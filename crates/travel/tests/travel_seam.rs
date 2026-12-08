use chrono::{Duration, Utc};
use corp_travel_domain::{
    Delegation, DelegationId, EntityId, LifecycleStatus, Membership, MembershipId, PersonId,
    TenantId,
};
use corp_travel_persistence::run_migrations;
use corp_travel_policy::{EnforcementMode, PolicyOutcome, PolicyRules};
use corp_travel_travel::{
    CheckoutFlightCommand, DuffelFakeSupplier, FakePaymentVault, FlightSearchQuery, FlightSupplier,
    HotelAggregatorFakeSupplier, HotelSearchQuery, HotelSupplier, cancel_flight_booking,
    checkout_flight_booking,
};
use rust_decimal_macros::dec;
use sqlx::{PgPool, Row, postgres::PgPoolOptions};
use uuid::Uuid;

fn admin_database_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://corp_travel:corp_travel@127.0.0.1:5432/corp_travel".into())
}

#[tokio::test]
async fn delegation_flight_checkout_and_cancellation_captures_unused_credit() {
    let base = admin_database_url();
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect(&base)
        .await
        .unwrap();
    let db = format!("corp_travel_trv_{}", Uuid::now_v7().simple());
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
    let exec_person = PersonId::new();
    let ea_person = PersonId::new();
    let exec_mem = MembershipId::new();
    let ea_mem = MembershipId::new();
    let pm_id = Uuid::now_v7();
    let now = Utc::now();

    sqlx::query("INSERT INTO tenants (id, name) VALUES ($1, 'Travel Corp')")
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
    for (pid, mid) in [(exec_person, exec_mem), (ea_person, ea_mem)] {
        sqlx::query("INSERT INTO persons (id, display_name) VALUES ($1, 'Traveler')")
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
    sqlx::query(
        "INSERT INTO payment_methods (id, tenant_id, entity_id, provider, vault_token, card_brand, last4, exp_month, exp_year) VALUES ($1, $2, $3, 'stripe_vault', 'tok_visa_corp', 'visa', '4242', 12, 2028)",
    )
    .bind(pm_id)
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .execute(&pool)
    .await
    .unwrap();

    let delegation_id = DelegationId::new();
    sqlx::query(
        "INSERT INTO delegations (id, tenant_id, entity_id, principal_membership_id, delegate_membership_id, starts_at, ends_at) VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(delegation_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(exec_mem.as_uuid())
    .bind(ea_mem.as_uuid())
    .bind(now - Duration::hours(1))
    .bind(now + Duration::hours(24))
    .execute(&pool)
    .await
    .unwrap();

    // Search flights & hotels through supplier traits
    let flight_supplier = DuffelFakeSupplier;
    let offers = flight_supplier
        .search_flights(&FlightSearchQuery {
            origin: "JFK".into(),
            destination: "LHR".into(),
            departure_at: now + Duration::days(14),
            cabin_class: "economy".into(),
        })
        .unwrap();
    assert_eq!(offers.len(), 3);

    let hotel_supplier = HotelAggregatorFakeSupplier;
    let hotels = hotel_supplier
        .search_hotels(&HotelSearchQuery {
            city: "London".into(),
            country_code: "GB".into(),
            check_in: now + Duration::days(14),
            check_out: now + Duration::days(17),
        })
        .unwrap();
    assert!(hotels[0].corporate_rate);

    let market_prices: Vec<_> = offers.iter().map(|o| o.total_amount).collect();
    let booked = checkout_flight_booking(
        &pool,
        &flight_supplier,
        &FakePaymentVault,
        &CheckoutFlightCommand {
            tenant_id,
            entity_id,
            traveler_membership: Membership {
                id: exec_mem,
                tenant_id,
                entity_id: Some(entity_id),
                person_id: exec_person,
                lifecycle_status: LifecycleStatus::Active,
                created_at: now,
                updated_at: now,
            },
            actor_membership: Membership {
                id: ea_mem,
                tenant_id,
                entity_id: Some(entity_id),
                person_id: ea_person,
                lifecycle_status: LifecycleStatus::Active,
                created_at: now,
                updated_at: now,
            },
            delegation: Some(Delegation {
                id: delegation_id,
                tenant_id,
                entity_id,
                principal_membership_id: exec_mem,
                delegate_membership_id: ea_mem,
                lifecycle_status: LifecycleStatus::Active,
                starts_at: now - Duration::hours(1),
                ends_at: Some(now + Duration::hours(24)),
                created_at: now,
                updated_at: now,
            }),
            trip_title: "London QBR".into(),
            offer: offers[0].clone(),
            market_offer_prices: market_prices,
            advance_booking_days: 14,
            policy_rules: PolicyRules {
                price_to_beat_buffer_pct: Some(dec!(15)),
                enforcement: Some(EnforcementMode::HardBlock),
                ..Default::default()
            },
            payment_method_id: pm_id,
            payment_vault_token: "tok_visa_corp".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(booked.policy_evaluation.outcome, PolicyOutcome::InPolicy);

    // Cancel and verify unused airline credit is captured
    let credit_id = cancel_flight_booking(
        &pool,
        &flight_supplier,
        tenant_id,
        entity_id,
        booked.booking_id,
        exec_person,
    )
    .await
    .unwrap();
    assert!(credit_id.is_some());

    let credit_status: String =
        sqlx::query("SELECT status FROM unused_flight_credits WHERE id = $1")
            .bind(credit_id.unwrap())
            .fetch_one(&pool)
            .await
            .unwrap()
            .get("status");
    assert_eq!(credit_status, "available");
}
