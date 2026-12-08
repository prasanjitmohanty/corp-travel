# Use Tenant and Entity tenancy boundaries

Use **Tenant** for the top-level customer organization and **Entity** for a
legally or accounting-distinct subsidiary within it. A Person has Membership
relationships and Role Assignments within a Tenant or Entity.

## Considered Options

Tenant-only isolation would not model subsidiary currencies, ERPs, charts of
accounts, policies, or card controls. A separate database or schema per Entity
would add disproportionate operational complexity before the platform is
running.
