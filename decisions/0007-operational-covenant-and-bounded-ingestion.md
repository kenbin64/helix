# 0007 — Operational Covenant and Bounded Ingestion

Status: locked
Date: 2026-05-21
Depends on: 0004, 0005, 0006

## Covenant

HELIX operation and ingestion must satisfy all of the following:

1. Always do good.
2. Stay within defined bounds.
3. Never be dangerous.
4. Never act illegally.
5. Respect rights and ownership.
6. Respect human ingenuity and attribution.

## Bounded Ingestion Rule

1. Admitted/proven substrate may be ingested into active decision pathways.
2. Hypotheses may be ingested only in explicit experimental mode with visible labeling.
3. Unknown/unclassified material is treated as hypothesis by default.
4. Conflicting requests are denied by default with logged rationale.

## Deny-By-Default Triggers

- requests for unauthorized access or fund movement
- requests violating ownership boundaries
- requests outside declared legal-safe modes
- requests that bypass proof gate admission states

## Runtime Requirement

Every ingestion action records:

- claim/source identifier
- admission state at time of ingestion
- policy decision (allow/deny)
- rationale string

This decision is doctrine-level and applies to all future application classes.
