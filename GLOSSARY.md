# Corporate Travel

A unified business travel, corporate card, and expense management platform for
organizations and their employees.

## Language

**Tenant**:
The top-level customer organization account.
_Avoid_: Account, customer, organization

**Entity**:
A legally or accounting-distinct subsidiary belonging to a **Tenant**.
_Avoid_: Subsidiary account, company

**Person**:
A human individual represented in the platform.
_Avoid_: User, member, account

**Membership**:
A **Person**'s relationship and access within a **Tenant** or **Entity**.
_Avoid_: User, account, assignment

**Delegation**:
Authority granted by a **Person** to another **Person** to act on their behalf.
_Avoid_: Proxy, impersonation

**Personal Trip**:
A leisure trip booked by a **Person** for personal use.
It creates no business-travel obligation for a **Tenant** or **Entity**.
_Avoid_: Personal booking, private travel

**Guest**:
A **Person** invited to participate in a booking or event without a
**Membership** in the relevant **Tenant** or **Entity**.
_Avoid_: External user, guest account

**Role Assignment**:
An active grant of role permissions to a **Person** through a **Membership**
at **Tenant** or **Entity** scope.
_Avoid_: User role, permission assignment

**Journal**:
A balanced set of **Ledger Entries** that records one financial effect.
_Avoid_: Transaction, posting, ledger batch

**Ledger Entry**:
An immutable debit or credit within a **Journal**.
_Avoid_: Transaction, line item, accounting entry

**Ledger Account**:
An accounting category within an **Entity** used to classify financial effects.
