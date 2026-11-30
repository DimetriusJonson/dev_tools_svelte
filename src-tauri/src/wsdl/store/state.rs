//! Persistence for imported WSDL files and the per-operation request state.
//!
//! Every function here takes the mutex-guarded connection through `AppDb` and
//! delegates the actual SQL to a `&Connection` helper, so the same code runs
//! against an in-memory database in tests.

use rusqlite::{params, Connection, OptionalExtension};

use crate::rest::RestProperty;
use crate::wsdl::{WsdlOperationDetail, WsdlOperationInput, WsdlState, SOAP_VERSION_11};

use super::*;

/// The two columns the request needs from an operation row, or the message the
/// frontend shows when the operation is no longer in the database.
pub(crate) fn operation_keys(
    conn: &Connection,
    operation_id: &str,
) -> Result<(String, String), String> {
    conn.query_row(
        "SELECT soap_action, input_template FROM wsdl_operations WHERE id = ?1",
        params![operation_id],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
    )
    .optional()
    .map_err(|error| error.to_string())?
    .ok_or_else(|| format!("not-found: no WSDL operation with id {operation_id}"))
}

/// The SOAP version a call runs under: the version of the endpoint the state has
/// selected, else of the first endpoint, else the WSDL default.
pub(crate) fn version_of(
    conn: &Connection,
    operation_id: &str,
    endpoint_id: &str,
) -> Result<String, String> {
    if !endpoint_id.is_empty() {
        if let Some(version) = conn
            .query_row(
                "SELECT soap_version FROM wsdl_endpoints WHERE id = ?1",
                params![endpoint_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|error| error.to_string())?
        {
            return Ok(version);
        }
    }

    Ok(conn
        .query_row(
            "SELECT soap_version FROM wsdl_endpoints WHERE operation_id = ?1 ORDER BY sort_order, id",
            params![operation_id],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| error.to_string())?
        .unwrap_or_else(|| SOAP_VERSION_11.to_string()))
}

pub(crate) fn endpoint_ids(conn: &Connection, operation_id: &str) -> Result<Vec<String>, String> {
    Ok(select_endpoints(conn, operation_id)?
        .into_iter()
        .map(|endpoint| endpoint.id)
        .collect())
}

pub(crate) fn read_state(
    conn: &Connection,
    operation_id: &str,
) -> Result<Option<WsdlState>, String> {
    conn.query_row(
        "SELECT COALESCE(endpoint_id, ''), request_body, headers, save_response, COALESCE(response_body, ''), response_headers, COALESCE(raw_request, ''), COALESCE(response_status_line, '') FROM wsdl_operation_state WHERE operation_id = ?1",
        params![operation_id],
        |row| {
            let headers: String = row.get(2)?;
            let response_headers: String = row.get(5)?;
            Ok(WsdlState {
                endpoint_id: row.get(0)?,
                request_body: row.get(1)?,
                headers: decode_headers(&headers),
                save_response: row.get(3)?,
                response_body: row.get(4)?,
                response_headers: decode_headers(&response_headers),
                raw_request: row.get(6)?,
                response_status_line: row.get(7)?,
            })
        },
    )
    .optional()
    .map_err(|error| error.to_string())
}

/// The state row of an operation, written when it is missing: an operation is
/// opened with the generated template, the first endpoint and the headers the
/// binding mandates.
pub(crate) fn write_state(
    conn: &Connection,
    operation_id: &str,
    state: &WsdlState,
) -> Result<(), String> {
    let headers = encode_headers(&state.headers)?;
    let response_headers = encode_headers(&state.response_headers)?;

    conn.execute(
        "INSERT INTO wsdl_operation_state (operation_id, endpoint_id, request_body, headers, save_response, response_body, response_headers, raw_request, response_status_line, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, CURRENT_TIMESTAMP) ON CONFLICT(operation_id) DO UPDATE SET endpoint_id = excluded.endpoint_id, request_body = excluded.request_body, headers = excluded.headers, save_response = excluded.save_response, response_body = excluded.response_body, response_headers = excluded.response_headers, raw_request = excluded.raw_request, response_status_line = excluded.response_status_line, updated_at = CURRENT_TIMESTAMP",
        params![
            operation_id,
            state.endpoint_id,
            state.request_body,
            headers,
            state.save_response,
            state.response_body,
            response_headers,
            state.raw_request,
            optional_status_line(&state.response_status_line)
        ],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// A state row shape for an operation that has never been opened.
pub(crate) fn empty_state() -> WsdlState {
    WsdlState {
        endpoint_id: String::new(),
        request_body: String::new(),
        headers: Vec::new(),
        save_response: false,
        response_body: String::new(),
        response_headers: Vec::new(),
        raw_request: String::new(),
        response_status_line: String::new(),
    }
}

/// Reads an operation with its endpoints and its state. The first open creates
/// the state row, and the mandatory headers are always recomputed from the
/// operation's action and the selected endpoint's version.
pub(crate) fn select_operation_detail(
    conn: &Connection,
    operation_id: &str,
) -> Result<WsdlOperationDetail, String> {
    let row = conn
        .query_row(
            "SELECT o.name, o.service_id, s.name, o.soap_action, o.input_element, o.output_element, o.input_template FROM wsdl_operations o JOIN wsdl_services s ON s.id = o.service_id WHERE o.id = ?1",
            params![operation_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                ))
            },
        )
        .optional()
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("not-found: no WSDL operation with id {operation_id}"))?;

    let (
        name,
        service_id,
        service_name,
        soap_action,
        input_element,
        output_element,
        input_template,
    ) = row;

    let mut endpoints = select_endpoints(conn, operation_id)?;
    let first = endpoints
        .first()
        .map(|endpoint| endpoint.id.clone())
        .unwrap_or_default();

    let mut state = match read_state(conn, operation_id)? {
        Some(state) => state,
        // The first open of an operation writes the generated template and the
        // first endpoint; the headers are rebuilt below from the real version.
        None => WsdlState {
            endpoint_id: first.clone(),
            request_body: input_template.clone(),
            ..empty_state()
        },
    };

    // An endpoint id the operation does not own — one a re-import replaced — is
    // not remembered: the selection falls back to the first endpoint, and the
    // version the headers are built from follows the value written here.
    if !endpoints
        .iter()
        .any(|endpoint| endpoint.id == state.endpoint_id)
    {
        state.endpoint_id = first;
    }

    let version = version_of(conn, operation_id, &state.endpoint_id)?;
    let locked = locked_headers(&version, &soap_action);

    state.headers = merge_locked_headers(
        &locked,
        &editable_for_save(&version, &soap_action, &state.headers),
    );

    // Reading an operation is also what canonicalizes its row, so a row written
    // by an older build or by a re-import ends up with the headers the file
    // mandates and a selection that exists.
    write_state(conn, operation_id, &state)?;

    for endpoint in endpoints.iter_mut() {
        endpoint.soap_action = soap_action.clone();
    }

    Ok(WsdlOperationDetail {
        id: operation_id.to_string(),
        name,
        service_id,
        service_name,
        soap_version: version,
        soap_action,
        input_element,
        output_element,
        input_template,
        endpoints,
        state,
    })
}

