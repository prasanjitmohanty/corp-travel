use axum::Json;
use corp_travel_api_contract::{
    DelegationSummary, DevTokenRequest, DevTokenResponse, ErrorResponse, HealthResponse,
    PrincipalResponse, RoleSummary,
};
use utoipa::OpenApi;

use crate::routes::{health, principal};

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Corp Travel API",
        version = "0.1.0",
        description = "Phase 1 foundation contract for tenancy, identity, RBAC, and principal resolution."
    ),
    paths(health::health, principal::get_principal, principal::issue_dev_token,),
    components(schemas(
        HealthResponse,
        RoleSummary,
        DelegationSummary,
        PrincipalResponse,
        DevTokenRequest,
        DevTokenResponse,
        ErrorResponse
    ))
)]
pub struct ApiDoc;

pub async fn openapi_json() -> Json<utoipa::openapi::OpenApi> {
    Json(ApiDoc::openapi())
}
