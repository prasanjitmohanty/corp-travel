-- 0009_erp_support_outbox.sql
-- Bi-directional ERP sync (QuickBooks, Xero, NetSuite), human-agent support queue, Duty of Care, and Redpanda outbox.

CREATE TABLE erp_connections (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  provider TEXT NOT NULL CHECK (provider IN ('quickbooks', 'xero', 'netsuite')),
  external_realm_id TEXT NOT NULL,
  encrypted_credentials TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disconnected', 'error')),
  last_synced_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, entity_id, provider),
  UNIQUE (tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id)
);

CREATE TABLE erp_sync_mappings (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  connection_id UUID NOT NULL,
  mapping_kind TEXT NOT NULL CHECK (mapping_kind IN ('ledger_account', 'tax_code', 'cost_center')),
  local_id UUID NOT NULL,
  external_id TEXT NOT NULL,
  external_name TEXT NOT NULL,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (connection_id, mapping_kind, local_id),
  FOREIGN KEY (tenant_id, entity_id, connection_id) REFERENCES erp_connections(tenant_id, entity_id, id)
);

CREATE TABLE erp_journal_exports (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  connection_id UUID NOT NULL,
  journal_id UUID NOT NULL REFERENCES journals(id),
  external_document_id TEXT NOT NULL,
  exported_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (connection_id, journal_id),
  FOREIGN KEY (tenant_id, entity_id, connection_id) REFERENCES erp_connections(tenant_id, entity_id, id)
);

CREATE TABLE support_tickets (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  requester_membership_id UUID NOT NULL,
  booking_id UUID,
  priority TEXT NOT NULL DEFAULT 'normal' CHECK (priority IN ('normal', 'urgent', 'emergency')),
  status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'escalated_tmc', 'resolved', 'closed')),
  subject TEXT NOT NULL,
  tmc_reference TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id),
  FOREIGN KEY (tenant_id, requester_membership_id) REFERENCES memberships(tenant_id, id),
  FOREIGN KEY (tenant_id, entity_id, booking_id) REFERENCES bookings(tenant_id, entity_id, id)
);

CREATE TABLE support_messages (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  ticket_id UUID NOT NULL,
  sender_kind TEXT NOT NULL CHECK (sender_kind IN ('traveler', 'agent', 'tmc', 'system')),
  body TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  FOREIGN KEY (tenant_id, entity_id, ticket_id) REFERENCES support_tickets(tenant_id, entity_id, id)
);

CREATE TABLE disruption_events (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  booking_id UUID NOT NULL,
  disruption_type TEXT NOT NULL CHECK (disruption_type IN ('delay', 'gate_change', 'cancellation')),
  summary TEXT NOT NULL,
  occurred_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  FOREIGN KEY (tenant_id, entity_id, booking_id) REFERENCES bookings(tenant_id, entity_id, id)
);

CREATE TABLE traveler_checkins (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  traveler_membership_id UUID NOT NULL,
  alert_id UUID,
  status TEXT NOT NULL CHECK (status IN ('safe', 'needs_assistance')),
  note TEXT,
  checked_in_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id),
  FOREIGN KEY (tenant_id, traveler_membership_id) REFERENCES memberships(tenant_id, id)
);

CREATE TABLE outbox_events (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID,
  topic TEXT NOT NULL CHECK (topic IN ('travel.events', 'expense.events', 'accounting.events', 'identity.events')),
  event_type TEXT NOT NULL,
  payload JSONB NOT NULL,
  published_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id)
);

CREATE INDEX outbox_events_unpublished_idx
  ON outbox_events (created_at ASC)
  WHERE published_at IS NULL;

GRANT SELECT, INSERT, UPDATE ON
  erp_connections,
  erp_sync_mappings,
  erp_journal_exports,
  support_tickets,
  support_messages,
  disruption_events,
  traveler_checkins,
  outbox_events
TO corp_travel_app;

ALTER TABLE erp_connections ENABLE ROW LEVEL SECURITY;
ALTER TABLE erp_sync_mappings ENABLE ROW LEVEL SECURITY;
ALTER TABLE erp_journal_exports ENABLE ROW LEVEL SECURITY;
ALTER TABLE support_tickets ENABLE ROW LEVEL SECURITY;
ALTER TABLE support_messages ENABLE ROW LEVEL SECURITY;
ALTER TABLE disruption_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE traveler_checkins ENABLE ROW LEVEL SECURITY;
ALTER TABLE outbox_events ENABLE ROW LEVEL SECURITY;

ALTER TABLE erp_connections FORCE ROW LEVEL SECURITY;
ALTER TABLE erp_sync_mappings FORCE ROW LEVEL SECURITY;
ALTER TABLE erp_journal_exports FORCE ROW LEVEL SECURITY;
ALTER TABLE support_tickets FORCE ROW LEVEL SECURITY;
ALTER TABLE support_messages FORCE ROW LEVEL SECURITY;
ALTER TABLE disruption_events FORCE ROW LEVEL SECURITY;
ALTER TABLE traveler_checkins FORCE ROW LEVEL SECURITY;
ALTER TABLE outbox_events FORCE ROW LEVEL SECURITY;

CREATE POLICY erp_connections_isolation ON erp_connections
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY erp_sync_mappings_isolation ON erp_sync_mappings
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY erp_journal_exports_isolation ON erp_journal_exports
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY support_tickets_isolation ON support_tickets
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY support_messages_isolation ON support_messages
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY disruption_events_isolation ON disruption_events
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY traveler_checkins_isolation ON traveler_checkins
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY outbox_events_isolation ON outbox_events
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id IS NULL OR entity_id = app_current_entity_id())
  );
