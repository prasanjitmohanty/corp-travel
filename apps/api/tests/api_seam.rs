use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use corp_travel_api::{ApiConfig, app_with_state};
use corp_travel_api_contract::{
    AllowanceResponse, DevTokenRequest, DevTokenResponse, FlightSearchRequest,
    FlightSearchResponse, PrincipalResponse, SupportTicketCreateRequest, SupportTicketResponse,
    TravelerCheckinRequest, TravelerCheckinResponse,
};
use corp_travel_domain::{EntityId, MembershipId, PersonId, TenantId};
use corp_travel_persistence::run_migrations;
use sqlx::{PgPool, postgres::PgPoolOptions};
use tower::ServiceExt;
use uuid::Uuid;

fn admin_database_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://corp_travel:corp_travel@127.0.0.1:5432/corp_travel".into())
}

async fn setup_api_db() -> (PgPool, TenantId, EntityId, PersonId, MembershipId) {
    let base_url = admin_database_url();
    let admin_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&base_url)
        .await
        .expect("connect admin postgres");

    let db_name = format!("corp_travel_api_{}", Uuid::now_v7().simple());
    sqlx::query(&format!("CREATE DATABASE {db_name}"))
        .execute(&admin_pool)
        .await
        .expect("create isolated api db");

    let (prefix, _) = base_url.rsplit_once('/').unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&format!("{prefix}/{db_name}"))
        .await
        .expect("connect isolated api db");

    run_migrations(&pool).await.expect("run migrations");

    let tenant_id = TenantId::new();
    let entity_id = EntityId::new();
    let person_id = PersonId::new();
    let membership_id = MembershipId::new();

    sqlx::query("INSERT INTO tenants (id, name) VALUES ($1, 'Acme Global')")
        .bind(tenant_id.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO entities (id, tenant_id, name, base_currency) VALUES ($1, $2, 'Acme US', 'USD')",
    )
    .bind(entity_id.as_uuid())
    .bind(tenant_id.as_uuid())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO persons (id, external_subject, display_name) VALUES ($1, 'dev-sub-1', 'Alex Rivera')",
    )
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

    // Assign canonical traveler role (seeded in 0002_rbac_delegation.sql)
    let traveler_role_id = Uuid::parse_str("01900000-0000-7000-8000-000000000001").unwrap();
    sqlx::query(
        "INSERT INTO role_assignments (id, tenant_id, entity_id, membership_id, role_id) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(membership_id.as_uuid())
    .bind(traveler_role_id)
    .execute(&pool)
    .await
    .unwrap();

    (pool, tenant_id, entity_id, person_id, membership_id)
}

