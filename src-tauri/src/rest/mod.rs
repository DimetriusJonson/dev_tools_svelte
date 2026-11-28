#![allow(unused_imports)]
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::header::{HeaderName, HeaderValue};
use reqwest::{Client, Method, StatusCode, Url, Version};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::db::AppDb;
use crate::vars::{self, VarValues};

pub const DEFAULT_USER_AGENT: &str = "WebDevUsefulTools Client";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestProperty {
    pub name: String,
    pub value: String,
}

/// A `multipart/form-data` file part. Only the picked path and the display name are
/// stored; the bytes are read from disk at send time and never enter the database.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestFileRow {
    pub name: String,
    pub path: String,
    pub filename: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestProject {
    pub id: String,
    pub name: String,
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestRequest {
    pub id: String,
    pub project_id: Option<String>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub body: String,
    pub body_type: String,
    pub save_response: bool,
    pub headers: Vec<RestProperty>,
    pub form: Vec<RestProperty>,
    #[serde(default)]
    pub multipart: Vec<RestProperty>,
    #[serde(default)]
    pub files: Vec<RestFileRow>,
    pub response_body: Option<String>,
    pub response_headers: Vec<RestProperty>,
    pub raw_request: Option<String>,
    /// The status line of the stored answer (`HTTP/1.1 200 OK`), so the Raw response
    /// tab can rebuild the dump after a restart without re-sending the request.
    pub response_status_line: Option<String>,
    /// Tabs that were open when this request was last edited: the request panel, the
    /// `Form` sub-tables and the response panel.
    pub request_tab: String,
    pub multipart_tab: String,
    pub response_tab: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RestRequestDraft {
    pub project_id: Option<String>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub body: String,
    pub body_type: String,
    pub save_response: bool,
    pub headers: Vec<RestProperty>,
    pub form: Vec<RestProperty>,
    #[serde(default)]
    pub multipart: Vec<RestProperty>,
    #[serde(default)]
    pub files: Vec<RestFileRow>,
    /// Optional for callers written before the tabs were stored: an absent code reads as
    /// the first tab of its panel.
    #[serde(default)]
    pub request_tab: String,
    #[serde(default)]
    pub multipart_tab: String,
    #[serde(default)]
    pub response_tab: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RestRequestUpdate {
    pub id: String,
    pub project_id: Option<String>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub body: String,
    pub body_type: String,
    pub save_response: bool,
    pub headers: Vec<RestProperty>,
    pub form: Vec<RestProperty>,
    #[serde(default)]
    pub multipart: Vec<RestProperty>,
    #[serde(default)]
    pub files: Vec<RestFileRow>,
    #[serde(default)]
    pub request_tab: String,
    #[serde(default)]
    pub multipart_tab: String,
    #[serde(default)]
    pub response_tab: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RestResponse {
    pub status: u16,
    pub status_text: String,
    /// `HTTP/1.1 200 OK` — the status line as the server sent it, version included.
    pub status_line: String,
    pub headers: Vec<RestProperty>,
    pub body: String,
    pub size: u64,
    pub duration_ms: f64,
    pub content_type: String,
    pub language: Option<String>,
    pub is_attachment: bool,
    pub filename: Option<String>,
    pub is_binary: bool,
    pub raw_request: String,
}

#[derive(Clone, Default)]
pub struct RestCancelState {
    inner: Arc<Mutex<CancelRegistry>>,
}

#[derive(Default)]
struct CancelRegistry {
    next_id: u64,
    running: HashMap<u64, oneshot::Sender<()>>,
}

impl RestCancelState {
    /// Registers a call and answers its id plus the signal to await. Every call owns a
    /// slot of its own: starting a second request must not drop the first request's
    /// sender, because a dropped sender wakes the first request as "aborted".
    fn begin(&self) -> (u64, oneshot::Receiver<()>) {
        let (sender, receiver) = oneshot::channel();
        let mut registry = self.registry();
        let id = registry.next_id;
        registry.next_id = registry.next_id.wrapping_add(1);
        registry.running.insert(id, sender);
        (id, receiver)
    }

    /// Drops only the slot of the call that created it, so a request that finishes
    /// never aborts a call started after it.
    fn clear(&self, id: u64) {
        self.registry().running.remove(&id);
    }

    /// Aborts every call still in flight and reports whether anything was running.
    fn cancel(&self) -> bool {
        let senders = {
            let mut registry = self.registry();
            std::mem::take(&mut registry.running)
        };
        senders
            .into_values()
            .map(|sender| sender.send(()).is_ok())
            .fold(false, |cancelled, sent| cancelled || sent)
    }

    fn registry(&self) -> std::sync::MutexGuard<'_, CancelRegistry> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[tauri::command(rename = "list_rest_projects", rename_all = "snake_case")]
pub fn cmd_list_rest_projects(db: tauri::State<'_, AppDb>) -> Result<Vec<RestProject>, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    list_rest_projects(&connection).map_err(|error| error.to_string())
}

#[tauri::command(rename = "create_rest_project", rename_all = "snake_case")]
pub fn cmd_create_rest_project(
    db: tauri::State<'_, AppDb>,
    name: String,
) -> Result<RestProject, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    create_rest_project(&connection, name.trim())
}

#[tauri::command(rename = "rename_rest_project", rename_all = "snake_case")]
pub fn cmd_rename_rest_project(
    db: tauri::State<'_, AppDb>,
    id: String,
    name: String,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    rename_rest_project(&connection, &id, name.trim())
}

#[tauri::command(rename = "delete_rest_project", rename_all = "snake_case")]
pub fn cmd_delete_rest_project(db: tauri::State<'_, AppDb>, id: String) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    delete_rest_project(&connection, &id)
}

#[tauri::command(rename = "list_rest_requests", rename_all = "snake_case")]
pub fn cmd_list_rest_requests(db: tauri::State<'_, AppDb>) -> Result<Vec<RestRequest>, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    list_rest_requests(&connection)
}

#[tauri::command(rename = "create_rest_request", rename_all = "snake_case")]
pub fn cmd_create_rest_request(
    db: tauri::State<'_, AppDb>,
    draft: RestRequestDraft,
) -> Result<RestRequest, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    create_rest_request(&connection, &draft)
}

#[tauri::command(rename = "update_rest_request", rename_all = "snake_case")]
pub fn cmd_update_rest_request(
    db: tauri::State<'_, AppDb>,
    request: RestRequestUpdate,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    update_rest_request(&connection, &request)
}

#[tauri::command(rename = "rename_rest_request", rename_all = "snake_case")]
pub fn cmd_rename_rest_request(
    db: tauri::State<'_, AppDb>,
    id: String,
    name: String,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    rename_rest_request(&connection, &id, name.trim())
}

#[tauri::command(rename = "delete_rest_request", rename_all = "snake_case")]
pub fn cmd_delete_rest_request(db: tauri::State<'_, AppDb>, id: String) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    delete_rest_request(&connection, &id)
}

#[tauri::command(rename = "duplicate_rest_request", rename_all = "snake_case")]
pub fn cmd_duplicate_rest_request(
    db: tauri::State<'_, AppDb>,
    id: String,
) -> Result<RestRequest, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    duplicate_rest_request(&connection, &id)
}

#[tauri::command(rename = "save_rest_response", rename_all = "snake_case")]
pub fn cmd_save_rest_response(
    db: tauri::State<'_, AppDb>,
    id: String,
    body: String,
    headers: Vec<RestProperty>,
    raw_request: String,
    status_line: String,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    save_rest_response(
        &connection,
        &id,
        &body,
        &headers,
        &raw_request,
        &status_line,
    )
}

#[tauri::command(rename = "clear_rest_response", rename_all = "snake_case")]
pub fn cmd_clear_rest_response(db: tauri::State<'_, AppDb>, id: String) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    clear_rest_response(&connection, &id)
}

#[tauri::command(rename = "execute_rest_request", rename_all = "snake_case")]
pub async fn cmd_execute_rest_request(
    cancel: tauri::State<'_, RestCancelState>,
    db: tauri::State<'_, AppDb>,
    app: tauri::AppHandle,
    method: String,
    url: String,
    headers: Vec<RestProperty>,
    body: String,
    body_type: String,
    form: Option<Vec<RestProperty>>,
    multipart: Option<Vec<RestProperty>>,
    files: Option<Vec<RestFileRow>>,
) -> Result<RestResponse, String> {
    let form = form.unwrap_or_default();
    let multipart = multipart.unwrap_or_default();
    let files = files.unwrap_or_default();
    let values = load_request_values(
        &db, &app, &url, &headers, &body, &body_type, &form, &multipart,
    )
    .await?;
    let PreparedCall {
        method,
        url,
        headers,
        body: request_body,
        raw_request,
    } = prepare_call(
        &method, &url, &headers, &body, &body_type, &form, &multipart, &files, &values,
    )?;
    let client = build_client()?;
    let (cancel_id, receiver) = cancel.begin();

    let mut builder = client.request(method, url);
    for (name, value) in &headers {
        builder = builder.header(name, value);
    }
    if !request_body.is_empty() {
        builder = builder.body(request_body);
    }

    let operation = async move {
        let started = Instant::now();
        let response = builder
            .send()
            .await
            .map_err(|error| format!("Request failed: {error}"))?;
        let duration_ms = started.elapsed().as_secs_f64() * 1000.0;
        let status = response.status();
        let version = response.version();
        let headers = response_headers(&response);
        let content_type = header_value(&headers, "content-type");
        let disposition = header_value(&headers, "content-disposition");
        let is_attachment = is_attachment_disposition(&disposition);
        let filename = filename_from_content_disposition(&disposition);
        let content_length = response.content_length();

        let mut body_text = String::new();
        let mut size = content_length.unwrap_or(0);
        let mut is_binary = false;
        let mut language = language_for_content_type(&content_type);

        if !is_attachment && (content_type.is_empty() || is_text_content_type(&content_type)) {
            let bytes = response
                .bytes()
                .await
                .map_err(|error| format!("Could not read the response: {error}"))?;
            size = bytes.len() as u64;
            match String::from_utf8(bytes.to_vec()) {
                Ok(text) => {
                    language = language_for_body(&content_type, &text);
                    body_text = text;
                }
                Err(_) => {
                    is_binary = true;
                    language = None;
                }
            }
        } else if !is_attachment {
            is_binary = true;
            language = None;
        }

        if is_attachment {
            language = None;
            is_binary = true;
        }

        Ok::<RestResponse, String>(RestResponse {
            status: status.as_u16(),
            status_text: status.canonical_reason().unwrap_or("").to_string(),
            status_line: build_status_line(version, status),
            headers,
            body: body_text,
            size,
            duration_ms,
            content_type,
            language,
            is_attachment,
            filename,
            is_binary,
            raw_request,
        })
    };

    let result = tokio::select! {
        result = operation => result,
        _ = receiver => Err("Request aborted".to_string()),
    };
    cancel.clear(cancel_id);
    result
}

#[tauri::command(rename = "cancel_rest_request", rename_all = "snake_case")]
pub fn cmd_cancel_rest_request(cancel: tauri::State<'_, RestCancelState>) -> bool {
    cancel.cancel()
}

#[tauri::command(rename = "download_rest_response", rename_all = "snake_case")]
pub async fn cmd_download_rest_response(
    db: tauri::State<'_, AppDb>,
    app: tauri::AppHandle,
    method: String,
    url: String,
    headers: Vec<RestProperty>,
    body: String,
    body_type: String,
    form: Option<Vec<RestProperty>>,
    multipart: Option<Vec<RestProperty>>,
    files: Option<Vec<RestFileRow>>,
    path: String,
) -> Result<u64, String> {
    let form = form.unwrap_or_default();
    let multipart = multipart.unwrap_or_default();
    let files = files.unwrap_or_default();
    let values = load_request_values(
        &db, &app, &url, &headers, &body, &body_type, &form, &multipart,
    )
    .await?;
    let call = prepare_call(
        &method, &url, &headers, &body, &body_type, &form, &multipart, &files, &values,
    )?;
    let client = build_client()?;
    let mut builder = client.request(call.method.clone(), call.url.clone());
    for (name, value) in &call.headers {
        builder = builder.header(name, value);
    }
    if !call.body.is_empty() {
        builder = builder.body(call.body.clone());
    }
    let response = builder
        .send()
        .await
        .map_err(|error| format!("Request failed: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "Server returned {} {}",
            response.status().as_u16(),
            response.status().canonical_reason().unwrap_or("")
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("Could not read the response: {error}"))?;
    let size = bytes.len() as u64;
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(parent) = Path::new(&path).parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
        }
        std::fs::write(path, bytes).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())??;
    Ok(size)
}

pub(crate) mod body;
pub(crate) mod content;
pub(crate) mod db;
#[cfg(test)]
pub(crate) mod dbtests;
#[cfg(test)]
pub(crate) mod httptests;
pub(crate) mod prepare;
#[cfg(test)]
pub(crate) mod resttests;
pub(crate) mod subst;
pub(crate) mod tabs;
pub(crate) mod url;
pub(crate) use body::*;
pub(crate) use content::*;
pub(crate) use db::*;
pub(crate) use prepare::*;
pub(crate) use subst::*;
pub(crate) use tabs::*;
pub(crate) use url::*;
