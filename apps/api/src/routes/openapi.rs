use axum::Json;
use corp_travel_api_contract::{
    AllowanceResponse, DelegationSummary, DevTokenRequest, DevTokenResponse, DutyOfCarePinDto,
    ErpExportJournalRequest, ErpExportJournalResponse, ErrorResponse, FlightOfferDto,
    FlightSearchRequest, FlightSearchResponse, HealthResponse, HotelOfferDto, HotelSearchRequest,
    MileageRequest, PerDiemRequest, PrincipalResponse, RoleSummary, ScimUserRequest,
    ScimUserResponse, SupportTicketCreateRequest, SupportTicketResponse, TravelerCheckinRequest,
    TravelerCheckinResponse,
};
use utoipa::OpenApi;

use crate::routes::{health, phase2, principal};

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Corp Travel API",
        version = "0.2.0",
        description = "Phase 1 & Phase 2 corporate travel, policy, expense, support, identity, and ERP API contract."
    ),
    paths(
        health::health,
        principal::get_principal,
        principal::issue_dev_token,
        phase2::search_flights,
        phase2::search_hotels,
        phase2::calculate_per_diem,
        phase2::calculate_mileage,
        phase2::create_ticket,
        phase2::duty_of_care_map,
        phase2::duty_of_care_checkin,
        phase2::scim_provision_user,
        phase2::erp_export_journal,
    ),
    components(schemas(
        HealthResponse,
        RoleSummary,
        DelegationSummary,
        PrincipalResponse,
        DevTokenRequest,
        DevTokenResponse,
        ErrorResponse,
        FlightSearchRequest,
        FlightOfferDto,
        FlightSearchResponse,
        HotelSearchRequest,
        HotelOfferDto,
        PerDiemRequest,
        MileageRequest,
        AllowanceResponse,
        SupportTicketCreateRequest,
        SupportTicketResponse,
        DutyOfCarePinDto,
        TravelerCheckinRequest,
        TravelerCheckinResponse,
        ScimUserRequest,
        ScimUserResponse,
        ErpExportJournalRequest,
        ErpExportJournalResponse
    ))
)]
pub struct ApiDoc;

pub async fn openapi_json() -> Json<utoipa::openapi::OpenApi> {
    Json(ApiDoc::openapi())
}
