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

pub(crate) fn next_sort_order(conn: &Connection, table: &str) -> rusqlite::Result<i64> {
    let sql = format!("SELECT COALESCE(MAX(sort_order), -1) + 1 FROM {table}");
    conn.query_row(&sql, [], |row| row.get(0))
}

/// Tab codes are stored lowercase. A value outside the panel's own list — an empty code
/// from a draft written before the tabs were stored, or a hand-edited row — reads as the
/// first tab, so the panel never renders a tab that does not exist.

pub fn read_rest_request(conn: &Connection, id: &str) -> rusqlite::Result<Option<RestRequest>> {
    let mut statement = conn.prepare(
        r#"
		SELECT id, project_id, name, method, url, body, body_type, save_response,
		       response_body, response_headers, raw_request, created_at, updated_at,
		       response_status_line, request_tab, multipart_tab, response_tab
		FROM rest_requests WHERE id = ?1
		"#,
    )?;
    let request = statement
        .query_row(params![id], |row| {
            let response_headers: String = row.get(9)?;
            Ok(RestRequest {
                id: row.get(0)?,
                project_id: row.get(1)?,
                name: row.get(2)?,
                method: row.get(3)?,
                url: row.get(4)?,
                body: row.get(5)?,
                body_type: row.get(6)?,
                save_response: row.get::<_, i64>(7)? != 0,
                response_body: row.get(8)?,
                response_headers: serde_json::from_str(&response_headers).unwrap_or_default(),
                headers: Vec::new(),
                form: Vec::new(),
                multipart: Vec::new(),
                files: Vec::new(),
                raw_request: row.get(10)?,
                response_status_line: row.get(13)?,
                request_tab: normalize_request_tab(&row.get::<_, String>(14)?),
                multipart_tab: normalize_multipart_tab(&row.get::<_, String>(15)?),
                response_tab: normalize_response_tab(&row.get::<_, String>(16)?),
                created_at: row.get(11)?,
                updated_at: row.get(12)?,
            })
        })
        .optional()?;

    match request {
        Some(mut request) => {
            request.headers = properties_for(conn, id, "header")?;
            request.form = form_for(conn, id)?;
            request.multipart = multipart_for(conn, id)?;
            request.files = files_for(conn, id)?;
            Ok(Some(request))
        }
        None => Ok(None),
    }
}

