use corp_travel_domain::{EntityId, MembershipId, TenantId};
use corp_travel_persistence::{PersistenceError, RlsContext, begin_scoped_tx};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Row};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum PolicyError {
    #[error("persistence error: {0}")]
    Persistence(#[from] PersistenceError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("approval request or step not found")]
    NotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnforcementMode {
    SoftWarning,
    HardBlock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyOutcome {
    InPolicy,
    SoftWarning,
    HardBlock,
}

impl PolicyOutcome {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InPolicy => "in_policy",
            Self::SoftWarning => "soft_warning",
            Self::HardBlock => "hard_block",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PolicyRules {
    pub max_hotel_nightly: Option<Decimal>,
    pub min_advance_booking_days: Option<u32>,
    pub min_hours_for_business_cabin: Option<u32>,
    pub price_to_beat_buffer_pct: Option<Decimal>,
    pub receipt_required_over: Option<Decimal>,
    #[serde(default)]
    pub blocked_suppliers: Vec<String>,
    pub enforcement: Option<EnforcementMode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TravelPolicyInput {
    pub amount: Decimal,
    pub market_offer_prices: Vec<Decimal>,
    pub advance_booking_days: u32,
    pub cabin_class: Option<String>,
    pub flight_duration_hours: Option<u32>,
    pub hotel_nightly_rate: Option<Decimal>,
    pub supplier_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyEvaluation {
    pub outcome: PolicyOutcome,
    pub price_to_beat_cap: Option<Decimal>,
    pub violations: Vec<String>,
}

/// Computes the dynamic "price-to-beat" benchmark cap as median(market_offer_prices) * (1 + buffer_pct / 100).
pub fn compute_price_to_beat(offer_prices: &[Decimal], buffer_pct: Decimal) -> Option<Decimal> {
    if offer_prices.is_empty() {
        return None;
    }
    let mut sorted = offer_prices.to_vec();
    sorted.sort();
    let mid = sorted.len() / 2;
    let median = if sorted.len() % 2 == 1 {
        sorted[mid]
    } else {
        (sorted[mid - 1] + sorted[mid]) / Decimal::from(2)
    };
    let multiplier = Decimal::ONE + (buffer_pct / Decimal::from(100));
    Some((median * multiplier).round_dp(2))
}

/// Evaluates static rules and dynamic price-to-beat benchmarks for a travel offer.
pub fn evaluate_travel_policy(rules: &PolicyRules, input: &TravelPolicyInput) -> PolicyEvaluation {
    let mut violations = Vec::new();

    if rules
        .blocked_suppliers
        .iter()
        .any(|s| s.eq_ignore_ascii_case(&input.supplier_code))
    {
        violations.push(format!(
            "supplier '{}' is blocked by policy",
            input.supplier_code
        ));
    }

    if let Some(min_days) = rules.min_advance_booking_days
        && input.advance_booking_days < min_days
    {
        violations.push(format!(
            "advance booking {}d is below minimum {}d",
            input.advance_booking_days, min_days
        ));
    }

    if let (Some(max_nightly), Some(nightly)) = (rules.max_hotel_nightly, input.hotel_nightly_rate)
        && nightly > max_nightly
    {
        violations.push(format!(
            "hotel nightly rate {} exceeds cap {}",
            nightly, max_nightly
        ));
    }

    if let (Some(min_hours), Some(cabin), Some(duration)) = (
        rules.min_hours_for_business_cabin,
        input.cabin_class.as_deref(),
        input.flight_duration_hours,
    ) && matches!(cabin, "business" | "first")
        && duration < min_hours
    {
        violations.push(format!(
            "{} cabin requires flight duration >= {}h (got {}h)",
            cabin, min_hours, duration
        ));
    }

    let price_to_beat_cap = rules
        .price_to_beat_buffer_pct
        .and_then(|pct| compute_price_to_beat(&input.market_offer_prices, pct));

    if let Some(cap) = price_to_beat_cap
        && input.amount > cap
    {
        violations.push(format!(
            "offer amount {} exceeds dynamic price-to-beat cap {}",
            input.amount, cap
        ));
    }

    let outcome = if violations.is_empty() {
        PolicyOutcome::InPolicy
    } else {
        match rules.enforcement.unwrap_or(EnforcementMode::SoftWarning) {
            EnforcementMode::SoftWarning => PolicyOutcome::SoftWarning,
            EnforcementMode::HardBlock => PolicyOutcome::HardBlock,
        }
    };

    PolicyEvaluation {
        outcome,
        price_to_beat_cap,
        violations,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyRecord {
    pub id: Uuid,
    pub tenant_id: TenantId,
    pub entity_id: Option<EntityId>,
    pub domain: String,
    pub name: String,
    pub rules: PolicyRules,
}

pub async fn create_policy(
    pool: &PgPool,
    tenant_id: TenantId,
    entity_id: Option<EntityId>,
    domain: &str,
    name: &str,
    rules: &PolicyRules,
) -> Result<PolicyRecord, PolicyError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id,
        },
    )
    .await?;

    let id = Uuid::now_v7();
    let rules_json = serde_json::to_value(rules)?;

    sqlx::query(
        r#"
        INSERT INTO policies (id, tenant_id, entity_id, domain, name, rules)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(id)
    .bind(tenant_id.as_uuid())
    .bind(entity_id.map(|e| e.as_uuid()))
    .bind(domain)
    .bind(name)
    .bind(rules_json)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(PolicyRecord {
        id,
        tenant_id,
        entity_id,
        domain: domain.to_owned(),
        name: name.to_owned(),
        rules: rules.clone(),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRequestRecord {
    pub id: Uuid,
    pub tenant_id: TenantId,
    pub entity_id: EntityId,
    pub requester_membership_id: MembershipId,
    pub subject_type: String,
    pub subject_id: Uuid,
    pub status: String,
    pub policy_outcome: String,
}

#[allow(clippy::too_many_arguments)]
pub async fn create_approval_request(
    pool: &PgPool,
    tenant_id: TenantId,
    entity_id: EntityId,
    requester_membership_id: MembershipId,
    subject_type: &str,
    subject_id: Uuid,
    policy_outcome: PolicyOutcome,
    justification: Option<&str>,
    approver_chain: &[MembershipId],
) -> Result<ApprovalRequestRecord, PolicyError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await?;

    let id = Uuid::now_v7();
    let status = if approver_chain.is_empty() && policy_outcome == PolicyOutcome::InPolicy {
        "approved"
    } else {
        "pending"
    };

    sqlx::query(
        r#"
        INSERT INTO approval_requests (
          id, tenant_id, entity_id, requester_membership_id,
          subject_type, subject_id, status, policy_outcome, justification
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        "#,
    )
    .bind(id)
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(requester_membership_id.as_uuid())
    .bind(subject_type)
    .bind(subject_id)
    .bind(status)
    .bind(policy_outcome.as_str())
    .bind(justification)
    .execute(&mut *tx)
    .await?;

    for (idx, approver) in approver_chain.iter().enumerate() {
        sqlx::query(
            r#"
            INSERT INTO approval_steps (
              id, tenant_id, entity_id, approval_request_id, step_order, approver_membership_id
            )
            VALUES ($1, $2, $3, $4, $5, $6)
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(tenant_id.as_uuid())
        .bind(entity_id.as_uuid())
        .bind(id)
        .bind((idx + 1) as i32)
        .bind(approver.as_uuid())
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(ApprovalRequestRecord {
        id,
        tenant_id,
        entity_id,
        requester_membership_id,
        subject_type: subject_type.to_owned(),
        subject_id,
        status: status.to_owned(),
        policy_outcome: policy_outcome.as_str().to_owned(),
    })
}

pub async fn decide_approval_request(
    pool: &PgPool,
    tenant_id: TenantId,
    entity_id: EntityId,
    request_id: Uuid,
    approver_membership_id: MembershipId,
    approved: bool,
    comment: Option<&str>,
) -> Result<String, PolicyError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await?;

    let step_status = if approved { "approved" } else { "rejected" };
    let updated = sqlx::query(
        r#"
        UPDATE approval_steps
        SET status = $1, comment = $2, decided_at = now()
        WHERE approval_request_id = $3 AND approver_membership_id = $4 AND status = 'pending'
        "#,
    )
    .bind(step_status)
    .bind(comment)
    .bind(request_id)
    .bind(approver_membership_id.as_uuid())
    .execute(&mut *tx)
    .await?;

    if updated.rows_affected() == 0 {
        return Err(PolicyError::NotFound);
    }

    let final_status = if !approved {
        "rejected".to_owned()
    } else {
        let remaining: i64 = sqlx::query(
            "SELECT COUNT(*) AS cnt FROM approval_steps WHERE approval_request_id = $1 AND status = 'pending'",
        )
        .bind(request_id)
        .fetch_one(&mut *tx)
        .await?
        .get("cnt");

        if remaining == 0 {
            "approved".to_owned()
        } else {
            "pending".to_owned()
        }
    };

    sqlx::query("UPDATE approval_requests SET status = $1, updated_at = now() WHERE id = $2")
        .bind(&final_status)
        .bind(request_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(final_status)
}
