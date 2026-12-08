use corp_travel_domain::{
    CurrencyCode, DomainError, EntityId, EntryDirection, JournalId, LedgerAccountId,
    NewLedgerEntry, TenantId,
};
use corp_travel_ledger::{LedgerError, PostJournalCommand, PostedJournal, post_journal};
use corp_travel_persistence::{PersistenceError, RlsContext, begin_scoped_tx};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Row};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum AccountingError {
    #[error("domain error: {0}")]
    Domain(#[from] DomainError),
    #[error("ledger error: {0}")]
    Ledger(#[from] LedgerError),
    #[error("persistence error: {0}")]
    Persistence(#[from] PersistenceError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("ERP connector error: {0}")]
    Erp(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErpProviderKind {
    Quickbooks,
    Xero,
    Netsuite,
}

impl ErpProviderKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Quickbooks => "quickbooks",
            Self::Xero => "xero",
            Self::Netsuite => "netsuite",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErpAccountDto {
    pub external_id: String,
    pub code: String,
    pub name: String,
}

pub trait ErpConnector: Send + Sync {
    fn provider(&self) -> ErpProviderKind;
    fn fetch_chart_of_accounts(&self) -> Result<Vec<ErpAccountDto>, AccountingError>;
    fn export_journal(&self, journal_id: JournalId) -> Result<String, AccountingError>;
}

pub struct FakeErpConnector {
    pub kind: ErpProviderKind,
}

impl ErpConnector for FakeErpConnector {
    fn provider(&self) -> ErpProviderKind {
        self.kind
    }

    fn fetch_chart_of_accounts(&self) -> Result<Vec<ErpAccountDto>, AccountingError> {
        Ok(vec![
            ErpAccountDto {
                external_id: format!("{}_acc_6100", self.kind.as_str()),
                code: "6100".into(),
                name: "Travel Expense".into(),
            },
            ErpAccountDto {
                external_id: format!("{}_acc_2100", self.kind.as_str()),
                code: "2100".into(),
                name: "Accounts Payable".into(),
            },
        ])
    }

    fn export_journal(&self, journal_id: JournalId) -> Result<String, AccountingError> {
        Ok(format!(
            "{}_JE_{}",
            self.kind.as_str().to_uppercase(),
            journal_id
        ))
    }
}

#[derive(Debug, Clone)]
pub struct FxSettlementCommand {
    pub tenant_id: TenantId,
    pub entity_id: EntityId,
    pub functional_currency: CurrencyCode,
    pub original_currency: CurrencyCode,
    pub original_amount: Decimal,
    pub booking_fx_rate: Decimal,
    pub settlement_fx_rate: Decimal,
    pub payable_account_id: LedgerAccountId,
    pub cash_account_id: LedgerAccountId,
    pub fx_gain_loss_account_id: LedgerAccountId,
    pub source_id: Uuid,
    pub idempotency_key: String,
}

/// Posts a balanced settlement Journal in functional currency, automatically booking
/// realized FX gain or loss when `settlement_fx_rate != booking_fx_rate`.
pub async fn post_fx_settlement_journal(
    pool: &PgPool,
    cmd: &FxSettlementCommand,
) -> Result<PostedJournal, AccountingError> {
    let booked_functional = (cmd.original_amount * cmd.booking_fx_rate).round_dp(2);
    let settled_functional = (cmd.original_amount * cmd.settlement_fx_rate).round_dp(2);

    let mut entries = vec![
        NewLedgerEntry {
            ledger_account_id: cmd.payable_account_id,
            direction: EntryDirection::Debit,
            original_currency: cmd.original_currency.clone(),
            original_amount: cmd.original_amount,
            functional_amount: booked_functional,
            exchange_rate: cmd.booking_fx_rate,
        },
        NewLedgerEntry {
            ledger_account_id: cmd.cash_account_id,
            direction: EntryDirection::Credit,
            original_currency: cmd.original_currency.clone(),
            original_amount: cmd.original_amount,
            functional_amount: settled_functional,
            exchange_rate: cmd.settlement_fx_rate,
        },
    ];

    let diff = settled_functional - booked_functional;
    if diff > Decimal::ZERO {
        // Paid more functional currency than booked -> FX loss (Debit)
        entries.push(NewLedgerEntry {
            ledger_account_id: cmd.fx_gain_loss_account_id,
            direction: EntryDirection::Debit,
            original_currency: cmd.functional_currency.clone(),
            original_amount: diff,
            functional_amount: diff,
            exchange_rate: Decimal::ONE,
        });
    } else if diff < Decimal::ZERO {
        // Paid less functional currency than booked -> FX gain (Credit)
        let gain = -diff;
        entries.push(NewLedgerEntry {
            ledger_account_id: cmd.fx_gain_loss_account_id,
            direction: EntryDirection::Credit,
            original_currency: cmd.functional_currency.clone(),
            original_amount: gain,
            functional_amount: gain,
            exchange_rate: Decimal::ONE,
        });
    }

    let posted = post_journal(
        pool,
        &PostJournalCommand {
            tenant_id: cmd.tenant_id,
            entity_id: cmd.entity_id,
            functional_currency: cmd.functional_currency.clone(),
            source_type: "fx_settlement".into(),
            source_id: cmd.source_id,
            idempotency_key: cmd.idempotency_key.clone(),
            entries,
        },
    )
    .await?;

    Ok(posted)
}

/// Idempotently exports a posted Journal to an Entity's ERP connection (QuickBooks, Xero, or NetSuite).
pub async fn export_journal_to_erp(
    pool: &PgPool,
    connector: &dyn ErpConnector,
    tenant_id: TenantId,
    entity_id: EntityId,
    connection_id: Uuid,
    journal_id: JournalId,
) -> Result<String, AccountingError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await?;

    if let Some(existing) = sqlx::query(
        "SELECT external_document_id FROM erp_journal_exports WHERE connection_id = $1 AND journal_id = $2",
    )
    .bind(connection_id)
    .bind(journal_id.as_uuid())
    .fetch_optional(&mut *tx)
    .await?
    {
        let doc_id: String = existing.get("external_document_id");
        tx.commit().await?;
        return Ok(doc_id);
    }

    let external_doc_id = connector.export_journal(journal_id)?;

    sqlx::query(
        r#"
        INSERT INTO erp_journal_exports (id, tenant_id, entity_id, connection_id, journal_id, external_document_id)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(connection_id)
    .bind(journal_id.as_uuid())
    .bind(&external_doc_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(external_doc_id)
}

/// Marks pending outbox events as published (used by the Redpanda relay worker).
pub async fn drain_unpublished_outbox(
    pool: &PgPool,
    tenant_id: TenantId,
    entity_id: Option<EntityId>,
) -> Result<usize, AccountingError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id,
        },
    )
    .await?;

    let updated =
        sqlx::query("UPDATE outbox_events SET published_at = now() WHERE published_at IS NULL")
            .execute(&mut *tx)
            .await?;

    tx.commit().await?;
    Ok(updated.rows_affected() as usize)
}
