# 0002 — Economic Model

> **Status:** locked.
> **Supersedes:** none.
> **Superseded by:** none.

## Context

HELIX makes promises (`MANIFESTO.md`) that no subscription-funded company can keep, because those promises destroy subscription revenue. The economic model must itself enforce the promises — words alone are insufficient.

## Decisions

### 1. Price: USD $30, one-time, perpetual, inheritable

- Below the credit-card friction threshold for an individual.
- Above the "is this junk?" perception threshold.
- High enough that ~5,000 sales fund a year of solo development.
- Inheritable by design: the license attaches to the human, not the device, account, or biometric. Heirs inherit without further payment.

### 2. Open source from day 0 — Apache 2.0

**Not Apache 2.0 at v1.0. Apache 2.0 from the first commit.**

Reasoning:

- The threat model (`ARCHITECTURE.md §7`) names "Us (the publisher)" as the first adversary. Mitigating it requires reproducible builds and audit-from-day-zero. Closed source until v1.0 mitigates nothing.
- Apache 2.0 plus the price model creates a stable equilibrium: anyone *can* fork and resell, but the original author's release is the canonical signed build, and the price is low enough that forking-to-resell is unattractive (no margin).
- Piracy is explicitly tolerated (`LICENSE.md §3`). A pirated binary is functionally identical to a paid one. Buyers buy to support the author, not to acquire functionality.

### 3. No refunds — by architecture, not policy

The previous `LICENSE.md §4` offered a 30-day refund window. **This is now revoked.** The new §4 reads:

> **Refunds are mechanically impossible by architectural design.**
>
> HELIX operates no payment-linked account, no license server, no identity-to-purchase mapping. The payment processor records a transaction; HELIX records nothing. There is no record to which a "refund" could be applied that would also disable the installed copy — because the installed copy was never enabled by a server-side flag in the first place.
>
> The author therefore offers no refunds, not as a policy choice but as a consequence of the zero-knowledge architecture. A purchase is a donation to the author's continued ability to ship; the binary works regardless of whether the payment is ever made, kept, or reversed.

This is the **refund-impossibility judo**: the architectural property that prevents abuse (no license server can be coerced into bricking a copy) also prevents refunds. The two properties are the same property.

### 4. No subscriptions, ever

- No "HELIX Pro" tier.
- No "HELIX Cloud" upsell.
- No "HELIX Plus" features locked behind recurring payment.
- No "HELIX for Business" with seat licensing.

If the author ever needs more money, the path is: ship a *new product* at a one-time price. Never recur on HELIX.

### 5. The Continuity Fund

A fraction of each sale (initial target: 30%) is set aside in a separate account earmarked for:

- Security maintenance of HELIX after the author walks away.
- The trustee group's compensation for emergency patches (per `LICENSE.md §6.3`).
- Hosting costs for the canonical signed-release distribution channel (NB: hosting is for *downloads*, never for user data — see `MANIFESTO.md`).

Target funding level before walk-away: 36 months of part-time security maintenance at trustee-market rates.

### 6. No VC, no investors, no equity

The author funds development from prior product sales (Ken's Games) and HELIX's own pre-orders. There is no investor to whom the author owes a return path that would compromise the promises in `MANIFESTO.md`. This is non-negotiable; the moment HELIX takes outside capital, every promise becomes a future hostage.

## Marketing consequence

The pricing page reads:

> **$30. Once. Forever. Yours.**
>
> No subscription. No refund. No login. No server. No catch.
>
> Source code: Apache 2.0 from the first commit. Build it yourself if you don't want to pay; we tolerate piracy. We charge $30 because it's how the author eats while shipping the next thing.

The honest pitch and the honest architecture are the same pitch.
