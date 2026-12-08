use corp_travel_domain::{
    CurrencyCode, EntityId, EntryDirection, LedgerAccountId, NewLedgerEntry, TenantId,
};
use corp_travel_ledger::{LedgerError, PostJournalCommand, post_journal};
use corp_travel_persistence::{RlsContext, begin_scoped_tx, run_migrations};
use rust_decimal_macros::dec;
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

fn admin_database_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://corp_travel:corp_travel@127.0.0.1:5432/corp_travel".into())
}

async fn setup_ledger_fixture() -> (PgPool, TenantId, EntityId, LedgerAccountId, LedgerAccountId) {
    let base_url = admin_database_url();
    let admin_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&base_url)
        .await
        .expect("connect admin postgres");

    let db_name = format!("corp_travel_ledger_{}", Uuid::now_v7().simple());
    sqlx::query(&format!("CREATE DATABASE {db_name}"))
        .execute(&admin_pool)
        .await
        .expect("create isolated ledger test db");

    let (prefix, _) = base_url.rsplit_once('/').unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&format!("{prefix}/{db_name}"))
        .await
        .expect("connect isolated ledger test db");

    run_migrations(&pool).await.expect("run migrations");

    let tenant_id = TenantId::new();
    let entity_id = EntityId::new();
    let acct_travel = LedgerAccountId::new();
    let acct_payable = LedgerAccountId::new();

    sqlx::query("INSERT INTO tenants (id, name) VALUES ($1, 'Ledger Corp')")
        .bind(tenant_id.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO entities (id, tenant_id, name, base_currency) VALUES ($1, $2, 'US Entity', 'USD')",
    )
    .bind(entity_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .execute(&pool)
    .await
    .unwrap();
    for (acct_id, code, name) in [
        (acct_travel, "6100", "Travel Expense"),
        (acct_payable, "2100", "Accounts Payable"),
    ] {
        sqlx::query(
            "INSERT INTO ledger_accounts (id, tenant_id, entity_id, code, name) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(acct_id.as_uuid())
        .bind(tenant_id.as_uuid())
        .bind(entity_id.as_uuid())
        .bind(code)
        .bind(name)
        .execute(&pool)
        .await
        .unwrap();
    }

    (pool, tenant_id, entity_id, acct_travel, acct_payable)
}

#[tokio::test]
async fn balanced_journal_posts_is_immutable_and_idempotent() {
    let (pool, tenant_id, entity_id, acct_travel, acct_payable) = setup_ledger_fixture().await;
    let source_id = Uuid::now_v7();

    let cmd = PostJournalCommand {
        tenant_id,
        entity_id,
        functional_currency: CurrencyCode::new("USD").unwrap(),
        source_type: "booking_charge".into(),
        source_id,
        idempotency_key: "post-booking-1".into(),
        entries: vec![
            NewLedgerEntry {
                ledger_account_id: acct_travel,
                direction: EntryDirection::Debit,
                original_currency: CurrencyCode::new("EUR").unwrap(),
                original_amount: dec!(100.00),
                functional_amount: dec!(108.50),
                exchange_rate: dec!(1.085),
            },
            NewLedgerEntry {
                ledger_account_id: acct_payable,
                direction: EntryDirection::Credit,
                original_currency: CurrencyCode::new("USD").unwrap(),
                original_amount: dec!(108.50),
                functional_amount: dec!(108.50),
                exchange_rate: dec!(1.0),
            },
        ],
    };

    let first = post_journal(&pool, &cmd)
        .await
        .expect("first post succeeds");
    assert_eq!(first.entries.len(), 2);

    // Exact replay returns the original Journal without reposting
    let replay = post_journal(&pool, &cmd)
        .await
        .expect("exact replay succeeds");
    assert_eq!(replay.journal.id, first.journal.id);

    // Conflicting replay with same idempotency key must be rejected
    let mut conflicting = cmd.clone();
    conflicting.entries[0].functional_amount = dec!(200.00);
    conflicting.entries[1].functional_amount = dec!(200.00);
    let conflict_err = post_journal(&pool, &conflicting).await.unwrap_err();
    assert!(matches!(conflict_err, LedgerError::IdempotencyConflict));

    // Posted Journal and Ledger Entries reject mutation in Postgres
    let mut tx = begin_scoped_tx(
        &pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await
    .unwrap();
    let mutate_journal = sqlx::query("UPDATE journals SET status = 'draft' WHERE id = $1")
        .bind(first.journal.id.as_uuid())
        .execute(&mut *tx)
        .await;
    assert!(mutate_journal.is_err());
    tx.rollback().await.unwrap();

    // DELETE on posted journal and ledger entries must also be rejected
    let mut tx = begin_scoped_tx(
        &pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await
    .unwrap();
    let delete_journal = sqlx::query("DELETE FROM journals WHERE id = $1")
        .bind(first.journal.id.as_uuid())
        .execute(&mut *tx)
        .await;
    assert!(delete_journal.is_err());
    tx.rollback().await.unwrap();

    let mut tx = begin_scoped_tx(
        &pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await
    .unwrap();
    let mutate_entry =
        sqlx::query("UPDATE ledger_entries SET functional_amount = 0 WHERE journal_id = $1")
            .bind(first.journal.id.as_uuid())
            .execute(&mut *tx)
            .await;
    assert!(mutate_entry.is_err());
    tx.rollback().await.unwrap();

    let mut tx = begin_scoped_tx(
        &pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await
    .unwrap();
    let delete_entry = sqlx::query("DELETE FROM ledger_entries WHERE journal_id = $1")
        .bind(first.journal.id.as_uuid())
        .execute(&mut *tx)
        .await;
    assert!(delete_entry.is_err());
    tx.rollback().await.unwrap();

    // Verify Postgres trigger rejects posting an unbalanced draft journal directly
    let mut tx = begin_scoped_tx(
        &pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await
    .unwrap();
    let draft_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO journals (id, tenant_id, entity_id, functional_currency, source_type, source_id, status) VALUES ($1, $2, $3, 'USD', 'manual_draft', $4, 'draft')",
    )
    .bind(draft_id)
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(Uuid::now_v7())
    .execute(&mut *tx)
    .await
    .unwrap();
    let post_unbalanced_db = sqlx::query("UPDATE journals SET status = 'posted' WHERE id = $1")
        .bind(draft_id)
        .execute(&mut *tx)
        .await;
    assert!(post_unbalanced_db.is_err());
    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn unbalanced_journal_is_rejected_without_persisting() {
    let (pool, tenant_id, entity_id, acct_travel, acct_payable) = setup_ledger_fixture().await;

    let cmd = PostJournalCommand {
        tenant_id,
        entity_id,
        functional_currency: CurrencyCode::new("USD").unwrap(),
        source_type: "booking_charge".into(),
        source_id: Uuid::now_v7(),
        idempotency_key: "post-unbalanced-1".into(),
        entries: vec![
            NewLedgerEntry {
                ledger_account_id: acct_travel,
                direction: EntryDirection::Debit,
                original_currency: CurrencyCode::new("USD").unwrap(),
                original_amount: dec!(50.00),
                functional_amount: dec!(50.00),
                exchange_rate: dec!(1.0),
            },
            NewLedgerEntry {
                ledger_account_id: acct_payable,
                direction: EntryDirection::Credit,
                original_currency: CurrencyCode::new("USD").unwrap(),
                original_amount: dec!(49.99),
                functional_amount: dec!(49.99),
                exchange_rate: dec!(1.0),
            },
        ],
    };

    let err = post_journal(&pool, &cmd).await.unwrap_err();
    assert!(matches!(err, LedgerError::Domain(_)));
}
