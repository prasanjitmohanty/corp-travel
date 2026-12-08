-- 0005_identity_org.sql
-- SSO/SCIM providers, Entity-scoped org units, HRIS org attributes, and GDPR-isolated traveler PII profiles.

CREATE TABLE identity_providers (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  protocol TEXT NOT NULL CHECK (protocol IN ('oidc', 'saml')),
  issuer_url TEXT NOT NULL,
  client_id TEXT NOT NULL,
  scim_token_hash TEXT,
  lifecycle_status TEXT NOT NULL DEFAULT 'active'
    CHECK (lifecycle_status IN ('active', 'inactive', 'archived', 'anonymized')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, protocol, issuer_url)
);

CREATE TABLE org_units (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('department', 'cost_center')),
  code TEXT NOT NULL,
  name TEXT NOT NULL,
  external_hris_id TEXT,
  lifecycle_status TEXT NOT NULL DEFAULT 'active'
    CHECK (lifecycle_status IN ('active', 'inactive', 'archived', 'anonymized')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (entity_id, kind, code),
  UNIQUE (tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id)
);

CREATE TABLE membership_org_attributes (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  membership_id UUID NOT NULL,
  manager_membership_id UUID,
  department_id UUID,
  cost_center_id UUID,
  external_hris_id TEXT,
  employment_status TEXT NOT NULL DEFAULT 'active'
    CHECK (employment_status IN ('active', 'on_leave', 'offboarded')),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, membership_id),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id),
  FOREIGN KEY (tenant_id, membership_id) REFERENCES memberships(tenant_id, id),
  FOREIGN KEY (tenant_id, manager_membership_id) REFERENCES memberships(tenant_id, id),
  FOREIGN KEY (tenant_id, entity_id, department_id) REFERENCES org_units(tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id, cost_center_id) REFERENCES org_units(tenant_id, entity_id, id)
);

-- Isolated Person PII table designed for GDPR erasure without mutating ledger or audit tables.
CREATE TABLE traveler_profiles (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  person_id UUID NOT NULL REFERENCES persons(id),
  legal_name TEXT,
  email TEXT,
  phone TEXT,
  date_of_birth DATE,
  passport_token TEXT,
  known_traveler_number TEXT,
  loyalty_programs JSONB NOT NULL DEFAULT '[]'::jsonb,
  payout_bank_token TEXT,
  payout_bank_verified BOOLEAN NOT NULL DEFAULT false,
  erased_at TIMESTAMPTZ,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, person_id)
);

GRANT SELECT, INSERT, UPDATE ON
  identity_providers,
  org_units,
  membership_org_attributes,
  traveler_profiles
TO corp_travel_app;

ALTER TABLE identity_providers ENABLE ROW LEVEL SECURITY;
ALTER TABLE org_units ENABLE ROW LEVEL SECURITY;
ALTER TABLE membership_org_attributes ENABLE ROW LEVEL SECURITY;
ALTER TABLE traveler_profiles ENABLE ROW LEVEL SECURITY;

ALTER TABLE identity_providers FORCE ROW LEVEL SECURITY;
ALTER TABLE org_units FORCE ROW LEVEL SECURITY;
ALTER TABLE membership_org_attributes FORCE ROW LEVEL SECURITY;
ALTER TABLE traveler_profiles FORCE ROW LEVEL SECURITY;

CREATE POLICY identity_providers_isolation ON identity_providers
  FOR ALL TO corp_travel_app
  USING (tenant_id = app_current_tenant_id())
  WITH CHECK (tenant_id = app_current_tenant_id());

CREATE POLICY org_units_isolation ON org_units
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY membership_org_attributes_isolation ON membership_org_attributes
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY traveler_profiles_isolation ON traveler_profiles
  FOR ALL TO corp_travel_app
  USING (tenant_id = app_current_tenant_id())
  WITH CHECK (tenant_id = app_current_tenant_id());
