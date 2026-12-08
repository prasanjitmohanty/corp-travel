-- 0008_expenses_reimbursements.sql
-- Receipts, OCR auto-itemized expenses, UK/EU VAT, per-diems, mileage, and ACH/SEPA/Faster Payments reimbursements.

CREATE TABLE receipts (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  uploaded_by_membership_id UUID NOT NULL,
  storage_uri TEXT NOT NULL,
  content_sha256 TEXT NOT NULL,
  ocr_payload JSONB NOT NULL DEFAULT '{}'::jsonb,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, entity_id, content_sha256),
  UNIQUE (tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id),
  FOREIGN KEY (tenant_id, uploaded_by_membership_id) REFERENCES memberships(tenant_id, id)
);

CREATE TABLE expenses (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  membership_id UUID NOT NULL,
  trip_id UUID,
  receipt_id UUID,
  ledger_account_id UUID NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('receipt', 'per_diem', 'mileage')),
  merchant_name TEXT NOT NULL,
  expense_date DATE NOT NULL,
  jurisdiction CHAR(2) NOT NULL,
  original_currency CHAR(3) NOT NULL CHECK (original_currency ~ '^[A-Z]{3}$'),
  original_amount NUMERIC(38, 12) NOT NULL CHECK (original_amount >= 0),
  recoverable_vat_amount NUMERIC(38, 12) NOT NULL DEFAULT 0 CHECK (recoverable_vat_amount >= 0),
  reimbursable_amount NUMERIC(38, 12) NOT NULL CHECK (reimbursable_amount >= 0),
  status TEXT NOT NULL DEFAULT 'submitted'
    CHECK (status IN ('submitted', 'pending_approval', 'approved', 'rejected', 'reimbursed')),
  policy_outcome TEXT NOT NULL DEFAULT 'in_policy'
    CHECK (policy_outcome IN ('in_policy', 'soft_warning', 'hard_block')),
  journal_id UUID REFERENCES journals(id),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id),
  FOREIGN KEY (tenant_id, membership_id) REFERENCES memberships(tenant_id, id),
  FOREIGN KEY (tenant_id, entity_id, trip_id) REFERENCES trips(tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id, receipt_id) REFERENCES receipts(tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id, ledger_account_id) REFERENCES ledger_accounts(tenant_id, entity_id, id)
);

CREATE TABLE expense_line_items (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  expense_id UUID NOT NULL,
  category TEXT NOT NULL,
  description TEXT NOT NULL,
  amount NUMERIC(38, 12) NOT NULL CHECK (amount >= 0),
  vat_amount NUMERIC(38, 12) NOT NULL DEFAULT 0 CHECK (vat_amount >= 0),
  reimbursable BOOLEAN NOT NULL DEFAULT true,
  FOREIGN KEY (tenant_id, entity_id, expense_id) REFERENCES expenses(tenant_id, entity_id, id)
);

CREATE TABLE reimbursement_batches (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  rail TEXT NOT NULL CHECK (rail IN ('ach', 'faster_payments', 'sepa')),
  currency CHAR(3) NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
  total_amount NUMERIC(38, 12) NOT NULL CHECK (total_amount > 0),
  status TEXT NOT NULL DEFAULT 'pending'
    CHECK (status IN ('pending', 'processing', 'settled', 'failed')),
  provider_batch_ref TEXT,
  idempotency_key TEXT NOT NULL,
  journal_id UUID REFERENCES journals(id),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, idempotency_key),
  UNIQUE (tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id)
);

CREATE TABLE reimbursement_payouts (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  batch_id UUID NOT NULL,
  expense_id UUID NOT NULL,
  recipient_membership_id UUID NOT NULL,
  amount NUMERIC(38, 12) NOT NULL CHECK (amount > 0),
  status TEXT NOT NULL DEFAULT 'pending'
    CHECK (status IN ('pending', 'processing', 'settled', 'failed')),
  provider_payout_ref TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, expense_id),
  FOREIGN KEY (tenant_id, entity_id, batch_id) REFERENCES reimbursement_batches(tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id, expense_id) REFERENCES expenses(tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, recipient_membership_id) REFERENCES memberships(tenant_id, id)
);

GRANT SELECT, INSERT, UPDATE ON
  receipts,
  expenses,
  expense_line_items,
  reimbursement_batches,
  reimbursement_payouts
TO corp_travel_app;

ALTER TABLE receipts ENABLE ROW LEVEL SECURITY;
ALTER TABLE expenses ENABLE ROW LEVEL SECURITY;
ALTER TABLE expense_line_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE reimbursement_batches ENABLE ROW LEVEL SECURITY;
ALTER TABLE reimbursement_payouts ENABLE ROW LEVEL SECURITY;

ALTER TABLE receipts FORCE ROW LEVEL SECURITY;
ALTER TABLE expenses FORCE ROW LEVEL SECURITY;
ALTER TABLE expense_line_items FORCE ROW LEVEL SECURITY;
ALTER TABLE reimbursement_batches FORCE ROW LEVEL SECURITY;
ALTER TABLE reimbursement_payouts FORCE ROW LEVEL SECURITY;

CREATE POLICY receipts_isolation ON receipts
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY expenses_isolation ON expenses
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY expense_line_items_isolation ON expense_line_items
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY reimbursement_batches_isolation ON reimbursement_batches
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY reimbursement_payouts_isolation ON reimbursement_payouts
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );
