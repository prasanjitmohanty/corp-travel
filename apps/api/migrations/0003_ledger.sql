-- 0003_ledger.sql
-- Entity-owned Ledger Accounts, Journals, and immutable double-entry Ledger Entries.

CREATE TABLE ledger_accounts (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  code TEXT NOT NULL,
  name TEXT NOT NULL,
  lifecycle_status TEXT NOT NULL DEFAULT 'active'
    CHECK (lifecycle_status IN ('active', 'inactive', 'archived', 'anonymized')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (entity_id, code),
  UNIQUE (tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id)
);

CREATE TABLE journals (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  functional_currency CHAR(3) NOT NULL CHECK (functional_currency ~ '^[A-Z]{3}$'),
  source_type TEXT NOT NULL,
  source_id UUID NOT NULL,
  status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'posted')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  posted_at TIMESTAMPTZ,
  UNIQUE (tenant_id, source_type, source_id),
  UNIQUE (tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id)
);

CREATE TABLE ledger_entries (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  journal_id UUID NOT NULL,
  ledger_account_id UUID NOT NULL,
  direction TEXT NOT NULL CHECK (direction IN ('debit', 'credit')),
  original_currency CHAR(3) NOT NULL CHECK (original_currency ~ '^[A-Z]{3}$'),
  original_amount NUMERIC(38, 12) NOT NULL CHECK (original_amount >= 0),
  functional_amount NUMERIC(38, 12) NOT NULL CHECK (functional_amount >= 0),
  exchange_rate NUMERIC(38, 12) NOT NULL CHECK (exchange_rate > 0),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  FOREIGN KEY (tenant_id, entity_id, journal_id) REFERENCES journals(tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id, ledger_account_id) REFERENCES ledger_accounts(tenant_id, entity_id, id)
);

CREATE INDEX ledger_entries_journal_idx
  ON ledger_entries (journal_id);
CREATE INDEX ledger_entries_account_idx
  ON ledger_entries (tenant_id, entity_id, ledger_account_id);

-- Enforce immutability of posted journals.
CREATE FUNCTION reject_posted_journal_mutation() RETURNS TRIGGER AS $$
BEGIN
  IF OLD.status = 'posted' THEN
    RAISE EXCEPTION 'posted journal % is immutable', OLD.id
      USING ERRCODE = 'check_violation';
  END IF;
  IF TG_OP = 'DELETE' THEN
    RETURN OLD;
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER journals_reject_posted_mutation
  BEFORE UPDATE OR DELETE ON journals
  FOR EACH ROW
  EXECUTE FUNCTION reject_posted_journal_mutation();

-- Enforce balanced debits and credits in functional currency when posting a journal.
CREATE FUNCTION enforce_balanced_journal_on_post() RETURNS TRIGGER AS $$
DECLARE
  v_entry_count BIGINT;
  v_debit_total NUMERIC(38, 12);
  v_credit_total NUMERIC(38, 12);
BEGIN
  IF NEW.status = 'posted' THEN
    IF TG_OP = 'INSERT' THEN
      RAISE EXCEPTION 'journal % must be created as draft before posting', NEW.id
        USING ERRCODE = 'check_violation';
    END IF;

    SELECT
      COUNT(*),
      COALESCE(SUM(CASE WHEN direction = 'debit' THEN functional_amount ELSE 0 END), 0),
      COALESCE(SUM(CASE WHEN direction = 'credit' THEN functional_amount ELSE 0 END), 0)
    INTO v_entry_count, v_debit_total, v_credit_total
    FROM ledger_entries
    WHERE journal_id = NEW.id;

    IF v_entry_count < 2 THEN
      RAISE EXCEPTION 'journal % requires at least two ledger entries to post', NEW.id
        USING ERRCODE = 'check_violation';
    END IF;

    IF v_debit_total <= 0 OR v_debit_total <> v_credit_total THEN
      RAISE EXCEPTION 'journal % is unbalanced: debits=% credits=%', NEW.id, v_debit_total, v_credit_total
        USING ERRCODE = 'check_violation';
    END IF;

    NEW.posted_at := COALESCE(NEW.posted_at, now());
  END IF;

  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER journals_enforce_balanced_post
  BEFORE INSERT OR UPDATE ON journals
  FOR EACH ROW
  EXECUTE FUNCTION enforce_balanced_journal_on_post();

-- Enforce immutability of ledger entries and prohibit adding entries to a posted journal.
CREATE FUNCTION reject_ledger_entry_mutation() RETURNS TRIGGER AS $$
BEGIN
  RAISE EXCEPTION 'ledger_entries are immutable and cannot be %d', lower(TG_OP)
    USING ERRCODE = 'check_violation';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER ledger_entries_immutable
  BEFORE UPDATE OR DELETE ON ledger_entries
  FOR EACH ROW
  EXECUTE FUNCTION reject_ledger_entry_mutation();

CREATE FUNCTION reject_entry_for_posted_journal() RETURNS TRIGGER AS $$
DECLARE
  v_status TEXT;
BEGIN
  SELECT status INTO v_status FROM journals WHERE id = NEW.journal_id;
  IF v_status = 'posted' THEN
    RAISE EXCEPTION 'cannot add ledger entry to posted journal %', NEW.journal_id
      USING ERRCODE = 'check_violation';
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER ledger_entries_reject_posted_journal
  BEFORE INSERT ON ledger_entries
  FOR EACH ROW
  EXECUTE FUNCTION reject_entry_for_posted_journal();
