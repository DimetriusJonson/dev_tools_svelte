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
use crate::rest::*;
use crate::vars::{self, VarValues};

use crate::rest::{body, content, db, prepare, subst, tabs, url};

#[tauri::command(rename = "list_rest_projects", rename_all = "snake_case")]
pub(crate) fn cmd_list_rest_projects(
    db: tauri::State<'_, AppDb>,
) -> Result<Vec<RestProject>, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    list_rest_projects(&connection).map_err(|error| error.to_string())
}

#[tauri::command(rename = "create_rest_project", rename_all = "snake_case")]
pub(crate) fn cmd_create_rest_project(
    db: tauri::State<'_, AppDb>,
    name: String,
) -> Result<RestProject, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    create_rest_project(&connection, name.trim())
}

#[tauri::command(rename = "rename_rest_project", rename_all = "snake_case")]
pub(crate) fn cmd_rename_rest_project(
    db: tauri::State<'_, AppDb>,
    id: String,
    name: String,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    rename_rest_project(&connection, &id, name.trim())
}

#[tauri::command(rename = "delete_rest_project", rename_all = "snake_case")]
pub(crate) fn cmd_delete_rest_project(
    db: tauri::State<'_, AppDb>,
    id: String,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    delete_rest_project(&connection, &id)
}

#[tauri::command(rename = "list_rest_requests", rename_all = "snake_case")]
pub(crate) fn cmd_list_rest_requests(
    db: tauri::State<'_, AppDb>,
) -> Result<Vec<RestRequest>, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    list_rest_requests(&connection)
}

#[tauri::command(rename = "create_rest_request", rename_all = "snake_case")]
pub(crate) fn cmd_create_rest_request(
    db: tauri::State<'_, AppDb>,
    draft: RestRequestDraft,
) -> Result<RestRequest, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    create_rest_request(&connection, &draft)
}

#[tauri::command(rename = "update_rest_request", rename_all = "snake_case")]
pub(crate) fn cmd_update_rest_request(
    db: tauri::State<'_, AppDb>,
    request: RestRequestUpdate,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    update_rest_request(&connection, &request)
}

#[tauri::command(rename = "rename_rest_request", rename_all = "snake_case")]
pub(crate) fn cmd_rename_rest_request(
    db: tauri::State<'_, AppDb>,
    id: String,
    name: String,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    rename_rest_request(&connection, &id, name.trim())
}

#[tauri::command(rename = "delete_rest_request", rename_all = "snake_case")]
pub(crate) fn cmd_delete_rest_request(
    db: tauri::State<'_, AppDb>,
    id: String,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    delete_rest_request(&connection, &id)
}

#[tauri::command(rename = "duplicate_rest_request", rename_all = "snake_case")]
pub(crate) fn cmd_duplicate_rest_request(
    db: tauri::State<'_, AppDb>,
    id: String,
) -> Result<RestRequest, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    duplicate_rest_request(&connection, &id)
}

#[tauri::command(rename = "save_rest_response", rename_all = "snake_case")]
pub(crate) fn cmd_save_rest_response(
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
pub(crate) fn cmd_clear_rest_response(
    db: tauri::State<'_, AppDb>,
    id: String,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    clear_rest_response(&connection, &id)
}

#[tauri::command(rename = "execute_rest_request", rename_all = "snake_case")]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn cmd_execute_rest_request(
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
pub(crate) fn cmd_cancel_rest_request(cancel: tauri::State<'_, RestCancelState>) -> bool {
    cancel.cancel()
}

#[tauri::command(rename = "download_rest_response", rename_all = "snake_case")]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn cmd_download_rest_response(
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
