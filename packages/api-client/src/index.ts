// Generated Phase 1 API contract matching `apps/api` Utoipa OpenAPI specification.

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

export class CorpTravelApiClient {
  constructor(private readonly baseUrl: string) {}

  async health(): Promise<HealthResponse> {
    const res = await fetch(`${this.baseUrl}/health`);
    if (!res.ok) {
      throw new Error(`Health check failed with status ${res.status}`);
    }
    return (await res.json()) as HealthResponse;
  }

  async issueDevToken(req: DevTokenRequest): Promise<DevTokenResponse> {
    const res = await fetch(`${this.baseUrl}/v1/dev/tokens`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(req),
    });
    if (!res.ok) {
      throw new Error(`Dev token issuance failed with status ${res.status}`);
    }
    return (await res.json()) as DevTokenResponse;
  }

  async getPrincipal(accessToken: string): Promise<PrincipalResponse> {
    const res = await fetch(`${this.baseUrl}/v1/principal`, {
      headers: { authorization: `Bearer ${accessToken}` },
    });
    if (!res.ok) {
      throw new Error(`Principal lookup failed with status ${res.status}`);
    }
    return (await res.json()) as PrincipalResponse;
  }
}
