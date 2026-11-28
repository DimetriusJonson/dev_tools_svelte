//! Persistence for imported WSDL files and the per-operation request state.
//!
//! Every function here takes the mutex-guarded connection through `AppDb` and
//! delegates the actual SQL to a `&Connection` helper, so the same code runs
//! against an in-memory database in tests.

use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::wsdl::WsdlProject;

pub(crate) fn next_sort_order(conn: &Connection, table: &str) -> rusqlite::Result<i64> {
    let sql = format!("SELECT COALESCE(MAX(sort_order), -1) + 1 FROM {table}");
    conn.query_row(&sql, [], |row| row.get(0))
}

pub(crate) fn select_projects(conn: &Connection) -> Result<Vec<WsdlProject>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, name, created_at FROM wsdl_projects ORDER BY sort_order, created_at, id",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(WsdlProject {
                id: row.get(0)?,
                name: row.get(1)?,
                created_at: row.get(2)?,
            })
        })
        .map_err(|error| error.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

pub(crate) fn select_project(conn: &Connection, id: &str) -> Option<WsdlProject> {
    conn.query_row(
        "SELECT id, name, created_at FROM wsdl_projects WHERE id = ?1",
        params![id],
        |row| {
            Ok(WsdlProject {
                id: row.get(0)?,
                name: row.get(1)?,
                created_at: row.get(2)?,
            })
        },
    )
    .optional()
    .ok()
    .flatten()
}

pub(crate) fn insert_project(conn: &Connection, name: &str) -> Result<WsdlProject, String> {
    if name.is_empty() {
        return Err("name-required: a project needs a name".to_string());
    }
    let id = Uuid::new_v4().to_string();
    let sort_order = next_sort_order(conn, "wsdl_projects").map_err(|error| error.to_string())?;
    conn.execute(
        "INSERT INTO wsdl_projects (id, name, sort_order) VALUES (?1, ?2, ?3)",
        params![id, name, sort_order],
    )
    .map_err(|error| error.to_string())?;
    select_project(conn, &id).ok_or_else(|| "not-found: the project was not stored".to_string())
}

pub(crate) fn rename_project_row(conn: &Connection, id: &str, name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("name-required: a project needs a name".to_string());
    }
    conn.execute(
        "UPDATE wsdl_projects SET name = ?2 WHERE id = ?1",
        params![id, name],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}