/// Stores what the user typed, keeping the stored answer untouched. A selected
/// endpoint that is not part of the operation is cleared rather than remembered,
/// because a re-import can replace it.
pub(crate) fn persist_state(conn: &Connection, input: &WsdlOperationInput) -> Result<(), String> {
    let (soap_action, _) = operation_keys(conn, &input.operation_id)?;

    let ids = endpoint_ids(conn, &input.operation_id)?;
    let endpoint_id = if ids.contains(&input.endpoint_id) {
        input.endpoint_id.clone()
    } else {
        String::new()
    };

    let version = version_of(conn, &input.operation_id, &endpoint_id)?;
    let locked = locked_headers(&version, &soap_action);
    let stored = read_state(conn, &input.operation_id)?.unwrap_or_else(empty_state);

    let state = WsdlState {
        endpoint_id,
        request_body: input.request_body.clone(),
        headers: merge_locked_headers(
            &locked,
            &editable_for_save(&version, &soap_action, &input.headers),
        ),
        save_response: input.save_response,
        ..stored
    };

    write_state(conn, &input.operation_id, &state)
}

/// Counts the operations of a file whose saved request body is text the user wrote
/// themselves: a body that differs from the template the last import generated and is
/// not blank. A state row exists only after the operation was opened, so an operation
/// nobody has seen can never count as edited. The refresh asks with this number before
/// it re-fetches, so answering «Отмена» leaves the database untouched.
pub(crate) fn edited_templates_count(conn: &Connection, file_id: &str) -> Result<i64, String> {
    conn.query_row(
        "SELECT COUNT(*) FROM wsdl_operations o JOIN wsdl_services s ON s.id = o.service_id \
         JOIN wsdl_operation_state st ON st.operation_id = o.id WHERE s.file_id = ?1 \
         AND trim(st.request_body) <> '' AND st.request_body <> o.input_template",
        params![file_id],
        |row| row.get::<_, i64>(0),
    )
    .map_err(|error| error.to_string())
}

/// Keeps the answer of a finished call so the operation shows it again later.
pub(crate) fn store_response(
    conn: &Connection,
    operation_id: &str,
    body: &str,
    headers: &[RestProperty],
    raw_request: &str,
    status_line: &str,
) -> Result<(), String> {
    operation_keys(conn, operation_id)?;
    let stored = read_state(conn, operation_id)?.unwrap_or_else(empty_state);

    let state = WsdlState {
        response_body: body.to_string(),
        response_headers: headers.to_vec(),
        raw_request: raw_request.to_string(),
        response_status_line: status_line.to_string(),
        ..stored
    };
    write_state(conn, operation_id, &state)
}

/// Empties the stored answer without touching the request the user wrote.
pub(crate) fn drop_response(conn: &Connection, operation_id: &str) -> Result<(), String> {
    operation_keys(conn, operation_id)?;
    let stored = read_state(conn, operation_id)?.unwrap_or_else(empty_state);

    let state = WsdlState {
        response_body: String::new(),
        response_headers: Vec::new(),
        raw_request: String::new(),
        response_status_line: String::new(),
        ..stored
    };
    write_state(conn, operation_id, &state)
}
