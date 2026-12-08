use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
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

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct FlightSearchRequest {
    pub origin: String,
    pub destination: String,
    pub departure_at: DateTime<Utc>,
    pub cabin_class: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct FlightOfferDto {
    pub offer_id: String,
    pub supplier_code: String,
    pub carrier_code: String,
    pub flight_number: String,
    pub origin: String,
    pub destination: String,
    pub departure_at: DateTime<Utc>,
    pub arrival_at: DateTime<Utc>,
    pub cabin_class: String,
    pub currency: String,
    pub total_amount: String,
    pub policy_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct FlightSearchResponse {
    pub price_to_beat_cap: Option<String>,
    pub offers: Vec<FlightOfferDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct HotelSearchRequest {
    pub city: String,
    pub country_code: String,
    pub check_in: DateTime<Utc>,
    pub check_out: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct HotelOfferDto {
    pub offer_id: String,
    pub supplier_code: String,
    pub property_name: String,
    pub city: String,
    pub country_code: String,
    pub nightly_rate: String,
    pub total_amount: String,
    pub currency: String,
    pub corporate_rate: bool,
    pub free_cancellation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct PerDiemRequest {
    pub jurisdiction: String,
    pub full_days: u32,
    pub partial_days: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct AllowanceResponse {
    pub currency: String,
    pub amount: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct MileageRequest {
    pub jurisdiction: String,
    pub distance: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct SupportTicketCreateRequest {
    pub booking_id: Option<Uuid>,
    pub priority: String,
    pub subject: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct SupportTicketResponse {
    pub ticket_id: Uuid,
    pub status: String,
    pub priority: String,
    pub subject: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct DutyOfCarePinDto {
    pub trip_id: Uuid,
    pub traveler_membership_id: Uuid,
    pub destination_code: Option<String>,
    pub city_name: Option<String>,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct TravelerCheckinRequest {
    pub status: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct TravelerCheckinResponse {
    pub checkin_id: Uuid,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct ScimUserRequest {
    pub external_subject: String,
    pub display_name: Option<String>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct ScimUserResponse {
    pub person_id: Uuid,
    pub membership_id: Uuid,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct ErpExportJournalRequest {
    pub connection_id: Uuid,
    pub journal_id: Uuid,
    pub provider: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct ErpExportJournalResponse {
    pub external_document_id: String,
}
