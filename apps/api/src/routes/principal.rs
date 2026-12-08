use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
};
use chrono::{Duration, Utc};
use corp_travel_api_contract::{
    DelegationSummary, DevTokenRequest, DevTokenResponse, ErrorResponse, PrincipalResponse,
    RoleSummary,
};
use corp_travel_authz::{evaluate_effective_permissions, role_assignment_applies};
use corp_travel_domain::{EntityId, MembershipId, TenantId};
use corp_travel_persistence::{PersistenceError, RlsContext, load_principal_context};
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct DevTokenClaims {
    pub tenant_id: Uuid,
    pub entity_id: Option<Uuid>,
    pub membership_id: Uuid,
    pub exp: usize,
}

pub(crate) fn decode_bearer_claims(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<DevTokenClaims, (StatusCode, Json<ErrorResponse>)> {
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                Json(ErrorResponse {
                    error: "missing bearer token".to_owned(),
                }),
            )
        })?;

    decode::<DevTokenClaims>(
        bearer,
        &DecodingKey::from_secret(state.config.jwt_secret.as_bytes()),
        &Validation::default(),
    )
    .map(|data| data.claims)
    .map_err(|_| {
        (
            StatusCode::UNAUTHORIZED,
            Json(ErrorResponse {
                error: "invalid bearer token".to_owned(),
            }),
        )
    })
}

#[utoipa::path(
    post,
    path = "/v1/dev/tokens",
    request_body = DevTokenRequest,
    responses(
        (status = 200, description = "Development-only bearer token", body = DevTokenResponse),
        (status = 404, description = "Disabled outside development", body = ErrorResponse)
    )
)]
pub async fn issue_dev_token(
    State(state): State<AppState>,
    Json(req): Json<DevTokenRequest>,
) -> Result<Json<DevTokenResponse>, (StatusCode, Json<ErrorResponse>)> {
    if !state.config.enable_dev_auth {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: "not found".to_owned(),
            }),
        ));
    }

    // Verify the requested seeded identity exists in the scoped Tenant/Entity context.
    load_principal_context(
        &state.pool,
        RlsContext {
            tenant_id: TenantId::from_uuid(req.tenant_id),
            entity_id: req.entity_id.map(EntityId::from_uuid),
        },
        MembershipId::from_uuid(req.membership_id),
    )
    .await
    .map_err(|err| match err {
        PersistenceError::NotFound => (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: "seeded identity not found in context".to_owned(),
            }),
        ),
        other => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: other.to_string(),
            }),
        ),
    })?;

    let exp = (Utc::now() + Duration::hours(1)).timestamp() as usize;
    let claims = DevTokenClaims {
        tenant_id: req.tenant_id,
        entity_id: req.entity_id,
        membership_id: req.membership_id,
        exp,
    };

    let token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(state.config.jwt_secret.as_bytes()),
    )
    .map_err(|err| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: format!("failed to issue dev token: {err}"),
            }),
        )
    })?;

    Ok(Json(DevTokenResponse {
        access_token: token,
        token_type: "Bearer".to_owned(),
    }))
}

#[utoipa::path(
    get,
    path = "/v1/principal",
    responses(
        (status = 200, description = "Current resolved Person, Membership, Roles, Permissions, and Delegations", body = PrincipalResponse),
        (status = 401, description = "Missing or invalid bearer token", body = ErrorResponse),
        (status = 403, description = "Inactive membership or unauthorized context", body = ErrorResponse)
    )
)]
pub async fn get_principal(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<PrincipalResponse>, (StatusCode, Json<ErrorResponse>)> {
    let claims = decode_bearer_claims(&state, &headers)?;
    let tenant_id = TenantId::from_uuid(claims.tenant_id);
    let entity_id = claims.entity_id.map(EntityId::from_uuid);
    let membership_id = MembershipId::from_uuid(claims.membership_id);

    let record = load_principal_context(
        &state.pool,
        RlsContext {
            tenant_id,
            entity_id,
        },
        membership_id,
    )
    .await
    .map_err(|err| match err {
        PersistenceError::NotFound => (
            StatusCode::UNAUTHORIZED,
            Json(ErrorResponse {
                error: "principal membership not found in context".to_owned(),
            }),
        ),
        other => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: other.to_string(),
            }),
        ),
    })?;

    let effective_permissions = evaluate_effective_permissions(
        &record.membership,
        &record.role_assignments,
        tenant_id,
        entity_id,
    )
    .map_err(|err| {
        (
            StatusCode::FORBIDDEN,
            Json(ErrorResponse {
                error: err.to_string(),
            }),
        )
    })?;

    let now = Utc::now();
    let roles = record
        .role_assignments
        .into_iter()
        .filter(|ra| role_assignment_applies(ra, record.membership.id, tenant_id, entity_id))
        .map(|ra| RoleSummary {
            role_id: ra.role_id.as_uuid(),
            scope: ra.role_scope.as_str().to_owned(),
            name: ra.role_name,
            entity_id: ra.entity_id.map(|id| id.as_uuid()),
        })
        .collect();

    let active_delegations = record
        .delegations
        .into_iter()
        .filter(|d| d.is_effective_at(now))
        .map(|d| DelegationSummary {
            delegation_id: d.id.as_uuid(),
            entity_id: d.entity_id.as_uuid(),
            principal_membership_id: d.principal_membership_id.as_uuid(),
            starts_at: d.starts_at,
            ends_at: d.ends_at,
        })
        .collect();

    let permission_names = effective_permissions
        .into_iter()
        .filter_map(|perm| serde_json::to_value(perm).ok())
        .filter_map(|val| val.as_str().map(str::to_owned))
        .collect();

    Ok(Json(PrincipalResponse {
        person_id: record.person.id.as_uuid(),
        display_name: record.person.display_name,
        tenant_id: record.membership.tenant_id.as_uuid(),
        entity_id: record.membership.entity_id.map(|id| id.as_uuid()),
        membership_id: record.membership.id.as_uuid(),
        lifecycle_status: record.membership.lifecycle_status.as_str().to_owned(),
        roles,
        effective_permissions: permission_names,
        active_delegations,
    }))
}
