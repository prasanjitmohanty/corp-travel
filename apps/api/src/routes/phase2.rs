use std::str::FromStr;

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use corp_travel_accounting::{ErpProviderKind, FakeErpConnector, export_journal_to_erp};
use corp_travel_api_contract::{
    AllowanceResponse, DutyOfCarePinDto, ErpExportJournalRequest, ErpExportJournalResponse,
    ErrorResponse, FlightOfferDto, FlightSearchRequest, FlightSearchResponse, HotelOfferDto,
    HotelSearchRequest, MileageRequest, PerDiemRequest, ScimUserRequest, ScimUserResponse,
    SupportTicketCreateRequest, SupportTicketResponse, TravelerCheckinRequest,
    TravelerCheckinResponse,
};
use corp_travel_domain::{EntityId, JournalId, MembershipId, TenantId};
use corp_travel_expense::{calculate_mileage_reimbursement, calculate_statutory_per_diem};
use corp_travel_identity::{ScimUserPayload, provision_scim_user};
use corp_travel_policy::compute_price_to_beat;
use corp_travel_support::{create_support_ticket, load_duty_of_care_map, record_traveler_checkin};
use corp_travel_travel::{
    DuffelFakeSupplier, FlightSearchQuery, FlightSupplier, HotelAggregatorFakeSupplier,
    HotelSearchQuery, HotelSupplier,
};
use rust_decimal::Decimal;

use crate::{AppState, routes::principal::decode_bearer_claims};

type ApiError = (StatusCode, Json<ErrorResponse>);

fn require_entity_context(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<(TenantId, EntityId, MembershipId), ApiError> {
    let claims = decode_bearer_claims(state, headers)?;
    let entity_id = claims.entity_id.ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: "entity_id context is required for this endpoint".to_owned(),
            }),
        )
    })?;
    Ok((
        TenantId::from_uuid(claims.tenant_id),
        EntityId::from_uuid(entity_id),
        MembershipId::from_uuid(claims.membership_id),
    ))
}

#[utoipa::path(
    post,
    path = "/v1/flights/search",
    request_body = FlightSearchRequest,
    responses(
        (status = 200, description = "Normalized flight offers with dynamic price-to-beat cap", body = FlightSearchResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse)
    )
)]
pub async fn search_flights(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<FlightSearchRequest>,
) -> Result<Json<FlightSearchResponse>, ApiError> {
    let _ctx = decode_bearer_claims(&state, &headers)?;
    let supplier = DuffelFakeSupplier;
    let offers = supplier
        .search_flights(&FlightSearchQuery {
            origin: req.origin,
            destination: req.destination,
            departure_at: req.departure_at,
            cabin_class: req.cabin_class,
        })
        .map_err(|err| {
            (
                StatusCode::BAD_GATEWAY,
                Json(ErrorResponse {
                    error: err.to_string(),
                }),
            )
        })?;

    let prices: Vec<Decimal> = offers.iter().map(|o| o.total_amount).collect();
    let cap = compute_price_to_beat(&prices, Decimal::from(15));

    let dto_offers = offers
        .into_iter()
        .map(|o| {
            let policy_status = match cap {
                Some(c) if o.total_amount > c => "out_of_policy",
                _ => "in_policy",
            };
            FlightOfferDto {
                offer_id: o.offer_id,
                supplier_code: o.supplier_code,
                carrier_code: o.carrier_code,
                flight_number: o.flight_number,
                origin: o.origin,
                destination: o.destination,
                departure_at: o.departure_at,
                arrival_at: o.arrival_at,
                cabin_class: o.cabin_class,
                currency: o.currency,
                total_amount: o.total_amount.to_string(),
                policy_status: policy_status.to_owned(),
            }
        })
        .collect();

    Ok(Json(FlightSearchResponse {
        price_to_beat_cap: cap.map(|c| c.to_string()),
        offers: dto_offers,
    }))
}

