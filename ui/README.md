# ui/

Vanilla JS · no frameworks. Wired into `helix-shell` (Tauri 2.0 host) in the next pass.

At v0.1 this folder will contain exactly four UI elements (`decisions/0001-v01-scope.md`):

1. Compose box
2. Destinations bar (Bluesky / Mastodon checkboxes)
3. History strip
4. Search box (FTS5 over the ledger)

No build step. No npm. No bundler. The shell loads these files directly.
