# 0000 — Methodology

> **Status:** locked.
> **Supersedes:** none.
> **Superseded by:** none.

## Context

HELIX is being designed by axiom-locking. New propositions arrive continuously. Each must be evaluated against the existing lock-set before being admitted (or rejected, or modified). Without a fixed methodology, evaluation degrades into opinion, and opinion compounds into incoherence.

## Decision

HELIX uses exactly **five evaluation tools** and exactly **one decision principle**.

### The five tools

1. **Truth tables.** For propositions with discrete inputs and discrete outputs, enumerate every input combination and verify the output column against the locks. A row that violates a lock is a falsifier.

2. **Regex.** For propositions about the shape of allowed strings, identifiers, or patterns, formalize as a regular expression and test against positive and negative example sets. Ambiguity in the regex is ambiguity in the proposition.

3. **Logic gates.** For propositions about composition of conditions (AND/OR/NOT/XOR), draw the gate diagram. A diagram that cannot be simplified to fewer than the proposed gates is the minimum complexity.

4. **Determination graphs.** For propositions about causal flow (A determines B determines C), draw the directed graph. Cycles are red flags; missing edges are unstated assumptions.

5. **Decision trees.** For propositions about branching choice (if A then X else if B then Y), draw the tree. A leaf without a terminal action is an incomplete proposition.

These five tools are exhaustive for the class of problems HELIX faces. Anything that cannot be expressed in one of them is not yet a proposition — it is still vibes.

### The one decision principle: the Steering Wheel

Per `GOVERNANCE.md §2`:

> **The math arbitrates. The human steers.**

The five tools produce evaluations. The human selects the question. Override of an evaluation, when it happens, is recorded as data (an `x` with `y = "override of evaluation N"` and reasoning attached). The override pattern over time is itself evaluable.

## Consequences

- Every locked axiom in `GOVERNANCE.md` was admitted via one or more of the five tools. The lock-set is therefore a consequence of the methodology, not an axiom set above it.
- New propositions must be presented with their evaluation, not just their assertion. "I think X" is not a proposal in HELIX; "X passes truth table Y under axiom Z" is.
- The five tools are themselves locked. Adding a sixth requires demonstrating, via the existing five, that the existing five are insufficient.

## Rejected alternatives

| Alternative | Why rejected |
|---|---|
| "Just use type theory" | Type theory presupposes that propositions are already well-formed. HELIX's primary evaluation problem is well-formedness itself, which type theory cannot bootstrap. |
| "Use formal verification (TLA+, Coq)" | Too heavy for the design phase. Reserved for safety-critical implementation review of `helix-core`, post-v0.1. |
| "Vibes-driven design" | Compounds into incoherence within ~10 propositions. Already disproven by prior personal projects. |
| "Whatever the LLM suggests" | Removes the steering wheel. The LLM evaluates; the human decides. |