#[utoipa::path(
    post,
    path = "/v1/hotels/search",
    request_body = HotelSearchRequest,
    responses(
        (status = 200, description = "Normalized hotel offers", body = Vec<HotelOfferDto>),
        (status = 401, description = "Unauthorized", body = ErrorResponse)
    )
)]
pub async fn search_hotels(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<HotelSearchRequest>,
) -> Result<Json<Vec<HotelOfferDto>>, ApiError> {
    let _ctx = decode_bearer_claims(&state, &headers)?;
    let supplier = HotelAggregatorFakeSupplier;
    let offers = supplier
        .search_hotels(&HotelSearchQuery {
            city: req.city,
            country_code: req.country_code,
            check_in: req.check_in,
            check_out: req.check_out,
        })
        .map_err(|err| {
            (
                StatusCode::BAD_GATEWAY,
                Json(ErrorResponse {
                    error: err.to_string(),
                }),
            )
        })?;

    Ok(Json(
        offers
            .into_iter()
            .map(|o| HotelOfferDto {
                offer_id: o.offer_id,
                supplier_code: o.supplier_code,
                property_name: o.property_name,
                city: o.city,
                country_code: o.country_code,
                nightly_rate: o.nightly_rate.to_string(),
                total_amount: o.total_amount.to_string(),
                currency: o.currency,
                corporate_rate: o.corporate_rate,
                free_cancellation: o.free_cancellation,
            })
            .collect(),
    ))
}

#[utoipa::path(
    post,
    path = "/v1/expenses/per-diem",
    request_body = PerDiemRequest,
    responses(
        (status = 200, description = "Calculated statutory per-diem allowance", body = AllowanceResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse)
    )
)]
pub async fn calculate_per_diem(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<PerDiemRequest>,
) -> Result<Json<AllowanceResponse>, ApiError> {
    let _ctx = decode_bearer_claims(&state, &headers)?;
    let (currency, amount) =
        calculate_statutory_per_diem(&req.jurisdiction, req.full_days, req.partial_days);
    Ok(Json(AllowanceResponse {
        currency,
        amount: amount.to_string(),
    }))
}

#[utoipa::path(
    post,
    path = "/v1/expenses/mileage",
    request_body = MileageRequest,
    responses(
        (status = 200, description = "Calculated statutory mileage reimbursement", body = AllowanceResponse),
        (status = 400, description = "Invalid distance", body = ErrorResponse)
    )
)]
pub async fn calculate_mileage(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<MileageRequest>,
) -> Result<Json<AllowanceResponse>, ApiError> {
    let _ctx = decode_bearer_claims(&state, &headers)?;
    let distance = Decimal::from_str(&req.distance).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: "invalid decimal distance".to_owned(),
            }),
        )
    })?;
    let (currency, amount) = calculate_mileage_reimbursement(&req.jurisdiction, distance);
    Ok(Json(AllowanceResponse {
        currency,
        amount: amount.to_string(),
    }))
}

#[utoipa::path(
    post,
    path = "/v1/support/tickets",
    request_body = SupportTicketCreateRequest,
    responses(
        (status = 200, description = "Created support ticket", body = SupportTicketResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse)
    )
)]
pub async fn create_ticket(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SupportTicketCreateRequest>,
) -> Result<Json<SupportTicketResponse>, ApiError> {
    let (tenant_id, entity_id, membership_id) = require_entity_context(&state, &headers)?;
    let created = create_support_ticket(
        &state.pool,
        tenant_id,
        entity_id,
        membership_id,
        req.booking_id,
        &req.priority,
        &req.subject,
        &req.message,
    )
    .await
    .map_err(|err| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: err.to_string(),
            }),
        )
    })?;

    Ok(Json(SupportTicketResponse {
        ticket_id: created.id,
        status: created.status,
        priority: created.priority,
        subject: created.subject,
    }))
}

