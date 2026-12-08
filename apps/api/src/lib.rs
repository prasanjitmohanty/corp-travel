pub mod routes;

use std::env;

use axum::{
    Router,
    routing::{get, post},
};
use sqlx::PgPool;

#[derive(Debug, Clone)]
pub struct ApiConfig {
    pub jwt_secret: String,
    pub enable_dev_auth: bool,
}

impl ApiConfig {
    pub fn from_env() -> Result<Self, String> {
        let app_env = env::var("APP_ENV").unwrap_or_else(|_| "development".to_owned());
        let is_production = app_env == "production";
        let enable_dev_auth = !is_production
            && env::var("ENABLE_DEV_AUTH")
                .map(|v| v != "false" && v != "0")
                .unwrap_or(true);
        let jwt_secret = match env::var("JWT_SECRET").or_else(|_| env::var("DEV_JWT_SECRET")) {
            Ok(secret) if !secret.trim().is_empty() => secret,
            _ if is_production => {
                return Err("JWT_SECRET must be configured in production".to_owned());
            }
            _ => "corp-travel-local-dev-secret".to_owned(),
        };

        Ok(Self {
            jwt_secret,
            enable_dev_auth,
        })
    }

    pub fn dev_for_tests() -> Self {
        Self {
            jwt_secret: "corp-travel-test-secret".to_owned(),
            enable_dev_auth: true,
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: ApiConfig,
}

/// Stateless starter router (used when no database pool is attached).
pub fn app() -> Router {
    Router::new()
        .route("/health", get(routes::health::health))
        .route("/openapi.json", get(routes::openapi::openapi_json))
}

/// Full Phase 1 & Phase 2 router backed by PostgreSQL with RLS-scoped routes.
pub fn app_with_state(pool: PgPool, config: ApiConfig) -> Router {
    let state = AppState { pool, config };
    Router::new()
        .route("/health", get(routes::health::health))
        .route("/openapi.json", get(routes::openapi::openapi_json))
        .route("/v1/principal", get(routes::principal::get_principal))
        .route("/v1/dev/tokens", post(routes::principal::issue_dev_token))
        .route("/v1/flights/search", post(routes::phase2::search_flights))
        .route("/v1/hotels/search", post(routes::phase2::search_hotels))
        .route(
            "/v1/expenses/per-diem",
            post(routes::phase2::calculate_per_diem),
        )
        .route(
            "/v1/expenses/mileage",
            post(routes::phase2::calculate_mileage),
        )
        .route("/v1/support/tickets", post(routes::phase2::create_ticket))
        .route(
            "/v1/duty-of-care/map",
            get(routes::phase2::duty_of_care_map),
        )
        .route(
            "/v1/duty-of-care/checkins",
            post(routes::phase2::duty_of_care_checkin),
        )
        .route(
            "/v1/scim/v2/Users",
            post(routes::phase2::scim_provision_user),
        )
        .route(
            "/v1/erp/export/journals",
            post(routes::phase2::erp_export_journal),
        )
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    #[tokio::test]
    async fn health_returns_service_status() {
        let response = app()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["content-type"], "application/json");
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        let health: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            health,
            serde_json::json!({"status": "ok", "service": "corp-travel-api"})
        );
    }

    #[tokio::test]
    async fn unknown_routes_return_not_found() {
        let response = app()
            .oneshot(
                Request::builder()
                    .uri("/missing")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
