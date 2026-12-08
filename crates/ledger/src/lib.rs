use std::str::FromStr;

use chrono::{DateTime, Utc};
use corp_travel_domain::{
    CurrencyCode, DomainError, EntityId, EntryDirection, IdempotencyRecordId, Journal, JournalId,
    JournalStatus, LedgerAccountId, LedgerEntry, LedgerEntryId, NewLedgerEntry, TenantId,
    validate_balanced_entries,
};
use corp_travel_persistence::{PersistenceError, RlsContext, begin_scoped_tx};
use rust_decimal::Decimal;
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Row, Transaction};
use thiserror::Error;
use uuid::Uuid;

const POST_JOURNAL_OPERATION: &str = "post_journal";

#[derive(Debug, Error)]
pub enum LedgerError {
    #[error("domain validation error: {0}")]
    Domain(#[from] DomainError),
    #[error("persistence error: {0}")]
    Persistence(#[from] PersistenceError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("idempotency key already used with different request payload")]
    IdempotencyConflict,
    #[error("duplicate source document for tenant")]
    DuplicateSource,
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Serialize)]
pub struct PostJournalCommand {
    pub tenant_id: TenantId,
    pub entity_id: EntityId,
    pub functional_currency: CurrencyCode,
    pub source_type: String,
    pub source_id: Uuid,
    #[serde(skip_serializing)]
    pub idempotency_key: String,
    pub entries: Vec<NewLedgerEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostedJournal {
    pub journal: Journal,
    pub entries: Vec<LedgerEntry>,
}

/// Posts a balanced, immutable Journal and its Ledger Entries inside an RLS-scoped transaction
/// with operation-specific idempotency.
pub async fn post_journal(
    pool: &PgPool,
    cmd: &PostJournalCommand,
) -> Result<PostedJournal, LedgerError> {
    if cmd.idempotency_key.trim().is_empty() {
        return Err(LedgerError::Domain(DomainError::InvalidAmount(
            "idempotency_key must not be empty".into(),
        )));
    }
    validate_balanced_entries(&cmd.entries)?;

    let request_hash = compute_request_hash(cmd)?;

    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id: cmd.tenant_id,
            entity_id: Some(cmd.entity_id),
        },
    )
    .await?;

    if let Some(existing) = sqlx::query(
        r#"
        SELECT request_hash, result_id
        FROM idempotency_records
        WHERE tenant_id = $1 AND operation = $2 AND idempotency_key = $3
        FOR UPDATE
        "#,
    )
    .bind(cmd.tenant_id.as_uuid())
    .bind(POST_JOURNAL_OPERATION)
    .bind(&cmd.idempotency_key)
    .fetch_optional(&mut *tx)
    .await?
    {
        let stored_hash: String = existing.get("request_hash");
        if stored_hash != request_hash {
            return Err(LedgerError::IdempotencyConflict);
        }
        if let Some(result_id) = existing.get::<Option<Uuid>, _>("result_id") {
            let posted = load_posted_journal(&mut tx, JournalId::from_uuid(result_id)).await?;
            tx.commit().await?;
            return Ok(posted);
        }
    }

    let idempotency_id = IdempotencyRecordId::new();
    let journal_id = JournalId::new();

    sqlx::query(
        r#"
        INSERT INTO idempotency_records (id, tenant_id, operation, idempotency_key, request_hash, result_id)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(idempotency_id.as_uuid())
    .bind(cmd.tenant_id.as_uuid())
    .bind(POST_JOURNAL_OPERATION)
    .bind(&cmd.idempotency_key)
    .bind(&request_hash)
    .bind(journal_id.as_uuid())
    .execute(&mut *tx)
    .await?;

    let insert_journal = sqlx::query(
        r#"
        INSERT INTO journals (id, tenant_id, entity_id, functional_currency, source_type, source_id, status)
        VALUES ($1, $2, $3, $4, $5, $6, 'draft')
        RETURNING created_at
        "#,
    )
    .bind(journal_id.as_uuid())
    .bind(cmd.tenant_id.as_uuid())
    .bind(cmd.entity_id.as_uuid())
    .bind(cmd.functional_currency.as_str())
    .bind(&cmd.source_type)
    .bind(cmd.source_id)
    .fetch_one(&mut *tx)
    .await;

    let created_at: DateTime<Utc> = match insert_journal {
        Ok(row) => row.get("created_at"),
        Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23505") => {
            return Err(LedgerError::DuplicateSource);
        }
        Err(err) => return Err(LedgerError::Database(err)),
    };

