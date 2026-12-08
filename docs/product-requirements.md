# Product Requirements: Corporate Travel, Expense & Spend Platform

## 1. Vision & Product Strategy

Build a unified, AI-native corporate travel, corporate card, and expense management platform (comparable to [Navan](https://navan.com/)) on top of the Phase 1 foundation defined in [phase-1-architecture.md](phase-1-architecture.md).

All domain terminology in this document follows [GLOSSARY.md](../GLOSSARY.md): **Tenant**, **Entity**, **Person**, **Membership**, **Delegation**, **Personal Trip**, **Guest**, **Role Assignment**, **Journal**, **Ledger Entry**, and **Ledger Account**.

### 1.1 Target Customer & Geography
- **Segment**: Mid-market and global multi-entity organizations.
- **Initial Launch Markets**: United States, United Kingdom, and European Union.
- **Multi-Entity & Multi-Currency**: First-class support for multiple **Entities** per **Tenant**, each with its own base currency, chart of **Ledger Accounts**, travel/expense policies, tax/VAT rules, payment funding sources, and ERP connector.

### 1.2 Monetization Model
Hybrid monetization requiring platform-owned billing, invoicing, and commission reconciliation:
1. **SaaS Subscription & Booking Fees**: Per-active-**Person** or per-booking fee schedules billed per **Tenant** or **Entity**.
2. **Travel Supplier Commissions**: Airline/hotel/rail/car commissions and overrides tracked from booking through settlement and reconciled against **Journals**.
3. **Corporate Card Interchange Share**: Revenue share from issued corporate card spend (Phase 3+).

### 1.3 Client Platform Split
- **Web (`apps/web`, Next.js)**: Full traveler booking experience plus all Admin, Finance, Policy Builder, Ledger & Reconciliation, ERP Sync, Event Management, Duty of Care, and Analytics consoles.
- **Mobile (`apps/mobile`, React Native / Expo)**: Traveler and approver workflows — flight/hotel/rail/car booking, live itinerary and boarding passes, push disruption alerts, Apple/Google Wallet virtual cards, camera/voice receipt capture, one-tap approvals, and AI assistant chat.

### 1.4 Explicitly Out of Scope
- **Traveler Savings Rewards** (gamified personal credits/payouts for booking below policy benchmarks) are excluded from this roadmap.

---

## 2. Roadmap Overview

| Phase | Focus | Primary Capabilities |
|---|---|---|
| **Phase 1** *(Complete / In Progress)* | Core Foundation | `Tenant`/`Entity` RLS, `Person`/`Membership`/`Delegation`, RBAC, immutable double-entry `Journal`/`Ledger Entry` ledger, OpenAPI client |
| **Phase 2** | Core Travel + Policy + Expense MVP | Flights & Hotels (aggregator APIs), dynamic Policy & Approval Engine, Company-Card-on-File & Reimbursements, OCR Expense Capture, VAT/Per-Diems, SSO/SCIM/HRIS, Support & Duty of Care, QuickBooks/Xero/NetSuite ERP sync |
| **Phase 3** | Corporate Cards, Rail/Car & Enterprise Scale | Issued Virtual & Physical Cards (Wallet + real-time spend controls), Rail & Car Rental inventory, direct GDS adapter path, SAP/Workday ERP, Tenant billing & commission reconciliation |
| **Phase 4** | BYOC, Events, Personal Trips & Sustainability | BYOC card-linking (Navan Connect-style), Group Travel & Events (`Guest` invites + payment allocation), isolated `Personal Trips`, CO2 tracking & EU CSRD reporting |
| **Phase 5** *(Progressive Rollout)* | Agentic AI & Workflow Automation | Conversational booking (human-in-the-loop checkout), AI disruption/rebooking, voice/video expense coding, admin policy/spend simulator, Slack/Teams bots |

---

## 3. Functional Requirements by Pillar

### 3.1 Travel Inventory, Booking & Fulfillment
- **FR-TRV-01 — Supplier Adapter Boundary (Phase 2+)**: Abstract search, pricing, hold, ticketing, modification, cancellation, and refund operations behind internal Rust service traits so supplier backends can be swapped or combined without changing domain or UI contracts.
- **FR-TRV-02 — Flights & NDC via Aggregators (Phase 2)**: Integrate flight aggregator APIs (e.g., Duffel for NDC/airlines) supporting one-way, round-trip, and multi-city search, fare families, seat selection, baggage, loyalty numbers, and instant ticketing without requiring day-1 IATA/ARC licensing.
- **FR-TRV-03 — Hotels via Aggregators (Phase 2)**: Integrate hotel aggregator APIs (e.g., Expedia Rapid, Hotelbeds) supporting corporate/negotiated rates, cancellation policies, rate inclusions (breakfast, Wi-Fi), and virtual/card-on-file settlement.
- **FR-TRV-04 — Unused Flight Credit Tracking (Phase 2)**: Automatically capture airline credits/vouchers upon cancellation, track expiration dates and passenger restrictions, notify **Persons** and admins before expiry, and surface eligible credits at checkout.
- **FR-TRV-05 — Delegation Booking (Phase 2)**: Allow a **Person** with an active **Delegation** to search, book, modify, and cancel trips on behalf of the principal **Person**, recording both actor and principal in `audit_events`.
- **FR-TRV-06 — Rail & Car Rentals (Phase 3)**: Add UK/EU/US rail (e.g., Trainline / SilverRail / Amtrak) and car rental aggregators (e.g., CarTrawler) with unified itinerary timelines.
- **FR-TRV-07 — Direct GDS & Negotiated Corporate Fares (Phase 3)**: Add direct GDS adapters (Amadeus / Sabre) behind the supplier boundary for enterprise corporate fare codes, private hotel rates, and ARC/BSP settlement.

### 3.2 Policy & Approval Engine
- **FR-POL-01 — Scoped Policies (Phase 2)**: Define travel and expense policies at **Tenant**, **Entity**, department/cost-center, or **Role Assignment** group level.
- **FR-POL-02 — Static Rules (Phase 2)**: Support advance-booking windows, maximum hotel nightly rates by city/tier, cabin class rules by flight duration, preferred/blocked suppliers, and receipt-required thresholds.
- **FR-POL-03 — Dynamic "Price-to-Beat" Benchmarks (Phase 2)**: Compute real-time market benchmark caps from live search results (e.g., median compliant fare + configurable percentage buffer) and display in-policy vs. out-of-policy indicators inline during search.
- **FR-POL-04 — Soft vs. Hard Enforcement (Phase 2)**: Configure each rule as soft-warning (requires justification + triggers approval/notification) or hard-block (prevents checkout).
- **FR-POL-05 — Configurable Approval Workflows (Phase 2)**: Support auto-approve for in-policy bookings/expenses, passive manager notifications, and multi-step approval chains (direct manager -> cost-center owner -> finance) with SLA escalation and mobile/Slack 1-tap approval.

### 3.3 Traveler Support, Disruptions & Duty of Care
- **FR-SUP-01 — Live Itinerary & Disruption Alerts (Phase 2)**: Ingest real-time flight status feeds (delays, gate changes, cancellations) and push notifications to `apps/mobile` and email.
- **FR-SUP-02 — Self-Serve Changes & Cancellations (Phase 2)**: Allow travelers and delegates to modify or cancel eligible bookings directly in web/mobile with real-time fare-difference and refund/credit previews.
- **FR-SUP-03 — Human-Agent Escalation Desk (Phase 2)**: Provide an integrated support ticket/chat queue with partner TMC fallback for complex rebookings, involuntary reroutes, and 24/7 emergencies.
- **FR-SUP-04 — Duty of Care Console (Phase 2)**: Provide a live traveler map showing current and upcoming traveler locations per **Entity**, risk/disruption overlays, bulk emergency messaging (SMS/push/email), and traveler "I'm safe" check-in workflows.

### 3.4 Expense Management, Tax/VAT & Reimbursements
- **FR-EXP-01 — Expense Capture & OCR (Phase 2)**: Capture expenses via mobile camera, email forwarding, or web upload; extract merchant, date, currency, tax/VAT, and line items via OCR.
- **FR-EXP-02 — Auto-Itemization (Phase 2)**: Automatically split multi-category receipts (especially hotel folios separating room rate, room tax, meals, parking, and personal incidentals) and flag non-reimbursable items.
- **FR-EXP-03 — UK/EU VAT & Statutory Allowances (Phase 2)**: Extract recoverable VAT/GST by jurisdiction, support statutory per-diems (e.g., German Verpflegungsmehraufwand, UK/EU meal allowances), and calculate mileage reimbursements using country-specific rates.
- **FR-EXP-04 — Out-of-Pocket Reimbursements (Phase 2)**: Support batch and instant employee reimbursements via ACH (US), Faster Payments (UK), and SEPA (EU), with automated bank-account verification and status tracking.
- **FR-EXP-05 — Automated Trip & Receipt Matching (Phase 2+)**: Automatically group expenses into trips and match card/booking transactions to receipts, minimizing manual expense reports.

### 3.5 Corporate Cards, Payments & BYOC
- **FR-CRD-01 — Company-Card-on-File Checkout (Phase 2)**: Allow **Entities** to store tokenized corporate funding cards for travel booking checkout without exposing raw card details to travelers.
- **FR-CRD-02 — Issued Virtual & Physical Cards (Phase 3)**: Integrate a card issuer processor (e.g., Stripe Issuing, Marqeta, or Adyen) to issue physical and single-use/trip-scoped virtual cards per **Entity** and **Person**, with Apple Pay and Google Wallet provisioning.
- **FR-CRD-03 — Programmatic Real-Time Spend Controls (Phase 3)**: Enforce velocity limits, MCC restrictions, active trip date windows, per-diem/event budgets, and instant card freeze on employee offboarding at authorization time.
- **FR-CRD-04 — BYOC Card-Linking / Navan Connect-Style (Phase 4)**: Allow **Entities** to link existing Visa/Mastercard corporate cards via card-network APIs to apply policy checks, real-time transaction feeds, receipt reminders, and automated reconciliation without switching banks.

### 3.6 Immutable Double-Entry Ledger, Accounting & ERP Sync
- **FR-ACC-01 — Ledger Integration (Phase 2+)**: Every financial event (booking charge, refund, unused credit issuance/redemption, reimbursement payout, card settlement, SaaS invoice, supplier commission) must post a balanced, idempotent **Journal** with **Ledger Entries** in both original and **Entity** functional currency (per ADR-0005).
- **FR-ACC-02 — Multi-Currency FX & Revaluation (Phase 2)**: Record spot FX rates at transaction and settlement timestamps and post realized FX gain/loss **Ledger Entries** automatically.
- **FR-ACC-03 — Bi-Directional ERP Connectors (Phase 2 & 3)**: Sync chart of **Ledger Accounts**, tax codes, departments/cost centers, and approved **Journals** with QuickBooks Online, Xero, and NetSuite in Phase 2, expanding to SAP and Workday Financials in Phase 3.
- **FR-ACC-04 — Tenant Billing & Commission Reconciliation (Phase 3)**: Generate **Tenant**/**Entity** SaaS/booking invoices, track payment collection, and reconcile travel supplier commissions and card interchange payouts against platform revenue **Ledger Accounts**.

### 3.7 Identity, SSO, SCIM & HRIS Sync
- **FR-IDM-01 — Enterprise SSO (Phase 2)**: Support SAML 2.0 and OIDC (Okta, Microsoft Entra ID, Google Workspace) mapped to `persons.external_subject` and **Tenant**/**Entity** **Memberships**.
- **FR-IDM-02 — SCIM 2.0 Provisioning (Phase 2)**: Automatically create, update, and deactivate **Memberships** and **Role Assignments** from the customer's IdP.
- **FR-IDM-03 — HRIS Sync & Automated Offboarding (Phase 2)**: Sync organizational hierarchy (managers, departments, cost centers, **Entity** assignments) via unified HRIS API (e.g., Merge/Finch) or native Workday/Rippling/BambooHR connectors. Offboarding a **Person** must automatically revoke **Memberships**, cancel pending approvals, and freeze issued cards.

### 3.8 Group Travel & Events (Phase 4)
- **FR-EVT-01 — Event Creation & Budgets**: Allow organizers to create events (offsites, conferences, candidate interviews) with dates, venues, attendance caps, and per-category travel budgets.
- **FR-EVT-02 — Employee & Guest Invitations**: Invite both **Memberships** and external **Guests** (without requiring a **Tenant**/**Entity** **Membership**), enforcing event-specific policies and booking windows.
- **FR-EVT-03 — Per-Booking-Type Payment Allocation**: Assign distinct payment methods or virtual cards per booking type (e.g., event virtual card for flights, corporate card-on-file for hotel room blocks, per-diem virtual card for ground/meals).

### 3.9 Personal Trips (Phase 4)
- **FR-PER-01 — Leisure Booking Access**: Allow **Persons** to book **Personal Trips** using eligible platform travel inventory.
- **FR-PER-02 — Strict Tenant/Entity Isolation**: **Personal Trips** must use personal payment methods only, create zero financial, tax, ledger, or Duty-of-Care obligation for any **Tenant** or **Entity**, and remain completely invisible to **Tenant**/**Entity** admins and audit exports.

### 3.10 Sustainability & Carbon Reporting (Phase 4)
- **FR-SUS-01 — Emissions at Point of Booking**: Display estimated CO2e emissions alongside every flight, hotel, and rail option using recognized methodologies (e.g., ICAO / DEFRA / Travel Impact Model).
- **FR-SUS-02 — Eco-Nudges & Policy Rules**: Surface rail-over-short-haul-air alternatives and allow admins to configure sustainability warnings or carbon budgets.
- **FR-SUS-03 — EU CSRD / ESG Reporting**: Provide downloadable, audit-ready Scope 3 Category 6 (Business Travel) emissions reports by **Entity**, department, and transport mode.

### 3.11 Agentic AI & Workflow Automation (Phase 5 — Progressive Rollout)
- **FR-AI-01 — Strict RLS & Guardrails**: Every AI tool call and retrieval query must execute inside the caller's `Tenant`/`Entity` RLS context and effective **Role Assignment** permissions. No cross-tenant training or data leakage is permitted.
- **FR-AI-02 — Conversational Travel Booking**: Allow **Persons** to search, compare, and assemble itineraries via natural language in web, mobile, and Slack/Teams. **Hard guardrail**: Final payment and ticketing always require explicit human confirmation of price, policy status, and itinerary summary.
- **FR-AI-03 — AI Disruption & Rebooking Assistant**: Proactively propose in-policy rebooking options during flight cancellations/delays and escalate seamlessly to a human agent with full context when needed.
- **FR-AI-04 — Multimodal Expense Coding**: Support photo, voice-memo, and short-video receipt submission that auto-populates category, **Ledger Account**, VAT code, trip link, and business purpose.
- **FR-AI-05 — Admin Policy & Spend Simulator**: Allow travel/finance admins to ask natural-language spend questions and simulate the budget impact of proposed policy changes against historical booking/expense data.
- **FR-AI-06 — Slack & Microsoft Teams Workflows**: Deliver interactive booking prompts, policy Q&A, approval cards, and receipt reminders directly inside Slack and Teams.

---

## 4. Non-Functional, Security & Compliance Requirements

- **NFR-SEC-01 — PCI-DSS Scope Minimization**: Maintain PCI-DSS SAQ-A / SAQ-A-EP posture by using hosted fields, tokenization vaults, and issuer-processor SDKs. Raw PAN and CVV must never touch `apps/api` or PostgreSQL.
- **NFR-SEC-02 — GDPR & Immutable Ledger Compatibility**: Support EU data residency options, data minimization, and right-to-erasure by keeping **Person** PII isolated in dedicated identity/traveler-profile tables while maintaining Phase 1's invariant that `journals`, `ledger_entries`, and `audit_events` contain no copied **Person** PII.
- **NFR-SEC-03 — SOC 2 Type II Controls**: Enforce immutable append-only `audit_events` for all privileged, financial, and booking mutations; least-privilege RBAC; encryption in transit (TLS 1.3) and at rest (KMS-managed keys); and automated secret rotation.
- **NFR-SEC-04 — PSD2 / Strong Customer Authentication (SCA)**: Support 3DS2 challenge flows for UK/EU card payments and SCA-compliant card management actions.
- **NFR-SEC-05 — KYB / KYC / AML**: Delegate entity underwriting (KYB), cardholder identity verification (KYC), and sanctions/AML screening to regulated card-issuing and payout partners, gating card/reimbursement activation on verified status.
- **NFR-REL-01 — Idempotency & Exactly-Once Financial Effects**: All booking checkouts, card authorization webhooks, reimbursement payouts, and ERP sync jobs must use idempotency keys (`idempotency_records`) and transactional outbox / Redpanda event delivery.
- **NFR-REL-02 — Availability & Latency**: Target 99.95% availability for real-time card authorization webhooks (p99 < 300ms) and booking/itinerary APIs; graceful degradation when upstream travel aggregators or ERPs experience outages.
- **NFR-OBS-01 — Observability**: Propagate `request_id` and `correlation_id` across API, Redpanda consumers, and external supplier calls; emit structured logs, Prometheus/OpenTelemetry metrics, and financial reconciliation alerts for any unbalanced or stalled settlements.

---

## 5. Verification & Acceptance Criteria (Cross-Phase)

1. **Tenant/Entity Isolation**: Automated RLS integration tests verify zero cross-**Tenant**, cross-**Entity**, or **Personal Trip** data leakage across REST APIs, Redpanda workers, and AI tools.
2. **Financial Integrity**: Every booking, refund, reimbursement, card settlement, and commission produces a balanced **Journal**; replay of any webhook or checkout request is idempotent.
3. **Contract Safety**: `apps/api` Utoipa OpenAPI spec remains the single source of truth for `packages/api-client`, consumed by both `apps/web` and `apps/mobile`.
4. **Compliance Gates**: Zero raw PAN/CVV in logs or DB; zero **Person** PII in `journals`, `ledger_entries`, or `audit_events`; GDPR erasure tests preserve ledger balances and audit trails.
