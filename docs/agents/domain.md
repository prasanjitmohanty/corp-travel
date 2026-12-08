# Domain Docs

Before feature exploration, read:

- The root `GLOSSARY.md`
- ADRs in `docs/adr/` that affect the area being changed

Use the glossary's canonical domain terms in specifications, issues, code
names, and tests. Do not use terms listed under `_Avoid_` when a canonical
term exists.

This repository uses a single-domain layout:

- `GLOSSARY.md` at the repository root
- `docs/adr/` at the repository root

If an existing change conflicts with an ADR, surface the conflict explicitly
instead of silently overriding the decision.
