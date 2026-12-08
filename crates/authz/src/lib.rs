use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use corp_travel_domain::{
    Delegation, EntityId, Membership, Permission, RoleAssignment, RoleScope, TenantId,
};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AuthzError {
    #[error("membership is not active")]
    InactiveMembership,
    #[error("tenant context does not match membership")]
    TenantContextMismatch,
    #[error("entity context does not match membership or delegation")]
    EntityContextMismatch,
    #[error("delegation does not match principal or delegate membership")]
    DelegationMembershipMismatch,
    #[error("delegation is not active or outside its effective window")]
    DelegationNotEffective,
}

/// Maps canonical platform roles (seeded in 0002_rbac_delegation.sql) to their granted permissions.
pub fn permissions_for_role(role_name: &str) -> BTreeSet<Permission> {
    use Permission::*;

    let perms: &[Permission] = match role_name {
        "traveler" => &[TravelBookSelf, ExpenseSubmit],
        "executive_assistant" => &[TravelBookSelf, TravelBookDelegate, ExpenseSubmit],
        "travel_manager" => &[
            TravelBookSelf,
            TravelBookDelegate,
            TravelManagePolicy,
            TravelViewDutyOfCare,
            ExpenseSubmit,
            ExpenseApprove,
        ],
        "finance_accounting" => &[
            ExpenseApprove,
            FinanceViewLedger,
            FinancePostJournal,
            FinanceManageErp,
            AuditView,
        ],
        "procurement_it_admin" => &[TenantManageDirectory, TenantManageEntities, AuditView],
        "tenant_admin" => &[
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
        ],
        _ => &[],
    };

    perms.iter().copied().collect()
}

/// Evaluates effective permissions for an active Membership within a Tenant and optional Entity scope
/// by unioning all applicable active Tenant-scoped and matching Entity-scoped Role Assignments.
pub fn evaluate_effective_permissions(
    membership: &Membership,
    assignments: &[RoleAssignment],
    target_tenant_id: TenantId,
    target_entity_id: Option<EntityId>,
) -> Result<BTreeSet<Permission>, AuthzError> {
    if membership.tenant_id != target_tenant_id {
        return Err(AuthzError::TenantContextMismatch);
    }
    if !membership.lifecycle_status.is_active() {
        return Err(AuthzError::InactiveMembership);
    }
    if let (Some(membership_entity), Some(target_entity)) = (membership.entity_id, target_entity_id)
        && membership_entity != target_entity
    {
        return Err(AuthzError::EntityContextMismatch);
    }

    let mut effective = BTreeSet::new();

    for assignment in assignments {
        if role_assignment_applies(
            assignment,
            membership.id,
            target_tenant_id,
            target_entity_id,
        ) {
            effective.extend(permissions_for_role(&assignment.role_name));
        }
    }

    Ok(effective)
}

/// Returns true if a Role Assignment is active and applies to the given Membership, Tenant, and Entity context.
pub fn role_assignment_applies(
    assignment: &RoleAssignment,
    membership_id: corp_travel_domain::MembershipId,
    target_tenant_id: TenantId,
    target_entity_id: Option<EntityId>,
) -> bool {
    if !assignment.lifecycle_status.is_active() {
        return false;
    }
    if assignment.membership_id != membership_id || assignment.tenant_id != target_tenant_id {
        return false;
    }

    match assignment.role_scope {
        RoleScope::Tenant => assignment.entity_id.is_none(),
        RoleScope::Entity => {
            assignment.entity_id.is_some() && assignment.entity_id == target_entity_id
        }
    }
}

/// Verifies that `delegate_membership` may act on behalf of `principal_membership` under
/// `delegation` in the given Tenant and Entity at timestamp `at`.
pub fn authorize_delegation(
    delegation: &Delegation,
    delegate_membership: &Membership,
    principal_membership: &Membership,
    target_tenant_id: TenantId,
    target_entity_id: EntityId,
    at: DateTime<Utc>,
) -> Result<(), AuthzError> {
    if delegate_membership.tenant_id != target_tenant_id
        || principal_membership.tenant_id != target_tenant_id
        || delegation.tenant_id != target_tenant_id
    {
        return Err(AuthzError::TenantContextMismatch);
    }

    if !delegate_membership.lifecycle_status.is_active()
        || !principal_membership.lifecycle_status.is_active()
    {
        return Err(AuthzError::InactiveMembership);
    }

    if delegation.entity_id != target_entity_id {
        return Err(AuthzError::EntityContextMismatch);
    }

    if delegation.delegate_membership_id != delegate_membership.id
        || delegation.principal_membership_id != principal_membership.id
    {
        return Err(AuthzError::DelegationMembershipMismatch);
    }

    if !delegation.is_effective_at(at) {
        return Err(AuthzError::DelegationNotEffective);
    }

    Ok(())
}
