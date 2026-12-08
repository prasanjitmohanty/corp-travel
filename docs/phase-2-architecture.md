# Phase 2 Architecture

Phase 2 builds on the Phase 1 foundation ([phase-1-architecture.md](phase-1-architecture.md)) to deliver the core US + UK/EU multi-entity Travel, Policy, Expense, Identity, Support, and ERP MVP defined in [product-requirements.md](product-requirements.md).

Phase 2 keeps the modular monolith boundary (`apps/api` remains the single deployable Rust binary, with background consumers running as Tokio tasks or a dedicated worker entrypoint from the same workspace). It does **not** implement issued corporate cards, BYOC card-linking, rail/car inventory, direct GDS ticketing, group events, Personal Trips, sustainability reporting, or agentic AI.

## Rust Workspace Expansion

Add focused domain crates to the root `Cargo.toml`:

```toml
[workspace]
members = [
  "apps/api",
  "crates/domain",
  "crates/persistence",
  "crates/authz",
  "crates/ledger",
  "crates/api-client",
  "crates/identity",
  "crates/policy",
  "crates/travel",
  "crates/expense",
  "crates/accounting",
  "crates/support",
]
```

Crate responsibilities:

- `identity`: OIDC/SAML SSO verification, SCIM 2.0 provisioning, org units (departments, cost centers, manager links), HRIS sync adapters, and automated offboarding hooks.
- `policy`: Scoped travel/expense policies (`Tenant`, `Entity`, department, `Role Assignment`), static rules, dynamic "price-to-beat" benchmark calculation, soft/hard enforcement evaluation, and multi-step approval state machines.
- `travel`: Trips, flight/hotel search orchestration, supplier adapter traits (`FlightSupplier`, `HotelSupplier`), hold/checkout/ticketing, `Delegation`-aware booking, self-serve modifications/cancellations, and unused flight credit tracking.
- `expense`: Receipt ingestion, OCR & hotel-folio auto-itemization adapter traits, UK/EU VAT extraction, statutory per-diem & mileage calculators, trip/receipt matching, and out-of-pocket reimbursement batches (ACH / Faster Payments / SEPA).
- `accounting`: Transactional outbox to Redpanda, multi-currency FX spot/settlement `Journal` posting, realized FX gain/loss posting, and bi-directional ERP connector traits (QuickBooks Online, Xero, NetSuite).
- `support`: Live flight-status ingestion, disruption alerting, human-agent escalation ticket queue (partner TMC fallback), and Duty of Care live traveler location & emergency check-in workflows.

## Core PostgreSQL Schema Additions

All new tables use UUIDv7 primary keys, enforce `ROW LEVEL SECURITY` scoped by `app.current_tenant_id` and `app.current_entity_id`, and maintain the Phase 1 invariant that financial (`journals`, `ledger_entries`) and `audit_events` tables never copy `Person` PII.

### `0005_identity_org.sql`
- `identity_providers`: Per-`Tenant` SAML 2.0 / OIDC configuration and SCIM bearer token hashes.
- `org_units`: Per-`Entity` departments and cost centers with external HRIS IDs.
- `membership_org_attributes`: Manager `membership_id`, `org_unit_id`, cost center, and HRIS employment status.
- `traveler_profiles`: Isolated `Person` PII (legal name, DOB, passport/KTN tokens, loyalty programs, verified payout bank tokens) designed for GDPR erasure without breaking ledger or audit history.

### `0006_policy_approvals.sql`
- `policies`: Scoped to `Tenant`, `Entity`, `org_unit`, or `Role Assignment` group; versioned JSONB rule sets (advance booking, hotel caps, cabin by duration, price-to-beat buffer %, receipt thresholds, soft vs. hard enforcement).
- `approval_workflows`: Configurable multi-step chains (auto-approve in-policy, passive notification, manager -> cost-center owner -> finance, SLA escalation).
- `approval_requests` & `approval_steps`: Stateful approval instances linked to a booking quote or expense submission, recording approver `membership_id`, decision, justification, and timestamps.

### `0007_travel_bookings.sql`
- `trips`: Container grouping bookings and expenses for a `Person` within an `Entity` (with optional `delegation_id`).
- `bookings`: Flight or hotel reservation with `supplier_code`, `supplier_booking_ref`, `pnr`, status (`quoted`, `pending_approval`, `held`, `ticketed`, `modified`, `cancelled`, `refunded`), policy evaluation snapshot, and tokenized `payment_method_id` (company-card-on-file, never raw PAN/CVV).
- `booking_segments`: Normalized flight legs (carrier, flight number, origin/dest IATA, departure/arrival UTC, cabin) and hotel stays (property, check-in/out, cancellation policy).
- `unused_flight_credits`: Airline vouchers/credits captured on cancellation (`carrier`, `amount`, `currency`, `expires_at`, `traveler_person_id`, `status`), linked to original and redeeming `booking_id`.

