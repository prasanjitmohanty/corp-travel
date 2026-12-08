use std::str::FromStr;

use chrono::{DateTime, Utc};
use corp_travel_domain::{
    AuditEvent, AuditEventId, Delegation, DelegationId, EntityId, LifecycleStatus, Membership,
    MembershipId, NewAuditEvent, Person, PersonId, RoleAssignment, RoleAssignmentId, RoleId,
    RoleScope, TenantId,
};
use serde_json::Value;
use sqlx::{PgPool, Postgres, Row, Transaction};
use thiserror::Error;
use uuid::Uuid;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../apps/api/migrations");

const PII_FIELDS: &[&str] = &[
    "display_name",
    "external_subject",
    "email",
    "phone",
    "phone_number",
    "passport",
    "passport_number",
    "ssn",
    "dob",
    "date_of_birth",
    "legal_name",
    "first_name",
    "last_name",
];

#[derive(Debug, Error)]
pub enum PersistenceError {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("migration error: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("invalid domain data stored in database: {0}")]
    InvalidData(String),
    #[error("record not found")]
    NotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RlsContext {
    pub tenant_id: TenantId,
    pub entity_id: Option<EntityId>,
}

#[derive(Debug, Clone)]
pub struct PrincipalRecord {
    pub person: Person,
    pub membership: Membership,
    pub role_assignments: Vec<RoleAssignment>,
    pub delegations: Vec<Delegation>,
}

/// Runs forward-only Phase 1 migrations using a privileged connection pool.
pub async fn run_migrations(pool: &PgPool) -> Result<(), PersistenceError> {
    MIGRATOR.run(pool).await?;
    Ok(())
}

/// Begins a PostgreSQL transaction under the non-privileged `corp_travel_app` role
/// with `app.current_tenant_id` and `app.current_entity_id` scoped locally to the transaction.
pub async fn begin_scoped_tx(
    pool: &PgPool,
    ctx: RlsContext,
) -> Result<Transaction<'_, Postgres>, PersistenceError> {
    let mut tx = pool.begin().await?;

    sqlx::query("SET LOCAL ROLE corp_travel_app")
        .execute(&mut *tx)
        .await?;

    sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
        .bind(ctx.tenant_id.to_string())
        .execute(&mut *tx)
        .await?;

    let entity_val = ctx.entity_id.map(|id| id.to_string()).unwrap_or_default();
    sqlx::query("SELECT set_config('app.current_entity_id', $1, true)")
        .bind(entity_val)
        .execute(&mut *tx)
        .await?;

    Ok(tx)
}

/// Recursively strips Person PII keys from audit state JSON snapshots so audit records
/// never store copied Person PII.
pub fn redact_audit_state(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let cleaned = map
                .into_iter()
                .filter(|(k, _)| {
                    let lower = k.to_ascii_lowercase();
                    !PII_FIELDS.contains(&lower.as_str())
                })
                .map(|(k, v)| (k, redact_audit_state(v)))
                .collect();
            Value::Object(cleaned)
        }
        Value::Array(items) => Value::Array(items.into_iter().map(redact_audit_state).collect()),
        other => other,
    }
}

