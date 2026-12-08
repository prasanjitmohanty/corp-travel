# Corp Travel

A unified, cloud-native **Business Travel, Expense Management, and Corporate
Accounting** platform built as a type-safe monorepo with a Rust (`axum`)
modular-monolith API, a Next.js web application, and a React Native (Expo)
mobile app for iOS and Android.

All domain terminology follows [GLOSSARY.md](./GLOSSARY.md) (`Tenant`,
`Entity`, `Person`, `Membership`, `Delegation`, `Personal Trip`, `Guest`,
`Role Assignment`, `Journal`, `Ledger Entry`, and `Ledger Account`).

## Features

### Multi-Tenancy, Isolation & Security
- **Tenant & Entity Hierarchy**: Top-level customer `Tenant` accounts owning
  multiple legally and accounting-distinct `Entities`, each with its own base
  currency, `Ledger Accounts`, travel/expense policies, and ERP connection.
- **PostgreSQL Row-Level Security (RLS)**: Normal application transactions bind
  `app.current_tenant_id` and `app.current_entity_id` under a non-privileged
  database role (`corp_travel_app`), enforcing cross-`Tenant` and cross-`Entity`
  isolation at the database layer while keeping migration/worker bypass roles
  explicitly separated.
- **UUIDv7 & Non-Destructive Lifecycles**: All primary and external identifiers
  use UUIDv7, and stateful records use explicit lifecycle statuses (`active`,
  `inactive`, `archived`, `anonymized`) instead of destructive deletes.
- **Append-Only Audit Trail & GDPR Compatibility**: Immutable `audit_events`
  record actor (`Person`/`Membership`), scope, action, target, redacted
  before/after state, request ID, correlation ID, and timestamp. Financial
  `Journals` and `Ledger Entries` reference opaque IDs without copying `Person`
  PII so GDPR erasure of `traveler_profiles` preserves accounting history.

### Identity, RBAC & Delegation
- **Role-Based Access Control (RBAC)**: Tenant-scoped and Entity-scoped
  `Role Assignments` with unioned effective permissions across active
  assignments (supporting Traveler, Executive Assistant, Travel Manager, Finance
  & Accounting, Tenant Admin, and Procurement/IT Admin personas).
- **Time-Bounded Delegation**: Allows Executive Assistants and delegates to act
  on behalf of a principal `Membership` within a bounded `Entity` and time
  window, recording both actor and principal in `audit_events`.
- **Enterprise SSO, SCIM 2.0 & HRIS Sync**: OIDC/SAML SSO provider model,
  SCIM 2.0 user provisioning (`POST /v1/scim/v2/Users`), org units (departments
  and cost centers), isolated `traveler_profiles`, and HRIS offboarding hooks
  that revoke `Memberships` and cancel pending approvals.
- **Local Development Identity**: Short-lived development JWT issuance
  (`POST /v1/dev/tokens`) and current-principal resolution
  (`GET /v1/principal`), automatically disabled in production.

### Corporate Travel & Dynamic Policy Engine
- **Flight & Hotel Search via Supplier Adapters**: Extensible Rust supplier
  adapter traits (`FlightSupplier` with Duffel NDC adapter and `HotelSupplier`
  with hotel aggregator adapter) returning normalized flight offers
  (`POST /v1/flights/search`) and corporate/negotiated hotel rates
  (`POST /v1/hotels/search`).
- **Dynamic "Price-to-Beat" Policy Caps**: Computes real-time market benchmark
  caps from live search offers and tags results inline as `in_policy` or
  `out_of_policy`.
- **Scoped Policies & Multi-Step Approvals**: Policies scoped by `Tenant`,
  `Entity`, org unit, or `Role Assignment`, supporting static rules, soft vs.
  hard enforcement, and configurable multi-step approval workflows.
- **Trip, Booking & Unused Credit Lifecycle**: Tracks `Trips`, `Bookings`
  (`quoted -> pending_approval -> held -> ticketed -> modified -> cancelled ->
  refunded`), flight/hotel segments, `Delegation`-aware booking, self-serve
  changes/cancellations, and unused flight credits captured on cancellation.

### Expense Management, Tax/VAT & Reimbursements
- **Statutory Per-Diem & Mileage Calculators**: Built-in `rust_decimal`
  calculators for statutory per-diems (`POST /v1/expenses/per-diem` for Germany,
  UK, and US) and statutory mileage reimbursements (`POST /v1/expenses/mileage`).
- **Receipt OCR, Hotel-Folio Auto-Itemization & VAT**: Schema and service
  support for receipt ingestion, duplicate detection, hotel-folio line-item
  splitting, and UK/EU recoverable VAT extraction.
