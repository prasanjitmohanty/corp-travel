use corp_travel_domain::{EntityId, LedgerAccountId, MembershipId, PersonId, TenantId};
use corp_travel_expense::{
    ExpenseError, FakeOcrProvider, FakePayoutProvider, PayoutRail, calculate_mileage_reimbursement,
    calculate_recoverable_vat, calculate_statutory_per_diem, execute_reimbursement_batch,
    submit_receipt_expense,
};
use corp_travel_persistence::run_migrations;
use rust_decimal_macros::dec;
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

fn admin_database_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://corp_travel:corp_travel@127.0.0.1:5432/corp_travel".into())
}

#[test]
fn vat_per_diem_and_mileage_calculators_match_jurisdiction_rates() {
    assert_eq!(calculate_recoverable_vat(dec!(120.00), "GB"), dec!(20.00));
    assert_eq!(calculate_recoverable_vat(dec!(119.00), "DE"), dec!(19.00));
    assert_eq!(calculate_recoverable_vat(dec!(100.00), "US"), dec!(0));

    let (de_ccy, de_pd) = calculate_statutory_per_diem("DE", 2, 1);
    assert_eq!(de_ccy, "EUR");
    assert_eq!(de_pd, dec!(70.00));

    let (uk_ccy, uk_mi) = calculate_mileage_reimbursement("GB", dec!(100));
    assert_eq!(uk_ccy, "GBP");
    assert_eq!(uk_mi, dec!(45.00));
}

#[tokio::test]
async fn hotel_folio_auto_itemization_duplicate_detection_and_idempotent_reimbursement() {
    let base = admin_database_url();
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect(&base)
        .await
        .unwrap();
    let db = format!("corp_travel_exp_{}", Uuid::now_v7().simple());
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
    let person_id = PersonId::new();
    let membership_id = MembershipId::new();
    let acct_id = LedgerAccountId::new();

    sqlx::query("INSERT INTO tenants (id, name) VALUES ($1, 'Expense Corp')")
        .bind(tenant_id.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO entities (id, tenant_id, name, base_currency) VALUES ($1, $2, 'UK', 'GBP')",
    )
    .bind(entity_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO persons (id, display_name) VALUES ($1, 'Sam')")
        .bind(person_id.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO memberships (id, tenant_id, entity_id, person_id) VALUES ($1, $2, $3, $4)",
    )
    .bind(membership_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(person_id.as_uuid())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO ledger_accounts (id, tenant_id, entity_id, code, name) VALUES ($1, $2, $3, '6200', 'Lodging')")
        .bind(acct_id.as_uuid())
        .bind(tenant_id.as_uuid())
        .bind(entity_id.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO traveler_profiles (id, tenant_id, person_id, payout_bank_token, payout_bank_verified) VALUES ($1, $2, $3, 'tok_gb_bank', true)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id.as_uuid())
    .bind(person_id.as_uuid())
    .execute(&pool)
    .await
    .unwrap();

    let folio_bytes = b"HOTEL_FOLIO: The Meridian London #8821";
    let submitted = submit_receipt_expense(
        &pool,
        &FakeOcrProvider,
        tenant_id,
        entity_id,
        membership_id,
        acct_id,
        "s3://receipts/folio-8821.pdf",
        folio_bytes,
    )
    .await
    .unwrap();

    // Room (200) + Breakfast (24) = 224 reimbursable; Minibar (18) excluded
    assert_eq!(submitted.original_amount, dec!(242.00));
    assert_eq!(submitted.reimbursable_amount, dec!(224.00));
    assert_eq!(submitted.recoverable_vat_amount, dec!(37.33));
    assert_eq!(submitted.line_item_count, 3);

    // Duplicate receipt upload rejected
    let dup = submit_receipt_expense(
        &pool,
        &FakeOcrProvider,
        tenant_id,
        entity_id,
        membership_id,
        acct_id,
        "s3://receipts/folio-8821-copy.pdf",
        folio_bytes,
    )
    .await
    .unwrap_err();
    assert!(matches!(dup, ExpenseError::DuplicateReceipt));

    // Approve expense and dispatch idempotent Faster Payments batch
    sqlx::query("UPDATE expenses SET status = 'approved' WHERE id = $1")
        .bind(submitted.expense_id)
        .execute(&pool)
        .await
        .unwrap();

    let batch = execute_reimbursement_batch(
        &pool,
        &FakePayoutProvider,
        tenant_id,
        entity_id,
        PayoutRail::FasterPayments,
        "GBP",
        &[submitted.expense_id],
        "reimb-batch-1",
    )
    .await
    .unwrap();
    assert_eq!(batch.payout_count, 1);
    assert_eq!(batch.total_amount, dec!(224.00));

    // Idempotent replay returns same batch without double paying
    let replay = execute_reimbursement_batch(
        &pool,
        &FakePayoutProvider,
        tenant_id,
        entity_id,
        PayoutRail::FasterPayments,
        "GBP",
        &[submitted.expense_id],
        "reimb-batch-1",
    )
    .await
    .unwrap();
    assert_eq!(replay.batch_id, batch.batch_id);
}