/// Appends an immutable, PII-redacted AuditEvent inside an active RLS-scoped transaction.
pub async fn append_audit_event(
    tx: &mut Transaction<'_, Postgres>,
    event: &NewAuditEvent,
) -> Result<AuditEvent, PersistenceError> {
    let id = AuditEventId::new();
    let before_state = event.before_state.clone().map(redact_audit_state);
    let after_state = event.after_state.clone().map(redact_audit_state);

    let row = sqlx::query(
        r#"
        INSERT INTO audit_events (
          id, tenant_id, entity_id, actor_person_id, actor_membership_id,
          action, target_type, target_id, before_state, after_state,
          request_id, correlation_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
        RETURNING occurred_at
        "#,
    )
    .bind(id.as_uuid())
    .bind(event.tenant_id.as_uuid())
    .bind(event.entity_id.map(|id| id.as_uuid()))
    .bind(event.actor_person_id.map(|id| id.as_uuid()))
    .bind(event.actor_membership_id.map(|id| id.as_uuid()))
    .bind(&event.action)
    .bind(&event.target_type)
    .bind(event.target_id)
    .bind(&before_state)
    .bind(&after_state)
    .bind(&event.request_id)
    .bind(&event.correlation_id)
    .fetch_one(&mut **tx)
    .await?;

    let occurred_at: DateTime<Utc> = row.get("occurred_at");

    Ok(AuditEvent {
        id,
        tenant_id: event.tenant_id,
        entity_id: event.entity_id,
        actor_person_id: event.actor_person_id,
        actor_membership_id: event.actor_membership_id,
        action: event.action.clone(),
        target_type: event.target_type.clone(),
        target_id: event.target_id,
        before_state,
        after_state,
        request_id: event.request_id.clone(),
        correlation_id: event.correlation_id.clone(),
        occurred_at,
    })
}

/// Loads the current Person, Membership, Role Assignments, and Delegations inside an
/// RLS-scoped transaction.
pub async fn load_principal_context(
    pool: &PgPool,
    ctx: RlsContext,
    membership_id: MembershipId,
) -> Result<PrincipalRecord, PersistenceError> {
    let mut tx = begin_scoped_tx(pool, ctx).await?;

    let m_row = sqlx::query(
        r#"
        SELECT id, tenant_id, entity_id, person_id, lifecycle_status, created_at, updated_at
        FROM memberships
        WHERE id = $1
        "#,
    )
    .bind(membership_id.as_uuid())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(PersistenceError::NotFound)?;

    let membership = Membership {
        id: MembershipId::from_uuid(m_row.get("id")),
        tenant_id: TenantId::from_uuid(m_row.get("tenant_id")),
        entity_id: m_row
            .get::<Option<Uuid>, _>("entity_id")
            .map(EntityId::from_uuid),
        person_id: PersonId::from_uuid(m_row.get("person_id")),
        lifecycle_status: parse_lifecycle(m_row.get::<String, _>("lifecycle_status"))?,
        created_at: m_row.get("created_at"),
        updated_at: m_row.get("updated_at"),
    };

    let p_row = sqlx::query(
        r#"
        SELECT id, external_subject, display_name, lifecycle_status, created_at, updated_at
        FROM persons
        WHERE id = $1
        "#,
    )
    .bind(membership.person_id.as_uuid())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(PersistenceError::NotFound)?;

    let person = Person {
        id: PersonId::from_uuid(p_row.get("id")),
        external_subject: p_row.get("external_subject"),
        display_name: p_row.get("display_name"),
        lifecycle_status: parse_lifecycle(p_row.get::<String, _>("lifecycle_status"))?,
        created_at: p_row.get("created_at"),
        updated_at: p_row.get("updated_at"),
    };

    let ra_rows = sqlx::query(
        r#"
        SELECT
          ra.id, ra.tenant_id, ra.entity_id, ra.membership_id, ra.role_id,
          r.name AS role_name, r.scope AS role_scope,
          ra.lifecycle_status, ra.created_at, ra.updated_at
        FROM role_assignments ra
        INNER JOIN roles r ON r.id = ra.role_id
        WHERE ra.membership_id = $1
        "#,
    )
    .bind(membership.id.as_uuid())
    .fetch_all(&mut *tx)
    .await?;

    let mut role_assignments = Vec::with_capacity(ra_rows.len());
    for row in ra_rows {
        role_assignments.push(RoleAssignment {
            id: RoleAssignmentId::from_uuid(row.get("id")),
            tenant_id: TenantId::from_uuid(row.get("tenant_id")),
            entity_id: row
                .get::<Option<Uuid>, _>("entity_id")
                .map(EntityId::from_uuid),
            membership_id: MembershipId::from_uuid(row.get("membership_id")),
            role_id: RoleId::from_uuid(row.get("role_id")),
            role_name: row.get("role_name"),
            role_scope: parse_role_scope(row.get::<String, _>("role_scope"))?,
            lifecycle_status: parse_lifecycle(row.get::<String, _>("lifecycle_status"))?,
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        });
    }

    let d_rows = sqlx::query(
        r#"
        SELECT
          id, tenant_id, entity_id, principal_membership_id, delegate_membership_id,
          lifecycle_status, starts_at, ends_at, created_at, updated_at
        FROM delegations
        WHERE delegate_membership_id = $1
        "#,
    )
    .bind(membership.id.as_uuid())
    .fetch_all(&mut *tx)
    .await?;

    let mut delegations = Vec::with_capacity(d_rows.len());
    for row in d_rows {
        delegations.push(Delegation {
            id: DelegationId::from_uuid(row.get("id")),
            tenant_id: TenantId::from_uuid(row.get("tenant_id")),
            entity_id: EntityId::from_uuid(row.get("entity_id")),
            principal_membership_id: MembershipId::from_uuid(row.get("principal_membership_id")),
            delegate_membership_id: MembershipId::from_uuid(row.get("delegate_membership_id")),
            lifecycle_status: parse_lifecycle(row.get::<String, _>("lifecycle_status"))?,
            starts_at: row.get("starts_at"),
            ends_at: row.get("ends_at"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        });
    }

    tx.commit().await?;

    Ok(PrincipalRecord {
        person,
        membership,
        role_assignments,
        delegations,
    })
}

fn parse_lifecycle(raw: String) -> Result<LifecycleStatus, PersistenceError> {
    LifecycleStatus::from_str(&raw).map_err(|err| PersistenceError::InvalidData(err.to_string()))
}

fn parse_role_scope(raw: String) -> Result<RoleScope, PersistenceError> {
    RoleScope::from_str(&raw).map_err(|err| PersistenceError::InvalidData(err.to_string()))
}