    let mut entries = Vec::with_capacity(cmd.entries.len());
    for entry in &cmd.entries {
        let entry_id = LedgerEntryId::new();
        let row = sqlx::query(
            r#"
            INSERT INTO ledger_entries (
              id, tenant_id, entity_id, journal_id, ledger_account_id,
              direction, original_currency, original_amount, functional_amount, exchange_rate
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            RETURNING created_at
            "#,
        )
        .bind(entry_id.as_uuid())
        .bind(cmd.tenant_id.as_uuid())
        .bind(cmd.entity_id.as_uuid())
        .bind(journal_id.as_uuid())
        .bind(entry.ledger_account_id.as_uuid())
        .bind(entry.direction.as_str())
        .bind(entry.original_currency.as_str())
        .bind(entry.original_amount)
        .bind(entry.functional_amount)
        .bind(entry.exchange_rate)
        .fetch_one(&mut *tx)
        .await?;

        entries.push(LedgerEntry {
            id: entry_id,
            tenant_id: cmd.tenant_id,
            entity_id: cmd.entity_id,
            journal_id,
            ledger_account_id: entry.ledger_account_id,
            direction: entry.direction,
            original_currency: entry.original_currency.clone(),
            original_amount: entry.original_amount,
            functional_amount: entry.functional_amount,
            exchange_rate: entry.exchange_rate,
            created_at: row.get("created_at"),
        });
    }

    let posted_row = sqlx::query(
        r#"
        UPDATE journals
        SET status = 'posted'
        WHERE id = $1
        RETURNING posted_at
        "#,
    )
    .bind(journal_id.as_uuid())
    .fetch_one(&mut *tx)
    .await?;

    let posted_at: Option<DateTime<Utc>> = posted_row.get("posted_at");

    tx.commit().await?;

    Ok(PostedJournal {
        journal: Journal {
            id: journal_id,
            tenant_id: cmd.tenant_id,
            entity_id: cmd.entity_id,
            functional_currency: cmd.functional_currency.clone(),
            source_type: cmd.source_type.clone(),
            source_id: cmd.source_id,
            status: JournalStatus::Posted,
            created_at,
            posted_at,
        },
        entries,
    })
}

async fn load_posted_journal(
    tx: &mut Transaction<'_, Postgres>,
    journal_id: JournalId,
) -> Result<PostedJournal, LedgerError> {
    let j_row = sqlx::query(
        r#"
        SELECT id, tenant_id, entity_id, functional_currency, source_type, source_id, status, created_at, posted_at
        FROM journals
        WHERE id = $1
        "#,
    )
    .bind(journal_id.as_uuid())
    .fetch_one(&mut **tx)
    .await?;

    let journal = Journal {
        id: JournalId::from_uuid(j_row.get("id")),
        tenant_id: TenantId::from_uuid(j_row.get("tenant_id")),
        entity_id: EntityId::from_uuid(j_row.get("entity_id")),
        functional_currency: CurrencyCode::new(
            j_row.get::<String, _>("functional_currency").trim(),
        )?,
        source_type: j_row.get("source_type"),
        source_id: j_row.get("source_id"),
        status: JournalStatus::from_str(&j_row.get::<String, _>("status"))?,
        created_at: j_row.get("created_at"),
        posted_at: j_row.get("posted_at"),
    };

    let e_rows = sqlx::query(
        r#"
        SELECT
          id, tenant_id, entity_id, journal_id, ledger_account_id,
          direction, original_currency, original_amount, functional_amount, exchange_rate, created_at
        FROM ledger_entries
        WHERE journal_id = $1
        ORDER BY created_at ASC, id ASC
        "#,
    )
    .bind(journal_id.as_uuid())
    .fetch_all(&mut **tx)
    .await?;

    let mut entries = Vec::with_capacity(e_rows.len());
    for row in e_rows {
        entries.push(LedgerEntry {
            id: LedgerEntryId::from_uuid(row.get("id")),
            tenant_id: TenantId::from_uuid(row.get("tenant_id")),
            entity_id: EntityId::from_uuid(row.get("entity_id")),
            journal_id: JournalId::from_uuid(row.get("journal_id")),
            ledger_account_id: LedgerAccountId::from_uuid(row.get("ledger_account_id")),
            direction: EntryDirection::from_str(&row.get::<String, _>("direction"))?,
            original_currency: CurrencyCode::new(row.get::<String, _>("original_currency").trim())?,
            original_amount: row.get::<Decimal, _>("original_amount"),
            functional_amount: row.get::<Decimal, _>("functional_amount"),
            exchange_rate: row.get::<Decimal, _>("exchange_rate"),
            created_at: row.get("created_at"),
        });
    }

    Ok(PostedJournal { journal, entries })
}

fn compute_request_hash(cmd: &PostJournalCommand) -> Result<String, LedgerError> {
    let payload = serde_json::to_vec(cmd)?;
    let digest = Sha256::digest(payload);
    Ok(hex::encode(digest))
}