#[tokio::test]
async fn openapi_endpoint_returns_valid_phase1_spec() {
    let (pool, _, _, _, _) = setup_api_db().await;
    let router = app_with_state(pool, ApiConfig::dev_for_tests());

    let res = router
        .oneshot(
            Request::builder()
                .uri("/openapi.json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let body = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(doc["info"]["title"], "Corp Travel API");
    assert!(doc["paths"]["/v1/principal"].is_object());
}

#[tokio::test]
async fn dev_token_and_principal_resolution_work_and_prod_disables_dev_tokens() {
    let (pool, tenant_id, entity_id, person_id, membership_id) = setup_api_db().await;

    // 1. Missing bearer token -> 401
    let router = app_with_state(pool.clone(), ApiConfig::dev_for_tests());
    let unauth = router
        .oneshot(
            Request::builder()
                .uri("/v1/principal")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // 2. Issue dev token in dev mode
    let router = app_with_state(pool.clone(), ApiConfig::dev_for_tests());
    let token_req = DevTokenRequest {
        tenant_id: tenant_id.as_uuid(),
        entity_id: Some(entity_id.as_uuid()),
        membership_id: membership_id.as_uuid(),
    };
    let token_res = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/dev/tokens")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&token_req).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(token_res.status(), StatusCode::OK);
    let token_body = to_bytes(token_res.into_body(), 64 * 1024).await.unwrap();
    let issued: DevTokenResponse = serde_json::from_slice(&token_body).unwrap();
    assert_eq!(issued.token_type, "Bearer");

    // 3. Call /v1/principal with issued Bearer token
    let router = app_with_state(pool.clone(), ApiConfig::dev_for_tests());
    let principal_res = router
        .oneshot(
            Request::builder()
                .uri("/v1/principal")
                .header(
                    header::AUTHORIZATION,
                    format!("Bearer {}", issued.access_token),
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(principal_res.status(), StatusCode::OK);
    let p_body = to_bytes(principal_res.into_body(), 64 * 1024)
        .await
        .unwrap();
    let principal: PrincipalResponse = serde_json::from_slice(&p_body).unwrap();
    assert_eq!(principal.person_id, person_id.as_uuid());
    assert_eq!(principal.tenant_id, tenant_id.as_uuid());
    assert_eq!(principal.entity_id, Some(entity_id.as_uuid()));
    assert!(
        principal
            .effective_permissions
            .contains(&"travel_book_self".to_owned())
    );

    // 4. Production mode disables /v1/dev/tokens -> 404
    let prod_router = app_with_state(
        pool,
        ApiConfig {
            jwt_secret: "prod-secret".into(),
            enable_dev_auth: false,
        },
    );
    let prod_res = prod_router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/dev/tokens")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&token_req).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prod_res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn phase2_travel_expense_support_and_duty_of_care_routes_work() {
    let (pool, tenant_id, entity_id, _, membership_id) = setup_api_db().await;

    let router = app_with_state(pool.clone(), ApiConfig::dev_for_tests());
    let token_res = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/dev/tokens")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::to_vec(&DevTokenRequest {
                        tenant_id: tenant_id.as_uuid(),
                        entity_id: Some(entity_id.as_uuid()),
                        membership_id: membership_id.as_uuid(),
                    })
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let issued: DevTokenResponse =
        serde_json::from_slice(&to_bytes(token_res.into_body(), 64 * 1024).await.unwrap()).unwrap();
    let auth = format!("Bearer {}", issued.access_token);

    // 1. Flight search returns offers + dynamic price-to-beat cap
    let flight_res = app_with_state(pool.clone(), ApiConfig::dev_for_tests())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/flights/search")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::to_vec(&FlightSearchRequest {
                        origin: "JFK".into(),
                        destination: "LHR".into(),
                        departure_at: chrono::Utc::now() + chrono::Duration::days(10),
                        cabin_class: "economy".into(),
                    })
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(flight_res.status(), StatusCode::OK);
    let flights: FlightSearchResponse =
        serde_json::from_slice(&to_bytes(flight_res.into_body(), 64 * 1024).await.unwrap())
            .unwrap();
    assert_eq!(flights.offers.len(), 3);
    assert!(flights.price_to_beat_cap.is_some());

    // 2. Statutory per-diem calculation
    let pd_res = app_with_state(pool.clone(), ApiConfig::dev_for_tests())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/expenses/per-diem")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"jurisdiction":"DE","full_days":2,"partial_days":1}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pd_res.status(), StatusCode::OK);
    let allowance: AllowanceResponse =
        serde_json::from_slice(&to_bytes(pd_res.into_body(), 64 * 1024).await.unwrap()).unwrap();
    assert_eq!(allowance.currency, "EUR");
    assert_eq!(allowance.amount, "70.00");

    // 3. Support ticket & Duty of Care check-in
    let ticket_res = app_with_state(pool.clone(), ApiConfig::dev_for_tests())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/support/tickets")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::to_vec(&SupportTicketCreateRequest {
                        booking_id: None,
                        priority: "urgent".into(),
                        subject: "Flight delayed".into(),
                        message: "Please rebook me".into(),
                    })
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ticket_res.status(), StatusCode::OK);
    let ticket: SupportTicketResponse =
        serde_json::from_slice(&to_bytes(ticket_res.into_body(), 64 * 1024).await.unwrap())
            .unwrap();
    assert_eq!(ticket.status, "open");

    let checkin_res = app_with_state(pool, ApiConfig::dev_for_tests())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/duty-of-care/checkins")
                .header(header::AUTHORIZATION, &auth)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::to_vec(&TravelerCheckinRequest {
                        status: "safe".into(),
                        note: Some("Arrived at hotel".into()),
                    })
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(checkin_res.status(), StatusCode::OK);
    let checkin: TravelerCheckinResponse =
        serde_json::from_slice(&to_bytes(checkin_res.into_body(), 64 * 1024).await.unwrap())
            .unwrap();
    assert_eq!(checkin.status, "safe");
}
