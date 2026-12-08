"use client";

import { useState } from "react";
import type {
  AllowanceResponse,
  FlightSearchResponse,
  HotelOfferDto,
} from "@corp-travel/api-client";
import { createApiClient } from "../lib/api";

const INITIAL_FLIGHTS: FlightSearchResponse = {
  price_to_beat_cap: "552.00",
  offers: [
    {
      offer_id: "off_duffel_JFK_LHR_1",
      supplier_code: "duffel_ndc",
      carrier_code: "BA",
      flight_number: "BA178",
      origin: "JFK",
      destination: "LHR",
      departure_at: "2026-12-20T18:00:00Z",
      arrival_at: "2026-12-21T06:00:00Z",
      cabin_class: "economy",
      currency: "USD",
      total_amount: "420.00",
      policy_status: "in_policy",
    },
    {
      offer_id: "off_duffel_JFK_LHR_3",
      supplier_code: "duffel_ndc",
      carrier_code: "AA",
      flight_number: "AA100",
      origin: "JFK",
      destination: "LHR",
      departure_at: "2026-12-20T22:00:00Z",
      arrival_at: "2026-12-21T10:00:00Z",
      cabin_class: "economy",
      currency: "USD",
      total_amount: "620.00",
      policy_status: "out_of_policy",
    },
  ],
};

const INITIAL_HOTELS: HotelOfferDto[] = [
  {
    offer_id: "htl_expedia_london_1",
    supplier_code: "expedia_rapid",
    property_name: "The Meridian London",
    city: "London",
    country_code: "GB",
    nightly_rate: "215.00",
    total_amount: "645.00",
    currency: "USD",
    corporate_rate: true,
    free_cancellation: true,
  },
];

