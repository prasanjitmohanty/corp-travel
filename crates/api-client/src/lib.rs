use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct HealthResponse {
    pub status: String,
    pub service: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct RoleSummary {
    pub role_id: Uuid,
    pub scope: String,
    pub name: String,
    pub entity_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct DelegationSummary {
    pub delegation_id: Uuid,
    pub entity_id: Uuid,
    pub principal_membership_id: Uuid,
    pub starts_at: DateTime<Utc>,
    pub ends_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct PrincipalResponse {
    pub person_id: Uuid,
    pub display_name: Option<String>,
    pub tenant_id: Uuid,
    pub entity_id: Option<Uuid>,
    pub membership_id: Uuid,
    pub lifecycle_status: String,
    pub roles: Vec<RoleSummary>,
    pub effective_permissions: Vec<String>,
    pub active_delegations: Vec<DelegationSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct DevTokenRequest {
    pub tenant_id: Uuid,
    pub entity_id: Option<Uuid>,
    pub membership_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct DevTokenResponse {
    pub access_token: String,
    pub token_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct ErrorResponse {
    pub error: String,
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Corp Travel API",
        version = "0.1.0",
        description = "Phase 1 foundation contract for tenancy, identity, RBAC, and principal resolution."
    ),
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
pub struct Phase1ApiDoc;

pub fn openapi_json() -> utoipa::openapi::OpenApi {
    Phase1ApiDoc::openapi()
}
