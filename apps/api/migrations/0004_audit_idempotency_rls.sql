-- 0004_audit_idempotency_rls.sql
-- Idempotency records, append-only audit events, non-privileged app role, and PostgreSQL RLS.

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
  occurred_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id)
);

CREATE INDEX audit_events_tenant_occurred_idx
  ON audit_events (tenant_id, occurred_at DESC);

-- Enforce append-only audit_events.
CREATE FUNCTION reject_audit_event_mutation() RETURNS TRIGGER AS $$
BEGIN
  RAISE EXCEPTION 'audit_events are append-only and cannot be %d', lower(TG_OP)
    USING ERRCODE = 'check_violation';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER audit_events_append_only
  BEFORE UPDATE OR DELETE ON audit_events
  FOR EACH ROW
  EXECUTE FUNCTION reject_audit_event_mutation();

-- Session context helpers for Row-Level Security (fail-closed when unset).
CREATE FUNCTION app_current_tenant_id() RETURNS UUID AS $$
  SELECT NULLIF(current_setting('app.current_tenant_id', true), '')::uuid;
$$ LANGUAGE sql STABLE;

CREATE FUNCTION app_current_entity_id() RETURNS UUID AS $$
  SELECT NULLIF(current_setting('app.current_entity_id', true), '')::uuid;
$$ LANGUAGE sql STABLE;

-- Create a dedicated non-privileged application role subject to RLS.
DO $$
BEGIN
  CREATE ROLE corp_travel_app NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS;
EXCEPTION
  WHEN duplicate_object OR unique_violation THEN
    NULL;
END
$$;

GRANT USAGE ON SCHEMA public TO corp_travel_app;
GRANT EXECUTE ON FUNCTION app_current_tenant_id() TO corp_travel_app;
GRANT EXECUTE ON FUNCTION app_current_entity_id() TO corp_travel_app;

GRANT SELECT, INSERT, UPDATE ON
  tenants,
  entities,
  persons,
  memberships,
  roles,
  role_assignments,
  delegations,
  ledger_accounts,
  journals,
  idempotency_records
TO corp_travel_app;

GRANT SELECT, INSERT ON
  ledger_entries,
  audit_events
TO corp_travel_app;

-- Enable and force Row-Level Security across all core tables.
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

ALTER TABLE tenants FORCE ROW LEVEL SECURITY;
ALTER TABLE entities FORCE ROW LEVEL SECURITY;
ALTER TABLE persons FORCE ROW LEVEL SECURITY;
ALTER TABLE memberships FORCE ROW LEVEL SECURITY;
ALTER TABLE roles FORCE ROW LEVEL SECURITY;
ALTER TABLE role_assignments FORCE ROW LEVEL SECURITY;
ALTER TABLE delegations FORCE ROW LEVEL SECURITY;
ALTER TABLE ledger_accounts FORCE ROW LEVEL SECURITY;
ALTER TABLE journals FORCE ROW LEVEL SECURITY;
ALTER TABLE ledger_entries FORCE ROW LEVEL SECURITY;
ALTER TABLE idempotency_records FORCE ROW LEVEL SECURITY;
ALTER TABLE audit_events FORCE ROW LEVEL SECURITY;

-- RLS policies for corp_travel_app.
CREATE POLICY tenants_isolation ON tenants
  FOR ALL TO corp_travel_app
  USING (id = app_current_tenant_id())
  WITH CHECK (id = app_current_tenant_id());

CREATE POLICY entities_isolation ON entities
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR id = app_current_entity_id())
  );

CREATE POLICY persons_select_isolation ON persons
  FOR SELECT TO corp_travel_app
  USING (
    app_current_tenant_id() IS NOT NULL
    AND EXISTS (
      SELECT 1 FROM memberships m
      WHERE m.person_id = persons.id
        AND m.tenant_id = app_current_tenant_id()
    )
  );

CREATE POLICY persons_write_isolation ON persons
  FOR INSERT TO corp_travel_app
  WITH CHECK (app_current_tenant_id() IS NOT NULL);

CREATE POLICY persons_update_isolation ON persons
  FOR UPDATE TO corp_travel_app
  USING (
    app_current_tenant_id() IS NOT NULL
    AND EXISTS (
      SELECT 1 FROM memberships m
      WHERE m.person_id = persons.id
        AND m.tenant_id = app_current_tenant_id()
    )
  )
  WITH CHECK (app_current_tenant_id() IS NOT NULL);

CREATE POLICY memberships_isolation ON memberships
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY roles_read_isolation ON roles
  FOR SELECT TO corp_travel_app
  USING (app_current_tenant_id() IS NOT NULL);

CREATE POLICY role_assignments_isolation ON role_assignments
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY delegations_isolation ON delegations
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY ledger_accounts_isolation ON ledger_accounts
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY journals_isolation ON journals
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY ledger_entries_isolation ON ledger_entries
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY idempotency_records_isolation ON idempotency_records
  FOR ALL TO corp_travel_app
  USING (tenant_id = app_current_tenant_id())
  WITH CHECK (tenant_id = app_current_tenant_id());

CREATE POLICY audit_events_isolation ON audit_events
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id IS NULL OR entity_id = app_current_entity_id())
  );
