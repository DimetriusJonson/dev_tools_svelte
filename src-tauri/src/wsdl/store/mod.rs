//! Persistence for imported WSDL files and the per-operation request state.
//!
//! Every function here takes the mutex-guarded connection through `AppDb` and
//! delegates the actual SQL to a `&Connection` helper, so the same code runs
//! against an in-memory database in tests.

use crate::db::AppDb;
use crate::rest::{normalize_rest_url, RestProperty};
use crate::wsdl::parser::{fetch_wsdl, parse_wsdl};
use crate::wsdl::{
    WsdlFetchState, WsdlFileSummary, WsdlImportResult, WsdlOperationDetail, WsdlOperationInput,
    WsdlProject, SOAP_VERSION_12,
};

/// Turns a poisoned lock into the message the frontend shows.
fn lock_error<T>(error: std::sync::PoisonError<T>) -> String {
    error.to_string()
}

/// An id part is a WSDL name; XML names never contain `:`, so this separator
/// cannot be confused with a name and the parts stay readable.
const ID_SEPARATOR: &str = "::";

/// The service id of a file, deterministic in its name so a re-import of the
/// same URL produces the same ids and the saved operation state survives.
pub(crate) fn service_id(file_id: &str, name: &str) -> String {
    format!("{file_id}{ID_SEPARATOR}{name}")
}

/// The operation id of a service, deterministic for the same reason.
pub(crate) fn operation_id(service: &str, name: &str) -> String {
    format!("{service}{ID_SEPARATOR}{name}")
}

/// Header rows are stored as JSON, like the REST response headers.
pub(crate) fn encode_headers(rows: &[RestProperty]) -> Result<String, String> {
    serde_json::to_string(rows).map_err(|error| error.to_string())
}

pub(crate) fn decode_headers(text: &str) -> Vec<RestProperty> {
    serde_json::from_str(text).unwrap_or_default()
}

/// A `SoapAction` value is quoted exactly once, never doubled, and an empty
/// action stays empty. Mirrors `utils/wsdl.ts::soapActionForCall`.
pub(crate) fn soap_action_for_call(action: &str) -> String {
    if action.is_empty() || action.starts_with('"') {
        return action.to_string();
    }
    format!("\"{action}\"")
}

/// The rows a binding mandates: 1.1 pins `Content-Type` and `SOAPAction`,
/// 1.2 pins one `Content-Type` carrying the action as an attribute. Mirrors
/// `utils/wsdl.ts::lockedHeadersFor`.
pub(crate) fn locked_headers(version: &str, action: &str) -> Vec<RestProperty> {
    let quoted = soap_action_for_call(action);

    if version == SOAP_VERSION_12 {
        let value = if action.is_empty() {
            "application/soap+xml; charset=utf-8".to_string()
        } else {
            format!("application/soap+xml; charset=utf-8; action={quoted}")
        };
        return vec![RestProperty {
            name: "Content-Type".to_string(),
            value,
        }];
    }

    vec![
        RestProperty {
            name: "Content-Type".to_string(),
            value: "text/xml; charset=utf-8".to_string(),
        },
        RestProperty {
            name: "SOAPAction".to_string(),
            value: quoted,
        },
    ]
}

/// Names of the mandatory rows, lowercased for the case-insensitive clash check.
pub(crate) fn locked_header_names(version: &str, action: &str) -> Vec<String> {
    locked_headers(version, action)
        .iter()
        .map(|row| row.name.to_lowercase())
        .collect()
}

/// The rows worth persisting: a blank name never reaches the wire, and a row
/// repeating a mandatory name is dropped rather than duplicated, because the
/// locked rows are recomputed from the file on every load. Mirrors
/// `utils/wsdl.ts::editableForSave`.
pub(crate) fn editable_for_save(
    version: &str,
    action: &str,
    rows: &[RestProperty],
) -> Vec<RestProperty> {
    let names = locked_header_names(version, action);
    rows.iter()
        .filter(|row| {
            !row.name.trim().is_empty() && !names.contains(&row.name.trim().to_lowercase())
        })
        .map(|row| RestProperty {
            name: row.name.trim().to_string(),
            value: row.value.clone(),
        })
        .collect()
}

/// Mandatory rows first, then the user rows in the order they were typed.
/// Mirrors `utils/wsdl.ts::mergeLockedHeaders`.
pub(crate) fn merge_locked_headers(
    mandatory: &[RestProperty],
    user: &[RestProperty],
) -> Vec<RestProperty> {
    let mut rows: Vec<RestProperty> = mandatory.to_vec();
    rows.extend(
        user.iter()
            .filter(|row| !row.name.trim().is_empty())
            .map(|row| RestProperty {
                name: row.name.trim().to_string(),
                value: row.value.clone(),
            }),
    );
    rows
}

