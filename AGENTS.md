# HELIX AI Directive (Root Handoff)

Purpose: This file is the first thing any new AI agent should read when opened in this folder.

## Project Identity

- Project: HELIX
- Core equation: `z = x * y` (Relation), `z = x * y^2` (Form)
- Product intent: local-first personal search and publish system
- Current code status: local CLI + Bluesky auth/publish HTTP bridge + Mastodon auth/publish HTTP bridge + durable connection registry + Tauri 2.0 GUI scaffold (`helix-gui`) are implemented and tested

## Non-Negotiable Rules

1. Local-first always. Write to local ledger first, then dispatch outward.
2. Do not treat external platforms as source of truth.
3. Archive ownership boundary:
- Owned/authored data: archive payload locally.
- Non-owned data: store lens/pointer + user note.
4. Keep substrate boundaries clean. No direct cross-substrate coupling patterns.
5. Make small, testable increments. Every claim must be validated by tests.

## Current Implemented CLI

- `ingest <path> [--vault <dir>]`
- `search <query> [--vault <dir>] [--limit <n>] [--json]`
- `stats [--vault <dir>]`
- `connect-bluesky <handle> [--vault <dir>] [--app-password <app_password>]`
- `publish-bluesky <handle> <text> [--vault <dir>] [--app-password <app_password>]`
- `archive-bluesky <handle> <remote_id> <source_uri> [note] [--owned] [--vault <dir>]`

- `connect-mastodon <instance> <handle> [--vault <dir>] [--access-token <token>]`
- `publish-mastodon <instance> <handle> <text> [--vault <dir>] [--access-token <token>]`
- `archive-mastodon <instance> <handle> <remote_id> <source_uri> [note] [--owned] [--vault <dir>]`
- `identity [--vault <dir>]` — show the vault's `helix:` handle

Mastodon auth may also be provided through `MASTODON_ACCESS_TOKEN`.

## First Commands For Any New AI Session

Run these from repo root:

```powershell
git status --short
git log --oneline -n 8
cargo test --workspace
```

Then run a smoke test:

```powershell
$env:BLUESKY_APP_PASSWORD="<your-app-password>"
cargo run -p helix-shell -- connect-bluesky ken.example --vault .helix-social
cargo run -p helix-shell -- publish-bluesky ken.example "hello manifold" --vault .helix-social
cargo run -p helix-shell -- search social://bluesky --vault .helix-social --limit 20
```

## Next Priority Work

1. Implement HUID (salted external identifier for published entries — `blake3(cid_salt || "huid-v1" || canonical_cid)`) in `helix-publish` publish flow.
2. Implement `helix-provenance` OpenTimestamps anchor (batch CIDs, submit to OTS calendar, store proof).
3. Wire `helix-gui` Tauri IPC commands to live backend (currently scaffold — commands compile but call placeholder logic).
4. Keep README and architecture docs in sync with each increment.

## Commercial Model (load-bearing — read before any distribution work)

$30 one-time purchase. Customer owns forever. Vendor retains zero control.

- **No license server, no activation endpoint, no kill switch** — ever.
- **No telemetry, no analytics, no crash reporter, no update ping** — ever.
- **No usage record retained by vendor** — structurally impossible, not policy.
- Only retained record: the payment processor transaction.

Full rationale: `decisions/0008-commercial-model.md` and `GOVERNANCE.md §14`.

Any code that phones home for any reason violates this covenant and must be removed.

## Do Not Do

- Do not add cloud/server dependency as source of truth.
- Do not bypass local ledger write path.
- Do not make broad refactors unrelated to the current task.

## Completion Standard

A task is complete only when:

1. Code compiles.
2. Tests pass.
3. Behavior is smoke-tested through CLI.
4. Docs updated if commands/flows changed.
5. Commit created with clear message.
