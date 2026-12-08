use chrono::{DateTime, Duration, Utc};
use corp_travel_authz::{AuthzError, authorize_delegation};
use corp_travel_domain::{
    CurrencyCode, Delegation, EntityId, Membership, NewAuditEvent, PersonId, TenantId,
};
use corp_travel_persistence::{PersistenceError, RlsContext, append_audit_event, begin_scoped_tx};
use corp_travel_policy::{
    PolicyEvaluation, PolicyOutcome, PolicyRules, TravelPolicyInput, evaluate_travel_policy,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgPool, Row};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum TravelError {
    #[error("persistence error: {0}")]
    Persistence(#[from] PersistenceError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("authorization error: {0}")]
    Authz(#[from] AuthzError),
    #[error("booking blocked by travel policy: {0:?}")]
    PolicyHardBlock(Vec<String>),
    #[error("supplier error: {0}")]
    Supplier(String),
    #[error("payment authorization failed: {0}")]
    Payment(String),
    #[error("booking not found")]
    NotFound,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlightSearchQuery {
    pub origin: String,
    pub destination: String,
    pub departure_at: DateTime<Utc>,
    pub cabin_class: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlightOffer {
    pub offer_id: String,
    pub supplier_code: String,
    pub carrier_code: String,
    pub flight_number: String,
    pub origin: String,
    pub destination: String,
    pub departure_at: DateTime<Utc>,
    pub arrival_at: DateTime<Utc>,
    pub cabin_class: String,
    pub currency: String,
    pub total_amount: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlightTicketResult {
    pub supplier_booking_ref: String,
    pub pnr: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlightCancelResult {
    pub refunded_amount: Decimal,
    pub unused_credit_amount: Decimal,
    pub voucher_reference: Option<String>,
    pub credit_expires_at: Option<DateTime<Utc>>,
}

pub trait FlightSupplier: Send + Sync {
    fn search_flights(&self, query: &FlightSearchQuery) -> Result<Vec<FlightOffer>, TravelError>;
    fn ticket_offer(&self, offer: &FlightOffer) -> Result<FlightTicketResult, TravelError>;
    fn cancel_booking(
        &self,
        supplier_booking_ref: &str,
        total_amount: Decimal,
    ) -> Result<FlightCancelResult, TravelError>;
}

/// Deterministic NDC flight aggregator fake (models Duffel-style offers, PNRs, and airline vouchers).
pub struct DuffelFakeSupplier;

impl FlightSupplier for DuffelFakeSupplier {
    fn search_flights(&self, query: &FlightSearchQuery) -> Result<Vec<FlightOffer>, TravelError> {
        let base_dep = query.departure_at;
        Ok(vec![
            FlightOffer {
                offer_id: format!("off_duffel_{}_{}_1", query.origin, query.destination),
                supplier_code: "duffel_ndc".into(),
                carrier_code: "BA".into(),
                flight_number: "BA178".into(),
                origin: query.origin.clone(),
                destination: query.destination.clone(),
                departure_at: base_dep,
                arrival_at: base_dep + Duration::hours(7),
                cabin_class: query.cabin_class.clone(),
                currency: "USD".into(),
                total_amount: Decimal::new(42000, 2),
            },
            FlightOffer {
                offer_id: format!("off_duffel_{}_{}_2", query.origin, query.destination),
                supplier_code: "duffel_ndc".into(),
                carrier_code: "VS".into(),
                flight_number: "VS004".into(),
                origin: query.origin.clone(),
                destination: query.destination.clone(),
                departure_at: base_dep + Duration::hours(2),
                arrival_at: base_dep + Duration::hours(9),
                cabin_class: query.cabin_class.clone(),
                currency: "USD".into(),
                total_amount: Decimal::new(48000, 2),
            },
            FlightOffer {
                offer_id: format!("off_duffel_{}_{}_3", query.origin, query.destination),
                supplier_code: "duffel_ndc".into(),
                carrier_code: "AA".into(),
                flight_number: "AA100".into(),
                origin: query.origin.clone(),
                destination: query.destination.clone(),
                departure_at: base_dep + Duration::hours(4),
                arrival_at: base_dep + Duration::hours(11),
                cabin_class: query.cabin_class.clone(),
                currency: "USD".into(),
                total_amount: Decimal::new(62000, 2),
            },
        ])
    }

    fn ticket_offer(&self, offer: &FlightOffer) -> Result<FlightTicketResult, TravelError> {
        Ok(FlightTicketResult {
            supplier_booking_ref: format!("ord_{}", Uuid::now_v7().simple()),
            pnr: format!("{}7X9K", offer.carrier_code),
        })
    }

    fn cancel_booking(
        &self,
        supplier_booking_ref: &str,
        total_amount: Decimal,
    ) -> Result<FlightCancelResult, TravelError> {
        Ok(FlightCancelResult {
            refunded_amount: Decimal::ZERO,
            unused_credit_amount: total_amount,
            voucher_reference: Some(format!(
                "VCH-{}",
                &supplier_booking_ref[..8.min(supplier_booking_ref.len())]
            )),
            credit_expires_at: Some(Utc::now() + Duration::days(365)),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotelSearchQuery {
    pub city: String,
    pub country_code: String,
    pub check_in: DateTime<Utc>,
    pub check_out: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotelOffer {
    pub offer_id: String,
    pub supplier_code: String,
    pub property_name: String,
    pub city: String,
    pub country_code: String,
    pub nightly_rate: Decimal,
    pub total_amount: Decimal,
    pub currency: String,
    pub corporate_rate: bool,
    pub free_cancellation: bool,
}

pub trait HotelSupplier: Send + Sync {
    fn search_hotels(&self, query: &HotelSearchQuery) -> Result<Vec<HotelOffer>, TravelError>;
}

pub struct HotelAggregatorFakeSupplier;

impl HotelSupplier for HotelAggregatorFakeSupplier {
    fn search_hotels(&self, query: &HotelSearchQuery) -> Result<Vec<HotelOffer>, TravelError> {
        let nights = (query.check_out - query.check_in).num_days().max(1);
        let rate = Decimal::new(21500, 2);
        Ok(vec![HotelOffer {
            offer_id: format!("htl_expedia_{}_1", query.city.to_lowercase()),
            supplier_code: "expedia_rapid".into(),
            property_name: format!("The Meridian {}", query.city),
            city: query.city.clone(),
            country_code: query.country_code.clone(),
            nightly_rate: rate,
            total_amount: rate * Decimal::from(nights),
            currency: "USD".into(),
            corporate_rate: true,
            free_cancellation: true,
        }])
    }
}

pub trait PaymentVault: Send + Sync {
    fn authorize_token(
        &self,
        vault_token: &str,
        amount: Decimal,
        currency: &CurrencyCode,
    ) -> Result<String, TravelError>;
}

pub struct FakePaymentVault;

impl PaymentVault for FakePaymentVault {
    fn authorize_token(
        &self,
        vault_token: &str,
        amount: Decimal,
        _currency: &CurrencyCode,
    ) -> Result<String, TravelError> {
        if !vault_token.starts_with("tok_") {
            return Err(TravelError::Payment(
                "only hosted vault tokens (tok_*) are permitted; raw PAN/CVV forbidden".into(),
            ));
        }
        if amount <= Decimal::ZERO {
            return Err(TravelError::Payment("amount must be positive".into()));
        }
        Ok(format!("auth_{}", Uuid::now_v7().simple()))
    }
}

#[derive(Debug, Clone)]
pub struct CheckoutFlightCommand {
    pub tenant_id: TenantId,
    pub entity_id: EntityId,
    pub traveler_membership: Membership,
    pub actor_membership: Membership,
    pub delegation: Option<Delegation>,
    pub trip_title: String,
    pub offer: FlightOffer,
    pub market_offer_prices: Vec<Decimal>,
    pub advance_booking_days: u32,
    pub policy_rules: PolicyRules,
    pub payment_method_id: Uuid,
    pub payment_vault_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookedFlightResult {
    pub trip_id: Uuid,
    pub booking_id: Uuid,
    pub pnr: String,
    pub supplier_booking_ref: String,
    pub policy_evaluation: PolicyEvaluation,
}

/// Checks Delegation (if acting on behalf of another Person), evaluates Policy,
/// authorizes tokenized company payment method, tickets via FlightSupplier, persists
/// Trip/Booking/Segment, and appends PII-free AuditEvent + OutboxEvent under RLS.
pub async fn checkout_flight_booking(
    pool: &PgPool,
    supplier: &dyn FlightSupplier,
    vault: &dyn PaymentVault,
    cmd: &CheckoutFlightCommand,
) -> Result<BookedFlightResult, TravelError> {
    let now = Utc::now();

    let delegation_id = if cmd.actor_membership.id != cmd.traveler_membership.id {
        let delegation = cmd
            .delegation
            .as_ref()
            .ok_or(AuthzError::DelegationNotEffective)?;
        authorize_delegation(
            delegation,
            &cmd.actor_membership,
            &cmd.traveler_membership,
            cmd.tenant_id,
            cmd.entity_id,
            now,
        )?;
        Some(delegation.id)
    } else {
        None
    };

    let duration_hours = (cmd.offer.arrival_at - cmd.offer.departure_at)
        .num_hours()
        .max(1) as u32;
    let evaluation = evaluate_travel_policy(
        &cmd.policy_rules,
        &TravelPolicyInput {
            amount: cmd.offer.total_amount,
            market_offer_prices: cmd.market_offer_prices.clone(),
            advance_booking_days: cmd.advance_booking_days,
            cabin_class: Some(cmd.offer.cabin_class.clone()),
            flight_duration_hours: Some(duration_hours),
            hotel_nightly_rate: None,
            supplier_code: cmd.offer.supplier_code.clone(),
        },
    );

    if evaluation.outcome == PolicyOutcome::HardBlock {
        return Err(TravelError::PolicyHardBlock(evaluation.violations));
    }

    let currency =
        CurrencyCode::new(&cmd.offer.currency).map_err(|e| TravelError::Supplier(e.to_string()))?;
    let _auth_ref =
        vault.authorize_token(&cmd.payment_vault_token, cmd.offer.total_amount, &currency)?;
    let ticket = supplier.ticket_offer(&cmd.offer)?;

    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id: cmd.tenant_id,
            entity_id: Some(cmd.entity_id),
        },
    )
    .await?;

    let trip_id = Uuid::now_v7();
    let booking_id = Uuid::now_v7();

    sqlx::query(
        r#"
        INSERT INTO trips (
          id, tenant_id, entity_id, traveler_membership_id, booked_by_membership_id,
          delegation_id, title, starts_at, ends_at, status
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'planned')
        "#,
    )
    .bind(trip_id)
    .bind(cmd.tenant_id.as_uuid())
    .bind(cmd.entity_id.as_uuid())
    .bind(cmd.traveler_membership.id.as_uuid())
    .bind(cmd.actor_membership.id.as_uuid())
    .bind(delegation_id.map(|d| d.as_uuid()))
    .bind(&cmd.trip_title)
    .bind(cmd.offer.departure_at)
    .bind(cmd.offer.arrival_at)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO bookings (
          id, tenant_id, entity_id, trip_id, kind, supplier_code, supplier_booking_ref,
          pnr, status, currency, total_amount, payment_method_id, policy_snapshot
        )
        VALUES ($1, $2, $3, $4, 'flight', $5, $6, $7, 'ticketed', $8, $9, $10, $11)
        "#,
    )
    .bind(booking_id)
    .bind(cmd.tenant_id.as_uuid())
    .bind(cmd.entity_id.as_uuid())
    .bind(trip_id)
    .bind(&cmd.offer.supplier_code)
    .bind(&ticket.supplier_booking_ref)
    .bind(&ticket.pnr)
    .bind(&cmd.offer.currency)
    .bind(cmd.offer.total_amount)
    .bind(cmd.payment_method_id)
    .bind(serde_json::to_value(&evaluation).unwrap_or_else(|_| json!({})))
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO booking_segments (
          id, tenant_id, entity_id, booking_id, segment_index, kind,
          carrier_or_property, flight_number, origin_code, destination_code,
          cabin_class, starts_at, ends_at
        )
        VALUES ($1, $2, $3, $4, 0, 'flight_leg', $5, $6, $7, $8, $9, $10, $11)
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(cmd.tenant_id.as_uuid())
    .bind(cmd.entity_id.as_uuid())
    .bind(booking_id)
    .bind(&cmd.offer.carrier_code)
    .bind(&cmd.offer.flight_number)
    .bind(&cmd.offer.origin)
    .bind(&cmd.offer.destination)
    .bind(&cmd.offer.cabin_class)
    .bind(cmd.offer.departure_at)
    .bind(cmd.offer.arrival_at)
    .execute(&mut *tx)
    .await?;

    append_audit_event(
        &mut tx,
        &NewAuditEvent {
            tenant_id: cmd.tenant_id,
            entity_id: Some(cmd.entity_id),
            actor_person_id: Some(cmd.actor_membership.person_id),
            actor_membership_id: Some(cmd.actor_membership.id),
            action: "travel.booking.ticketed".into(),
            target_type: "booking".into(),
            target_id: booking_id,
            before_state: None,
            after_state: Some(json!({
                "trip_id": trip_id,
                "traveler_membership_id": cmd.traveler_membership.id.as_uuid(),
                "delegation_id": delegation_id.map(|d| d.as_uuid()),
                "pnr": ticket.pnr,
                "policy_outcome": evaluation.outcome.as_str()
            })),
            request_id: None,
            correlation_id: None,
        },
    )
    .await?;

    sqlx::query(
        r#"
        INSERT INTO outbox_events (id, tenant_id, entity_id, topic, event_type, payload)
        VALUES ($1, $2, $3, 'travel.events', 'booking.ticketed', $4)
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(cmd.tenant_id.as_uuid())
    .bind(cmd.entity_id.as_uuid())
    .bind(json!({
        "booking_id": booking_id,
        "trip_id": trip_id,
        "total_amount": cmd.offer.total_amount.to_string(),
        "currency": cmd.offer.currency
    }))
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(BookedFlightResult {
        trip_id,
        booking_id,
        pnr: ticket.pnr,
        supplier_booking_ref: ticket.supplier_booking_ref,
        policy_evaluation: evaluation,
    })
}

/// Cancels a flight booking and automatically captures any resulting unused airline credit.
pub async fn cancel_flight_booking(
    pool: &PgPool,
    supplier: &dyn FlightSupplier,
    tenant_id: TenantId,
    entity_id: EntityId,
    booking_id: Uuid,
    traveler_person_id: PersonId,
) -> Result<Option<Uuid>, TravelError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await?;

    let row = sqlx::query(
        r#"
        SELECT b.supplier_booking_ref, b.currency, b.total_amount, s.carrier_or_property
        FROM bookings b
        LEFT JOIN booking_segments s ON s.booking_id = b.id AND s.segment_index = 0
        WHERE b.id = $1
        "#,
    )
    .bind(booking_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(TravelError::NotFound)?;

    let supplier_ref: String = row.get("supplier_booking_ref");
    let currency: String = row.get::<String, _>("currency").trim().to_owned();
    let total_amount: Decimal = row.get("total_amount");
    let carrier: String = row
        .get::<Option<String>, _>("carrier_or_property")
        .unwrap_or_else(|| "XX".into());

    let cancel_res = supplier.cancel_booking(&supplier_ref, total_amount)?;

    sqlx::query("UPDATE bookings SET status = 'cancelled', updated_at = now() WHERE id = $1")
        .bind(booking_id)
        .execute(&mut *tx)
        .await?;

    let mut credit_id = None;
    if cancel_res.unused_credit_amount > Decimal::ZERO
        && let (Some(voucher), Some(expires_at)) =
            (cancel_res.voucher_reference, cancel_res.credit_expires_at)
    {
        let cid = Uuid::now_v7();
        sqlx::query(
            r#"
            INSERT INTO unused_flight_credits (
              id, tenant_id, entity_id, traveler_person_id, source_booking_id,
              carrier_code, voucher_reference, currency, amount, expires_at, status
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'available')
            "#,
        )
        .bind(cid)
        .bind(tenant_id.as_uuid())
        .bind(entity_id.as_uuid())
        .bind(traveler_person_id.as_uuid())
        .bind(booking_id)
        .bind(&carrier)
        .bind(&voucher)
        .bind(&currency)
        .bind(cancel_res.unused_credit_amount)
        .bind(expires_at)
        .execute(&mut *tx)
        .await?;
        credit_id = Some(cid);
    }

    tx.commit().await?;
    Ok(credit_id)
}