- **Tokenized Funding & Out-of-Pocket Reimbursements**: Hosted-vault tokenized
  company payment methods (no raw PAN/CVV stored) and multi-rail employee
  reimbursement batches (US ACH, UK Faster Payments, EU SEPA).

### Immutable Double-Entry Ledger & ERP Sync
- **Decimal Double-Entry Accounting**: Uses `rust_decimal` exclusively (zero
  floating-point math) for `Ledger Accounts`, `Journals`, and immutable
  debit/credit `Ledger Entries` storing original currency, functional currency,
  and FX exchange-rate snapshots.
- **Database-Enforced Accounting Invariants**: PostgreSQL triggers reject
  unbalanced `Journal` postings, block updates/deletes on posted `Journals` and
  `Ledger Entries`, and enforce per-`Tenant` source uniqueness.
- **Mandatory Idempotency**: Tenant- and operation-scoped `idempotency_records`
  guarantee deterministic replay and reject conflicting retries on mutating
  financial commands.
- **Bi-Directional ERP Sync & Transactional Outbox**: Multi-currency FX
  settlement posting, transactional outbox for Redpanda event streaming, and
  idempotent `Journal` exports (`POST /v1/erp/export/journals`) with connectors
  for QuickBooks Online, Xero, and NetSuite.

### Duty of Care & 24/7 Traveler Support
- **Live Duty of Care Map**: Derives active and upcoming traveler locations per
  `Entity` from booking segments under RLS (`GET /v1/duty-of-care/map`).
- **Emergency "I'm Safe" Check-Ins**: One-tap traveler safety check-ins
  (`POST /v1/duty-of-care/checkins`) available via API and the mobile app.
- **Disruption Tracking & Support Escalation**: Flight disruption event
  tracking and human-agent escalation tickets (`POST /v1/support/tickets`) with
  partner TMC fallback support.

### Clients & End-to-End Type Safety
- **OpenAPI & Generated TypeScript Client**: Utoipa generates the OpenAPI spec
  (`GET /openapi.json` and `packages/api-client/openapi.json`) and strictly
  typed `@corp-travel/api-client` contracts consumed by both Web and Mobile.
- **Web App (`apps/web`, Next.js App Router)**: Unified `TravelWorkspace` with
  tabs for **Travel & Policy** (flight search with Price-to-Beat caps and
  negotiated corporate hotels), **Expenses & VAT** (statutory per-diem
  estimator), **Duty of Care**, and **SSO & ERP Sync**.
- **Mobile App (`apps/mobile`, React Native / Expo)**: Traveler flight card
  with inline policy badge and one-tap **Duty of Care: I'm Safe** check-in.

### API Endpoints

| Method & Path | Purpose |
|---|---|
| `GET /health` | Service health status |
| `GET /openapi.json` | Utoipa-generated OpenAPI specification |
| `POST /v1/dev/tokens` | Development-only JWT issuance (disabled in production) |
| `GET /v1/principal` | Current `Person`, `Membership`, and effective permissions |
| `POST /v1/flights/search` | Normalized flight search with dynamic Price-to-Beat cap |
| `POST /v1/hotels/search` | Normalized hotel search with corporate rate indicators |
| `POST /v1/expenses/per-diem` | Statutory per-diem allowance calculation (DE, GB, US) |
| `POST /v1/expenses/mileage` | Statutory mileage reimbursement calculation |
| `POST /v1/support/tickets` | Create a traveler support / escalation ticket |
| `GET /v1/duty-of-care/map` | Entity-scoped live and upcoming traveler locations |
| `POST /v1/duty-of-care/checkins` | Record a traveler safety check-in |
| `POST /v1/scim/v2/Users` | SCIM 2.0 user provisioning |
| `POST /v1/erp/export/journals` | Idempotent `Journal` export to QuickBooks, Xero, or NetSuite |

### Roadmap (Planned Phases 3–5)
See [docs/product-requirements.md](./docs/product-requirements.md) for full
details:
- **Phase 3**: Issued virtual & physical corporate cards (Apple/Google Wallet,
  real-time spend controls), Rail & Car Rental inventory, direct GDS adapters,
  SAP/Workday Financials ERP, and `Tenant` billing & commission reconciliation.
- **Phase 4**: Bring-Your-Own-Card (BYOC) card-linking, Group Travel & Events
  (`Guest` invites and per-booking payment allocation), isolated
  `Personal Trips`, and CO₂ emissions / EU CSRD Scope 3 reporting.
- **Phase 5**: Agentic AI & workflow automation (conversational booking with
  human-in-the-loop checkout, AI disruption rebooking, multimodal expense
  coding, admin policy/spend simulator, and Slack/Teams bots).

## Structure

