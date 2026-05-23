# 0008 — Commercial Model: $30 Perpetual, Zero-Control

**Status:** Accepted
**Date:** 2026-05-22
**Supersedes:** none
**Governed by:** GOVERNANCE.md §14

---

## Context

HELIX is a local-first personal search and publish system. Its core axioms (§6, §12, §7) require that the user's vault be structurally private — not policy-private. The commercial model must not contradict the technical model: any licensing mechanism that requires a phone-home would introduce a vendor-controlled availability dependency, which violates §6 and §12 at the root.

---

## Decision

HELIX is sold as a one-time purchase at **$30 USD**. The customer receives a perpetual, irrevocable right to run the software. The vendor retains zero ongoing control or visibility.

### What the vendor retains

- The financial transaction record (held by the payment processor, not directly by the vendor).
- Nothing else.

### What the vendor does not retain

| Thing | Status |
|---|---|
| Ability to deactivate the software | Never exists |
| Telemetry / usage data | Never collected |
| Crash reports | Never sent |
| Update pings | Never sent |
| Device fingerprint | Never generated |
| Account or identity record for the user | Never created |
| Record of what the user searches, stores, or publishes | Structurally impossible |

---

## Consequences

### For the codebase

1. **No license-check call.** No network request of any kind is emitted at startup, at runtime, or in the background to validate a license key or activation token.
2. **No telemetry dependency.** No analytics SDK, no crash-reporter library, no third-party tracking of any kind is linked into any release artifact.
3. **No vendor-controlled update channel.** The binary does not phone home for updates. The user may update by downloading a new artifact or rebuilding from source; the vendor may publish new versions, but the user's running copy is unaffected.
4. **Self-contained artifact.** The release artifact is buildable from source using only public toolchains (Rust stable, crates.io). No vendor-operated endpoint is required to build, install, or run.
5. **Feature flags are local.** Any future tier distinction is encoded in the vault's local state or in the build artifact — never resolved by a server response.

### For future development

- Pro/business tiers (Phase 2+, as noted in AGENTS.md) must honor this covenant. A higher-tier feature may require purchasing a different artifact; it may not require maintaining a vendor-side entitlement record that could be revoked.
- The payment processor holds the transaction. The vendor may use the transaction record for accounting and tax purposes. No behavioral data is attached to that record.

### For the user

The privacy guarantee is not a policy. It is a consequence of the architecture: there is no channel through which the vendor could learn what the user does, because no such channel is built. The user does not need to trust the vendor's stated intentions; they can verify by inspecting the source.

---

## Alternatives considered

| Alternative | Rejected because |
|---|---|
| Subscription ($X/mo) | Creates a recurring vendor-controlled off switch; violates §14 |
| One-time + activation server | Activation server = availability dependency; single point of revocation |
| Freemium with telemetry | Telemetry violates §14; mixing with §7 (opaque inside) |
| Open-source only, no commercial | Does not fund development; does not prevent this model either — these are orthogonal |

---

## References

- GOVERNANCE.md §6 — Local-First Storage
- GOVERNANCE.md §7 — Mrs. Kravitz (opaque inside)
- GOVERNANCE.md §12 — Local Primacy (The Mirror Principle)
- GOVERNANCE.md §14 — The Commercial Covenant
