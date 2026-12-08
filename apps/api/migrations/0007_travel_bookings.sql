-- 0007_travel_bookings.sql
-- Trips, flight/hotel bookings, segments, tokenized company payment methods, and unused flight credits.

CREATE TABLE payment_methods (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  provider TEXT NOT NULL,
  vault_token TEXT NOT NULL,
  card_brand TEXT NOT NULL,
  last4 CHAR(4) NOT NULL CHECK (last4 ~ '^[0-9]{4}$'),
  exp_month SMALLINT NOT NULL CHECK (exp_month BETWEEN 1 AND 12),
  exp_year SMALLINT NOT NULL CHECK (exp_year >= 2024),
  lifecycle_status TEXT NOT NULL DEFAULT 'active'
    CHECK (lifecycle_status IN ('active', 'inactive', 'archived', 'anonymized')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id)
);

CREATE TABLE trips (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  traveler_membership_id UUID NOT NULL,
  booked_by_membership_id UUID NOT NULL,
  delegation_id UUID REFERENCES delegations(id),
  title TEXT NOT NULL,
  starts_at TIMESTAMPTZ NOT NULL,
  ends_at TIMESTAMPTZ NOT NULL,
  status TEXT NOT NULL DEFAULT 'planned'
    CHECK (status IN ('planned', 'active', 'completed', 'cancelled')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id) REFERENCES entities(tenant_id, id),
  FOREIGN KEY (tenant_id, traveler_membership_id) REFERENCES memberships(tenant_id, id),
  FOREIGN KEY (tenant_id, booked_by_membership_id) REFERENCES memberships(tenant_id, id)
);

CREATE TABLE bookings (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  trip_id UUID NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('flight', 'hotel')),
  supplier_code TEXT NOT NULL,
  supplier_booking_ref TEXT NOT NULL,
  pnr TEXT,
  status TEXT NOT NULL DEFAULT 'quoted'
    CHECK (status IN ('quoted', 'pending_approval', 'held', 'ticketed', 'modified', 'cancelled', 'refunded')),
  currency CHAR(3) NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
  total_amount NUMERIC(38, 12) NOT NULL CHECK (total_amount >= 0),
  payment_method_id UUID,
  policy_snapshot JSONB NOT NULL DEFAULT '{}'::jsonb,
  journal_id UUID REFERENCES journals(id),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id, trip_id) REFERENCES trips(tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id, payment_method_id) REFERENCES payment_methods(tenant_id, entity_id, id)
);

CREATE TABLE booking_segments (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  booking_id UUID NOT NULL,
  segment_index INT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('flight_leg', 'hotel_stay')),
  carrier_or_property TEXT NOT NULL,
  flight_number TEXT,
  origin_code TEXT,
  destination_code TEXT,
  city_name TEXT,
  country_code CHAR(2),
  cabin_class TEXT,
  starts_at TIMESTAMPTZ NOT NULL,
  ends_at TIMESTAMPTZ NOT NULL,
  metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
  FOREIGN KEY (tenant_id, entity_id, booking_id) REFERENCES bookings(tenant_id, entity_id, id)
);

CREATE TABLE unused_flight_credits (
  id UUID PRIMARY KEY,
  tenant_id UUID NOT NULL REFERENCES tenants(id),
  entity_id UUID NOT NULL,
  traveler_person_id UUID NOT NULL REFERENCES persons(id),
  source_booking_id UUID NOT NULL,
  redeemed_booking_id UUID,
  carrier_code TEXT NOT NULL,
  voucher_reference TEXT NOT NULL,
  currency CHAR(3) NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
  amount NUMERIC(38, 12) NOT NULL CHECK (amount > 0),
  expires_at TIMESTAMPTZ NOT NULL,
  status TEXT NOT NULL DEFAULT 'available'
    CHECK (status IN ('available', 'redeemed', 'expired')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  FOREIGN KEY (tenant_id, entity_id, source_booking_id) REFERENCES bookings(tenant_id, entity_id, id),
  FOREIGN KEY (tenant_id, entity_id, redeemed_booking_id) REFERENCES bookings(tenant_id, entity_id, id)
);

GRANT SELECT, INSERT, UPDATE ON
  payment_methods,
  trips,
  bookings,
  booking_segments,
  unused_flight_credits
TO corp_travel_app;

ALTER TABLE payment_methods ENABLE ROW LEVEL SECURITY;
ALTER TABLE trips ENABLE ROW LEVEL SECURITY;
ALTER TABLE bookings ENABLE ROW LEVEL SECURITY;
ALTER TABLE booking_segments ENABLE ROW LEVEL SECURITY;
ALTER TABLE unused_flight_credits ENABLE ROW LEVEL SECURITY;

ALTER TABLE payment_methods FORCE ROW LEVEL SECURITY;
ALTER TABLE trips FORCE ROW LEVEL SECURITY;
ALTER TABLE bookings FORCE ROW LEVEL SECURITY;
ALTER TABLE booking_segments FORCE ROW LEVEL SECURITY;
ALTER TABLE unused_flight_credits FORCE ROW LEVEL SECURITY;

CREATE POLICY payment_methods_isolation ON payment_methods
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY trips_isolation ON trips
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY bookings_isolation ON bookings
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY booking_segments_isolation ON booking_segments
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );

CREATE POLICY unused_flight_credits_isolation ON unused_flight_credits
  FOR ALL TO corp_travel_app
  USING (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  )
  WITH CHECK (
    tenant_id = app_current_tenant_id()
    AND (app_current_entity_id() IS NULL OR entity_id = app_current_entity_id())
  );
