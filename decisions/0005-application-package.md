# 0005 — Application Package (Math/Logic/Lock/Dimensional/Decision)

Status: locked
Date: 2026-05-21
Depends on: 0000, 0001, 0003, 0004

## Intent

Define a concrete, buildable package that turns the locked manifold doctrine into application classes with:

- module boundaries
- API contracts
- test vectors
- required proof artifacts

This package does not supersede v0.1 scope. It provides the canonical expansion grammar for post-v0.1 applications.

## Base Stack (locked inputs)

1. Mathematical core: `z = x · y`, `z = x · y²`, gradients.
2. Logic core: truth tables, gate predicates, regex/path constraints.
3. Control core: lock/key + phase + topology + neighbor propagation.
4. Structural core: contact ladder + operation ladder + bijection.
5. Decision core: determination graphs + decision trees.

## Module Boundaries

### M1 — Surface Engine (core math)

Owner crate: `helix-core`

Responsibilities:

- evaluate `step(x, y, surface)`
- compute gradients/confidence
- manage frame contract (`SAMPLE -> EVALUATE -> PUBLISH -> RENDER`)

Non-responsibilities:

- no I/O
- no platform calls
- no persistence

### M2 — Circuit and Policy Engine

Owner crate: `helix-core` (near-term) / dedicated crate later

Responsibilities:

- evaluate topology/phase lock states
- map admissible ops (`+`, `-`, `*`, `/`)
- produce explicit allow/deny reasons

Non-responsibilities:

- no auth storage
- no UI decisions

### M3 — Determination/Decision Engine

Owner crate: `helix-core` + `helix-ledger` indices

Responsibilities:

- build determination graphs from observations
- execute decision trees against graph states
- return chosen branch + rationale path

Non-responsibilities:

- no direct publisher calls

### M4 — Application Router

Owner crate: `helix-shell` orchestration layer

Responsibilities:

- route composed intents into application classes
- enforce proof gate state checks before enabling class defaults

Non-responsibilities:

- no bespoke logic outside stack modules

### M5 — Evidence and Proof Gate Adapter

Owner crate: `helix-ledger` + `helix-shell`

Responsibilities:

- record derivation refs, test refs, reproducibility commands, falsification results
- expose claim state (`hypothesis`, `proven`, `regressed`)

Non-responsibilities:

- no silent promotion of hypotheses

## API Contracts (v1)

### Surface API

```text
POST /surface/step
Request: { x: f64, y: f64, surface: "relation"|"form", vantage: string }
Response: { z: f64, gradient: [f64,f64], confidence: f64 }
```

### Circuit API

```text
POST /circuit/evaluate
Request: {
  x_connectivity: "none"|"single_line"|"full",
  y_connectivity: "none"|"single_line"|"full",
  faces_connected: bool,
  phase: "quarter_turn_out_of_phase"|"quarter_turn_in_phase"
}
Response: {
  gate: "open"|"locked",
  admissible_ops: ["add"|"sub"|"mul"|"div"],
  reason: string
}
```

### Decision API

```text
POST /decision/evaluate
Request: {
  subject_coord: string,
  intent_coord: string,
  graph_id: string,
  tree_id: string
}
Response: {
  branch_id: string,
  outcome: string,
  rationale_path: string[],
  confidence: f64
}
```

### Proof API

```text
POST /proof/claim
Request: {
  claim_id: string,
  derivation_ref: string,
  test_command: string,
  falsification_refs: string[]
}
Response: { state: "hypothesis"|"proven"|"regressed", missing_artifacts: string[] }
```

## Application Classes

### A1 — Policy Router

Description:

- geometric allow/deny for actions and routes

Depends on:

- M1, M2, M5

### A2 — Adaptive Search and Ranking

Description:

- rank results by gradient/confidence and determination context

Depends on:

- M1, M3, M5

### A3 — Multi-Destination Publish Control

Description:

- one compose intent, many render surfaces, topology-aware transforms

Depends on:

- M1, M2, M4, publisher adapters

### A4 — Geometry-Native Authorization

Description:

- key membership in lock predicates with instant neighbor propagation semantics

Depends on:

- M2, M5

### A5 — Workflow Compiler

Description:

- convert regex/path constraints into deterministic execution graphs

Depends on:

- M2, M3, M4

## Test Vectors (baseline)

### TV1 — Circuit Open on Out-of-Phase

Input:

- full x, full y, faces connected, out-of-phase

Expected:

- gate open, no ops

### TV2 — Additive-Only Single-Line X

Input:

- x single-line, y none, faces connected, in-phase

Expected:

- gate locked, ops `{add, sub}` only

### TV3 — Multiplicative Full-X

Input:

- x full, y none, faces connected, in-phase

Expected:

- gate locked, ops `{mul, div}`

### TV4 — Multiplicative Full-Y

Input:

- x none, y full, faces connected, in-phase

Expected:

- gate locked, ops `{mul, div}`

### TV5 — Void/Closed No-Face Connection

Input:

- x full, y full, faces disconnected, in-phase

Expected:

- gate open, no ops

### TV6 — Neighbor Flip Propagation

Input:

- flip one `z = x · y` cell with adjacent neighbors

Expected:

- neighbor-visible at next commit (`N -> N+1`) only

## Required Proof Artifacts By Class

### A1 Policy Router

- derivation: mapping of rule predicates to topology/phase states
- executable: circuit API contract tests + integration tests
- reproducibility: command script for deterministic replay
- falsification: contradictory allow/deny attempts resolved

### A2 Adaptive Search

- derivation: relevance from gradient + determination graph
- executable: ranking invariants and monotonicity tests
- reproducibility: frozen fixture corpus
- falsification: adversarial query tests

### A3 Publish Control

- derivation: route transforms from intent and surface predicates
- executable: destination matrix tests
- reproducibility: recorded publish simulations
- falsification: malformed route and phase mismatch tests

### A4 Auth

- derivation: key membership in lock predicates
- executable: grant/deny matrix tests
- reproducibility: deterministic seed and key fixtures
- falsification: key collision and replay attempts

### A5 Workflow Compiler

- derivation: regex/path constraints to graph traversal
- executable: graph branch and termination tests
- reproducibility: fixture graph snapshots
- falsification: cycle and dead-end contradiction tests

## Admission Rule

No application class can become default-enabled until all four proof artifacts pass under §15.

Hypothesis classes may exist behind explicit experimental flags only.

## Immediate Implementation Order

1. A1 Policy Router
2. A4 Geometry-Native Authorization
3. A2 Adaptive Search
4. A3 Publish Control
5. A5 Workflow Compiler
