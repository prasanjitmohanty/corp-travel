# Enforce context isolation with PostgreSQL RLS

Normal application database access will use PostgreSQL Row-Level Security with
tenant and, where applicable, entity context set on each SQL transaction.
Migration and background-worker roles remain separate and privileged.

## Considered Options

Application-only filtering was rejected because it can be bypassed by a missing
predicate. Separate databases per Tenant were rejected because they would
multiply migrations, backups, observability, and cross-Entity operations.
