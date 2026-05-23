//! Device-to-device delta sync for HELIX manifold devices.
//!
//! # Protocol
//!
//! Two roles: **listener** (receiver) and **pusher** (sender).
//!
//! ```text
//! Listener                           Pusher
//!   SyncServer::bind()
//!   prints QR (JSON payload)  ──────── user scans QR or pastes payload
//!   serve_one() blocks
//!                               push_delta(target, ledger, since_ms)
//!                                  POST /push  { rows, content }
//!   applies delta, returns ──────────────────────────────────────────
//! ```
//!
//! The QR payload encodes `{ip, port, nonce}`.  The nonce authenticates
//! exactly one push — the server shuts down after the first accepted push.
//!
//! Authentication: `Authorization: Bearer <nonce>` header on every request.
//! The nonce is 32 hex chars (16 random bytes) — single-use.
//!
//! Transport: plain HTTP on the LAN.  No TLS required for v1 (QR pairing
//! is already a physical-presence proof; data is content-addressed CIDs).

use std::io;
use std::path::PathBuf;
use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

use axum::{
    Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json,
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use tokio::sync::{oneshot, Mutex as TokioMutex};

use helix_ledger::LocalLedger;

// ── Wire types ────────────────────────────────────────────────────────────────

/// QR payload: everything a pusher needs to reach the listener.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QrTarget {
    /// LAN IP of the listening device.
    pub ip: String,
    /// TCP port the listener is bound to.
    pub port: u16,
    /// Single-use 32-hex-char authentication nonce.
    pub nonce: String,
}

/// One pointer row from the `points` table.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestRow {
    /// Milliseconds since unix epoch when the row was written.
    pub timestamp_ms: i64,
    /// Lens / source identifier (y axis).
    pub y: String,
    /// Content-address of the payload (x axis).
    pub x: String,
}

/// One content row from the `content` table.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentRow {
    /// Content-address of the payload (x axis).
    pub x: String,
    /// Raw payload text (z axis).
    pub z: String,
}

/// Body of `POST /push`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushPayload {
    /// Pointer rows to merge into the receiving vault.
    pub rows: Vec<ManifestRow>,
    /// Content rows to merge into the receiving vault.
    pub content: Vec<ContentRow>,
}

/// Response of `POST /push`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushResult {
    /// Number of new rows accepted into the ledger.
    pub accepted: usize,
}

// ── Server internals ──────────────────────────────────────────────────────────
//
// rusqlite::Connection is !Send, so LocalLedger cannot live in axum state.
// We store vault_root + cid_salt instead; each handler opens a fresh
// LocalLedger inside spawn_blocking (blocking thread pool).

#[derive(Clone)]
struct ServerState {
    vault_root:  Arc<PathBuf>,
    cid_salt:    [u8; 32],
    nonce:       String,
    shutdown_tx: Arc<TokioMutex<Option<oneshot::Sender<usize>>>>,
    accepted:    Arc<AtomicUsize>,
}

fn check_nonce(state: &ServerState, headers: &HeaderMap) -> bool {
    headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|v| v == state.nonce)
        .unwrap_or(false)
}

#[derive(Deserialize)]
struct ManifestQuery {
    since: Option<i64>,
}