```text
apps/
  api/               Rust + Axum HTTP API and SQLx migrations (0001–0009)
  web/               Next.js App Router + TypeScript web workspace
  mobile/            React Native + Expo + TypeScript mobile app
crates/
  domain/            UUIDv7 identifiers, domain models, and core invariants
  persistence/       SQLx pool, RLS transaction context, and repositories
  authz/             RBAC effective permissions and Delegation enforcement
  ledger/            Decimal double-entry Journal posting and idempotency
  api-client/        Utoipa OpenAPI DTOs and contract schemas
  identity/          SSO, SCIM 2.0 provisioning, org units, and HRIS hooks
  policy/            Scoped policies, dynamic Price-to-Beat, and approvals
  travel/            Supplier adapters, Trips, Bookings, and unused credits
  expense/           OCR/itemization, VAT, statutory per-diem/mileage, payouts
  accounting/        FX posting, transactional outbox, and ERP connectors
  support/           Disruptions, escalation tickets, and Duty of Care
packages/
  api-client/        Generated OpenAPI spec and TypeScript API client
  ui-tokens/         Shared design tokens
  rust-workspace/    Turborepo task bridge for Cargo workspace commands
docs/
  adr/               Architecture Decision Records (0001–0005)
  phase-1-architecture.md
  phase-2-architecture.md
  product-requirements.md
GLOSSARY.md          Canonical domain vocabulary
Cargo.toml           Rust workspace
package.json         npm workspaces and scripts
turbo.json           Turborepo task graph
docker-compose.yml   Local PostgreSQL, Redis, Redpanda, and Redpanda Console
```

JavaScript dependencies are installed from the repository root with one
`package-lock.json`. Rust dependencies use the root `Cargo.lock`. Commit both
lockfiles.

## Prerequisites

- Node.js 22.18+ and npm 10+.
- A current stable [Rust toolchain](https://rustup.rs/), including Cargo,
  rustfmt, and Clippy.
- For mobile: Expo Go on a physical device, or Android Studio with an Android
  emulator. The iOS simulator requires macOS and Xcode.
- Local native builds additionally require the
  [Expo native development prerequisites](https://docs.expo.dev/guides/local-app-development/),
  including the Android SDK/JDK for Android or Xcode/CocoaPods for iOS.

## Install

```sh
npm install
cargo fetch
```

Use `npm ci` instead of `npm install` for clean, lockfile-based installs.

## Development

Start the local foundation services:

```sh
cp .env.example .env
docker compose up -d
docker compose ps
```

PostgreSQL, Redis, Redpanda, and Redpanda Console are available with the
defaults in `.env.example`. Override their ports or credentials by editing
`.env`.

Run Turborepo-coordinated workspace tasks:

```sh
npm run turbo:build
npm run turbo:lint
npm run turbo:typecheck
npm run turbo:check
```

Run the API and web application together:

```sh
npm run dev
```

Or run each application in its own terminal:

```sh
npm run dev:api      # http://127.0.0.1:8080
npm run dev:web      # http://localhost:3000
npm run dev:mobile   # Expo dev server; scan the QR code with Expo Go
```

Open the mobile app in an emulator or simulator:

```sh
npm run android
npm run ios
```

The web and mobile clients consume the shared `@corp-travel/api-client`
package (with offline preview fallbacks when the API is not running). The API
exposes `/health` and `/openapi.json` without authentication:

```sh
curl http://127.0.0.1:8080/health
# {"status":"ok","service":"corp-travel-api"}
```

The backend binds to loopback by default. Override its listen address with an
environment variable:

```sh
API_ADDR=0.0.0.0:8080 npm run dev:api
RUST_LOG=debug npm run dev:api
```

The API reads environment variables from the shell; it does not automatically
load `.env` files. For future device-to-API requests, use `10.0.2.2:8080` from the
Android emulator, `127.0.0.1:8080` from the iOS simulator, or your computer's LAN
IP from a physical device. Non-loopback access requires the backend to bind to
`0.0.0.0` and the firewall to allow the port. Use HTTPS for deployed APIs; add an
explicit CORS policy if calling the API directly from a browser.

## Checks and builds

```sh
npm run check       # Web lint, Rust formatting/Clippy, TS checks, Rust tests
npm run build       # Release Rust API and production Next.js build
npm run build:api
npm run build:web
```

Start the production web server with `npm run start --workspace=@corp-travel/web`.
The backend binary is `target/release/corp-travel-api`.

Expo generates native projects when needed; generated `ios/` and `android/`
folders are ignored. Generate and run a local native build with:

```sh
npm run native:android --workspace=@corp-travel/mobile
npm run native:ios --workspace=@corp-travel/mobile
```

For signed distribution builds, configure your own application identifiers and
signing credentials, then use
[EAS Build](https://docs.expo.dev/build/introduction/) or the native build tools.
Persist native configuration in Expo app config/config plugins rather than
editing ignored generated projects.
