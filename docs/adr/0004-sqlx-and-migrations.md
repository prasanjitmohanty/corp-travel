# Use SQLx with forward-only migrations

Use SQLx with compile-time checked SQL and versioned, forward-only migrations.
Database behavior will be tested through isolated PostgreSQL test databases,
including RLS and ledger invariants.

## Considered Options

An ORM was rejected because it would obscure the RLS and immutable-ledger
database invariants. Mutable migration history was rejected because it makes
deployed database state harder to reproduce and verify.
