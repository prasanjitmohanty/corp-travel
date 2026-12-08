use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

macro_rules! define_id {
    ($name:ident) => {
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            pub fn new() -> Self {
                Self(Uuid::now_v7())
            }

            pub fn from_uuid(id: Uuid) -> Self {
                Self(id)
            }

            pub fn as_uuid(&self) -> Uuid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl FromStr for $name {
            type Err = uuid::Error;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Uuid::parse_str(s).map(Self)
            }
        }

        impl From<Uuid> for $name {
            fn from(value: Uuid) -> Self {
                Self(value)
            }
        }

        impl From<$name> for Uuid {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}

define_id!(TenantId);
define_id!(EntityId);
define_id!(PersonId);
define_id!(MembershipId);
define_id!(RoleId);
define_id!(RoleAssignmentId);
define_id!(DelegationId);
define_id!(LedgerAccountId);
define_id!(JournalId);
define_id!(LedgerEntryId);
define_id!(IdempotencyRecordId);
define_id!(AuditEventId);

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DomainError {
    #[error("invalid currency code: {0}")]
    InvalidCurrencyCode(String),
    #[error("invalid lifecycle status: {0}")]
    InvalidLifecycleStatus(String),
    #[error("invalid role scope: {0}")]
    InvalidRoleScope(String),
    #[error("invalid journal status: {0}")]
    InvalidJournalStatus(String),
    #[error("invalid ledger entry direction: {0}")]
    InvalidEntryDirection(String),
    #[error("invalid amount: {0}")]
    InvalidAmount(String),
    #[error("invalid delegation window")]
    InvalidDelegationWindow,
    #[error("journal is unbalanced: debits={debits}, credits={credits}")]
    UnbalancedJournal { debits: Decimal, credits: Decimal },
    #[error("journal must contain at least two entries")]
    InsufficientJournalEntries,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CurrencyCode(String);

impl CurrencyCode {
    pub fn new(code: impl Into<String>) -> Result<Self, DomainError> {
        let code = code.into();
        if code.len() != 3 || !code.chars().all(|c| c.is_ascii_uppercase()) {
            return Err(DomainError::InvalidCurrencyCode(code));
        }
        Ok(Self(code))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CurrencyCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleStatus {
    Active,
    Inactive,
    Archived,
    Anonymized,
}

impl LifecycleStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Inactive => "inactive",
            Self::Archived => "archived",
            Self::Anonymized => "anonymized",
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self, Self::Active)
    }
}

impl FromStr for LifecycleStatus {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "active" => Ok(Self::Active),
            "inactive" => Ok(Self::Inactive),
            "archived" => Ok(Self::Archived),
            "anonymized" => Ok(Self::Anonymized),
            other => Err(DomainError::InvalidLifecycleStatus(other.to_owned())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleScope {
    Tenant,
    Entity,
}

impl RoleScope {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Tenant => "tenant",
            Self::Entity => "entity",
        }
    }
}

impl FromStr for RoleScope {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "tenant" => Ok(Self::Tenant),
            "entity" => Ok(Self::Entity),
            other => Err(DomainError::InvalidRoleScope(other.to_owned())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    TravelBookSelf,
    TravelBookDelegate,
    TravelManagePolicy,
    TravelViewDutyOfCare,
    ExpenseSubmit,
    ExpenseApprove,
    FinanceViewLedger,
    FinancePostJournal,
    FinanceManageErp,
    TenantManageDirectory,
    TenantManageEntities,
    TenantManageRoles,
    AuditView,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tenant {
    pub id: TenantId,
    pub name: String,
    pub lifecycle_status: LifecycleStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entity {
    pub id: EntityId,
    pub tenant_id: TenantId,
    pub name: String,
    pub base_currency: CurrencyCode,
    pub lifecycle_status: LifecycleStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: PersonId,
    pub external_subject: Option<String>,
    pub display_name: Option<String>,
    pub lifecycle_status: LifecycleStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Membership {
    pub id: MembershipId,
    pub tenant_id: TenantId,
    pub entity_id: Option<EntityId>,
    pub person_id: PersonId,
    pub lifecycle_status: LifecycleStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Role {
    pub id: RoleId,
    pub scope: RoleScope,
    pub name: String,
    pub lifecycle_status: LifecycleStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleAssignment {
    pub id: RoleAssignmentId,
    pub tenant_id: TenantId,
    pub entity_id: Option<EntityId>,
    pub membership_id: MembershipId,
    pub role_id: RoleId,
    pub role_name: String,
    pub role_scope: RoleScope,
    pub lifecycle_status: LifecycleStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delegation {
    pub id: DelegationId,
    pub tenant_id: TenantId,
    pub entity_id: EntityId,
    pub principal_membership_id: MembershipId,
    pub delegate_membership_id: MembershipId,
    pub lifecycle_status: LifecycleStatus,
    pub starts_at: DateTime<Utc>,
    pub ends_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Delegation {
    pub fn is_effective_at(&self, at: DateTime<Utc>) -> bool {
        if !self.lifecycle_status.is_active() {
            return false;
        }
        if at < self.starts_at {
            return false;
        }
        match self.ends_at {
            Some(ends_at) => at < ends_at,
            None => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JournalStatus {
    Draft,
    Posted,
}

impl JournalStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Posted => "posted",
        }
    }
}

impl FromStr for JournalStatus {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "draft" => Ok(Self::Draft),
            "posted" => Ok(Self::Posted),
            other => Err(DomainError::InvalidJournalStatus(other.to_owned())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryDirection {
    Debit,
    Credit,
}

impl EntryDirection {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Debit => "debit",
            Self::Credit => "credit",
        }
    }
}

impl FromStr for EntryDirection {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "debit" => Ok(Self::Debit),
            "credit" => Ok(Self::Credit),
            other => Err(DomainError::InvalidEntryDirection(other.to_owned())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerAccount {
    pub id: LedgerAccountId,
    pub tenant_id: TenantId,
    pub entity_id: EntityId,
    pub code: String,
    pub name: String,
    pub lifecycle_status: LifecycleStatus,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Journal {
    pub id: JournalId,
    pub tenant_id: TenantId,
    pub entity_id: EntityId,
    pub functional_currency: CurrencyCode,
    pub source_type: String,
    pub source_id: Uuid,
    pub status: JournalStatus,
    pub created_at: DateTime<Utc>,
    pub posted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub id: LedgerEntryId,
    pub tenant_id: TenantId,
    pub entity_id: EntityId,
    pub journal_id: JournalId,
    pub ledger_account_id: LedgerAccountId,
    pub direction: EntryDirection,
    pub original_currency: CurrencyCode,
    pub original_amount: Decimal,
    pub functional_amount: Decimal,
    pub exchange_rate: Decimal,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewLedgerEntry {
    pub ledger_account_id: LedgerAccountId,
    pub direction: EntryDirection,
    pub original_currency: CurrencyCode,
    pub original_amount: Decimal,
    pub functional_amount: Decimal,
    pub exchange_rate: Decimal,
}

impl NewLedgerEntry {
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.original_amount < Decimal::ZERO {
            return Err(DomainError::InvalidAmount(
                "original_amount must be non-negative".into(),
            ));
        }
        if self.functional_amount < Decimal::ZERO {
            return Err(DomainError::InvalidAmount(
                "functional_amount must be non-negative".into(),
            ));
        }
        if self.exchange_rate <= Decimal::ZERO {
            return Err(DomainError::InvalidAmount(
                "exchange_rate must be positive".into(),
            ));
        }
        Ok(())
    }
}

pub fn validate_balanced_entries(entries: &[NewLedgerEntry]) -> Result<(), DomainError> {
    if entries.len() < 2 {
        return Err(DomainError::InsufficientJournalEntries);
    }

    let mut debits = Decimal::ZERO;
    let mut credits = Decimal::ZERO;

    for entry in entries {
        entry.validate()?;
        match entry.direction {
            EntryDirection::Debit => debits += entry.functional_amount,
            EntryDirection::Credit => credits += entry.functional_amount,
        }
    }

    if debits != credits || debits <= Decimal::ZERO {
        return Err(DomainError::UnbalancedJournal { debits, credits });
    }

    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEvent {
    pub id: AuditEventId,
    pub tenant_id: TenantId,
    pub entity_id: Option<EntityId>,
    pub actor_person_id: Option<PersonId>,
    pub actor_membership_id: Option<MembershipId>,
    pub action: String,
    pub target_type: String,
    pub target_id: Uuid,
    pub before_state: Option<serde_json::Value>,
    pub after_state: Option<serde_json::Value>,
    pub request_id: Option<String>,
    pub correlation_id: Option<String>,
    pub occurred_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAuditEvent {
    pub tenant_id: TenantId,
    pub entity_id: Option<EntityId>,
    pub actor_person_id: Option<PersonId>,
    pub actor_membership_id: Option<MembershipId>,
    pub action: String,
    pub target_type: String,
    pub target_id: Uuid,
    pub before_state: Option<serde_json::Value>,
    pub after_state: Option<serde_json::Value>,
    pub request_id: Option<String>,
    pub correlation_id: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn ids_generate_uuid_v7() {
        let id = TenantId::new();
        assert_eq!(id.as_uuid().get_version_num(), 7);
    }

    #[test]
    fn currency_code_requires_three_uppercase_ascii_letters() {
        assert!(CurrencyCode::new("USD").is_ok());
        assert!(CurrencyCode::new("usd").is_err());
        assert!(CurrencyCode::new("US").is_err());
        assert!(CurrencyCode::new("US1").is_err());
    }

    #[test]
    fn balanced_entries_pass_and_unbalanced_fail() {
        let acct_a = LedgerAccountId::new();
        let acct_b = LedgerAccountId::new();
        let usd = CurrencyCode::new("USD").unwrap();
        let eur = CurrencyCode::new("EUR").unwrap();

        let balanced = vec![
            NewLedgerEntry {
                ledger_account_id: acct_a,
                direction: EntryDirection::Debit,
                original_currency: eur.clone(),
                original_amount: dec!(100.00),
                functional_amount: dec!(108.50),
                exchange_rate: dec!(1.085),
            },
            NewLedgerEntry {
                ledger_account_id: acct_b,
                direction: EntryDirection::Credit,
                original_currency: usd.clone(),
                original_amount: dec!(108.50),
                functional_amount: dec!(108.50),
                exchange_rate: dec!(1.0),
            },
        ];
        assert!(validate_balanced_entries(&balanced).is_ok());

        let unbalanced = vec![
            NewLedgerEntry {
                ledger_account_id: acct_a,
                direction: EntryDirection::Debit,
                original_currency: usd.clone(),
                original_amount: dec!(50.00),
                functional_amount: dec!(50.00),
                exchange_rate: dec!(1.0),
            },
            NewLedgerEntry {
                ledger_account_id: acct_b,
                direction: EntryDirection::Credit,
                original_currency: usd,
                original_amount: dec!(49.99),
                functional_amount: dec!(49.99),
                exchange_rate: dec!(1.0),
            },
        ];
        assert!(matches!(
            validate_balanced_entries(&unbalanced),
            Err(DomainError::UnbalancedJournal { .. })
        ));
    }

    #[test]
    fn delegation_respects_time_window_and_lifecycle() {
        let now = Utc::now();
        let delegation = Delegation {
            id: DelegationId::new(),
            tenant_id: TenantId::new(),
            entity_id: EntityId::new(),
            principal_membership_id: MembershipId::new(),
            delegate_membership_id: MembershipId::new(),
            lifecycle_status: LifecycleStatus::Active,
            starts_at: now - chrono::Duration::hours(1),
            ends_at: Some(now + chrono::Duration::hours(1)),
            created_at: now,
            updated_at: now,
        };

        assert!(delegation.is_effective_at(now));
        assert!(!delegation.is_effective_at(now - chrono::Duration::hours(2)));
        assert!(!delegation.is_effective_at(now + chrono::Duration::hours(2)));
    }
}
