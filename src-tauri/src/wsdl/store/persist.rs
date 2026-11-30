//! Persistence for imported WSDL files and the per-operation request state.
//!
//! Every function here takes the mutex-guarded connection through `AppDb` and
//! delegates the actual SQL to a `&Connection` helper, so the same code runs
//! against an in-memory database in tests.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::wsdl::parser::{ParsedFile, XmlDom};
use crate::wsdl::xsd::{body_template, XsdIndex};
use crate::wsdl::{
    WsdlEndpoint, WsdlFileRow, WsdlFileSummary, WsdlImportResult, WsdlOperation, WsdlService,
    SOAP_VERSION_11,
};

use super::*;

/// Deletes a project together with everything it owns. The schema declares no
/// foreign keys, so the cascade is written out here.
pub(crate) fn remove_project(conn: &Connection, id: &str) -> Result<(), String> {
    let mut statement = conn
        .prepare("SELECT id FROM wsdl_files WHERE project_id = ?1")
        .map_err(|error| error.to_string())?;
    let files = statement
        .query_map(params![id], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| error.to_string())?;

    for file in files {
        remove_file(conn, &file)?;
    }
    conn.execute("DELETE FROM wsdl_projects WHERE id = ?1", params![id])
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// The `wsdl_files` rows without the document text the explorer never shows.
pub(crate) fn select_file_rows(conn: &Connection) -> Result<Vec<WsdlFileRow>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, COALESCE(project_id, ''), name, source_url, parse_warnings, imported_at
             FROM wsdl_files ORDER BY sort_order, imported_at, id",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            let warnings: String = row.get(4)?;
            Ok(WsdlFileRow {
                id: row.get(0)?,
                project_id: row.get(1)?,
                name: row.get(2)?,
                source_url: row.get(3)?,
                warnings: serde_json::from_str(&warnings).unwrap_or_default(),
                imported_at: row.get(5)?,
            })
        })
        .map_err(|error| error.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

pub(crate) fn select_files(conn: &Connection) -> Result<Vec<WsdlFileSummary>, String> {
    let mut summaries = Vec::new();
    for row in select_file_rows(conn)? {
        let services = select_tree(conn, &row.id)?;
        summaries.push(WsdlFileSummary {
            id: row.id,
            project_id: row.project_id,
            name: row.name,
            source_url: row.source_url,
            warnings: row.warnings,
            services,
            imported_at: row.imported_at,
        });
    }
    Ok(summaries)
}

/// The service/operation tree of one file. An operation reports the SOAP
/// version of its first endpoint because every endpoint of one operation is
/// merged into that single row.
pub(crate) fn select_tree(conn: &Connection, file_id: &str) -> Result<Vec<WsdlService>, String> {
    let services = select_services(conn, file_id)?;

    let mut tree = Vec::with_capacity(services.len());
    for (id, name) in services {
        let operations = select_operations(conn, &id)?;

        let mut entries = Vec::with_capacity(operations.len());
        for (operation_id, name, soap_action) in operations {
            let endpoints = select_endpoints(conn, &operation_id)?;
            entries.push(WsdlOperation {
                soap_version: endpoints
                    .first()
                    .map(|endpoint| endpoint.soap_version.clone())
                    .unwrap_or_else(|| SOAP_VERSION_11.to_string()),
                endpoint_count: endpoints.len(),
                id: operation_id,
                name,
                soap_action,
            });
        }

        tree.push(WsdlService {
            id,
            name,
            operations: entries,
        });
    }
    Ok(tree)
}

pub(crate) fn select_services(
    conn: &Connection,
    file_id: &str,
) -> Result<Vec<(String, String)>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, name FROM wsdl_services WHERE file_id = ?1 ORDER BY sort_order, name, id",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![file_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

pub(crate) fn select_operations(
    conn: &Connection,
    service_id: &str,
) -> Result<Vec<(String, String, String)>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, name, soap_action FROM wsdl_operations WHERE service_id = ?1 ORDER BY sort_order, name, id",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![service_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

pub(crate) fn select_endpoints(
    conn: &Connection,
    operation_id: &str,
) -> Result<Vec<WsdlEndpoint>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, url, soap_version, binding, port_name FROM wsdl_endpoints WHERE operation_id = ?1 ORDER BY sort_order, id",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![operation_id], |row| {
            Ok(WsdlEndpoint {
                id: row.get(0)?,
                url: row.get(1)?,
                soap_version: row.get(2)?,
                soap_action: String::new(),
                port_name: row.get(4)?,
                binding_name: row.get(3)?,
            })
        })
        .map_err(|error| error.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}