async fn route_manifest(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Query(params): Query<ManifestQuery>,
) -> Result<Json<Vec<ManifestRow>>, StatusCode> {
    if !check_nonce(&state, &headers) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let since = params.since.unwrap_or(0);
    let root = Arc::clone(&state.vault_root);
    let salt = state.cid_salt;
    let rows = tokio::task::spawn_blocking(move || {
        let ledger = LocalLedger::open_with_salt(root.as_ref(), salt)?;
        ledger.manifest_since(since)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(
        rows.into_iter()
            .map(|(y, x, ts)| ManifestRow { timestamp_ms: ts, y, x })
            .collect(),
    ))
}

async fn route_content(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(xs): Json<Vec<String>>,
) -> Result<Json<Vec<ContentRow>>, StatusCode> {
    if !check_nonce(&state, &headers) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let root = Arc::clone(&state.vault_root);
    let salt = state.cid_salt;
    let rows = tokio::task::spawn_blocking(move || {
        let ledger = LocalLedger::open_with_salt(root.as_ref(), salt)?;
        ledger.content_for_xs(&xs)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(
        rows.into_iter()
            .map(|(x, z)| ContentRow { x, z })
            .collect(),
    ))
}

async fn route_push(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(payload): Json<PushPayload>,
) -> Result<Json<PushResult>, StatusCode> {
    if !check_nonce(&state, &headers) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let root = Arc::clone(&state.vault_root);
    let salt = state.cid_salt;
    let accepted = tokio::task::spawn_blocking(move || {
        let ledger = LocalLedger::open_with_salt(root.as_ref(), salt)?;
        let rows: Vec<(i64, String, String)> = payload.rows.iter()
            .map(|r| (r.timestamp_ms, r.y.clone(), r.x.clone()))
            .collect();
        let content: Vec<(String, String)> = payload.content.iter()
            .map(|c| (c.x.clone(), c.z.clone()))
            .collect();
        ledger.apply_sync_delta(&rows, &content)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    state.accepted.fetch_add(accepted, Ordering::Relaxed);

    // Signal graceful shutdown — one push per QR code.
    let mut tx = state.shutdown_tx.lock().await;
    if let Some(sender) = tx.take() {
        let _ = sender.send(state.accepted.load(Ordering::Relaxed));
    }

    Ok(Json(PushResult { accepted }))
}

// ── Public API ────────────────────────────────────────────────────────────────

/// Handle returned by [`SyncServer::bind`].
///
/// Print the QR before calling [`SyncServer::serve_one`] — `serve_one` blocks
/// until one push completes.
pub struct SyncServer {
    nonce: String,
    port:  u16,
}

impl SyncServer {
    /// Bind a random LAN port and generate a single-use nonce.
    ///
    /// The bound port is discovered by binding `0.0.0.0:0` and reading back
    /// the OS-assigned port.  Call [`Self::qr_target`] to get the full
    /// connection payload, then [`Self::serve_one`] to start accepting.
    pub fn bind() -> io::Result<Self> {
        // Bind briefly with std::net to discover the OS-assigned port, then
        // drop the listener.  axum/tokio will re-bind the same port inside
        // serve_one() — there is a tiny TOCTOU window, but for LAN sync this
        // is acceptable.
        let listener = std::net::TcpListener::bind("0.0.0.0:0")?;
        let port = listener.local_addr()?.port();
        drop(listener);

        let mut nonce_bytes = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce: String = nonce_bytes.iter().map(|b| format!("{b:02x}")).collect();

        Ok(Self { nonce, port })
    }

    /// Return the bound port.  Use this to display the port before calling
    /// [`Self::serve_one`].
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Build the QR target using the device's primary LAN IP.
    pub fn qr_target(&self) -> io::Result<QrTarget> {
        let ip = local_ip_address::local_ip()
            .map(|a| a.to_string())
            .unwrap_or_else(|_| "127.0.0.1".to_string());
        Ok(QrTarget { ip, port: self.port, nonce: self.nonce.clone() })
    }

    /// Render the QR target as a compact JSON string (suitable for QR encoding).
    pub fn qr_json(&self) -> io::Result<String> {
        let target = self.qr_target()?;
        serde_json::to_string(&target)
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e))
    }

    /// Render the connection payload as terminal Unicode QR art.
    ///
    /// The returned string can be printed directly to a terminal; standard
    /// phone camera apps can scan it.
    pub fn qr_ascii(&self) -> io::Result<String> {
        let json = self.qr_json()?;
        let code = qrcode::QrCode::new(json.as_bytes())
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
        let art = code
            .render::<char>()
            .quiet_zone(true)
            .dark_color('#')
            .light_color(' ')
            .build();
        Ok(art)
    }

    /// Block until one push is received from a peer, then return.
    ///
    /// Opens its own `LocalLedger` connections per request via `spawn_blocking`
    /// (WAL mode allows concurrent readers).  Pass the vault root and CID salt
    /// from the caller's ledger instance.
    ///
    /// Returns the number of new pointer rows accepted from the peer.
    pub fn serve_one(self, vault_root: PathBuf, cid_salt: [u8; 32]) -> io::Result<usize> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        rt.block_on(async move {
            let (shutdown_tx, shutdown_rx) = oneshot::channel::<usize>();
            let state = ServerState {
                vault_root:  Arc::new(vault_root),
                cid_salt,
                nonce:       self.nonce,
                shutdown_tx: Arc::new(TokioMutex::new(Some(shutdown_tx))),
                accepted:    Arc::new(AtomicUsize::new(0)),
            };

            let app = Router::new()
                .route("/manifest", get(route_manifest))
                .route("/content",  post(route_content))
                .route("/push",     post(route_push))
                .with_state(state.clone());

            let bind_addr = format!("0.0.0.0:{}", self.port);
            let listener = tokio::net::TcpListener::bind(&bind_addr)
                .await
                .map_err(|e| io::Error::new(io::ErrorKind::AddrInUse, e))?;

            axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = shutdown_rx.await;
                })
                .await
                .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

            Ok(state.accepted.load(Ordering::Relaxed))
        })
    }
}