#[utoipa::path(
    get,
    path = "/v1/duty-of-care/map",
    responses(
        (status = 200, description = "Live and upcoming Entity traveler locations", body = Vec<DutyOfCarePinDto>),
        (status = 401, description = "Unauthorized", body = ErrorResponse)
    )
)]
pub async fn duty_of_care_map(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<DutyOfCarePinDto>>, ApiError> {
    let (tenant_id, entity_id, _) = require_entity_context(&state, &headers)?;
    let pins = load_duty_of_care_map(&state.pool, tenant_id, entity_id)
        .await
        .map_err(|err| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    error: err.to_string(),
                }),
            )
        })?;

    Ok(Json(
        pins.into_iter()
            .map(|p| DutyOfCarePinDto {
                trip_id: p.trip_id,
                traveler_membership_id: p.traveler_membership_id.as_uuid(),
                destination_code: p.destination_code,
                city_name: p.city_name,
                starts_at: p.starts_at,
                ends_at: p.ends_at,
            })
            .collect(),
    ))
}

#[utoipa::path(
    post,
    path = "/v1/duty-of-care/checkins",
    request_body = TravelerCheckinRequest,
    responses(
        (status = 200, description = "Recorded traveler safety check-in", body = TravelerCheckinResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse)
    )
)]
pub async fn duty_of_care_checkin(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<TravelerCheckinRequest>,
) -> Result<Json<TravelerCheckinResponse>, ApiError> {
    let (tenant_id, entity_id, membership_id) = require_entity_context(&state, &headers)?;
    let id = record_traveler_checkin(
        &state.pool,
        tenant_id,
        entity_id,
        membership_id,
        &req.status,
        req.note.as_deref(),
    )
    .await
    .map_err(|err| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: err.to_string(),
            }),
        )
    })?;

    Ok(Json(TravelerCheckinResponse {
        checkin_id: id,
        status: req.status,
    }))
}

#[utoipa::path(
    post,
    path = "/v1/scim/v2/Users",
    request_body = ScimUserRequest,
    responses(
        (status = 200, description = "Provisioned SCIM user", body = ScimUserResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse)
    )
)]
pub async fn scim_provision_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ScimUserRequest>,
) -> Result<Json<ScimUserResponse>, ApiError> {
    let claims = decode_bearer_claims(&state, &headers)?;
    let provisioned = provision_scim_user(
        &state.pool,
        TenantId::from_uuid(claims.tenant_id),
        claims.entity_id.map(EntityId::from_uuid),
        &ScimUserPayload {
            external_subject: req.external_subject,
            display_name: req.display_name,
            active: req.active,
        },
    )
    .await
    .map_err(|err| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: err.to_string(),
            }),
        )
    })?;

    Ok(Json(ScimUserResponse {
        person_id: provisioned.person_id.as_uuid(),
        membership_id: provisioned.membership_id.as_uuid(),
        active: provisioned.active,
    }))
}

#[utoipa::path(
    post,
    path = "/v1/erp/export/journals",
    request_body = ErpExportJournalRequest,
    responses(
        (status = 200, description = "Exported Journal to ERP idempotently", body = ErpExportJournalResponse),
        (status = 400, description = "Unsupported ERP provider", body = ErrorResponse)
    )
)]
pub async fn erp_export_journal(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ErpExportJournalRequest>,
) -> Result<Json<ErpExportJournalResponse>, ApiError> {
    let (tenant_id, entity_id, _) = require_entity_context(&state, &headers)?;
    let kind = match req.provider.as_str() {
        "quickbooks" => ErpProviderKind::Quickbooks,
        "xero" => ErpProviderKind::Xero,
        "netsuite" => ErpProviderKind::Netsuite,
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(ErrorResponse {
                    error: "unsupported ERP provider".to_owned(),
                }),
            ));
        }
    };
    let connector = FakeErpConnector { kind };
    let external_document_id = export_journal_to_erp(
        &state.pool,
        &connector,
        tenant_id,
        entity_id,
        req.connection_id,
        JournalId::from_uuid(req.journal_id),
    )
    .await
    .map_err(|err| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: err.to_string(),
            }),
        )
    })?;

    Ok(Json(ErpExportJournalResponse {
        external_document_id,
    }))
}
