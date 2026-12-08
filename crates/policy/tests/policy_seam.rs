use corp_travel_domain::{EntityId, MembershipId, PersonId, TenantId};
use corp_travel_persistence::run_migrations;
use corp_travel_policy::{
    EnforcementMode, PolicyOutcome, PolicyRules, TravelPolicyInput, compute_price_to_beat,
    create_approval_request, create_policy, decide_approval_request, evaluate_travel_policy,
};
use rust_decimal_macros::dec;
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

fn admin_database_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://corp_travel:corp_travel@127.0.0.1:5432/corp_travel".into())
}

async fn setup_policy_db() -> (PgPool, TenantId, EntityId, MembershipId, MembershipId) {
    let base = admin_database_url();
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect(&base)
        .await
        .unwrap();
    let db = format!("corp_travel_pol_{}", Uuid::now_v7().simple());
    sqlx::query(&format!("CREATE DATABASE {db}"))
        .execute(&admin)
        .await
        .unwrap();
    let (prefix, _) = base.rsplit_once('/').unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&format!("{prefix}/{db}"))
        .await
        .unwrap();
    run_migrations(&pool).await.unwrap();

    let tenant_id = TenantId::new();
    let entity_id = EntityId::new();
    let requester = MembershipId::new();
    let manager = MembershipId::new();

    sqlx::query("INSERT INTO tenants (id, name) VALUES ($1, 'Policy Corp')")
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

    for mid in [requester, manager] {
        let pid = PersonId::new();
        sqlx::query("INSERT INTO persons (id, display_name) VALUES ($1, 'User')")
            .bind(pid.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO memberships (id, tenant_id, entity_id, person_id) VALUES ($1, $2, $3, $4)",
        )
        .bind(mid.as_uuid())
        .bind(tenant_id.as_uuid())
        .bind(entity_id.as_uuid())
        .bind(pid.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    }

    (pool, tenant_id, entity_id, requester, manager)
}

#[test]
fn dynamic_price_to_beat_and_static_rules_evaluate_accurately() {
    let cap = compute_price_to_beat(&[dec!(300), dec!(400), dec!(500)], dec!(15)).unwrap();
    assert_eq!(cap, dec!(460.00));

    let rules = PolicyRules {
        max_hotel_nightly: Some(dec!(250)),
        min_advance_booking_days: Some(7),
        min_hours_for_business_cabin: Some(6),
        price_to_beat_buffer_pct: Some(dec!(15)),
        receipt_required_over: Some(dec!(25)),
        blocked_suppliers: vec!["BAD_AIR".into()],
        enforcement: Some(EnforcementMode::HardBlock),
    };

    let in_policy = evaluate_travel_policy(
        &rules,
        &TravelPolicyInput {
            amount: dec!(440),
            market_offer_prices: vec![dec!(300), dec!(400), dec!(500)],
            advance_booking_days: 10,
            cabin_class: Some("economy".into()),
            flight_duration_hours: Some(3),
            hotel_nightly_rate: None,
            supplier_code: "DUFFEL_BA".into(),
        },
    );
    assert_eq!(in_policy.outcome, PolicyOutcome::InPolicy);
    assert_eq!(in_policy.price_to_beat_cap, Some(dec!(460.00)));

    let blocked = evaluate_travel_policy(
        &rules,
        &TravelPolicyInput {
            amount: dec!(520),
            market_offer_prices: vec![dec!(300), dec!(400), dec!(500)],
            advance_booking_days: 2,
            cabin_class: Some("business".into()),
            flight_duration_hours: Some(3),
            hotel_nightly_rate: None,
            supplier_code: "BAD_AIR".into(),
        },
    );
    assert_eq!(blocked.outcome, PolicyOutcome::HardBlock);
    assert_eq!(blocked.violations.len(), 4);
}

#[tokio::test]
async fn policy_persistence_and_multistep_approval_workflow_run_under_rls() {
    let (pool, tenant_id, entity_id, requester, manager) = setup_policy_db().await;

    let saved = create_policy(
        &pool,
        tenant_id,
        Some(entity_id),
        "travel",
        "Standard US Travel",
        &PolicyRules {
            price_to_beat_buffer_pct: Some(dec!(15)),
            enforcement: Some(EnforcementMode::SoftWarning),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(saved.name, "Standard US Travel");

    let req = create_approval_request(
        &pool,
        tenant_id,
        entity_id,
        requester,
        "booking",
        Uuid::now_v7(),
        PolicyOutcome::SoftWarning,
        Some("Direct flight needed for client keynote"),
        &[manager],
    )
    .await
    .unwrap();
    assert_eq!(req.status, "pending");

    let status = decide_approval_request(
        &pool,
        tenant_id,
        entity_id,
        req.id,
        manager,
        true,
        Some("Approved for keynote"),
    )
    .await
    .unwrap();
    assert_eq!(status, "approved");
}