// ── Client (push) side ────────────────────────────────────────────────────────

/// Parse a QR JSON string into a [`QrTarget`].
pub fn parse_qr_target(json: &str) -> io::Result<QrTarget> {
    serde_json::from_str(json)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("invalid QR payload: {e}")))
}

/// Push local delta to a listening peer (blocking).
///
/// Collects all pointer rows newer than `since_ms` from `ledger`, fetches
/// their content, and POSTs the bundle to the peer's `/push` endpoint.
///
/// Returns the number of rows the peer accepted.
pub fn push_delta(
    target: &QrTarget,
    ledger: &LocalLedger,
    since_ms: i64,
) -> io::Result<usize> {
    let base = format!("http://{}:{}", target.ip, target.port);
    let auth = format!("Bearer {}", target.nonce);

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

    // 1. Gather our delta from the local ledger.
    let manifest = ledger.manifest_since(since_ms)?;
    if manifest.is_empty() {
        return Ok(0);
    }
    let xs: Vec<String> = manifest.iter().map(|(_, x, _)| x.clone()).collect();
    let content_pairs = ledger.content_for_xs(&xs)?;

    let payload = PushPayload {
        rows: manifest
            .iter()
            .map(|(y, x, ts)| ManifestRow { timestamp_ms: *ts, y: y.clone(), x: x.clone() })
            .collect(),
        content: content_pairs
            .iter()
            .map(|(x, z)| ContentRow { x: x.clone(), z: z.clone() })
            .collect(),
    };

    // 2. POST to peer.
    let resp: PushResult = client
        .post(format!("{base}/push"))
        .header("Authorization", &auth)
        .json(&payload)
        .send()
        .map_err(|e| io::Error::new(io::ErrorKind::ConnectionRefused, e))?
        .json()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

    Ok(resp.accepted)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_target_round_trips_json() {
        let target = QrTarget {
            ip: "192.168.1.42".to_string(),
            port: 34971,
            nonce: "deadbeefdeadbeefdeadbeefdeadbeef".to_string(),
        };
        let json = serde_json::to_string(&target).unwrap();
        let parsed: QrTarget = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.ip, target.ip);
        assert_eq!(parsed.port, target.port);
        assert_eq!(parsed.nonce, target.nonce);
    }

    #[test]
    fn parse_qr_target_rejects_garbage() {
        let result = parse_qr_target("not json");
        assert!(result.is_err());
    }

    #[test]
    fn sync_server_bind_generates_nonce() {
        let server = SyncServer::bind().unwrap();
        assert_eq!(server.nonce.len(), 32);
        assert!(server.nonce.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(server.port > 0);
    }

    #[test]
    fn sync_server_qr_json_is_valid() {
        let server = SyncServer::bind().unwrap();
        let port  = server.port();
        let nonce = server.nonce.clone();
        let json  = server.qr_json().unwrap();
        let target: QrTarget = serde_json::from_str(&json).unwrap();
        assert_eq!(target.port,  port);
        assert_eq!(target.nonce, nonce);
    }

    #[test]
    fn push_payload_round_trips() {
        let payload = PushPayload {
            rows: vec![ManifestRow {
                timestamp_ms: 1_000_000,
                y: "social://bluesky/alice".to_string(),
                x: "abc123".to_string(),
            }],
            content: vec![ContentRow {
                x: "abc123".to_string(),
                z: "hello world".to_string(),
            }],
        };
        let json = serde_json::to_string(&payload).unwrap();
        let parsed: PushPayload = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.rows[0].y, "social://bluesky/alice");
        assert_eq!(parsed.content[0].z, "hello world");
    }
}