/// Deletes a file and everything it owns. The schema declares no foreign keys,
/// so the cascade is written out here; the saved states go with the file because
/// their operation ids can no longer be resolved.
pub(crate) fn remove_file(conn: &Connection, id: &str) -> Result<(), String> {
    let tree = "operation_id IN (SELECT o.id FROM wsdl_operations o JOIN wsdl_services s ON s.id = o.service_id WHERE s.file_id = ?1)";
    // The states go first: every statement below finds its rows through the tree,
    // so the tree has to still exist while the states are looked up. The pane sizes of
    // the operations are keyed by their id, so they go with the same tree.
    for sql in [
        &format!("DELETE FROM wsdl_operation_state WHERE {tree}"),
        &format!(
            "DELETE FROM layout_state WHERE key IN (SELECT '{prefix}' || o.id FROM wsdl_operations o \
             JOIN wsdl_services s ON s.id = o.service_id WHERE s.file_id = ?1)",
            prefix = crate::layout::OPERATION_KEY_PREFIX
        ),
        &format!("DELETE FROM wsdl_endpoints WHERE {tree}"),
        "DELETE FROM wsdl_operations WHERE service_id IN (SELECT id FROM wsdl_services WHERE file_id = ?1)",
        "DELETE FROM wsdl_services WHERE file_id = ?1",
        "DELETE FROM wsdl_files WHERE id = ?1",
    ] {
        conn.execute(sql, params![id]).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Deletes the tree of a file but keeps its `wsdl_files` row and its saved
/// operation states, which is what a re-import needs.
pub(crate) fn remove_tree(conn: &Connection, file_id: &str) -> Result<(), String> {
    for sql in [
        "DELETE FROM wsdl_endpoints WHERE operation_id IN (SELECT o.id FROM wsdl_operations o JOIN wsdl_services s ON s.id = o.service_id WHERE s.file_id = ?1)",
        "DELETE FROM wsdl_operations WHERE service_id IN (SELECT id FROM wsdl_services WHERE file_id = ?1)",
        "DELETE FROM wsdl_services WHERE file_id = ?1",
    ] {
        conn.execute(sql, params![file_id])
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// The name the explorer shows for a file: the last path segment of the URL,
/// falling back to the host when the URL ends with a slash.
pub(crate) fn display_name(url: &reqwest::Url) -> String {
    let last = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .unwrap_or_default()
        .trim();
    if last.is_empty() {
        return url.host_str().unwrap_or(url.as_str()).to_string();
    }
    last.to_string()
}

/// Reads the file row of a URL already imported into the same project. An empty
/// project id is stored as NULL, and `IS` is what compares NULLs as equal.
pub(crate) fn find_file(
    conn: &Connection,
    project_id: &str,
    url: &str,
) -> Result<Option<WsdlFileRow>, String> {
    let stored = optional_project(project_id);
    conn.query_row(
        "SELECT id, COALESCE(project_id, ''), name, source_url, parse_warnings, imported_at FROM wsdl_files WHERE project_id IS ?1 AND source_url = ?2",
        params![stored, url],
        |row| {
            let warnings: String = row.get(4)?;
            Ok(WsdlFileRow {
                id: row.get(0)?,
                project_id: row.get(1)?,
                name: row.get(2)?,
                source_url: row.get(3)?,
                warnings: serde_json::from_str(&warnings).unwrap_or_default(),
                imported_at: row.get(5)?,
            })
        },
    )
    .optional()
    .map_err(|error| error.to_string())
}

/// "" means "no project", which the schema keeps as NULL.
pub(crate) fn optional_project(project_id: &str) -> Option<&str> {
    if project_id.is_empty() {
        None
    } else {
        Some(project_id)
    }
}

/// "No status known" is NULL, exactly like `save_rest_response` writes it: a dump
/// rebuilt from such a row simply has no first line instead of an invented one.
pub(crate) fn optional_status_line(status_line: &str) -> Option<&str> {
    if status_line.is_empty() {
        None
    } else {
        Some(status_line)
    }
}

/// The endpoint ids already in use for this file, keyed by the operation and the
/// address they point at, so a re-import of the same document keeps them and the
/// state that names one of them stays valid.
pub(crate) fn kept_endpoint_ids(
    conn: &Connection,
    file_id: &str,
) -> Result<HashMap<(String, String, String), String>, String> {
    let mut statement = conn
        .prepare(
            "SELECT o.id, e.url, e.soap_version, e.id FROM wsdl_endpoints e JOIN wsdl_operations o ON o.id = e.operation_id JOIN wsdl_services s ON s.id = o.service_id WHERE s.file_id = ?1 ORDER BY e.sort_order, e.id",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![file_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| error.to_string())?;

    let mut kept = HashMap::new();
    for (operation, address, version, id) in rows {
        kept.entry((operation, address, version)).or_insert(id);
    }
    Ok(kept)
}

/// Reports a warning once: the same code found in two parts is one line in the UI.
pub(crate) fn push_warning(warnings: &mut Vec<String>, text: &str) {
    if !text.is_empty() && !warnings.iter().any(|known| known == text) {
        warnings.push(text.to_string());
    }
}

/// The request skeleton of an operation's input part. A part whose element cannot
/// be resolved produces an empty template plus a warning rather than a failed
/// import, so the operation stays openable and editable.
pub(crate) fn template_for(
    dom: &XmlDom,
    index: &XsdIndex,
    reference: Option<&(String, String)>,
) -> (String, Vec<String>) {
    let Some((uri, local)) = reference else {
        return (String::new(), Vec::new());
    };

    let fragment = body_template(dom, index, dom.root(), uri, local);
    (fragment.xml, fragment.warnings)
}

/// Reads back one file with its tree, the shape every command returns.
pub(crate) fn summary_of(conn: &Connection, id: &str) -> Result<WsdlFileSummary, String> {
    let row = conn
        .query_row(
            "SELECT id, COALESCE(project_id, ''), name, source_url, parse_warnings, imported_at FROM wsdl_files WHERE id = ?1",
            params![id],
            |row| {
                let warnings: String = row.get(4)?;
                Ok(WsdlFileRow {
                    id: row.get(0)?,
                    project_id: row.get(1)?,
                    name: row.get(2)?,
                    source_url: row.get(3)?,
                    warnings: serde_json::from_str(&warnings).unwrap_or_default(),
                    imported_at: row.get(5)?,
                })
            },
        )
        .optional()
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("not-found: no WSDL file with id {id}"))?;

    Ok(WsdlFileSummary {
        id: row.id.clone(),
        project_id: row.project_id,
        name: row.name,
        source_url: row.source_url,
        warnings: row.warnings,
        services: select_tree(conn, &row.id)?,
        imported_at: row.imported_at,
    })
}

/// Inserts the row of a new import, or refreshes the row of an already imported
/// URL in place so its id — and every operation id derived from it — survives.
#[allow(clippy::too_many_arguments)]
pub(crate) fn write_file_row(
    conn: &Connection,
    file_id: &str,
    project_id: &str,
    endpoint: &reqwest::Url,
    source: &str,
    warnings: &[String],
    existing: Option<&WsdlFileRow>,
) -> Result<(), String> {
    let name = display_name(endpoint);
    let warnings = serde_json::to_string(warnings).map_err(|error| error.to_string())?;

    if existing.is_some() {
        conn.execute(
            "UPDATE wsdl_files SET name = ?2, raw_xml = ?3, parse_warnings = ?4, imported_at = CURRENT_TIMESTAMP WHERE id = ?1",
            params![file_id, name, source, warnings],
        )
        .map_err(|error| error.to_string())?;
        return Ok(());
    }

    let sort_order = next_sort_order(conn, "wsdl_files").map_err(|error| error.to_string())?;
    conn.execute(
        "INSERT INTO wsdl_files (id, project_id, name, source_url, raw_xml, parse_warnings, sort_order) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            file_id,
            optional_project(project_id),
            name,
            endpoint.as_str(),
            source,
            warnings,
            sort_order
        ],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// Writes the service/operation/endpoint tree with the deterministic ids derived
/// from the names, reusing an endpoint id whenever the same operation still
/// points at the same address with the same SOAP version.
///
/// `reset_templates` rewrites the saved request body of every operation of this file
/// from the freshly generated template. Without it the body is left untouched, which
/// is what keeps text the user typed across a re-import.
pub(crate) fn write_tree(
    conn: &Connection,
    file_id: &str,
    parsed: &ParsedFile,
    kept: &HashMap<(String, String, String), String>,
    index: &XsdIndex,
    reset_templates: bool,
) -> Result<Vec<String>, String> {
    let mut warnings: Vec<String> = Vec::new();

    for (position, service) in parsed.services.iter().enumerate() {
        let sid = service_id(file_id, &service.name);
        conn.execute(
            "INSERT INTO wsdl_services (id, file_id, name, sort_order) VALUES (?1, ?2, ?3, ?4)",
            params![sid, file_id, service.name, position as i64],
        )
        .map_err(|error| error.to_string())?;

        for (position, operation) in service.operations.iter().enumerate() {
            let operation_id = operation_id(&sid, &operation.name);
            let (template, found) = template_for(&parsed.dom, index, operation.input_ref.as_ref());
            for warning in found {
                push_warning(&mut warnings, &warning);
            }

            conn.execute(
                "INSERT INTO wsdl_operations (id, service_id, name, soap_action, input_element, output_element, input_template, sort_order) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    operation_id,
                    sid,
                    operation.name,
                    operation.soap_action,
                    operation.input_element,
                    operation.output_element,
                    template,
                    position as i64
                ],
            )
            .map_err(|error| error.to_string())?;

            let mut seen: Vec<(String, String)> = Vec::new();
            let mut order: i64 = 0;
            for endpoint in &operation.endpoints {
                let address = (endpoint.url.clone(), endpoint.soap_version.clone());
                if seen.contains(&address) {
                    continue;
                }
                seen.push(address.clone());

                let id = kept
                    .get(&(operation_id.clone(), address.0.clone(), address.1.clone()))
                    .cloned()
                    .unwrap_or_else(|| Uuid::new_v4().to_string());

                conn.execute(
                    "INSERT INTO wsdl_endpoints (id, operation_id, url, soap_version, binding, port_name, sort_order) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        id,
                        operation_id,
                        address.0,
                        address.1,
                        endpoint.binding_name,
                        endpoint.port_name,
                        order
                    ],
                )
                .map_err(|error| error.to_string())?;
                order += 1;
            }

            // A state row exists only once the operation has been opened, so an
            // operation nobody has seen has no body to rewrite. The answer is all or
            // nothing: the dialog asks about the whole file, not per operation.
            if reset_templates {
                conn.execute(
                    "UPDATE wsdl_operation_state SET request_body = ?1, updated_at = CURRENT_TIMESTAMP WHERE operation_id = ?2",
                    params![template, operation_id],
                )
                .map_err(|error| error.to_string())?;
            }
        }
    }

    Ok(warnings)
}

/// Stores a parsed document in one transaction. A file whose URL was imported
/// into the same project before keeps its id, so the operation ids derived from
/// it — and the request state stored under them — survive a re-import.
///
/// `reset_templates` decides whether the re-import rewrites the request bodies the
/// user may have edited; the frontend asks before it ever sends `true`.
pub(crate) fn persist_file(
    conn: &mut Connection,
    project_id: &str,
    endpoint: &reqwest::Url,
    source: &str,
    parsed: &ParsedFile,
    reset_templates: bool,
) -> Result<WsdlImportResult, String> {
    let transaction = conn.transaction().map_err(|error| error.to_string())?;

    let existing = find_file(&transaction, project_id, endpoint.as_str())?;
    let reimported = existing.is_some();
    let file_id = existing
        .as_ref()
        .map(|row| row.id.clone())
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let kept = kept_endpoint_ids(&transaction, &file_id)?;
    remove_tree(&transaction, &file_id)?;

    let index = XsdIndex::build(&parsed.dom);
    let extra = write_tree(
        &transaction,
        &file_id,
        parsed,
        &kept,
        &index,
        reset_templates,
    )?;

    let mut warnings = parsed.warnings.clone();
    for text in extra {
        push_warning(&mut warnings, &text);
    }

    write_file_row(
        &transaction,
        &file_id,
        project_id,
        endpoint,
        source,
        &warnings,
        existing.as_ref(),
    )?;
    transaction.commit().map_err(|error| error.to_string())?;

    Ok(WsdlImportResult {
        summary: summary_of(conn, &file_id)?,
        reimported,
        warnings,
    })
}
