# Phase 1 Architecture

Phase 1 establishes the foundation only. It does not implement travel
booking, cards, expense capture, ERP sync, or live SSO/SCIM providers.

## Monorepo

```text
corp-travel/
├── apps/
│   ├── api/
│   │   ├── Cargo.toml
│   │   ├── migrations/
│   │   │   ├── 0001_tenancy_identity.sql
│   │   │   ├── 0002_rbac_delegation.sql
│   │   │   ├── 0003_ledger.sql
│   │   │   └── 0004_audit_idempotency_rls.sql
│   │   └── src/
│   │       ├── main.rs
│   │       ├── lib.rs
│   │       └── routes/
│   │           ├── mod.rs
│   │           ├── health.rs
│   │           ├── openapi.rs
│   │           └── principal.rs
│   ├── web/
│   └── mobile/
├── crates/
│   ├── domain/
│   │   ├── Cargo.toml
│   │   └── src/lib.rs
│   ├── persistence/
│   │   ├── Cargo.toml
│   │   └── src/lib.rs
│   ├── authz/
│   │   ├── Cargo.toml
│   │   └── src/lib.rs
│   ├── ledger/
│   │   ├── Cargo.toml
│   │   └── src/lib.rs
│   └── api-client/
│       ├── Cargo.toml
│       └── src/lib.rs
├── packages/
│   ├── api-client/
│   └── ui-tokens/
├── docs/
│   ├── adr/
│   └── phase-1-architecture.md
├── docker-compose.yml
├── Cargo.toml
├── package.json
├── turbo.json
├── GLOSSARY.md
├── Cargo.lock
└── package-lock.json
```

`apps/api` is the only deployable Rust binary. The other Rust crates are
library boundaries within one process.

## Rust Workspace

The root `Cargo.toml` should include:

```toml
[workspace]
members = [
  "apps/api",
  "crates/domain",
  "crates/persistence",
  "crates/authz",
  "crates/ledger",
  "crates/api-client",
]
resolver = "3"
```

Crate responsibilities:

- `domain`: UUIDv7 identifiers, domain types, lifecycle status types, and
  cross-crate invariants.
- `persistence`: SQLx connection setup, repositories, RLS transaction context,
  migrations, and isolation helpers.
- `authz`: Membership, Delegation, Role Assignment, and effective-permission
  evaluation.
- `ledger`: Journal/Entry creation, idempotency, posting invariants, and
  functional-currency balance rules.
- `api-client`: Utoipa response/request types and OpenAPI export support.
- `apps/api`: Axum composition, health/OpenAPI/current-principal routes, and
  process configuration.

## Core PostgreSQL Schema

All IDs are UUIDv7 values generated in application code and stored as `UUID`.
Normal application transactions set `app.current_tenant_id` and, when
applicable, `app.current_entity_id`. Migrations and privileged workers use
explicit bypass roles.

```sql
-- 0001_tenancy_identity.sql

CREATE TABLE tenants (
  id UUID PRIMARY KEY,
  name TEXT NOT NULL,
  lifecycle_status TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE entities (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  name TEXT NOT NULL,
  base_currency CHAR(3) NOT NULL,
  lifecycle_status TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE persons (
  id UUID PRIMARY KEY,
  external_subject TEXT,
  display_name TEXT,
  lifecycle_status TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE memberships (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID REFERENCES entities(id),
  person_id UUID NOT NULL REFERENCES persons(id),
  lifecycle_status TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX memberships_tenant_person_idx
  ON memberships (tenant_id, person_id);
CREATE INDEX memberships_entity_person_idx
  ON memberships (entity_id, person_id);
```

```sql
-- 0002_rbac_delegation.sql

CREATE TABLE roles (
  id UUID PRIMARY KEY,
  scope TEXT NOT NULL CHECK (scope IN ('tenant', 'entity')),
  name TEXT NOT NULL,
  lifecycle_status TEXT NOT NULL,
  UNIQUE (scope, name)
);

CREATE TABLE role_assignments (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID REFERENCES entities(id),
  membership_id UUID NOT NULL REFERENCES memberships(id),
  role_id UUID NOT NULL REFERENCES roles(id),
  lifecycle_status TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, entity_id, membership_id, role_id)
);

CREATE TABLE delegations (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL REFERENCES entities(id),
  principal_membership_id UUID NOT NULL REFERENCES memberships(id),
  delegate_membership_id UUID NOT NULL REFERENCES memberships(id),
  lifecycle_status TEXT NOT NULL,
  starts_at TIMESTAMPTZ NOT NULL,
  ends_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
```

