use corp_travel_domain::{EntityId, MembershipId, PersonId, TenantId};
use corp_travel_persistence::run_migrations;
use corp_travel_support::{
    create_support_ticket, escalate_ticket_to_tmc, load_duty_of_care_map, record_traveler_checkin,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

fn admin_database_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://corp_travel:corp_travel@127.0.0.1:5432/corp_travel".into())
}

#[tokio::test]
async fn support_escalation_and_duty_of_care_checkin_work_under_rls() {
    let base = admin_database_url();
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect(&base)
        .await
        .unwrap();
    let db = format!("corp_travel_sup_{}", Uuid::now_v7().simple());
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

    sqlx::query("INSERT INTO tenants (id, name) VALUES ($1, 'Support Corp')")
        .bind(tenant_id.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO entities (id, tenant_id, name, base_currency) VALUES ($1, $2, 'EU', 'EUR')",
    )
    .bind(entity_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO persons (id, display_name) VALUES ($1, 'Maya')")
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

    let ticket = create_support_ticket(
        &pool,
        tenant_id,
        entity_id,
        membership_id,
        None,
        "urgent",
        "Cancelled flight BA178",
        "Need immediate rebooking to London",
    )
    .await
    .unwrap();
    assert_eq!(ticket.status, "open");

    let tmc_ref = escalate_ticket_to_tmc(&pool, tenant_id, entity_id, ticket.id)
        .await
        .unwrap();
    assert!(tmc_ref.starts_with("TMC-"));

    let pins = load_duty_of_care_map(&pool, tenant_id, entity_id)
        .await
        .unwrap();
    assert!(pins.is_empty());

    let checkin_id = record_traveler_checkin(
        &pool,
        tenant_id,
        entity_id,
        membership_id,
        "safe",
        Some("At airport lounge"),
    )
    .await
    .unwrap();
    assert_eq!(checkin_id.get_version_num(), 7);
}