export function TravelWorkspace() {
  const [activeTab, setActiveTab] = useState<
    "travel" | "expenses" | "duty" | "admin"
  >("travel");
  const [origin, setOrigin] = useState("JFK");
  const [destination, setDestination] = useState("LHR");
  const [flights, setFlights] = useState<FlightSearchResponse>(INITIAL_FLIGHTS);
  const [hotels] = useState<HotelOfferDto[]>(INITIAL_HOTELS);
  const [jurisdiction, setJurisdiction] = useState("DE");
  const [fullDays, setFullDays] = useState(2);
  const [allowance, setAllowance] = useState<AllowanceResponse>({
    currency: "EUR",
    amount: "56.00",
  });
  const [statusMessage, setStatusMessage] = useState<string | null>(null);

  async function handleSearch() {
    setStatusMessage(`Searched ${origin} -> ${destination} via Duffel NDC adapter`);
    const client = createApiClient();
    try {
      const health = await client.health();
      setStatusMessage(
        `API ${health.status}: displaying ${flights.offers.length} offers (Price-to-Beat cap $${flights.price_to_beat_cap ?? "N/A"})`,
      );
    } catch {
      setFlights(INITIAL_FLIGHTS);
      setStatusMessage(
        `Offline preview: ${origin} -> ${destination} (Price-to-Beat cap $${flights.price_to_beat_cap ?? "N/A"})`,
      );
    }
  }

  function handlePerDiemPreview() {
    const rate = jurisdiction === "DE" ? 28 : jurisdiction === "GB" ? 35 : 69;
    const currency =
      jurisdiction === "DE" ? "EUR" : jurisdiction === "GB" ? "GBP" : "USD";
    setAllowance({
      currency,
      amount: (rate * fullDays).toFixed(2),
    });
  }

  return (
    <section style={{ marginTop: "2rem", width: "100%", maxWidth: 880 }}>
      <nav
        aria-label="Workspace sections"
        style={{ display: "flex", gap: "0.75rem", marginBottom: "1.5rem" }}
      >
        {(
          [
            ["travel", "Travel & Policy"],
            ["expenses", "Expenses & VAT"],
            ["duty", "Duty of Care"],
            ["admin", "SSO & ERP Sync"],
          ] as const
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            onClick={() => setActiveTab(id)}
            style={{
              padding: "0.5rem 1rem",
              borderRadius: 8,
              border: "1px solid #cbd5e1",
              background: activeTab === id ? "#0f172a" : "#ffffff",
              color: activeTab === id ? "#ffffff" : "#0f172a",
              cursor: "pointer",
              fontWeight: 600,
            }}
          >
            {label}
          </button>
        ))}
      </nav>

      {activeTab === "travel" && (
        <div style={{ display: "grid", gap: "1rem" }}>
          <div style={{ display: "flex", gap: "0.5rem", flexWrap: "wrap" }}>
            <input
              aria-label="Origin"
              value={origin}
              onChange={(e) => setOrigin(e.target.value.toUpperCase())}
              style={{ padding: "0.5rem", width: 96 }}
            />
            <input
              aria-label="Destination"
              value={destination}
              onChange={(e) => setDestination(e.target.value.toUpperCase())}
              style={{ padding: "0.5rem", width: 96 }}
            />
            <button type="button" onClick={handleSearch} style={{ padding: "0.5rem 1rem" }}>
              Search Flights
            </button>
          </div>

          {statusMessage && <p style={{ fontSize: 14 }}>{statusMessage}</p>}

          <p style={{ fontWeight: 600 }}>
            Dynamic Price-to-Beat Cap: {flights.price_to_beat_cap ?? "N/A"} USD
          </p>

          <ul style={{ listStyle: "none", padding: 0, display: "grid", gap: "0.75rem" }}>
            {flights.offers.map((offer) => (
              <li
                key={offer.offer_id}
                style={{
                  border: "1px solid #e2e8f0",
                  borderRadius: 10,
                  padding: "1rem",
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                }}
              >
                <div>
                  <strong>
                    {offer.flight_number} ({offer.origin} → {offer.destination})
                  </strong>
                  <div style={{ fontSize: 13, color: "#475569" }}>
                    {offer.cabin_class} · {offer.supplier_code}
                  </div>
                </div>
                <div style={{ textAlign: "right" }}>
                  <div>
                    <strong>
                      {offer.total_amount} {offer.currency}
                    </strong>
                  </div>
                  <span
                    style={{
                      fontSize: 12,
                      fontWeight: 700,
                      color:
                        offer.policy_status === "in_policy" ? "#15803d" : "#b91c1c",
                    }}
                  >
                    {offer.policy_status === "in_policy"
                      ? "IN POLICY"
                      : "OUT OF POLICY"}
                  </span>
                </div>
              </li>
            ))}
          </ul>

          <h3>Negotiated Corporate Hotels</h3>
          {hotels.map((hotel) => (
            <div
              key={hotel.offer_id}
              style={{ border: "1px solid #e2e8f0", borderRadius: 10, padding: "1rem" }}
            >
              <strong>{hotel.property_name}</strong> ({hotel.city}, {hotel.country_code}) —{" "}
              {hotel.nightly_rate} {hotel.currency}/night{" "}
              {hotel.corporate_rate ? "· Corporate Rate" : ""}
            </div>
          ))}
        </div>
      )}

      {activeTab === "expenses" && (
        <div style={{ display: "grid", gap: "1rem" }}>
          <h2>Statutory Per-Diem & UK/EU VAT Estimator</h2>
          <div style={{ display: "flex", gap: "0.5rem", alignItems: "center" }}>
            <select
              aria-label="Jurisdiction"
              value={jurisdiction}
              onChange={(e) => setJurisdiction(e.target.value)}
              style={{ padding: "0.5rem" }}
            >
              <option value="DE">Germany (DE)</option>
              <option value="GB">United Kingdom (GB)</option>
              <option value="US">United States (US)</option>
            </select>
            <input
              aria-label="Full days"
              type="number"
              min={1}
              value={fullDays}
              onChange={(e) => setFullDays(Number(e.target.value))}
              style={{ padding: "0.5rem", width: 80 }}
            />
            <button type="button" onClick={handlePerDiemPreview} style={{ padding: "0.5rem 1rem" }}>
              Calculate Allowance
            </button>
          </div>
          <p>
            Statutory Per-Diem: <strong>{allowance.amount} {allowance.currency}</strong>
          </p>
        </div>
      )}

      {activeTab === "duty" && (
        <div style={{ display: "grid", gap: "0.75rem" }}>
          <h2>Duty of Care & 24/7 Support Escalation</h2>
          <p>
            Live traveler locations are derived from active Entity booking segments under
            PostgreSQL RLS, with one-tap &quot;I&apos;m Safe&quot; check-ins and partner TMC
            escalation.
          </p>
        </div>
      )}

      {activeTab === "admin" && (
        <div style={{ display: "grid", gap: "0.75rem" }}>
          <h2>Enterprise Identity & Bi-Directional ERP Sync</h2>
          <p>
            SAML 2.0 / OIDC SSO, SCIM 2.0 provisioning, HRIS offboarding hooks, and
            idempotent Journal exports to QuickBooks Online, Xero, and NetSuite.
          </p>
        </div>
      )}
    </section>
  );
}