```sql
-- 0003_ledger.sql

CREATE TABLE ledger_accounts (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL REFERENCES entities(id),
  code TEXT NOT NULL,
  name TEXT NOT NULL,
  lifecycle_status TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (entity_id, code)
);

CREATE TABLE journals (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL REFERENCES entities(id),
  functional_currency CHAR(3) NOT NULL,
  source_type TEXT NOT NULL,
  source_id UUID NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('draft', 'posted')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  posted_at TIMESTAMPTZ,
  UNIQUE (tenant_id, source_type, source_id)
);

CREATE TABLE ledger_entries (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL REFERENCES entities(id),
  journal_id UUID NOT NULL REFERENCES journals(id),
  ledger_account_id UUID NOT NULL REFERENCES ledger_accounts(id),
  direction TEXT NOT NULL CHECK (direction IN ('debit', 'credit')),
  original_currency CHAR(3) NOT NULL,
  original_amount NUMERIC(38, 12) NOT NULL CHECK (original_amount >= 0),
  functional_amount NUMERIC(38, 12) NOT NULL CHECK (functional_amount >= 0),
  exchange_rate NUMERIC(38, 12) NOT NULL CHECK (exchange_rate > 0),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX ledger_entries_journal_idx
  ON ledger_entries (journal_id);
```

```sql
-- 0004_audit_idempotency_rls.sql

CREATE TABLE idempotency_records (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  operation TEXT NOT NULL,
  idempotency_key TEXT NOT NULL,
  request_hash TEXT NOT NULL,
  result_id UUID,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, operation, idempotency_key)
);

CREATE TABLE audit_events (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID,
  actor_person_id UUID,
  actor_membership_id UUID,
  action TEXT NOT NULL,
  target_type TEXT NOT NULL,
  target_id UUID NOT NULL,
  before_state JSONB,
  after_state JSONB,
  request_id TEXT,
  correlation_id TEXT,
  occurred_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

ALTER TABLE tenants ENABLE ROW LEVEL SECURITY;
ALTER TABLE entities ENABLE ROW LEVEL SECURITY;
ALTER TABLE persons ENABLE ROW LEVEL SECURITY;
ALTER TABLE memberships ENABLE ROW LEVEL SECURITY;
ALTER TABLE roles ENABLE ROW LEVEL SECURITY;
ALTER TABLE role_assignments ENABLE ROW LEVEL SECURITY;
ALTER TABLE delegations ENABLE ROW LEVEL SECURITY;
ALTER TABLE ledger_accounts ENABLE ROW LEVEL SECURITY;
ALTER TABLE journals ENABLE ROW LEVEL SECURITY;
ALTER TABLE ledger_entries ENABLE ROW LEVEL SECURITY;
ALTER TABLE idempotency_records ENABLE ROW LEVEL SECURITY;
ALTER TABLE audit_events ENABLE ROW LEVEL SECURITY;
```

Phase 1 migrations should also add tenant/entity RLS policies for normal
application roles. Policies are scoped by `app.current_tenant_id` and
`app.current_entity_id`. Privileged migration and worker roles must remain
explicitly separate and must not inherit normal application policies.

The database migration layer should add triggers that:

1. reject updates or deletes to posted journals;
2. reject updates or deletes to ledger entries;
3. reject a journal transition to `posted` unless debit and credit
   `functional_amount` totals are equal for that journal;
4. enforce tenant/entity consistency between a Journal, its Ledger Entries,
   and its Ledger Accounts;
5. append audit events only; audit event updates and deletes are prohibited.

## API and Contract Boundary

Phase 1 routes are limited to:

- `GET /health`
- `GET /openapi.json`
- `GET /v1/principal` for the current Person/Membership context
- development-only token issuance for local seeded identities

Utoipa generates the OpenAPI document. TypeScript types are emitted into
`packages/api-client`; web and mobile depend on that package rather than
duplicating DTO definitions.

## Local Infrastructure

Docker Compose provides:

- Postgres at `postgres:5432`
- Redis at `redis:6379`
- Redpanda at `redpanda:9092`
- Redpanda Console at `localhost:8081`

No external provider adapter or event consumer is started in Phase 1.

## Verification Gate

Phase 1 is complete only when:

- migrations pass against an isolated Postgres database;
- Tenant and Entity RLS isolation tests fail on cross-context access;
- effective Role Assignments include unioned permissions;
- draft journals cannot post unless balanced;
- posted Journals and Ledger Entries reject mutation;
- idempotency replay returns the original result without reposting;
- audit and ledger records contain no copied Person PII;
- web and mobile typecheck against the generated API client;
- formatting, Clippy, and Rust tests pass.
