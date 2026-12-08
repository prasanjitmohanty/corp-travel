-- 0002_rbac_delegation.sql
-- Roles, Tenant/Entity Role Assignments, and time-bounded Delegations.

CREATE TABLE roles (
  id UUID PRIMARY KEY,
  scope TEXT NOT NULL CHECK (scope IN ('tenant', 'entity')),
  name TEXT NOT NULL,
  lifecycle_status TEXT NOT NULL DEFAULT 'active'
    CHECK (lifecycle_status IN ('active', 'inactive', 'archived', 'anonymized')),
  UNIQUE (scope, name)
);

CREATE TABLE role_assignments (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID,
  membership_id UUID NOT NULL,
  role_id UUID NOT NULL REFERENCES roles(id),
  lifecycle_status TEXT NOT NULL DEFAULT 'active'
    CHECK (lifecycle_status IN ('active', 'inactive', 'archived', 'anonymized')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE NULLS NOT DISTINCT (tenant_id, entity_id, membership_id, role_id),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id),
  FOREIGN KEY (tenant_id, membership_id) REFERENCES memberships(tenant_id, id)
);

CREATE INDEX role_assignments_membership_idx
  ON role_assignments (tenant_id, membership_id);

CREATE TABLE delegations (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  principal_membership_id UUID NOT NULL,
  delegate_membership_id UUID NOT NULL,
  lifecycle_status TEXT NOT NULL DEFAULT 'active'
    CHECK (lifecycle_status IN ('active', 'inactive', 'archived', 'anonymized')),
  starts_at TIMESTAMPTZ NOT NULL,
  ends_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CHECK (principal_membership_id <> delegate_membership_id),
  CHECK (ends_at IS NULL OR ends_at > starts_at),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id),
  FOREIGN KEY (tenant_id, principal_membership_id) REFERENCES memberships(tenant_id, id),
  FOREIGN KEY (tenant_id, delegate_membership_id) REFERENCES memberships(tenant_id, id)
);

CREATE INDEX delegations_delegate_idx
  ON delegations (tenant_id, entity_id, delegate_membership_id);

-- Seed canonical platform roles.
INSERT INTO roles (id, scope, name, lifecycle_status) VALUES
  ('01900000-0000-7000-8000-000000000001', 'entity', 'traveler', 'active'),
  ('01900000-0000-7000-8000-000000000002', 'entity', 'executive_assistant', 'active'),
  ('01900000-0000-7000-8000-000000000003', 'entity', 'travel_manager', 'active'),
  ('01900000-0000-7000-8000-000000000004', 'entity', 'finance_accounting', 'active'),
  ('01900000-0000-7000-8000-000000000005', 'tenant', 'tenant_admin', 'active'),
  ('01900000-0000-7000-8000-000000000006', 'tenant', 'procurement_it_admin', 'active')
ON CONFLICT (scope, name) DO NOTHING;
