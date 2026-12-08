use chrono::{DateTime, Utc};
use corp_travel_domain::{EntityId, MembershipId, TenantId};
use corp_travel_persistence::{PersistenceError, RlsContext, begin_scoped_tx};
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Row};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum SupportError {
    #[error("persistence error: {0}")]
    Persistence(#[from] PersistenceError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("support ticket not found")]
    NotFound,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupportTicketRecord {
    pub id: Uuid,
    pub tenant_id: TenantId,
    pub entity_id: EntityId,
    pub status: String,
    pub priority: String,
    pub subject: String,
    pub tmc_reference: Option<String>,
}

#[allow(clippy::too_many_arguments)]
pub async fn create_support_ticket(
    pool: &PgPool,
    tenant_id: TenantId,
    entity_id: EntityId,
    requester_membership_id: MembershipId,
    booking_id: Option<Uuid>,
    priority: &str,
    subject: &str,
    initial_message: &str,
) -> Result<SupportTicketRecord, SupportError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await?;

    let id = Uuid::now_v7();
    sqlx::query(
        r#"
        INSERT INTO support_tickets (id, tenant_id, entity_id, requester_membership_id, booking_id, priority, status, subject)
        VALUES ($1, $2, $3, $4, $5, $6, 'open', $7)
        "#,
    )
    .bind(id)
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(requester_membership_id.as_uuid())
    .bind(booking_id)
    .bind(priority)
    .bind(subject)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO support_messages (id, tenant_id, entity_id, ticket_id, sender_kind, body)
        VALUES ($1, $2, $3, $4, 'traveler', $5)
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(id)
    .bind(initial_message)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(SupportTicketRecord {
        id,
        tenant_id,
        entity_id,
        status: "open".into(),
        priority: priority.to_owned(),
        subject: subject.to_owned(),
        tmc_reference: None,
    })
}

/// Escalates a support ticket to the 24/7 partner TMC fallback desk.
pub async fn escalate_ticket_to_tmc(
    pool: &PgPool,
    tenant_id: TenantId,
    entity_id: EntityId,
    ticket_id: Uuid,
) -> Result<String, SupportError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await?;

    let tmc_ref = format!("TMC-{}", &ticket_id.simple().to_string()[..8]);
    let res = sqlx::query(
        "UPDATE support_tickets SET status = 'escalated_tmc', tmc_reference = $1, updated_at = now() WHERE id = $2",
    )
    .bind(&tmc_ref)
    .bind(ticket_id)
    .execute(&mut *tx)
    .await?;

    if res.rows_affected() == 0 {
        return Err(SupportError::NotFound);
    }

    tx.commit().await?;
    Ok(tmc_ref)
}

pub async fn record_flight_disruption(
    pool: &PgPool,
    tenant_id: TenantId,
    entity_id: EntityId,
    booking_id: Uuid,
    disruption_type: &str,
    summary: &str,
) -> Result<Uuid, SupportError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await?;

    let id = Uuid::now_v7();
    sqlx::query(
        r#"
        INSERT INTO disruption_events (id, tenant_id, entity_id, booking_id, disruption_type, summary)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(id)
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(booking_id)
    .bind(disruption_type)
    .bind(summary)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(id)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TravelerLocationPin {
    pub trip_id: Uuid,
    pub traveler_membership_id: MembershipId,
    pub destination_code: Option<String>,
    pub city_name: Option<String>,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
}

/// Derives active and upcoming traveler locations for the Entity Duty of Care map under RLS.
pub async fn load_duty_of_care_map(
    pool: &PgPool,
    tenant_id: TenantId,
    entity_id: EntityId,
) -> Result<Vec<TravelerLocationPin>, SupportError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await?;

    let rows = sqlx::query(
        r#"
        SELECT t.id AS trip_id, t.traveler_membership_id, s.destination_code, s.city_name, s.starts_at, s.ends_at
        FROM booking_segments s
        INNER JOIN bookings b ON b.id = s.booking_id
        INNER JOIN trips t ON t.id = b.trip_id
        WHERE b.status IN ('ticketed', 'modified')
        ORDER BY s.starts_at ASC
        "#,
    )
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(rows
        .into_iter()
        .map(|row| TravelerLocationPin {
            trip_id: row.get("trip_id"),
            traveler_membership_id: MembershipId::from_uuid(row.get("traveler_membership_id")),
            destination_code: row.get("destination_code"),
            city_name: row.get("city_name"),
            starts_at: row.get("starts_at"),
            ends_at: row.get("ends_at"),
        })
        .collect())
}

pub async fn record_traveler_checkin(
    pool: &PgPool,
    tenant_id: TenantId,
    entity_id: EntityId,
    traveler_membership_id: MembershipId,
    status: &str,
    note: Option<&str>,
) -> Result<Uuid, SupportError> {
    let mut tx = begin_scoped_tx(
        pool,
        RlsContext {
            tenant_id,
            entity_id: Some(entity_id),
        },
    )
    .await?;

    let id = Uuid::now_v7();
    sqlx::query(
        r#"
        INSERT INTO traveler_checkins (id, tenant_id, entity_id, traveler_membership_id, status, note)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(id)
    .bind(tenant_id.as_uuid())
    .bind(entity_id.as_uuid())
    .bind(traveler_membership_id.as_uuid())
    .bind(status)
    .bind(note)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(id)
}
