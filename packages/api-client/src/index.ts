// Generated Phase 1 & Phase 2 API contract matching `packages/api-client/openapi.json`.

export interface HealthResponse {
  status: string;
  service: string;
}

export interface RoleSummary {
  role_id: string;
  scope: "tenant" | "entity" | string;
  name: string;
  entity_id: string | null;
}

export interface DelegationSummary {
  delegation_id: string;
  entity_id: string;
  principal_membership_id: string;
  starts_at: string;
  ends_at: string | null;
}

export interface PrincipalResponse {
  person_id: string;
  display_name: string | null;
  tenant_id: string;
  entity_id: string | null;
  membership_id: string;
  lifecycle_status: string;
  roles: RoleSummary[];
  effective_permissions: string[];
  active_delegations: DelegationSummary[];
}

export interface DevTokenRequest {
  tenant_id: string;
  entity_id?: string | null;
  membership_id: string;
}

export interface DevTokenResponse {
  access_token: string;
  token_type: string;
}

export interface ErrorResponse {
  error: string;
}

export interface FlightSearchRequest {
  origin: string;
  destination: string;
  departure_at: string;
  cabin_class: string;
}

export interface FlightOfferDto {
  offer_id: string;
  supplier_code: string;
  carrier_code: string;
  flight_number: string;
  origin: string;
  destination: string;
  departure_at: string;
  arrival_at: string;
  cabin_class: string;
  currency: string;
  total_amount: string;
  policy_status: "in_policy" | "out_of_policy" | string;
}

export interface FlightSearchResponse {
  price_to_beat_cap: string | null;
  offers: FlightOfferDto[];
}

export interface HotelSearchRequest {
  city: string;
  country_code: string;
  check_in: string;
  check_out: string;
}

export interface HotelOfferDto {
  offer_id: string;
  supplier_code: string;
  property_name: string;
  city: string;
  country_code: string;
  nightly_rate: string;
  total_amount: string;
  currency: string;
  corporate_rate: boolean;
  free_cancellation: boolean;
}

export interface PerDiemRequest {
  jurisdiction: string;
  full_days: number;
  partial_days: number;
}

export interface MileageRequest {
  jurisdiction: string;
  distance: string;
}

export interface AllowanceResponse {
  currency: string;
  amount: string;
}

export interface SupportTicketCreateRequest {
  booking_id?: string | null;
  priority: "normal" | "urgent" | "emergency" | string;
  subject: string;
  message: string;
}

export interface SupportTicketResponse {
  ticket_id: string;
  status: string;
  priority: string;
  subject: string;
}

export interface DutyOfCarePinDto {
  trip_id: string;
  traveler_membership_id: string;
  destination_code: string | null;
  city_name: string | null;
  starts_at: string;
  ends_at: string;
}

export interface TravelerCheckinRequest {
  status: "safe" | "needs_assistance" | string;
  note?: string | null;
}

export interface TravelerCheckinResponse {
  checkin_id: string;
  status: string;
}

export interface ScimUserRequest {
  external_subject: string;
  display_name?: string | null;
  active: boolean;
}

export interface ScimUserResponse {
  person_id: string;
  membership_id: string;
  active: boolean;
}

export interface ErpExportJournalRequest {
  connection_id: string;
  journal_id: string;
  provider: "quickbooks" | "xero" | "netsuite" | string;
}

export interface ErpExportJournalResponse {
  external_document_id: string;
}

export class CorpTravelApiClient {
  constructor(private readonly baseUrl: string) {}

  private async request<T>(
    path: string,
    init?: RequestInit,
    accessToken?: string,
  ): Promise<T> {
    const headers: Record<string, string> = {
      ...(init?.headers as Record<string, string> | undefined),
    };
    if (accessToken) {
      headers.authorization = `Bearer ${accessToken}`;
    }
    const res = await fetch(`${this.baseUrl}${path}`, { ...init, headers });
    if (!res.ok) {
      throw new Error(`Request to ${path} failed with status ${res.status}`);
    }
    return (await res.json()) as T;
  }

  health(): Promise<HealthResponse> {
    return this.request<HealthResponse>("/health");
  }

  issueDevToken(req: DevTokenRequest): Promise<DevTokenResponse> {
    return this.request<DevTokenResponse>("/v1/dev/tokens", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(req),
    });
  }

  getPrincipal(accessToken: string): Promise<PrincipalResponse> {
    return this.request<PrincipalResponse>("/v1/principal", undefined, accessToken);
  }

  searchFlights(
    accessToken: string,
    req: FlightSearchRequest,
  ): Promise<FlightSearchResponse> {
    return this.request<FlightSearchResponse>(
      "/v1/flights/search",
      {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(req),
      },
      accessToken,
    );
  }

  searchHotels(
    accessToken: string,
    req: HotelSearchRequest,
  ): Promise<HotelOfferDto[]> {
    return this.request<HotelOfferDto[]>(
      "/v1/hotels/search",
      {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(req),
      },
      accessToken,
    );
  }

  calculatePerDiem(
    accessToken: string,
    req: PerDiemRequest,
  ): Promise<AllowanceResponse> {
    return this.request<AllowanceResponse>(
      "/v1/expenses/per-diem",
      {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(req),
      },
      accessToken,
    );
  }

  calculateMileage(
    accessToken: string,
    req: MileageRequest,
  ): Promise<AllowanceResponse> {
    return this.request<AllowanceResponse>(
      "/v1/expenses/mileage",
      {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(req),
      },
      accessToken,
    );
  }

  createSupportTicket(
    accessToken: string,
    req: SupportTicketCreateRequest,
  ): Promise<SupportTicketResponse> {
    return this.request<SupportTicketResponse>(
      "/v1/support/tickets",
      {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(req),
      },
      accessToken,
    );
  }

  getDutyOfCareMap(accessToken: string): Promise<DutyOfCarePinDto[]> {
    return this.request<DutyOfCarePinDto[]>(
      "/v1/duty-of-care/map",
      undefined,
      accessToken,
    );
  }

  submitDutyOfCareCheckin(
    accessToken: string,
    req: TravelerCheckinRequest,
  ): Promise<TravelerCheckinResponse> {
    return this.request<TravelerCheckinResponse>(
      "/v1/duty-of-care/checkins",
      {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(req),
      },
      accessToken,
    );
  }
}
