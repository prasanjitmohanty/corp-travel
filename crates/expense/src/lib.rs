use chrono::NaiveDate;
use corp_travel_domain::{EntityId, LedgerAccountId, MembershipId, TenantId};
use corp_travel_persistence::{PersistenceError, RlsContext, begin_scoped_tx};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum ExpenseError {
    #[error("persistence error: {0}")]
    Persistence(#[from] PersistenceError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("duplicate receipt detected")]
    DuplicateReceipt,
    #[error("payout bank account is not verified for recipient")]
    UnverifiedPayoutAccount,
    #[error("payout provider error: {0}")]
    Payout(String),
    #[error("no eligible approved expenses found")]
    NoEligibleExpenses,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrLineItem {
    pub category: String,
    pub description: String,
    pub amount: Decimal,
    pub vat_amount: Decimal,
    pub reimbursable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrExtraction {
    pub merchant_name: String,
    pub expense_date: NaiveDate,
    pub jurisdiction: String,
    pub currency: String,
    pub line_items: Vec<OcrLineItem>,
}

pub trait OcrProvider: Send + Sync {
    fn extract_receipt(&self, raw_bytes: &[u8]) -> Result<OcrExtraction, ExpenseError>;
}

/// Deterministic OCR fake that auto-itemizes hotel folios (separating room, tax, meals, and non-reimbursable minibar).
pub struct FakeOcrProvider;

impl OcrProvider for FakeOcrProvider {
    fn extract_receipt(&self, raw_bytes: &[u8]) -> Result<OcrExtraction, ExpenseError> {
        let text = String::from_utf8_lossy(raw_bytes);
        if text.contains("HOTEL_FOLIO") {
            Ok(OcrExtraction {
                merchant_name: "The Meridian London".into(),
                expense_date: NaiveDate::from_ymd_opt(2026, 12, 8).unwrap(),
                jurisdiction: "GB".into(),
                currency: "GBP".into(),
                line_items: vec![
                    OcrLineItem {
                        category: "lodging".into(),
                        description: "Standard Room Night".into(),
                        amount: Decimal::new(20000, 2),
                        vat_amount: Decimal::new(3333, 2),
                        reimbursable: true,
                    },
                    OcrLineItem {
                        category: "meals".into(),
                        description: "Breakfast".into(),
                        amount: Decimal::new(2400, 2),
                        vat_amount: Decimal::new(400, 2),
                        reimbursable: true,
                    },
                    OcrLineItem {
                        category: "personal".into(),
                        description: "Minibar".into(),
                        amount: Decimal::new(1800, 2),
                        vat_amount: Decimal::ZERO,
                        reimbursable: false,
                    },
                ],
            })
        } else {
            Ok(OcrExtraction {
                merchant_name: "City Taxi".into(),
                expense_date: NaiveDate::from_ymd_opt(2026, 12, 8).unwrap(),
                jurisdiction: "US".into(),
                currency: "USD".into(),
                line_items: vec![OcrLineItem {
                    category: "ground_transport".into(),
                    description: "Airport transfer".into(),
                    amount: Decimal::new(4500, 2),
                    vat_amount: Decimal::ZERO,
                    reimbursable: true,
                }],
            })
        }
    }
}

/// Calculates recoverable VAT from a gross amount for supported US/UK/EU jurisdictions.
pub fn calculate_recoverable_vat(gross_amount: Decimal, jurisdiction: &str) -> Decimal {
    let rate = match jurisdiction {
        "GB" | "FR" => Decimal::new(20, 2),
        "DE" => Decimal::new(19, 2),
        _ => Decimal::ZERO,
    };
    if rate == Decimal::ZERO {
        return Decimal::ZERO;
    }
    let net = gross_amount / (Decimal::ONE + rate);
    (gross_amount - net).round_dp(2)
}

/// Computes statutory per-diem allowance (DE Verpflegungsmehraufwand, UK, US).
pub fn calculate_statutory_per_diem(
    jurisdiction: &str,
    full_days: u32,
    partial_days: u32,
) -> (String, Decimal) {
    let (currency, full_rate, partial_rate) = match jurisdiction {
        "DE" => ("EUR", Decimal::new(2800, 2), Decimal::new(1400, 2)),
        "GB" => ("GBP", Decimal::new(3500, 2), Decimal::new(1500, 2)),
        _ => ("USD", Decimal::new(6900, 2), Decimal::new(5175, 2)),
    };
    let total = (full_rate * Decimal::from(full_days) + partial_rate * Decimal::from(partial_days))
        .round_dp(2);
    (currency.to_owned(), total)
}

/// Computes statutory mileage reimbursement (US IRS, UK HMRC, DE Pendlerpauschale).
pub fn calculate_mileage_reimbursement(jurisdiction: &str, distance: Decimal) -> (String, Decimal) {
    let (currency, rate) = match jurisdiction {
        "GB" => ("GBP", Decimal::new(45, 2)),
        "DE" => ("EUR", Decimal::new(30, 2)),
        _ => ("USD", Decimal::new(67, 2)),
    };
    (currency.to_owned(), (distance * rate).round_dp(2))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmittedExpense {
    pub expense_id: Uuid,
    pub receipt_id: Uuid,
    pub matched_trip_id: Option<Uuid>,
    pub original_amount: Decimal,
    pub recoverable_vat_amount: Decimal,
    pub reimbursable_amount: Decimal,
    pub line_item_count: usize,
}

/// Uploads a receipt (rejecting SHA-256 duplicates), runs OCR + hotel-folio auto-itemization,
/// auto-matches overlapping trips, and persists Expense + ExpenseLineItems under RLS.
#[allow(clippy::too_many_arguments)]
pub async fn submit_receipt_expense(
    pool: &PgPool,
    ocr: &dyn OcrProvider,
    tenant_id: TenantId,
    entity_id: EntityId,
    membership_id: MembershipId,
    ledger_account_id: LedgerAccountId,
    storage_uri: &str,
    raw_bytes: &[u8],
) -> Result<SubmittedExpense, ExpenseError> {
    let sha256 = hex::encode(Sha256::digest(raw_bytes));
    let extracted = ocr.extract_receipt(raw_bytes)?;

    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await?;

    let receipt_id = Uuid::now_v7();
    let receipt_insert = sqlx::query(
        r#"
        INSERT INTO receipts (id, tenant_id, entity_id, uploaded_by_membership_id, storage_uri, content_sha256, ocr_payload)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
    )
    .bind(receipt_id)
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(membership_id.as_uuid())
    .bind(storage_uri)
    .bind(&sha256)
    .bind(serde_json::to_value(&extracted).unwrap_or_else(|_| json!({})))
    .execute(&mut *tx)
    .await;

    if let Err(sqlx::Error::Database(db_err)) = receipt_insert {
        if db_err.code().as_deref() == Some("23505") {
            return Err(ExpenseError::DuplicateReceipt);
        }
        return Err(ExpenseError::Database(sqlx::Error::Database(db_err)));
    } else if let Err(err) = receipt_insert {
        return Err(ExpenseError::Database(err));
    }

    // Auto-match an overlapping trip for this traveler
    let matched_trip_id: Option<Uuid> = sqlx::query(
        r#"
        SELECT id FROM trips
        WHERE traveler_membership_id = $1
          AND starts_at::date <= $2 AND ends_at::date >= $2
        ORDER BY starts_at DESC
        LIMIT 1
        "#,
    )
    .bind(membership_id.as_uuid())
    .bind(extracted.expense_date)
    .fetch_optional(&mut *tx)
    .await?
    .map(|r| r.get("id"));

    let mut original_amount = Decimal::ZERO;
    let mut recoverable_vat_amount = Decimal::ZERO;
    let mut reimbursable_amount = Decimal::ZERO;
    for item in &extracted.line_items {
        original_amount += item.amount;
        if item.reimbursable {
            reimbursable_amount += item.amount;
            recoverable_vat_amount += item.vat_amount;
        }
    }

    let expense_id = Uuid::now_v7();
    sqlx::query(
        r#"
        INSERT INTO expenses (
          id, tenant_id, entity_id, membership_id, trip_id, receipt_id, ledger_account_id,
          kind, merchant_name, expense_date, jurisdiction, original_currency,
          original_amount, recoverable_vat_amount, reimbursable_amount, status, policy_outcome
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, 'receipt', $8, $9, $10, $11, $12, $13, $14, 'submitted', 'in_policy')
        "#,
    )
    .bind(expense_id)
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(membership_id.as_uuid())
    .bind(matched_trip_id)
    .bind(receipt_id)
    .bind(ledger_account_id.as_uuid())
    .bind(&extracted.merchant_name)
    .bind(extracted.expense_date)
    .bind(&extracted.jurisdiction)
    .bind(&extracted.currency)
    .bind(original_amount)
    .bind(recoverable_vat_amount)
    .bind(reimbursable_amount)
    .execute(&mut *tx)
    .await?;

    for item in &extracted.line_items {
        sqlx::query(
            r#"
            INSERT INTO expense_line_items (
              id, tenant_id, entity_id, expense_id, category, description, amount, vat_amount, reimbursable
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(tenant_id.as_uuid())
        .bind(entity_id.as_uuid())
        .bind(expense_id)
        .bind(&item.category)
        .bind(&item.description)
        .bind(item.amount)
        .bind(item.vat_amount)
        .bind(item.reimbursable)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(SubmittedExpense {
        expense_id,
        receipt_id,
        matched_trip_id,
        original_amount,
        recoverable_vat_amount,
        reimbursable_amount,
        line_item_count: extracted.line_items.len(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayoutRail {
    Ach,
    FasterPayments,
    Sepa,
}

impl PayoutRail {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ach => "ach",
            Self::FasterPayments => "faster_payments",
            Self::Sepa => "sepa",
        }
    }
}

pub trait PayoutProvider: Send + Sync {
    fn dispatch_batch(
        &self,
        rail: PayoutRail,
        currency: &str,
        total_amount: Decimal,
        idempotency_key: &str,
    ) -> Result<String, ExpenseError>;
}

pub struct FakePayoutProvider;

impl PayoutProvider for FakePayoutProvider {
    fn dispatch_batch(
        &self,
        rail: PayoutRail,
        _currency: &str,
        total_amount: Decimal,
        _idempotency_key: &str,
    ) -> Result<String, ExpenseError> {
        if total_amount <= Decimal::ZERO {
            return Err(ExpenseError::Payout("total must be positive".into()));
        }
        Ok(format!(
            "batch_{}_{}",
            rail.as_str(),
            Uuid::now_v7().simple()
        ))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReimbursementBatchResult {
    pub batch_id: Uuid,
    pub provider_batch_ref: String,
    pub payout_count: usize,
    pub total_amount: Decimal,
}

/// Dispatches an idempotent reimbursement batch (ACH / Faster Payments / SEPA) for approved expenses,
/// requiring verified payout bank accounts in `traveler_profiles`.
#[allow(clippy::too_many_arguments)]
pub async fn execute_reimbursement_batch(
    pool: &PgPool,
    provider: &dyn PayoutProvider,
    tenant_id: TenantId,
    entity_id: EntityId,
    rail: PayoutRail,
    currency: &str,
    expense_ids: &[Uuid],
    idempotency_key: &str,
) -> Result<ReimbursementBatchResult, ExpenseError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await?;

    if let Some(existing) = sqlx::query(
        "SELECT id, provider_batch_ref, total_amount FROM reimbursement_batches WHERE tenant_id = $1 AND idempotency_key = $2",
    )
    .bind(tenant_id.as_uuid())
    .bind(idempotency_key)
    .fetch_optional(&mut *tx)
    .await?
    {
        let batch_id: Uuid = existing.get("id");
        let count: i64 =
            sqlx::query("SELECT COUNT(*) AS cnt FROM reimbursement_payouts WHERE batch_id = $1")
                .bind(batch_id)
                .fetch_one(&mut *tx)
                .await?
                .get("cnt");
        tx.commit().await?;
        return Ok(ReimbursementBatchResult {
            batch_id,
            provider_batch_ref: existing
                .get::<Option<String>, _>("provider_batch_ref")
                .unwrap_or_default(),
            payout_count: count as usize,
            total_amount: existing.get("total_amount"),
        });
    }

    let rows = sqlx::query(
        r#"
        SELECT e.id, e.membership_id, e.reimbursable_amount,
               COALESCE(tp.payout_bank_verified, false) AS bank_verified
        FROM expenses e
        INNER JOIN memberships m ON m.id = e.membership_id
        LEFT JOIN traveler_profiles tp ON tp.tenant_id = e.tenant_id AND tp.person_id = m.person_id
        WHERE e.id = ANY($1) AND e.status = 'approved' AND e.original_currency = $2
        "#,
    )
    .bind(expense_ids)
    .bind(currency)
    .fetch_all(&mut *tx)
    .await?;

    if rows.is_empty() {
        return Err(ExpenseError::NoEligibleExpenses);
    }

    let mut total_amount = Decimal::ZERO;
    for row in &rows {
        let verified: bool = row.get("bank_verified");
        if !verified {
            return Err(ExpenseError::UnverifiedPayoutAccount);
        }
        total_amount += row.get::<Decimal, _>("reimbursable_amount");
    }

    let provider_ref = provider.dispatch_batch(rail, currency, total_amount, idempotency_key)?;
    let batch_id = Uuid::now_v7();

    sqlx::query(
        r#"
        INSERT INTO reimbursement_batches (
          id, tenant_id, entity_id, rail, currency, total_amount, status, provider_batch_ref, idempotency_key
        )
        VALUES ($1, $2, $3, $4, $5, $6, 'settled', $7, $8)
        "#,
    )
    .bind(batch_id)
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(rail.as_str())
    .bind(currency)
    .bind(total_amount)
    .bind(&provider_ref)
    .bind(idempotency_key)
    .execute(&mut *tx)
    .await?;

    for row in &rows {
        let exp_id: Uuid = row.get("id");
        let mem_id: Uuid = row.get("membership_id");
        let amt: Decimal = row.get("reimbursable_amount");

        sqlx::query(
            r#"
            INSERT INTO reimbursement_payouts (
              id, tenant_id, entity_id, batch_id, expense_id, recipient_membership_id, amount, status, provider_payout_ref
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, 'settled', $8)
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(tenant_id.as_uuid())
        .bind(entity_id.as_uuid())
        .bind(batch_id)
        .bind(exp_id)
        .bind(mem_id)
        .bind(amt)
        .bind(format!("{provider_ref}_{exp_id}"))
        .execute(&mut *tx)
        .await?;

        sqlx::query("UPDATE expenses SET status = 'reimbursed', updated_at = now() WHERE id = $1")
            .bind(exp_id)
            .execute(&mut *tx)
            .await?;
    }

    sqlx::query(
        r#"
        INSERT INTO outbox_events (id, tenant_id, entity_id, topic, event_type, payload)
        VALUES ($1, $2, $3, 'expense.events', 'reimbursement.settled', $4)
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(json!({
        "batch_id": batch_id,
        "rail": rail.as_str(),
        "currency": currency,
        "total_amount": total_amount.to_string()
    }))
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(ReimbursementBatchResult {
        batch_id,
        provider_batch_ref: provider_ref,
        payout_count: rows.len(),
        total_amount,
    })
}
