use chrono::{Duration, Utc};
use corp_travel_authz::{AuthzError, authorize_delegation, evaluate_effective_permissions};
use corp_travel_domain::{
    Delegation, DelegationId, EntityId, LifecycleStatus, Membership, MembershipId, Permission,
    PersonId, RoleAssignment, RoleAssignmentId, RoleId, RoleScope, TenantId,
};

fn active_membership(tenant_id: TenantId, entity_id: Option<EntityId>) -> Membership {
    let now = Utc::now();
    Membership {
        id: MembershipId::new(),
        tenant_id,
        entity_id,
        person_id: PersonId::new(),
        lifecycle_status: LifecycleStatus::Active,
        created_at: now,
        updated_at: now,
    }
}

fn assignment(
    membership: &Membership,
    entity_id: Option<EntityId>,
    role_scope: RoleScope,
    role_name: &str,
    lifecycle_status: LifecycleStatus,
) -> RoleAssignment {
    let now = Utc::now();
    RoleAssignment {
        id: RoleAssignmentId::new(),
        tenant_id: membership.tenant_id,
        entity_id,
        membership_id: membership.id,
        role_id: RoleId::new(),
        role_name: role_name.to_owned(),
        role_scope,
        lifecycle_status,
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn effective_permissions_union_active_tenant_and_entity_roles_and_ignore_revoked() {
    let tenant_id = TenantId::new();
    let entity_a = EntityId::new();
    let entity_b = EntityId::new();
    let membership = active_membership(tenant_id, Some(entity_a));

    let assignments = vec![
        assignment(
            &membership,
            Some(entity_a),
            RoleScope::Entity,
            "traveler",
            LifecycleStatus::Active,
        ),
        assignment(
            &membership,
            None,
            RoleScope::Tenant,
            "procurement_it_admin",
            LifecycleStatus::Active,
        ),
        // Revoked role must not grant permissions
        assignment(
            &membership,
            Some(entity_a),
            RoleScope::Entity,
            "finance_accounting",
            LifecycleStatus::Inactive,
        ),
        // Other entity role must not bleed into entity_a
        assignment(
            &membership,
            Some(entity_b),
            RoleScope::Entity,
            "travel_manager",
            LifecycleStatus::Active,
        ),
    ];

    let perms =
        evaluate_effective_permissions(&membership, &assignments, tenant_id, Some(entity_a))
            .expect("active membership should resolve");

    assert!(perms.contains(&Permission::TravelBookSelf));
    assert!(perms.contains(&Permission::ExpenseSubmit));
    assert!(perms.contains(&Permission::TenantManageDirectory));
    assert!(!perms.contains(&Permission::FinancePostJournal));
    assert!(!perms.contains(&Permission::TravelManagePolicy));
}

#[test]
fn inactive_membership_or_cross_tenant_context_is_rejected() {
    let tenant_a = TenantId::new();
    let tenant_b = TenantId::new();
    let mut membership = active_membership(tenant_a, None);

    assert_eq!(
        evaluate_effective_permissions(&membership, &[], tenant_b, None),
        Err(AuthzError::TenantContextMismatch)
    );

    membership.lifecycle_status = LifecycleStatus::Inactive;
    assert_eq!(
        evaluate_effective_permissions(&membership, &[], tenant_a, None),
        Err(AuthzError::InactiveMembership)
    );
}

#[test]
fn delegation_enforces_entity_scope_and_time_window() {
    let tenant_id = TenantId::new();
    let entity_a = EntityId::new();
    let entity_b = EntityId::new();
    let principal = active_membership(tenant_id, Some(entity_a));
    let delegate = active_membership(tenant_id, Some(entity_a));
    let now = Utc::now();

    let delegation = Delegation {
        id: DelegationId::new(),
        tenant_id,
        entity_id: entity_a,
        principal_membership_id: principal.id,
        delegate_membership_id: delegate.id,
        lifecycle_status: LifecycleStatus::Active,
        starts_at: now - Duration::hours(1),
        ends_at: Some(now + Duration::hours(1)),
        created_at: now,
        updated_at: now,
    };

    assert!(
        authorize_delegation(&delegation, &delegate, &principal, tenant_id, entity_a, now).is_ok()
    );

    assert_eq!(
        authorize_delegation(&delegation, &delegate, &principal, tenant_id, entity_b, now),
        Err(AuthzError::EntityContextMismatch)
    );

    assert_eq!(
        authorize_delegation(
            &delegation,
            &delegate,
            &principal,
            tenant_id,
            entity_a,
            now + Duration::hours(2)
        ),
        Err(AuthzError::DelegationNotEffective)
    );
}
