# 0004 — Circuit Topology Semantics Proof Package (v1)

Status: proven
Scope: `circuit_topology_lock_unlock_v1`
Date: 2026-05-21

## Claim

For coupled Form surfaces (`z = x · y²`) with declared vantage and quarter-turn phase relation:

1. Single-line x-only connection admits additive flow only (`+`, `-`).
2. Full x-side connectivity admits multiplicative flow (`*`, `/`).
3. Full y-side connectivity admits multiplicative flow (`*`, `/`).
4. No face connection admits no flow (open circuit).
5. Quarter-turn out-of-phase is open.
6. Quarter-turn in-phase is locked.

## Derivation (from locked principles)

- From `§10` Operation Ladder: lower-rank adjacency supports additive primitives, while full side connectivity enables multiplicative primitives.
- From `§14` Geometric Computation: logic is derived from contour/connectivity predicates over manifold neighborhoods.
- From `§15` Proof Gate: admission requires derivation + executable tests + reproducibility + falsification.

Predicate model:

- `faces_connected = false` => no boundary transfer => open
- `phase = QuarterTurnOutOfPhase` => gate open
- `phase = QuarterTurnInPhase` and topology satisfied => gate locked
- `x = SingleLine && y = None` => `{Add, Subtract}`
- `x = Full || y = Full` => `{Multiply, Divide}`

## Executable Proof

Implementation target:

- `crates/helix-core/src/lib.rs`
- Function: `evaluate_circuit_topology(...) -> CircuitEvaluation`

Primary tests:

- `circuit_opens_when_quarter_turn_out_of_phase`
- `circuit_locks_when_quarter_turn_in_phase`
- `single_line_x_only_allows_additive_flow`
- `full_x_connectivity_is_multiplicative`
- `full_y_connectivity_is_multiplicative`
- `no_face_connection_is_open_even_if_axes_are_full`

## Falsification Checks

Negative tests intentionally attempt contradiction:

- `falsification_single_line_x_has_no_multiplication`
- `falsification_out_of_phase_denies_addition_too`

Both must pass for claim admission.

## Reproducibility

Run exactly:

```powershell
cd c:\projects\helix
cargo test -p helix-core
```

Expected:

- exit code `0`
- all tests pass, including falsification tests above

## Admission Decision

`circuit_topology_lock_unlock_v1` is promoted from `hypothesis_pending_proof` to `proven` when the command above passes in CI/local with deterministic results.
