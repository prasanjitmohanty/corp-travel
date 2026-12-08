use chrono::{DateTime, NaiveDate, Utc};
use corp_travel_domain::{EntityId, MembershipId, NewAuditEvent, PersonId, TenantId};
use corp_travel_persistence::{PersistenceError, RlsContext, append_audit_event, begin_scoped_tx};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgPool, Row};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum IdentityError {
    #[error("persistence error: {0}")]
    Persistence(#[from] PersistenceError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("invalid SSO assertion: {0}")]
    InvalidAssertion(String),
    #[error("provider error: {0}")]
    Provider(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SsoProtocol {
    Oidc,
    Saml,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedSsoSubject {
    pub external_subject: String,
    pub display_name: Option<String>,
    pub protocol: SsoProtocol,
}

pub trait IdpProvider: Send + Sync {
    fn verify_assertion(&self, assertion: &str) -> Result<VerifiedSsoSubject, IdentityError>;
}

/// Deterministic IdP verifier for local development and automated tests.
pub struct FakeIdpProvider {
    pub protocol: SsoProtocol,
}

impl IdpProvider for FakeIdpProvider {
    fn verify_assertion(&self, assertion: &str) -> Result<VerifiedSsoSubject, IdentityError> {
        let rest = assertion.strip_prefix("valid:").ok_or_else(|| {
            IdentityError::InvalidAssertion("assertion must start with valid:".into())
        })?;
        let mut parts = rest.splitn(2, ':');
        let subject = parts.next().unwrap_or_default().trim();
        if subject.is_empty() {
            return Err(IdentityError::InvalidAssertion("empty subject".into()));
        }
        let display_name = parts.next().map(|s| s.trim().to_owned());
        Ok(VerifiedSsoSubject {
            external_subject: subject.to_owned(),
            display_name,
            protocol: self.protocol,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScimUserPayload {
    pub external_subject: String,
    pub display_name: Option<String>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScimProvisionResult {
    pub person_id: PersonId,
    pub membership_id: MembershipId,
    pub active: bool,
}

/// Provisions or updates a Person + Membership via SCIM 2.0 inside an RLS-scoped transaction.
pub async fn provision_scim_user(
    pool: &PgPool,
    tenant_id: TenantId,
    entity_id: Option<EntityId>,
    payload: &ScimUserPayload,
) -> Result<ScimProvisionResult, IdentityError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id,
        },
    )
    .await?;

    let existing_person = sqlx::query("SELECT id FROM persons WHERE external_subject = $1")
        .bind(&payload.external_subject)
        .fetch_optional(&mut *tx)
        .await?;

    let lifecycle = if payload.active { "active" } else { "inactive" };

    let person_id = match existing_person {
        Some(row) => {
            let id = PersonId::from_uuid(row.get("id"));
            sqlx::query(
                "UPDATE persons SET display_name = COALESCE($2, display_name), updated_at = now() WHERE id = $1",
            )
            .bind(id.as_uuid())
            .bind(&payload.display_name)
            .execute(&mut *tx)
            .await?;
            id
        }
        None => {
            let id = PersonId::new();
            sqlx::query(
                "INSERT INTO persons (id, external_subject, display_name, lifecycle_status) VALUES ($1, $2, $3, 'active')",
            )
            .bind(id.as_uuid())
            .bind(&payload.external_subject)
            .bind(&payload.display_name)
            .execute(&mut *tx)
            .await?;
            id
        }
    };

    let existing_membership =
        sqlx::query("SELECT id FROM memberships WHERE tenant_id = $1 AND person_id = $2 LIMIT 1")
            .bind(tenant_id.as_uuid())
            .bind(person_id.as_uuid())
            .fetch_optional(&mut *tx)
            .await?;

    let membership_id = match existing_membership {
        Some(row) => {
            let id = MembershipId::from_uuid(row.get("id"));
            sqlx::query(
                "UPDATE memberships SET lifecycle_status = $2, updated_at = now() WHERE id = $1",
            )
            .bind(id.as_uuid())
            .bind(lifecycle)
            .execute(&mut *tx)
            .await?;
            id
        }
        None => {
            let id = MembershipId::new();
            sqlx::query(
                "INSERT INTO memberships (id, tenant_id, entity_id, person_id, lifecycle_status) VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(id.as_uuid())
            .bind(tenant_id.as_uuid())
            .bind(entity_id.map(|e| e.as_uuid()))
            .bind(person_id.as_uuid())
            .bind(lifecycle)
            .execute(&mut *tx)
            .await?;
            id
        }
    };

    append_audit_event(
        &mut tx,
        &NewAuditEvent {
            tenant_id,
            entity_id,
            actor_person_id: None,
            actor_membership_id: None,
            action: "scim.user.provisioned".into(),
            target_type: "membership".into(),
            target_id: membership_id.as_uuid(),
            before_state: None,
            after_state: Some(json!({ "lifecycle_status": lifecycle })),
            request_id: None,
            correlation_id: None,
        },
    )
    .await?;

    tx.commit().await?;

    Ok(ScimProvisionResult {
        person_id,
        membership_id,
        active: payload.active,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HrisEmployeeRecord {
    pub membership_id: MembershipId,
    pub manager_membership_id: Option<MembershipId>,
    pub department_code: Option<String>,
    pub department_name: Option<String>,
    pub cost_center_code: Option<String>,
    pub cost_center_name: Option<String>,
    pub external_hris_id: String,
    pub employment_status: String,
}

pub trait HrisProvider: Send + Sync {
    fn fetch_directory(
        &self,
        tenant_id: TenantId,
    ) -> Result<Vec<HrisEmployeeRecord>, IdentityError>;
}

pub struct FakeHrisProvider {
    pub records: Vec<HrisEmployeeRecord>,
}

impl HrisProvider for FakeHrisProvider {
    fn fetch_directory(
        &self,
        _tenant_id: TenantId,
    ) -> Result<Vec<HrisEmployeeRecord>, IdentityError> {
        Ok(self.records.clone())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HrisSyncSummary {
    pub synced_count: usize,
    pub offboarded_count: usize,
}

/// Syncs org units and employment status from an HRIS provider.
/// Offboarded employees have their Membership deactivated, pending approvals cancelled,
/// and an `identity.events` outbox event emitted.
pub async fn sync_hris_directory(
    pool: &PgPool,
    tenant_id: TenantId,
    entity_id: EntityId,
    provider: &dyn HrisProvider,
) -> Result<HrisSyncSummary, IdentityError> {
    let records = provider.fetch_directory(tenant_id)?;
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await?;

    let mut offboarded_count = 0usize;

    for record in &records {
        let department_id = if let (Some(code), Some(name)) =
            (&record.department_code, &record.department_name)
        {
            Some(upsert_org_unit(&mut tx, tenant_id, entity_id, "department", code, name).await?)
        } else {
            None
        };

        let cost_center_id = if let (Some(code), Some(name)) =
            (&record.cost_center_code, &record.cost_center_name)
        {
            Some(upsert_org_unit(&mut tx, tenant_id, entity_id, "cost_center", code, name).await?)
        } else {
            None
        };

        sqlx::query(
            r#"
            INSERT INTO membership_org_attributes (
              id, tenant_id, entity_id, membership_id, manager_membership_id,
              department_id, cost_center_id, external_hris_id, employment_status
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            ON CONFLICT (tenant_id, membership_id) DO UPDATE SET
              manager_membership_id = EXCLUDED.manager_membership_id,
              department_id = EXCLUDED.department_id,
              cost_center_id = EXCLUDED.cost_center_id,
              external_hris_id = EXCLUDED.external_hris_id,
              employment_status = EXCLUDED.employment_status,
              updated_at = now()
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(tenant_id.as_uuid())
        .bind(entity_id.as_uuid())
        .bind(record.membership_id.as_uuid())
        .bind(record.manager_membership_id.map(|m| m.as_uuid()))
        .bind(department_id)
        .bind(cost_center_id)
        .bind(&record.external_hris_id)
        .bind(&record.employment_status)
        .execute(&mut *tx)
        .await?;

        if record.employment_status == "offboarded" {
            offboarded_count += 1;

            sqlx::query(
                "UPDATE memberships SET lifecycle_status = 'inactive', updated_at = now() WHERE id = $1",
            )
            .bind(record.membership_id.as_uuid())
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                r#"
                UPDATE approval_requests
                SET status = 'cancelled', updated_at = now()
                WHERE requester_membership_id = $1 AND status = 'pending'
                "#,
            )
            .bind(record.membership_id.as_uuid())
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                r#"
                UPDATE approval_steps
                SET status = 'cancelled'
                WHERE approver_membership_id = $1 AND status = 'pending'
                "#,
            )
            .bind(record.membership_id.as_uuid())
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                r#"
                INSERT INTO outbox_events (id, tenant_id, entity_id, topic, event_type, payload)
                VALUES ($1, $2, $3, 'identity.events', 'membership.offboarded', $4)
                "#,
            )
            .bind(Uuid::now_v7())
            .bind(tenant_id.as_uuid())
            .bind(entity_id.as_uuid())
            .bind(json!({
                "membership_id": record.membership_id.as_uuid(),
                "entity_id": entity_id.as_uuid()
            }))
            .execute(&mut *tx)
            .await?;

            append_audit_event(
                &mut tx,
                &NewAuditEvent {
                    tenant_id,
                    entity_id: Some(entity_id),
                    actor_person_id: None,
                    actor_membership_id: None,
                    action: "hris.membership.offboarded".into(),
                    target_type: "membership".into(),
                    target_id: record.membership_id.as_uuid(),
                    before_state: Some(json!({ "lifecycle_status": "active" })),
                    after_state: Some(json!({ "lifecycle_status": "inactive" })),
                    request_id: None,
                    correlation_id: None,
                },
            )
            .await?;
        }
    }

    tx.commit().await?;

    Ok(HrisSyncSummary {
        synced_count: records.len(),
        offboarded_count,
    })
}

async fn upsert_org_unit(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tenant_id: TenantId,
    entity_id: EntityId,
    kind: &str,
    code: &str,
    name: &str,
) -> Result<Uuid, sqlx::Error> {
    let row = sqlx::query(
        r#"
        INSERT INTO org_units (id, tenant_id, entity_id, kind, code, name)
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (entity_id, kind, code) DO UPDATE SET
          name = EXCLUDED.name,
          updated_at = now()
        RETURNING id
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(kind)
    .bind(code)
    .bind(name)
    .fetch_one(&mut **tx)
    .await?;

    Ok(row.get("id"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TravelerProfileInput {
    pub legal_name: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub date_of_birth: Option<NaiveDate>,
    pub passport_token: Option<String>,
    pub known_traveler_number: Option<String>,
    pub payout_bank_token: Option<String>,
    pub payout_bank_verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TravelerProfileRecord {
    pub id: Uuid,
    pub tenant_id: TenantId,
    pub person_id: PersonId,
    pub legal_name: Option<String>,
    pub email: Option<String>,
    pub payout_bank_verified: bool,
    pub erased_at: Option<DateTime<Utc>>,
}

pub async fn upsert_traveler_profile(
    pool: &PgPool,
    tenant_id: TenantId,
    person_id: PersonId,
    input: &TravelerProfileInput,
) -> Result<TravelerProfileRecord, IdentityError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id: None,
        },
    )
    .await?;

    let row = sqlx::query(
        r#"
        INSERT INTO traveler_profiles (
          id, tenant_id, person_id, legal_name, email, phone, date_of_birth,
          passport_token, known_traveler_number, payout_bank_token, payout_bank_verified
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        ON CONFLICT (tenant_id, person_id) DO UPDATE SET
          legal_name = EXCLUDED.legal_name,
          email = EXCLUDED.email,
          phone = EXCLUDED.phone,
          date_of_birth = EXCLUDED.date_of_birth,
          passport_token = EXCLUDED.passport_token,
          known_traveler_number = EXCLUDED.known_traveler_number,
          payout_bank_token = EXCLUDED.payout_bank_token,
          payout_bank_verified = EXCLUDED.payout_bank_verified,
          updated_at = now()
        RETURNING id, legal_name, email, payout_bank_verified, erased_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id.as_uuid())
    .bind(person_id.as_uuid())
    .bind(&input.legal_name)
    .bind(&input.email)
    .bind(&input.phone)
    .bind(input.date_of_birth)
    .bind(&input.passport_token)
    .bind(&input.known_traveler_number)
    .bind(&input.payout_bank_token)
    .bind(input.payout_bank_verified)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(TravelerProfileRecord {
        id: row.get("id"),
        tenant_id,
        person_id,
        legal_name: row.get("legal_name"),
        email: row.get("email"),
        payout_bank_verified: row.get("payout_bank_verified"),
        erased_at: row.get("erased_at"),
    })
}

/// GDPR right-to-erasure: clears isolated Person PII fields without touching immutable ledger or audit tables.
pub async fn erase_traveler_profile_pii(
    pool: &PgPool,
    tenant_id: TenantId,
    person_id: PersonId,
) -> Result<TravelerProfileRecord, IdentityError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id: None,
        },
    )
    .await?;

    let row = sqlx::query(
        r#"
        UPDATE traveler_profiles
        SET
          legal_name = NULL,
          email = NULL,
          phone = NULL,
          date_of_birth = NULL,
          passport_token = NULL,
          known_traveler_number = NULL,
          loyalty_programs = '[]'::jsonb,
          payout_bank_token = NULL,
          payout_bank_verified = false,
          erased_at = now(),
          updated_at = now()
        WHERE tenant_id = $1 AND person_id = $2
        RETURNING id, legal_name, email, payout_bank_verified, erased_at
        "#,
    )
    .bind(tenant_id.as_uuid())
    .bind(person_id.as_uuid())
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE persons SET display_name = NULL, lifecycle_status = 'anonymized', updated_at = now() WHERE id = $1",
    )
    .bind(person_id.as_uuid())
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(TravelerProfileRecord {
        id: row.get("id"),
        tenant_id,
        person_id,
        legal_name: row.get("legal_name"),
        email: row.get("email"),
        payout_bank_verified: row.get("payout_bank_verified"),
        erased_at: row.get("erased_at"),
    })
}
