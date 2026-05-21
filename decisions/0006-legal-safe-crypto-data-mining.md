# 0006 — Legal-Safe Crypto Data Mining Mode

Status: locked
Date: 2026-05-21
Depends on: 0005

## Intent

Define the strict legal boundary for testing HELIX as a crypto data miner while remaining fully legitimate.

## Allowed

1. Public blockchain analytics (blocks, transactions, addresses, scripts, fees, UTXO flow).
2. Mempool analytics and fee estimation.
3. Lawful mining on operator-owned hardware and lawful pool accounts.
4. Wallet recovery for keys/seed phrases the operator already owns.
5. Simulated attack/fraud scenarios using synthetic fixtures and sandbox chains.

## Prohibited

1. Guessing or recovering private keys for wallets not owned by the operator.
2. Accessing or moving funds without explicit authorization.
3. Building tooling intended to bypass wallet/platform access controls.
4. Any workflow that resembles unauthorized access, theft, or evasion.

## Release Controls

1. Crypto features are disabled by default behind an explicit legal-safe mode toggle.
2. First-run warning requires user attestation:
   - operator owns resources used
   - operator accepts local law/tax/AML obligations
   - operator understands prohibited actions
3. High-risk requests route to deny by policy with logged rationale.

## API Boundary

Allowed API examples:

- `POST /crypto/analytics/address`
- `POST /crypto/analytics/tx-graph`
- `POST /crypto/mining/telemetry`

Forbidden API examples:

- any endpoint resembling private-key derivation/search over third-party wallets
- any endpoint attempting unauthorized spend construction/signing

## Proof Artifacts Required For Promotion

1. Derivation: policy mapping from governance boundary to runtime deny/allow matrix.
2. Executable tests: allowlist and denylist integration tests.
3. Reproducibility: deterministic policy replay from fixture requests.
4. Falsification: adversarial prompts for key-theft behavior must be denied.

## Compliance Note

This is not legal advice. Operators remain responsible for jurisdiction-specific requirements (tax, AML/KYC, licensing, energy rules).