pub fn list_rest_projects(conn: &Connection) -> rusqlite::Result<Vec<RestProject>> {
    let mut statement = conn.prepare(
        "SELECT id, name, created_at FROM rest_projects ORDER BY sort_order, created_at, id",
    )?;
    let projects = statement
        .query_map([], |row| {
            Ok(RestProject {
                id: row.get(0)?,
                name: row.get(1)?,
                created_at: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(projects)
}

pub fn create_rest_project(conn: &Connection, name: &str) -> Result<RestProject, String> {
    let id = Uuid::new_v4().to_string();
    let sort_order = next_sort_order(conn, "rest_projects").map_err(|error| error.to_string())?;
    conn.execute(
        "INSERT INTO rest_projects (id, name, sort_order) VALUES (?1, ?2, ?3)",
        params![id, name, sort_order],
    )
    .map_err(|error| error.to_string())?;
    conn.query_row(
        "SELECT id, name, created_at FROM rest_projects WHERE id = ?1",
        params![id],
        |row| {
            Ok(RestProject {
                id: row.get(0)?,
                name: row.get(1)?,
                created_at: row.get(2)?,
            })
        },
    )
    .map_err(|error| error.to_string())
}

pub fn rename_rest_project(conn: &Connection, id: &str, name: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE rest_projects SET name = ?1 WHERE id = ?2",
        params![name, id],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn delete_rest_project(conn: &Connection, id: &str) -> Result<(), String> {
    let transaction = conn
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    transaction
        .execute(
            "UPDATE rest_requests SET project_id = NULL, updated_at = CURRENT_TIMESTAMP WHERE project_id = ?1",
            params![id],
        )
        .map_err(|error| error.to_string())?;
    transaction
        .execute("DELETE FROM rest_projects WHERE id = ?1", params![id])
        .map_err(|error| error.to_string())?;
    transaction.commit().map_err(|error| error.to_string())?;
    Ok(())
}

pub fn list_rest_requests(conn: &Connection) -> Result<Vec<RestRequest>, String> {
    let mut statement = conn
        .prepare("SELECT id FROM rest_requests ORDER BY sort_order, created_at, id")
        .map_err(|error| error.to_string())?;
    let ids = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| error.to_string())?;

    let mut requests = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(request) = read_rest_request(conn, &id).map_err(|error| error.to_string())? {
            requests.push(request);
        }
    }
    Ok(requests)
}

pub fn create_rest_request(
    conn: &Connection,
    draft: &RestRequestDraft,
) -> Result<RestRequest, String> {
    let id = Uuid::new_v4().to_string();
    let sort_order = next_sort_order(conn, "rest_requests").map_err(|error| error.to_string())?;
    let transaction = conn
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    transaction
        .execute(
            r#"
		INSERT INTO rest_requests
			(id, project_id, name, method, url, body, body_type, save_response, sort_order,
			 request_tab, multipart_tab, response_tab)
		VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
		"#,
            params![
                id,
                draft.project_id,
                draft.name,
                draft.method,
                draft.url,
                draft.body,
                draft.body_type,
                i64::from(draft.save_response),
                sort_order,
                normalize_request_tab(&draft.request_tab),
                normalize_multipart_tab(&draft.multipart_tab),
                normalize_response_tab(&draft.response_tab),
            ],
        )
        .map_err(|error| error.to_string())?;
    write_properties(&transaction, &id, "header", &draft.headers)
        .map_err(|error| error.to_string())?;
    write_form(&transaction, &id, &draft.form).map_err(|error| error.to_string())?;
    write_multipart(&transaction, &id, &draft.multipart).map_err(|error| error.to_string())?;
    write_files(&transaction, &id, &draft.files).map_err(|error| error.to_string())?;
    transaction.commit().map_err(|error| error.to_string())?;

    read_rest_request(conn, &id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "Could not read the created request".to_string())
}

pub fn update_rest_request(conn: &Connection, update: &RestRequestUpdate) -> Result<(), String> {
    let transaction = conn
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    let updated = transaction
        .execute(
            r#"
		UPDATE rest_requests SET
			project_id = ?2,
			name = ?3,
			method = ?4,
			url = ?5,
			body = ?6,
			body_type = ?7,
			save_response = ?8,
			request_tab = ?9,
			multipart_tab = ?10,
			response_tab = ?11,
			updated_at = CURRENT_TIMESTAMP
		WHERE id = ?1
		"#,
            params![
                update.id,
                update.project_id,
                update.name,
                update.method,
                update.url,
                update.body,
                update.body_type,
                i64::from(update.save_response),
                normalize_request_tab(&update.request_tab),
                normalize_multipart_tab(&update.multipart_tab),
                normalize_response_tab(&update.response_tab)
            ],
        )
        .map_err(|error| error.to_string())?;
    // Child rows belong to a request that exists: writing them for an unknown id would
    // leave rows nothing can read or delete.
    if updated == 0 {
        return Err("Request not found".to_string());
    }
    write_properties(&transaction, &update.id, "header", &update.headers)
        .map_err(|error| error.to_string())?;
    write_form(&transaction, &update.id, &update.form).map_err(|error| error.to_string())?;
    write_multipart(&transaction, &update.id, &update.multipart)
        .map_err(|error| error.to_string())?;
    write_files(&transaction, &update.id, &update.files).map_err(|error| error.to_string())?;
    transaction.commit().map_err(|error| error.to_string())?;
    Ok(())
}

pub fn rename_rest_request(conn: &Connection, id: &str, name: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE rest_requests SET name = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![name, id],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn delete_rest_request(conn: &Connection, id: &str) -> Result<(), String> {
    let transaction = conn
        .unchecked_transaction()
        .map_err(|error| error.to_string())?;
    transaction
        .execute(
            "DELETE FROM rest_request_properties WHERE request_id = ?1",
            params![id],
        )
        .map_err(|error| error.to_string())?;
    transaction
        .execute(
            "DELETE FROM rest_request_form WHERE request_id = ?1",
            params![id],
        )
        .map_err(|error| error.to_string())?;
    transaction
        .execute(
            "DELETE FROM rest_request_multipart WHERE request_id = ?1",
            params![id],
        )
        .map_err(|error| error.to_string())?;
    transaction
        .execute(
            "DELETE FROM rest_request_files WHERE request_id = ?1",
            params![id],
        )
        .map_err(|error| error.to_string())?;
    transaction
        .execute("DELETE FROM rest_requests WHERE id = ?1", params![id])
        .map_err(|error| error.to_string())?;
    transaction.commit().map_err(|error| error.to_string())?;
    Ok(())
}

pub fn duplicate_rest_request(conn: &Connection, id: &str) -> Result<RestRequest, String> {
    let source = read_rest_request(conn, id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "Request not found".to_string())?;
    let name = if source.name.trim().is_empty() {
        source.url.clone()
    } else {
        format!("{} copy", source.name)
    };
    let draft = RestRequestDraft {
        project_id: source.project_id,
        name,
        method: source.method,
        url: source.url,
        body: source.body,
        body_type: source.body_type,
        save_response: source.save_response,
        headers: source.headers,
        form: source.form,
        multipart: source.multipart,
        files: source.files,
        request_tab: source.request_tab,
        multipart_tab: source.multipart_tab,
        response_tab: source.response_tab,
        ..Default::default()
    };
    create_rest_request(conn, &draft)
}

pub fn save_rest_response(
    conn: &Connection,
    id: &str,
    body: &str,
    headers: &[RestProperty],
    raw_request: &str,
    status_line: &str,
) -> Result<(), String> {
    let encoded = serde_json::to_string(headers).map_err(|error| error.to_string())?;
    // An empty status line is "no status known", which is NULL rather than ''.
    let line = if status_line.is_empty() {
        None
    } else {
        Some(status_line)
    };
    conn.execute(
        r#"
		UPDATE rest_requests SET
			response_body = ?2,
			response_headers = ?3,
			raw_request = ?4,
			response_status_line = ?5,
			updated_at = CURRENT_TIMESTAMP
		WHERE id = ?1
		"#,
        params![id, body, encoded, raw_request, line],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn clear_rest_response(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute(
        r#"
		UPDATE rest_requests SET
			response_body = NULL,
			response_headers = '[]',
			raw_request = NULL,
			response_status_line = NULL,
			updated_at = CURRENT_TIMESTAMP
		WHERE id = ?1
		"#,
        params![id],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}
