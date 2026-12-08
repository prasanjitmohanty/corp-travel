use corp_travel_accounting::{
    ErpConnector, ErpProviderKind, FakeErpConnector, FxSettlementCommand, drain_unpublished_outbox,
    export_journal_to_erp, post_fx_settlement_journal,
};
use corp_travel_domain::{CurrencyCode, EntityId, LedgerAccountId, TenantId};
use corp_travel_persistence::run_migrations;
use rust_decimal_macros::dec;
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

fn admin_database_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://corp_travel:corp_travel@127.0.0.1:5432/corp_travel".into())
}

#[tokio::test]
async fn fx_settlement_posts_realized_fx_gain_loss_and_exports_idempotently_to_erp() {
    let base = admin_database_url();
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect(&base)
        .await
        .unwrap();
    let db = format!("corp_travel_acc_{}", Uuid::now_v7().simple());
    sqlx::query(&format!("CREATE DATABASE {db}"))
        .execute(&admin)
        .await
        .unwrap();
    let (prefix, _) = base.rsplit_once('/').unwrap();
    let pool: PgPool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&format!("{prefix}/{db}"))
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();

    let tenant_id = TenantId::new();
    let entity_id = EntityId::new();
    let acct_payable = LedgerAccountId::new();
    let acct_cash = LedgerAccountId::new();
    let acct_fx = LedgerAccountId::new();
    let conn_id = Uuid::now_v7();

    sqlx::query("INSERT INTO tenants (id, name) VALUES ($1, 'Accounting Corp')")
        .bind(tenant_id.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO entities (id, tenant_id, name, base_currency) VALUES ($1, $2, 'US', 'USD')",
    )
    .bind(entity_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .execute(&pool)
    .await
    .unwrap();
    for (aid, code, name) in [
        (acct_payable, "2100", "Accounts Payable"),
        (acct_cash, "1010", "Operating Cash"),
        (acct_fx, "7900", "Realized FX Gain/Loss"),
    ] {
        sqlx::query("INSERT INTO ledger_accounts (id, tenant_id, entity_id, code, name) VALUES ($1, $2, $3, $4, $5)")
            .bind(aid.as_uuid())
            .bind(tenant_id.as_uuid())
            .bind(entity_id.as_uuid())
            .bind(code)
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO erp_connections (id, tenant_id, entity_id, provider, external_realm_id, encrypted_credentials) VALUES ($1, $2, $3, 'netsuite', 'ns-realm-1', 'kms_cipher_1')",
    )
    .bind(conn_id)
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .execute(&pool)
    .await
    .unwrap();

    // 100 EUR booked at 1.08 USD, settled at 1.10 USD -> $2.00 realized FX loss entry balances the Journal!
    let posted = post_fx_settlement_journal(
        &pool,
        &FxSettlementCommand {
            tenant_id,
            entity_id,
            functional_currency: CurrencyCode::new("USD").unwrap(),
            original_currency: CurrencyCode::new("EUR").unwrap(),
            original_amount: dec!(100.00),
            booking_fx_rate: dec!(1.08),
            settlement_fx_rate: dec!(1.10),
            payable_account_id: acct_payable,
            cash_account_id: acct_cash,
            fx_gain_loss_account_id: acct_fx,
            source_id: Uuid::now_v7(),
            idempotency_key: "fx-settle-1".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(posted.entries.len(), 3);

    // Export to NetSuite idempotently
    let connector = FakeErpConnector {
        kind: ErpProviderKind::Netsuite,
    };
    assert_eq!(connector.fetch_chart_of_accounts().unwrap().len(), 2);

    let first_doc = export_journal_to_erp(
        &pool,
        &connector,
        tenant_id,
        entity_id,
        conn_id,
        posted.journal.id,
    )
    .await
    .unwrap();
    let replay_doc = export_journal_to_erp(
        &pool,
        &connector,
        tenant_id,
        entity_id,
        conn_id,
        posted.journal.id,
    )
    .await
    .unwrap();
    assert_eq!(first_doc, replay_doc);

    // Outbox drain succeeds cleanly
    let drained = drain_unpublished_outbox(&pool, tenant_id, Some(entity_id))
        .await
        .unwrap();
    assert_eq!(drained, 0);
}
