use corp_travel_domain::{EntityId, TenantId};
use corp_travel_identity::{
    FakeHrisProvider, FakeIdpProvider, HrisEmployeeRecord, IdpProvider, ScimUserPayload,
    SsoProtocol, TravelerProfileInput, erase_traveler_profile_pii, provision_scim_user,
    sync_hris_directory, upsert_traveler_profile,
};
use corp_travel_persistence::run_migrations;
use sqlx::{PgPool, Row, postgres::PgPoolOptions};
use uuid::Uuid;

fn admin_database_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://corp_travel:corp_travel@127.0.0.1:5432/corp_travel".into())
}

async fn setup_db() -> (PgPool, TenantId, EntityId) {
    let base = admin_database_url();
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect(&base)
        .await
        .unwrap();
    let db = format!("corp_travel_id_{}", Uuid::now_v7().simple());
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
    sqlx::query("INSERT INTO tenants (id, name) VALUES ($1, 'Identity Corp')")
        .bind(tenant_id.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO entities (id, tenant_id, name, base_currency) VALUES ($1, $2, 'UK Ltd', 'GBP')")
        .bind(entity_id.as_uuid())
        .bind(tenant_id.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    (pool, tenant_id, entity_id)
}

#[tokio::test]
async fn sso_scim_hris_offboarding_and_gdpr_erasure_work_end_to_end() {
    let (pool, tenant_id, entity_id) = setup_db().await;

    // 1. SSO assertion verification
    let idp = FakeIdpProvider {
        protocol: SsoProtocol::Oidc,
    };
    let subject = idp
        .verify_assertion("valid:okta-user-42:Jordan Lee")
        .unwrap();
    assert_eq!(subject.external_subject, "okta-user-42");
    assert!(idp.verify_assertion("tampered-token").is_err());

    // 2. SCIM provisioning
    let scim = provision_scim_user(
        &pool,
        tenant_id,
        Some(entity_id),
        &ScimUserPayload {
            external_subject: subject.external_subject.clone(),
            display_name: subject.display_name.clone(),
            active: true,
        },
    )
    .await
    .unwrap();
    assert!(scim.active);

    // 3. Upsert isolated PII profile and erase via GDPR without affecting audit_events
    let profile = upsert_traveler_profile(
        &pool,
        tenant_id,
        scim.person_id,
        &TravelerProfileInput {
            legal_name: Some("Jordan Lee".into()),
            email: Some("jordan@identity.example".into()),
            phone: Some("+447700900001".into()),
            date_of_birth: None,
            passport_token: Some("tok_pass_1".into()),
            known_traveler_number: Some("KTN123".into()),
            payout_bank_token: Some("tok_bank_1".into()),
            payout_bank_verified: true,
        },
    )
    .await
    .unwrap();
    assert_eq!(profile.email.as_deref(), Some("jordan@identity.example"));

    let erased = erase_traveler_profile_pii(&pool, tenant_id, scim.person_id)
        .await
        .unwrap();
    assert!(erased.email.is_none());
    assert!(erased.legal_name.is_none());
    assert!(erased.erased_at.is_some());

    // 4. HRIS sync with offboarding revokes membership and emits outbox event
    let hris = FakeHrisProvider {
        records: vec![HrisEmployeeRecord {
            membership_id: scim.membership_id,
            manager_membership_id: None,
            department_code: Some("ENG".into()),
            department_name: Some("Engineering".into()),
            cost_center_code: Some("CC-100".into()),
            cost_center_name: Some("Platform".into()),
            external_hris_id: "hris-42".into(),
            employment_status: "offboarded".into(),
        }],
    };
    let summary = sync_hris_directory(&pool, tenant_id, entity_id, &hris)
        .await
        .unwrap();
    assert_eq!(summary.synced_count, 1);
    assert_eq!(summary.offboarded_count, 1);

    let status: String = sqlx::query("SELECT lifecycle_status FROM memberships WHERE id = $1")
        .bind(scim.membership_id.as_uuid())
        .fetch_one(&pool)
        .await
        .unwrap()
        .get("lifecycle_status");
    assert_eq!(status, "inactive");

    let outbox_count: i64 = sqlx::query(
        "SELECT COUNT(*) AS cnt FROM outbox_events WHERE event_type = 'membership.offboarded'",
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .get("cnt");
    assert_eq!(outbox_count, 1);
}
