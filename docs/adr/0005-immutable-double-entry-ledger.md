# Use immutable double-entry journal postings

Financial effects will be stored as immutable Journals and debit/credit Ledger
Entries. A Journal is posted only when debit and credit functional-currency
totals balance. Posted Journals and Ledger Entries cannot be updated or deleted.

## Considered Options

Mutable account balances were rejected because they do not preserve an
auditable derivation of financial history. Storing only external card or booking
records was rejected because it would leave no platform-owned source of truth
for reconciled accounting.
