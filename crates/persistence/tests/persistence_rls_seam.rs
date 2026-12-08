use corp_travel_domain::{EntityId, MembershipId, NewAuditEvent, PersonId, TenantId};
use corp_travel_persistence::{
    RlsContext, append_audit_event, begin_scoped_tx, redact_audit_state, run_migrations,
};
use serde_json::json;
use sqlx::{PgPool, Row, postgres::PgPoolOptions};
use uuid::Uuid;

fn admin_database_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://corp_travel:corp_travel@127.0.0.1:5432/corp_travel".into())
}

async fn setup_isolated_db() -> PgPool {
    let base_url = admin_database_url();
    let admin_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&base_url)
        .await
        .expect("connect admin postgres");

    let db_name = format!("corp_travel_test_{}", Uuid::now_v7().simple());
    sqlx::query(&format!("CREATE DATABASE {db_name}"))
        .execute(&admin_pool)
        .await
        .expect("create isolated test database");

    let (prefix, _) = base_url
        .rsplit_once('/')
        .expect("DATABASE_URL must contain db name");
    let test_url = format!("{prefix}/{db_name}");

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&test_url)
        .await
        .expect("connect isolated test database");

    run_migrations(&pool).await.expect("run migrations");
    pool
}

#[tokio::test]
async fn rls_enforces_tenant_and_entity_isolation_under_app_role() {
    let pool = setup_isolated_db().await;

    let tenant_a = TenantId::new();
    let tenant_b = TenantId::new();
    let entity_a1 = EntityId::new();
    let entity_a2 = EntityId::new();
    let entity_b1 = EntityId::new();

    // Seed with privileged connection (migrations/admin role)
    for (tid, name) in [(tenant_a, "Tenant A"), (tenant_b, "Tenant B")] {
        sqlx::query("INSERT INTO tenants (id, name) VALUES ($1, $2)")
            .bind(tid.as_uuid())
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
    }
    for (eid, tid, name) in [
        (entity_a1, tenant_a, "Entity A1"),
        (entity_a2, tenant_a, "Entity A2"),
        (entity_b1, tenant_b, "Entity B1"),
    ] {
        sqlx::query(
            "INSERT INTO entities (id, tenant_id, name, base_currency) VALUES ($1, $2, $3, 'USD')",
        )
        .bind(eid.as_uuid())
        .bind(tid.as_uuid())
        .bind(name)
        .execute(&pool)
        .await
        .unwrap();
    }

    // Scoped to Tenant A, Entity A1 -> must ONLY see Entity A1
    let mut tx = begin_scoped_tx(
        &pool,
        RlsContext {
            tenant_id: tenant_a,
            entity_id: Some(entity_a1),
        },
    )
    .await
    .unwrap();

    let rows = sqlx::query("SELECT id FROM entities")
        .fetch_all(&mut *tx)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get::<Uuid, _>("id"), entity_a1.as_uuid());

    // Attempting to insert an entity for Tenant B from Tenant A context must fail RLS WITH CHECK
    let cross_tenant_insert = sqlx::query(
        "INSERT INTO entities (id, tenant_id, name, base_currency) VALUES ($1, $2, 'Sneaky', 'USD')",
    )
    .bind(EntityId::new().as_uuid())
    .bind(tenant_b.as_uuid())
    .execute(&mut *tx)
    .await;
    assert!(cross_tenant_insert.is_err());

    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn audit_events_are_append_only_and_redact_person_pii() {
    let pool = setup_isolated_db().await;
    let tenant_id = TenantId::new();
    let entity_id = EntityId::new();

    sqlx::query("INSERT INTO tenants (id, name) VALUES ($1, 'Audit Corp')")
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

    let mut tx = begin_scoped_tx(
        &pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await
    .unwrap();

    let event = append_audit_event(
        &mut tx,
        &NewAuditEvent {
            tenant_id,
            entity_id: Some(entity_id),
            actor_person_id: Some(PersonId::new()),
            actor_membership_id: Some(MembershipId::new()),
            action: "membership.updated".into(),
            target_type: "membership".into(),
            target_id: Uuid::now_v7(),
            before_state: Some(json!({"status": "active", "display_name": "Jane Doe", "email": "jane@example.com"})),
            after_state: Some(json!({"status": "inactive", "external_subject": "sub-123"})),
            request_id: Some("req-1".into()),
            correlation_id: Some("corr-1".into()),
        },
    )
    .await
    .unwrap();

    let before = event.before_state.unwrap();
    assert_eq!(before["status"], "active");
    assert!(before.get("display_name").is_none());
    assert!(before.get("email").is_none());

    let after = event.after_state.unwrap();
    assert!(after.get("external_subject").is_none());

    // Direct mutation (UPDATE or DELETE) must be rejected by trigger / privileges
    let update_res = sqlx::query("UPDATE audit_events SET action = 'tampered' WHERE id = $1")
        .bind(event.id.as_uuid())
        .execute(&mut *tx)
        .await;
    assert!(update_res.is_err());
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
    let delete_res = sqlx::query("DELETE FROM audit_events WHERE id = $1")
        .bind(event.id.as_uuid())
        .execute(&mut *tx)
        .await;
    assert!(delete_res.is_err());

    tx.rollback().await.unwrap();

    // Verify standalone redaction helper strips nested PII too
    let redacted = redact_audit_state(json!({
        "nested": {"email": "a@b.com", "role": "traveler"},
        "passport": "X12345"
    }));
    assert!(redacted.get("passport").is_none());
    assert!(redacted["nested"].get("email").is_none());
    assert_eq!(redacted["nested"]["role"], "traveler");
}