### `0008_expenses_reimbursements.sql`
- `payment_methods`: Tokenized `Entity` funding cards (hosted-vault tokens only, PCI-DSS SAQ-A/A-EP).
- `expenses`: Submitted expense linked to `Entity`, `membership_id`, optional `trip_id`, `ledger_account_id`, original amount/currency, VAT/tax breakdown, category (`receipt`, `per_diem`, `mileage`), policy status, and `journal_id`.
- `expense_line_items`: Auto-itemized sub-lines (e.g., hotel folio room vs. tax vs. meals vs. personal non-reimbursable).
- `receipts`: Object-storage pointer, OCR extraction payload, content hash (duplicate detection), and redaction metadata.
- `reimbursement_batches` & `reimbursement_payouts`: Out-of-pocket payout batches (ACH, Faster Payments, SEPA) with provider reference, idempotency key, status, and settlement `journal_id`.

### `0009_erp_support_outbox.sql`
- `erp_connections` & `erp_sync_mappings`: Per-`Entity` OAuth tokens (KMS-encrypted), mapped `ledger_account_id` / tax-code / cost-center external IDs, and sync cursors for QuickBooks, Xero, and NetSuite.
- `erp_journal_exports`: Idempotent tracking of posted `Journal` exports and external ERP document IDs.
- `support_tickets` & `support_messages`: Escalation queue for disruption rebooking and TMC fallback.
- `traveler_checkins` & `disruption_events`: Duty of Care location snapshots (derived from active `booking_segments`), flight-status disruptions, and emergency "I'm safe" responses.
- `outbox_events`: Transactional outbox table published to Redpanda topics (`travel.events`, `expense.events`, `accounting.events`, `identity.events`).

## External Adapter Boundaries

Every external integration sits behind an async Rust trait with a deterministic in-memory fake for CI/tests:

1. `FlightSupplier` (Phase 2 impl: Duffel NDC; Phase 3+ extensible to Amadeus/Sabre).
2. `HotelSupplier` (Phase 2 impl: Expedia Rapid / Hotelbeds).
3. `PaymentVault` (hosted card tokenization & 3DS2/SCA authorization; zero raw PAN/CVV in `apps/api`).
4. `PayoutProvider` (US ACH, UK Faster Payments, EU SEPA batch payouts + bank verification).
5. `OcrProvider` (receipt extraction & hotel folio line-item splitting).
6. `ErpConnector` (QuickBooks Online, Xero, NetSuite).
7. `HrisProvider` (unified HRIS sync + offboarding webhook handling).
8. `FlightStatusProvider` (real-time delay/cancellation/gate-change feed).

## API Contract Additions

Exposed from `apps/api` via Utoipa and generated into `packages/api-client`:

- Identity & SCIM: `POST /v1/auth/sso/{provider}/callback`, `GET/POST/PATCH /v1/scim/v2/Users`, `POST /v1/hris/sync`.
- Policy & Approvals: `CRUD /v1/policies`, `POST /v1/policies/evaluate`, `GET /v1/approvals/inbox`, `POST /v1/approvals/{id}/decide`.
- Travel: `POST /v1/flights/search`, `POST /v1/hotels/search`, `CRUD /v1/trips`, `POST /v1/bookings/checkout`, `POST /v1/bookings/{id}/modify`, `POST /v1/bookings/{id}/cancel`, `GET /v1/credits/unused`.
- Expense & Reimbursements: `POST /v1/receipts/upload`, `CRUD /v1/expenses`, `POST /v1/expenses/per-diem`, `POST /v1/expenses/mileage`, `POST /v1/reimbursements/batches`.
- Accounting & ERP: `POST /v1/erp/connections`, `POST /v1/erp/sync/accounts`, `POST /v1/erp/export/journals`.
- Support & Duty of Care: `CRUD /v1/support/tickets`, `GET /v1/duty-of-care/map`, `POST /v1/duty-of-care/alerts`, `POST /v1/duty-of-care/checkins`.

## Web & Mobile MVP Slices

- **`apps/web` (Next.js)**: Flight & hotel search/booking with inline price-to-beat badges, Policy & Approval Builder, Expense review & reimbursement batching, Duty of Care live map, SSO/SCIM/HRIS settings, and ERP sync dashboard.
- **`apps/mobile` (React Native / Expo)**: Traveler itinerary & boarding passes, push disruption alerts, flight/hotel search & self-serve rebooking, camera receipt capture, 1-tap approval inbox, and Duty of Care "I'm safe" check-in.

## Phase 2 Verification Gate

Phase 2 is complete only when:

- All migrations (`0005`–`0009`) pass cleanly on an isolated PostgreSQL instance with RLS isolation tests proving zero cross-`Tenant` and cross-`Entity` leakage.
- End-to-end flight & hotel booking flow (search -> price-to-beat policy check -> approval -> tokenized company-card checkout -> balanced `Journal` posting -> cancellation -> unused credit capture) passes with deterministic supplier fakes.
- `Delegation`-based booking records both actor and principal in `audit_events` and rejects expired or cross-`Entity` delegations.
- Out-of-pocket expense (OCR + hotel folio split + UK/EU VAT + per-diem/mileage) -> approval -> reimbursement payout -> multi-currency FX `Journal` -> ERP export passes idempotently.
- HRIS/SCIM offboarding revokes `Membership`, cancels pending approvals, and blocks new checkouts/reimbursements.
- Zero raw PAN/CVV appears in logs or DB; GDPR erasure of `traveler_profiles` preserves all `journals`, `ledger_entries`, and `audit_events`.
- `packages/api-client`, `apps/web`, `apps/mobile`, `cargo fmt`, `cargo clippy`, and all Rust/TS tests pass.