pub(crate) fn list_projects(db: tauri::State<'_, AppDb>) -> Result<Vec<WsdlProject>, String> {
    let connection = db.conn.lock().map_err(lock_error)?;
    select_projects(&connection)
}

pub(crate) fn create_project(
    db: tauri::State<'_, AppDb>,
    name: String,
) -> Result<WsdlProject, String> {
    let connection = db.conn.lock().map_err(lock_error)?;
    insert_project(&connection, name.trim())
}

pub(crate) fn rename_project(
    db: tauri::State<'_, AppDb>,
    id: String,
    name: String,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(lock_error)?;
    rename_project_row(&connection, &id, name.trim())
}

pub(crate) fn delete_project(db: tauri::State<'_, AppDb>, id: String) -> Result<(), String> {
    let connection = db.conn.lock().map_err(lock_error)?;
    remove_project(&connection, &id)
}

pub(crate) fn list_files(db: tauri::State<'_, AppDb>) -> Result<Vec<WsdlFileSummary>, String> {
    let connection = db.conn.lock().map_err(lock_error)?;
    select_files(&connection)
}

/// Fetches a WSDL and writes it, its services, operations and endpoints.
///
/// The network work happens before the connection is locked, so a slow server
/// does not block every other command. Nothing is written when the fetch or the
/// parse fails: a broken document leaves the previously imported file intact.
///
/// `reset_templates` rewrites the request bodies of the file's operations from the
/// freshly generated templates. The frontend only sends `true` after the user has
/// agreed to lose their edits.
pub(crate) async fn import_file(
    db: tauri::State<'_, AppDb>,
    cancel: tauri::State<'_, WsdlFetchState>,
    project_id: String,
    url: String,
    reset_templates: bool,
) -> Result<WsdlImportResult, String> {
    let waiter = cancel.begin();
    let queued = cancel.take_pending();

    let endpoint = match normalize_rest_url(&url) {
        Ok(endpoint) => endpoint,
        Err(error) => {
            cancel.clear();
            return Err(format!("not-url: {error}"));
        }
    };

    let source = match fetch_wsdl(queued, waiter, endpoint.as_str()).await {
        Ok(source) => source,
        Err(error) => {
            cancel.clear();
            return Err(error);
        }
    };
    cancel.clear();

    let parsed = parse_wsdl(&source)?;

    let mut connection = db.conn.lock().map_err(lock_error)?;
    persist_file(
        &mut connection,
        &project_id,
        &endpoint,
        &source,
        &parsed,
        reset_templates,
    )
}

/// How many request bodies of a file were written by the user rather than left as the
/// generated template. The refresh reads this before it fetches anything, so a dialog
/// the user cancels never touches the database or the network.
pub(crate) fn count_edited_templates(
    db: tauri::State<'_, AppDb>,
    id: String,
) -> Result<i64, String> {
    let connection = db.conn.lock().map_err(lock_error)?;
    edited_templates_count(&connection, &id)
}

pub(crate) fn delete_file(db: tauri::State<'_, AppDb>, id: String) -> Result<(), String> {
    let connection = db.conn.lock().map_err(lock_error)?;
    remove_file(&connection, &id)
}

/// Reads one operation with its endpoints and its saved state, creating the
/// state row on first open and re-applying the headers the binding mandates.
pub(crate) fn get_operation(
    db: tauri::State<'_, AppDb>,
    operation_id: String,
) -> Result<WsdlOperationDetail, String> {
    let connection = db.conn.lock().map_err(lock_error)?;
    select_operation_detail(&connection, &operation_id)
}

/// Stores what the user typed for one operation: the selected endpoint, the
/// body, the editable headers and the save flag. The response columns keep
/// whatever they already held, and headers that clash with the binding's
/// mandatory rows are dropped here rather than sent twice.
pub(crate) fn save_operation_state(
    db: tauri::State<'_, AppDb>,
    input: WsdlOperationInput,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(lock_error)?;
    persist_state(&connection, &input)
}

/// Keeps the answer of a finished call so the operation shows it again later.
pub(crate) fn save_response(
    db: tauri::State<'_, AppDb>,
    operation_id: String,
    body: String,
    headers: Vec<RestProperty>,
    raw_request: String,
    status_line: Option<String>,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(lock_error)?;
    store_response(
        &connection,
        &operation_id,
        &body,
        &headers,
        &raw_request,
        status_line.as_deref().unwrap_or_default(),
    )
}

/// Empties the stored answer without touching the request the user wrote.
pub(crate) fn clear_response(
    db: tauri::State<'_, AppDb>,
    operation_id: String,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(lock_error)?;
    drop_response(&connection, &operation_id)
}

pub(crate) mod persist;
/// Where the next row of a table sits in the order the explorer shows it.
pub(crate) mod rows;
pub(crate) mod state;
use persist::*;
use rows::*;
use state::*;

#[cfg(test)]
pub(crate) mod storetests;
