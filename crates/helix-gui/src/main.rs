//! HELIX GUI — Tauri 2.0 desktop application.
//!
//! Registers all IPC commands and launches the Tauri webview host.
// HELIX GUI — Tauri 2.0 entry point.
//
// Registers all IPC commands and starts the Tauri application.
// The web frontend lives in ui/ and communicates via `window.__TAURI__.core.invoke`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::cmd_identity,
            commands::cmd_stats,
            commands::cmd_search,
            commands::cmd_hot_search,
            commands::cmd_manifest_since,
            commands::cmd_traverse,
            commands::cmd_ingest_path,
            commands::cmd_publish_bluesky,
            commands::cmd_publish_mastodon,
            commands::cmd_connect_bluesky,
            commands::cmd_connect_mastodon,
            commands::cmd_archive_bluesky,
            commands::cmd_archive_mastodon,
            commands::cmd_sync_qr,
            commands::cmd_bookmark_add,
            commands::cmd_bookmark_list,
            commands::cmd_command_history,
            // Connections Hub
            commands::cmd_list_connections,
            // Whitelist / blacklist
            commands::cmd_get_whitelist,
            commands::cmd_set_whitelist,
            commands::cmd_get_blacklist,
            commands::cmd_set_blacklist,
            // Vault UI lock
            commands::cmd_vault_lock_enabled,
            commands::cmd_vault_set_lock,
            commands::cmd_vault_verify_password,
            commands::cmd_vault_clear_lock,
            // Oracle (MIND substrate — Layer 6)
            commands::cmd_oracle_available,
            commands::cmd_nl_search,
            commands::cmd_oracle_ask,
            // Node metadata (tags, notes — editable in 3D HUD)
            commands::cmd_get_node_meta,
            commands::cmd_set_node_meta,
        ])
        .run(tauri::generate_context!())
        .expect("error while running HELIX");
}
