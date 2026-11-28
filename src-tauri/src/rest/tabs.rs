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

use super::*;

pub(crate) fn normalize_tab(value: &str, allowed: &[&str], fallback: &str) -> String {
    let code = value.trim().to_ascii_lowercase();
    match allowed.iter().find(|candidate| **candidate == code) {
        Some(candidate) => candidate.to_string(),
        None => fallback.to_string(),
    }
}

pub fn normalize_request_tab(value: &str) -> String {
    normalize_tab(value, &["headers", "query", "cookies", "raw"], "headers")
}

pub fn normalize_multipart_tab(value: &str) -> String {
    normalize_tab(value, &["fields", "files"], "fields")
}

pub fn normalize_response_tab(value: &str) -> String {
    normalize_tab(value, &["response", "headers", "raw"], "response")
}

pub(crate) fn properties_for(
    conn: &Connection,
    request_id: &str,
    kind: &str,
) -> rusqlite::Result<Vec<RestProperty>> {
    let mut statement = conn.prepare(
        "SELECT name, value FROM rest_request_properties WHERE request_id = ?1 AND kind = ?2 ORDER BY sort_order, id",
    )?;
    let rows = statement
        .query_map(params![request_id, kind], |row| {
            Ok(RestProperty {
                name: row.get(0)?,
                value: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(crate) fn write_properties(
    conn: &Connection,
    request_id: &str,
    kind: &str,
    rows: &[RestProperty],
) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM rest_request_properties WHERE request_id = ?1 AND kind = ?2",
        params![request_id, kind],
    )?;
    let mut statement = conn.prepare(
        "INSERT INTO rest_request_properties (request_id, kind, name, value, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for (index, property) in rows.iter().enumerate() {
        if property.name.trim().is_empty() {
            continue;
        }
        statement.execute(params![
            request_id,
            kind,
            property.name,
            property.value,
            index as i64
        ])?;
    }
    Ok(())
}

pub(crate) fn form_for(conn: &Connection, request_id: &str) -> rusqlite::Result<Vec<RestProperty>> {
    let mut statement = conn.prepare(
        "SELECT name, value FROM rest_request_form WHERE request_id = ?1 ORDER BY sort_order, id",
    )?;
    let rows = statement
        .query_map(params![request_id], |row| {
            Ok(RestProperty {
                name: row.get(0)?,
                value: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(crate) fn write_form(
    conn: &Connection,
    request_id: &str,
    rows: &[RestProperty],
) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM rest_request_form WHERE request_id = ?1",
        params![request_id],
    )?;
    let mut statement = conn.prepare(
        "INSERT INTO rest_request_form (request_id, name, value, sort_order) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (index, property) in rows.iter().enumerate() {
        if property.name.trim().is_empty() {
            continue;
        }
        statement.execute(params![
            request_id,
            property.name,
            property.value,
            index as i64
        ])?;
    }
    Ok(())
}

/// The Form tab's field table, stored apart from the Form-encode rows so switching
/// between the two tabs never rewrites either one.

pub(crate) fn multipart_for(
    conn: &Connection,
    request_id: &str,
) -> rusqlite::Result<Vec<RestProperty>> {
    let mut statement = conn.prepare(
        "SELECT name, value FROM rest_request_multipart WHERE request_id = ?1 ORDER BY sort_order, id",
    )?;
    let rows = statement
        .query_map(params![request_id], |row| {
            Ok(RestProperty {
                name: row.get(0)?,
                value: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(crate) fn write_multipart(
    conn: &Connection,
    request_id: &str,
    rows: &[RestProperty],
) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM rest_request_multipart WHERE request_id = ?1",
        params![request_id],
    )?;
    let mut statement = conn.prepare(
        "INSERT INTO rest_request_multipart (request_id, name, value, sort_order) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (index, property) in rows.iter().enumerate() {
        if property.name.trim().is_empty() {
            continue;
        }
        statement.execute(params![
            request_id,
            property.name,
            property.value,
            index as i64
        ])?;
    }
    Ok(())
}

pub(crate) fn files_for(conn: &Connection, request_id: &str) -> rusqlite::Result<Vec<RestFileRow>> {
    let mut statement = conn.prepare(
        "SELECT name, path, filename FROM rest_request_files WHERE request_id = ?1 ORDER BY sort_order, id",
    )?;
    let rows = statement
        .query_map(params![request_id], |row| {
            Ok(RestFileRow {
                name: row.get(0)?,
                path: row.get(1)?,
                filename: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// File rows keep only the path and the display name, so a row whose name is blank has
/// nothing to attach to and is not stored — the client reports it as `name-required`.

pub(crate) fn write_files(
    conn: &Connection,
    request_id: &str,
    rows: &[RestFileRow],
) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM rest_request_files WHERE request_id = ?1",
        params![request_id],
    )?;
    let mut statement = conn.prepare(
        "INSERT INTO rest_request_files (request_id, name, path, filename, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for (index, file) in rows.iter().enumerate() {
        if file.name.trim().is_empty() {
            continue;
        }
        statement.execute(params![
            request_id,
            file.name,
            file.path,
            file.filename,
            index as i64
        ])?;
    }
    Ok(())
}

pub(crate) async fn load_request_values(
    db: &tauri::State<'_, AppDb>,
    app: &tauri::AppHandle,
    url: &str,
    headers: &[RestProperty],
    body: &str,
    body_type: &str,
    form: &[RestProperty],
    multipart: &[RestProperty],
) -> Result<VarValues, String> {
    let parsed = normalize_url_with_vars(url)?;
    let names = referenced_var_names(&parsed, headers, body, body_type, form, multipart);
    if names.is_empty() {
        return Ok(VarValues::default());
    }
    let database = db.inner().clone();
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let connection = database.conn.lock().map_err(|error| error.to_string())?;
        vars::load_values(&connection, &vars::KeyringSecrets::new(handle), &names)
    })
    .await
    .map_err(|error| error.to_string())?
}
