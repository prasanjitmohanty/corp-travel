-- 0006_policy_approvals.sql
-- Scoped travel/expense policies, dynamic price-to-beat rules, and multi-step approval workflows.

CREATE TABLE policies (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID,
  org_unit_id UUID,
  role_id UUID REFERENCES roles(id),
  domain TEXT NOT NULL CHECK (domain IN ('travel', 'expense')),
  name TEXT NOT NULL,
  version INT NOT NULL DEFAULT 1,
  rules JSONB NOT NULL,
  lifecycle_status TEXT NOT NULL DEFAULT 'active'
    CHECK (lifecycle_status IN ('active', 'inactive', 'archived', 'anonymized')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id)
);

CREATE TABLE approval_workflows (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  domain TEXT NOT NULL CHECK (domain IN ('travel', 'expense')),
  name TEXT NOT NULL,
  auto_approve_in_policy BOOLEAN NOT NULL DEFAULT true,
  passive_notify_manager BOOLEAN NOT NULL DEFAULT true,
  steps JSONB NOT NULL,
  lifecycle_status TEXT NOT NULL DEFAULT 'active'
    CHECK (lifecycle_status IN ('active', 'inactive', 'archived', 'anonymized')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id)
);

CREATE TABLE approval_requests (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  workflow_id UUID REFERENCES approval_workflows(id),
  requester_membership_id UUID NOT NULL,
  subject_type TEXT NOT NULL CHECK (subject_type IN ('booking', 'expense')),
  subject_id UUID NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending'
    CHECK (status IN ('pending', 'approved', 'rejected', 'cancelled')),
  policy_outcome TEXT NOT NULL CHECK (policy_outcome IN ('in_policy', 'soft_warning', 'hard_block')),
  justification TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, id),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id),
  FOREIGN KEY (tenant_id, requester_membership_id) REFERENCES memberships(tenant_id, id)
);

CREATE TABLE approval_steps (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  approval_request_id UUID NOT NULL,
  step_order INT NOT NULL,
  approver_membership_id UUID NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending'
    CHECK (status IN ('pending', 'approved', 'rejected', 'skipped', 'cancelled')),
  comment TEXT,
  decided_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id),
  FOREIGN KEY (tenant_id, approval_request_id) REFERENCES approval_requests(tenant_id, id),
  FOREIGN KEY (tenant_id, approver_membership_id) REFERENCES memberships(tenant_id, id)
);

GRANT SELECT, INSERT, UPDATE ON
  policies,
  approval_workflows,
  approval_requests,
  approval_steps
TO corp_travel_app;

ALTER TABLE policies ENABLE ROW LEVEL SECURITY;
ALTER TABLE approval_workflows ENABLE ROW LEVEL SECURITY;
ALTER TABLE approval_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE approval_steps ENABLE ROW LEVEL SECURITY;

ALTER TABLE policies FORCE ROW LEVEL SECURITY;
ALTER TABLE approval_workflows FORCE ROW LEVEL SECURITY;
ALTER TABLE approval_requests FORCE ROW LEVEL SECURITY;
ALTER TABLE approval_steps FORCE ROW LEVEL SECURITY;

CREATE POLICY policies_isolation ON policies
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY approval_workflows_isolation ON approval_workflows
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY approval_requests_isolation ON approval_requests
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY approval_steps_isolation ON approval_steps
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );
