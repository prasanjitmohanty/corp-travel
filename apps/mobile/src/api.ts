import {
  CorpTravelApiClient,
  type HealthResponse,
  type PrincipalResponse,
} from "@corp-travel/api-client";

export type { HealthResponse, PrincipalResponse };

export function createMobileApiClient(
  baseUrl = "http://127.0.0.1:8080",
): CorpTravelApiClient {
  return new CorpTravelApiClient(baseUrl);
}
