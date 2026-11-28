use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::State;
use tokio::sync::watch;

use crate::db::{self, AppDb};

pub const SHARE_SCHEME: &str = "webdev-useful-tools";
pub const SHARE_PORT: u16 = 3030;
pub const MAX_UPLOAD_BYTES: usize = 50 * 1024 * 1024;
pub const DEEP_LINK_EVENT: &str = "share:deep-link";
/// Memory-only uploads are kept until the app closes; the cap stops a long session from
/// holding an unbounded pile of payloads.
pub const MAX_MEMORY_UPLOADS: usize = 24;

/// How long an upload survives. `Memory` never reaches SQLite: the payload lives in RAM
/// only, so its link dies with the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retention {
    Memory,
    Days(u32),
    Always,
}

/// The codes the frontend sends; an unknown one is a bug rather than a user typo.
pub fn parse_retention(raw: &str) -> Option<Retention> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "none" => Some(Retention::Memory),
        "1d" => Some(Retention::Days(1)),
        "3d" => Some(Retention::Days(3)),
        "7d" => Some(Retention::Days(7)),
        "always" => Some(Retention::Always),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeepLinkTarget {
    pub server: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NetworkInterface {
    pub name: String,
    pub ip: String,
    pub url: String,
    pub is_loopback: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ShareServerStatus {
    pub running: bool,
    pub port: u16,
    pub error: Option<String>,
}

impl Default for ShareServerStatus {
    fn default() -> Self {
        Self {
            running: false,
            port: SHARE_PORT,
            error: None,
        }
    }
}

#[derive(Clone, Default)]
pub struct ShareServerState {
    status: Arc<Mutex<ShareServerStatus>>,
    shutdown: Arc<Mutex<Option<watch::Sender<bool>>>>,
}

impl ShareServerState {
    pub fn snapshot(&self) -> ShareServerStatus {
        self.status
            .lock()
            .map(|status| status.clone())
            .unwrap_or_default()
    }

    pub fn mark_started(&self, shutdown: watch::Sender<bool>) {
        if let Ok(mut status) = self.status.lock() {
            *status = ShareServerStatus {
                running: true,
                port: SHARE_PORT,
                error: None,
            };
        }
        if let Ok(mut sender) = self.shutdown.lock() {
            *sender = Some(shutdown);
        }
    }

    pub fn mark_error(&self, message: impl Into<String>) {
        if let Ok(mut status) = self.status.lock() {
            status.running = false;
            status.error = Some(message.into());
        }
    }

    pub fn stop(&self) {
        if let Ok(mut sender) = self.shutdown.lock() {
            if let Some(sender) = sender.take() {
                let _ = sender.send(true);
            }
        }
    }
}

/// Uploads the user chose not to store. They answer the HTTP endpoints exactly like
/// database rows, but only for as long as this process runs.
#[derive(Clone, Default)]
pub struct MemoryUploads {
    entries: Arc<Mutex<MemoryEntries>>,
}

#[derive(Default)]
struct MemoryEntries {
    uploads: HashMap<String, (db::SharedUpload, u64)>,
    sequence: u64,
}

impl MemoryUploads {
    pub fn insert(&self, upload: db::SharedUpload) {
        {
            let Ok(mut entries) = self.entries.lock() else {
                return;
            };
            entries.sequence += 1;
            let sequence = entries.sequence;
            entries
                .uploads
                .insert(upload.id.clone(), (upload, sequence));
        }
        // The cap is re-read through `len` after every eviction, so an insert that raced
        // with this one cannot leave the map over the limit.
        while self.len() > MAX_MEMORY_UPLOADS {
            let Ok(mut entries) = self.entries.lock() else {
                return;
            };
            let oldest = entries
                .uploads
                .values()
                .min_by_key(|(_, sequence)| *sequence)
                .map(|(upload, _)| upload.id.clone());
            match oldest {
                Some(id) => {
                    entries.uploads.remove(&id);
                }
                None => break,
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<db::SharedUpload> {
        self.entries
            .lock()
            .ok()?
            .uploads
            .get(id)
            .map(|(upload, _)| upload.clone())
    }

    pub fn remove(&self, id: &str) -> bool {
        self.entries
            .lock()
            .map(|mut entries| entries.uploads.remove(id).is_some())
            .unwrap_or(false)
    }

    pub fn len(&self) -> usize {
        self.entries
            .lock()
            .map(|entries| entries.uploads.len())
            .unwrap_or(0)
    }
}

/// Everything the share server reads from: expired rows are filtered out on the way.
#[derive(Clone)]
pub struct ShareStore {
    pub db: AppDb,
    pub memory: MemoryUploads,
}

impl ShareStore {
    pub fn new(db: AppDb) -> Self {
        Self {
            db,
            memory: MemoryUploads::default(),
        }
    }

    /// Drops uploads whose retention ran out. Reads and writes call it, so no timer is
    /// needed to keep the database from holding expired payloads.
    pub fn purge_expired(&self) {
        if let Ok(connection) = self.db.conn.lock() {
            let _ = db::purge_expired_uploads(&connection);
        }
    }

    pub fn find(&self, id: &str) -> Result<Option<db::SharedUpload>, String> {
        if let Some(upload) = self.memory.get(id) {
            return Ok(Some(upload));
        }
        self.purge_expired();
        let connection = self.db.conn.lock().map_err(|error| error.to_string())?;
        db::read_shared_upload(&connection, id).map_err(|error| error.to_string())
    }

    /// Forgets an upload, in memory or in the database. The share link is the whole
    /// credential: anybody holding it can drop the payload it points at.
    pub fn delete(&self, id: &str) -> Result<bool, String> {
        if self.memory.remove(id) {
            return Ok(true);
        }
        let connection = self.db.conn.lock().map_err(|error| error.to_string())?;
        db::delete_shared_upload(&connection, id).map_err(|error| error.to_string())
    }
}

#[derive(Clone, Default)]
pub struct PendingDeepLink {
    target: Arc<Mutex<Option<DeepLinkTarget>>>,
}

impl PendingDeepLink {
    pub fn set(&self, target: DeepLinkTarget) {
        if let Ok(mut slot) = self.target.lock() {
            *slot = Some(target);
        }
    }

    pub fn take(&self) -> Option<DeepLinkTarget> {
        self.target.lock().ok().and_then(|mut slot| slot.take())
    }

    pub fn clear(&self) {
        if let Ok(mut slot) = self.target.lock() {
            *slot = None;
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SharedUploadResponse {
    pub id: String,
    pub filename: String,
    pub content_type: String,
    pub size: i64,
    pub created_at: String,
    pub viewer: String,
    pub language: Option<String>,
    pub content: Option<String>,
    pub raw_url: String,
    /// `false` when the payload is only in the sharer's memory.
    pub stored: bool,
    /// `None` means the upload does not expire.
    pub expires_at: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ShareUploadResult {
    pub id: String,
    pub link: String,
    pub server: String,
    pub filename: String,
    pub size: u64,
    /// `false` when the payload lives in the sharer's RAM only and dies with the app.
    pub stored: bool,
    /// `None` for a memory-only upload or one kept forever.
    pub expires_at: Option<String>,
}

#[tauri::command(rename_all = "snake_case")]
pub fn list_share_interfaces() -> Vec<NetworkInterface> {
    list_network_interfaces()
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_share_server_status(status: State<'_, ShareServerState>) -> ShareServerStatus {
    status.snapshot()
}

#[tauri::command(rename_all = "snake_case")]
pub fn restart_share_server(
    store: State<'_, ShareStore>,
    status: State<'_, ShareServerState>,
) -> ShareServerStatus {
    crate::http_server::restart(&status, store.inner().clone())
}

#[tauri::command(rename_all = "snake_case")]
pub fn upload_share_content(
    store: State<'_, ShareStore>,
    content: String,
    filename: String,
    content_type: String,
    server: String,
    retention: String,
) -> Result<ShareUploadResult, String> {
    let server = normalize_server(&server)?;
    store_upload(
        store.inner(),
        sanitize_filename(&filename),
        content_type,
        content.as_bytes(),
        server,
        &retention,
    )
}

#[tauri::command(rename_all = "snake_case")]
pub async fn upload_share_file(
    store: State<'_, ShareStore>,
    path: String,
    server: String,
    retention: String,
) -> Result<ShareUploadResult, String> {
    let server = normalize_server(&server)?;
    let store = store.inner().clone();

    tauri::async_runtime::spawn_blocking(move || {
        let metadata = std::fs::metadata(&path).map_err(|error| error.to_string())?;
        if metadata.len() > MAX_UPLOAD_BYTES as u64 {
            return Err(format!(
                "File is too large. Maximum size is {} MB",
                MAX_UPLOAD_BYTES / (1024 * 1024)
            ));
        }
        let data = std::fs::read(&path).map_err(|error| error.to_string())?;
        let filename = filename_from_path(&path);
        let content_type = content_type_from_path(&path);
        store_upload(&store, filename, content_type, &data, server, &retention)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command(rename_all = "snake_case")]
pub async fn load_shared_upload(
    server: String,
    id: String,
) -> Result<SharedUploadResponse, String> {
    let server = normalize_server(&server)?;
    let id = normalize_id(&id)?;
    let url = format!("{server}/api/uploads/{id}");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Share server is unavailable: {error}"))?;

    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err("Upload not found".to_string());
    }
    if !response.status().is_success() {
        return Err(format!("Share server returned {}", response.status()));
    }

    response
        .json::<SharedUploadResponse>()
        .await
        .map_err(|error| format!("Invalid share response: {error}"))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn download_shared_upload(
    server: String,
    id: String,
    path: String,
) -> Result<(), String> {
    let server = normalize_server(&server)?;
    let id = normalize_id(&id)?;
    let url = format!("{server}/api/uploads/{id}/raw");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Share server is unavailable: {error}"))?;

    if !response.status().is_success() {
        return Err(format!("Share server returned {}", response.status()));
    }

    let bytes = response.bytes().await.map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(parent) = Path::new(&path).parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
        }
        std::fs::write(path, bytes).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_shared_upload(server: String, id: String) -> Result<(), String> {
    let server = normalize_server(&server)?;
    let id = normalize_id(&id)?;
    let url = format!("{server}/api/uploads/{id}");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .delete(url)
        .send()
        .await
        .map_err(|error| format!("Share server is unavailable: {error}"))?;

    match response.status() {
        reqwest::StatusCode::NO_CONTENT => Ok(()),
        reqwest::StatusCode::NOT_FOUND => Err("Upload not found".to_string()),
        status => Err(format!("Share server returned {status}")),
    }
}

#[tauri::command(rename_all = "snake_case")]
pub fn consume_pending_deep_link(pending: State<'_, PendingDeepLink>) -> Option<DeepLinkTarget> {
    pending.take()
}
#[tauri::command(rename_all = "snake_case")]
pub fn clear_pending_deep_link(pending: State<'_, PendingDeepLink>) {
    pending.clear();
}

pub(crate) mod links;

#[cfg(test)]
pub(crate) mod sharetests;

pub(crate) use links::{
    content_type_from_path, filename_from_path, install_deep_link_handler, list_network_interfaces,
    normalize_id, normalize_server, sanitize_filename, store_upload, viewer_response,
};
