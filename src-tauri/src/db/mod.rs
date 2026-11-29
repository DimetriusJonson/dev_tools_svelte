use std::sync::{Arc, Mutex};

use rusqlite::{params, Connection, ErrorCode, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorState {
    pub tool_key: String,
    pub content: String,
    pub indent: i64,
    pub opt_format: bool,
    pub opt_unescape: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedUpload {
    pub id: String,
    pub filename: String,
    pub content_type: String,
    pub data: Vec<u8>,
    pub size: i64,
    pub created_at: String,
    /// `None` means "keep forever"; only database rows carry an expiry.
    pub expires_at: Option<String>,
    /// `false` for uploads kept in RAM only, `true` for rows in `shared_uploads`.
    pub stored: bool,
}

#[derive(Clone)]
pub struct AppDb {
    pub conn: Arc<Mutex<Connection>>,
}

pub fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        r#"
		CREATE TABLE IF NOT EXISTS editor_state (
			tool_key TEXT PRIMARY KEY,
			content TEXT NOT NULL DEFAULT '',
			indent INTEGER NOT NULL DEFAULT 4,
			opt_format INTEGER NOT NULL DEFAULT 1,
			-- Off by default: the formatter leaves entity text as written until the user asks.
			opt_unescape INTEGER NOT NULL DEFAULT 0,
			updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
		);

		CREATE TABLE IF NOT EXISTS app_settings (
			key TEXT PRIMARY KEY,
			value TEXT NOT NULL
		);

		CREATE TABLE IF NOT EXISTS shared_uploads (
			id TEXT PRIMARY KEY,
			filename TEXT NOT NULL,
			content_type TEXT NOT NULL,
			data BLOB NOT NULL,
			size INTEGER NOT NULL,
			created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
			-- NULL keeps the row forever; a value is the UTC instant it expires at.
			expires_at DATETIME
		);

		CREATE TABLE IF NOT EXISTS rest_projects (
			id TEXT PRIMARY KEY,
			name TEXT NOT NULL,
			sort_order INTEGER NOT NULL DEFAULT 0,
			created_at DATETIME DEFAULT CURRENT_TIMESTAMP
		);

		CREATE TABLE IF NOT EXISTS rest_requests (
			id TEXT PRIMARY KEY,
			project_id TEXT,
			name TEXT NOT NULL DEFAULT '',
			method TEXT NOT NULL DEFAULT 'GET',
			url TEXT NOT NULL DEFAULT '',
			body TEXT NOT NULL DEFAULT '',
			body_type TEXT NOT NULL DEFAULT 'json',
			save_response INTEGER NOT NULL DEFAULT 0,
			response_body TEXT,
			response_headers TEXT NOT NULL DEFAULT '[]',
			raw_request TEXT,
			response_status_line TEXT,
			-- Tabs that were open the last time this request was edited: the request
			-- panel, the `Form` sub-tables and the response panel.
			request_tab TEXT NOT NULL DEFAULT 'headers',
			multipart_tab TEXT NOT NULL DEFAULT 'fields',
			response_tab TEXT NOT NULL DEFAULT 'response',
			sort_order INTEGER NOT NULL DEFAULT 0,
			created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
			updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
		);

		CREATE TABLE IF NOT EXISTS rest_request_properties (
			id INTEGER PRIMARY KEY AUTOINCREMENT,
			request_id TEXT NOT NULL,
			kind TEXT NOT NULL,
			name TEXT NOT NULL DEFAULT '',
			value TEXT NOT NULL DEFAULT '',
			sort_order INTEGER NOT NULL DEFAULT 0
		);

		CREATE TABLE IF NOT EXISTS rest_request_form (
			id INTEGER PRIMARY KEY AUTOINCREMENT,
			request_id TEXT NOT NULL,
			name TEXT NOT NULL DEFAULT '',
			value TEXT NOT NULL DEFAULT '',
			sort_order INTEGER NOT NULL DEFAULT 0
		);

		CREATE TABLE IF NOT EXISTS rest_request_multipart (
			id INTEGER PRIMARY KEY AUTOINCREMENT,
			request_id TEXT NOT NULL,
			name TEXT NOT NULL DEFAULT '',
			value TEXT NOT NULL DEFAULT '',
			sort_order INTEGER NOT NULL DEFAULT 0
		);

		CREATE TABLE IF NOT EXISTS rest_request_files (
			id INTEGER PRIMARY KEY AUTOINCREMENT,
			request_id TEXT NOT NULL,
			name TEXT NOT NULL DEFAULT '',
			path TEXT NOT NULL DEFAULT '',
			filename TEXT NOT NULL DEFAULT '',
			sort_order INTEGER NOT NULL DEFAULT 0
		);

		CREATE INDEX IF NOT EXISTS idx_rest_requests_project ON rest_requests(project_id);
		CREATE INDEX IF NOT EXISTS idx_rest_properties_request ON rest_request_properties(request_id);
		CREATE INDEX IF NOT EXISTS idx_rest_form_request ON rest_request_form(request_id);
		CREATE INDEX IF NOT EXISTS idx_rest_multipart_request ON rest_request_multipart(request_id);
		CREATE INDEX IF NOT EXISTS idx_rest_files_request ON rest_request_files(request_id);
		-- Global variables: `{{ name }}` in query values, header values, bodies and
		-- form fields. A secure variable keeps only its name here; the value lives in
		-- the OS credential store, keyed by `id`, so renaming never orphans a secret.
		CREATE TABLE IF NOT EXISTS global_vars (
			id TEXT PRIMARY KEY,
			name TEXT NOT NULL,
			secure INTEGER NOT NULL DEFAULT 0,
			-- Always '' when secure = 1: the value is only ever in the keyring.
			value TEXT NOT NULL DEFAULT '',
			sort_order INTEGER NOT NULL DEFAULT 0,
			created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
			updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
		);

		CREATE UNIQUE INDEX IF NOT EXISTS idx_global_vars_name
			ON global_vars(name COLLATE NOCASE);

		-- WSDL client: projects, imported files, the parsed tree and per-operation state.
		CREATE TABLE IF NOT EXISTS wsdl_projects (
			id TEXT PRIMARY KEY,
			name TEXT NOT NULL,
			sort_order INTEGER NOT NULL DEFAULT 0,
			created_at DATETIME DEFAULT CURRENT_TIMESTAMP
		);

		CREATE TABLE IF NOT EXISTS wsdl_files (
			id TEXT PRIMARY KEY,
			project_id TEXT,
			name TEXT NOT NULL,
			source_url TEXT NOT NULL,
			raw_xml TEXT NOT NULL DEFAULT '',
			parse_warnings TEXT NOT NULL DEFAULT '[]',
			sort_order INTEGER NOT NULL DEFAULT 0,
			imported_at DATETIME DEFAULT CURRENT_TIMESTAMP,
			UNIQUE(project_id, source_url)
		);

		CREATE TABLE IF NOT EXISTS wsdl_services (
			id TEXT PRIMARY KEY,
			file_id TEXT NOT NULL,
			name TEXT NOT NULL,
			sort_order INTEGER NOT NULL DEFAULT 0
		);

		CREATE TABLE IF NOT EXISTS wsdl_operations (
			id TEXT PRIMARY KEY,
			service_id TEXT NOT NULL,
			name TEXT NOT NULL,
			soap_action TEXT NOT NULL DEFAULT '',
			input_element TEXT NOT NULL DEFAULT '',
			output_element TEXT NOT NULL DEFAULT '',
			input_template TEXT NOT NULL DEFAULT '',
			sort_order INTEGER NOT NULL DEFAULT 0
		);

		CREATE TABLE IF NOT EXISTS wsdl_endpoints (
			id TEXT PRIMARY KEY,
			operation_id TEXT NOT NULL,
			url TEXT NOT NULL,
			soap_version TEXT NOT NULL DEFAULT '1.1',
			binding TEXT NOT NULL DEFAULT '',
			port_name TEXT NOT NULL DEFAULT '',
			sort_order INTEGER NOT NULL DEFAULT 0
		);

		CREATE TABLE IF NOT EXISTS wsdl_operation_state (
			operation_id TEXT PRIMARY KEY,
			endpoint_id TEXT,
			request_body TEXT NOT NULL DEFAULT '',
			headers TEXT NOT NULL DEFAULT '[]',
			save_response INTEGER NOT NULL DEFAULT 0,
			response_body TEXT,
			response_headers TEXT NOT NULL DEFAULT '[]',
			raw_request TEXT,
			response_status_line TEXT,
			updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
		);

		CREATE INDEX IF NOT EXISTS idx_wsdl_files_project ON wsdl_files(project_id);
		CREATE INDEX IF NOT EXISTS idx_wsdl_services_file ON wsdl_services(file_id);
		CREATE INDEX IF NOT EXISTS idx_wsdl_operations_service ON wsdl_operations(service_id);
		CREATE INDEX IF NOT EXISTS idx_wsdl_endpoints_operation ON wsdl_endpoints(operation_id);

		-- Every pane size a resizer set. One row per layout: a global one (`xml`, `url`,
		-- `rest-explorer`, `wsdl-explorer`) or one owned by a request or an operation
		-- (`rest-request:<id>`, `wsdl-operation:<id>`). A NULL size means that resizer was
		-- never dragged, so the page keeps its own default instead.
		CREATE TABLE IF NOT EXISTS layout_state (
			key TEXT PRIMARY KEY,
			width INTEGER,
			height INTEGER,
			updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
		);

		INSERT INTO rest_request_form (request_id, name, value, sort_order)
		SELECT p.request_id, p.name, p.value, p.sort_order
		FROM rest_request_properties p
		WHERE p.kind = 'form'
			AND NOT EXISTS (
				SELECT 1 FROM rest_request_form f WHERE f.request_id = p.request_id
			);

		DELETE FROM rest_request_properties WHERE kind = 'form';
		"#,
    )?;
    // Databases created before the retention selector have no expiry column.
    ensure_column(conn, "shared_uploads", "expires_at", "DATETIME")?;
    // Databases created before the Raw response tab have no stored status line, so a
    // saved answer from an older app would rebuild a dump without its first line. The
    // WSDL state row needs the same column for the same reason.
    ensure_column(conn, "rest_requests", "response_status_line", "TEXT")?;
    ensure_column(conn, "wsdl_operation_state", "response_status_line", "TEXT")?;
    // Requests saved before the open tabs were persisted keep their data and get the
    // default tabs: the request panel, the `Поля` table and the response body.
    ensure_column(
        conn,
        "rest_requests",
        "request_tab",
        "TEXT NOT NULL DEFAULT 'headers'",
    )?;
    ensure_column(
        conn,
        "rest_requests",
        "multipart_tab",
        "TEXT NOT NULL DEFAULT 'fields'",
    )?;
    ensure_column(
        conn,
        "rest_requests",
        "response_tab",
        "TEXT NOT NULL DEFAULT 'response'",
    )
}

/// Adds a column to an existing table. `CREATE TABLE IF NOT EXISTS` never alters a
/// table that is already there, so every schema change needs a guarded `ALTER TABLE`.
fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    declaration: &str,
) -> rusqlite::Result<()> {
    let mut statement = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let columns: Vec<String> = statement
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<_>>()?;
    if columns.iter().any(|name| name == column) {
        return Ok(());
    }
    conn.execute(
        &format!("ALTER TABLE {table} ADD COLUMN {column} {declaration}"),
        [],
    )?;
    Ok(())
}

pub fn read_editor_state(
    conn: &Connection,
    tool_key: &str,
) -> rusqlite::Result<Option<EditorState>> {
    let mut statement = conn.prepare(
		"SELECT tool_key, content, indent, opt_format, opt_unescape FROM editor_state WHERE tool_key = ?1",
	)?;
    statement
        .query_row(params![tool_key], |row| {
            Ok(EditorState {
                tool_key: row.get(0)?,
                content: row.get(1)?,
                indent: row.get(2)?,
                opt_format: row.get::<_, i64>(3)? != 0,
                opt_unescape: row.get::<_, i64>(4)? != 0,
            })
        })
        .optional()
}

pub fn write_editor_state(conn: &Connection, state: &EditorState) -> rusqlite::Result<()> {
    conn.execute(
        r#"
		INSERT INTO editor_state (tool_key, content, indent, opt_format, opt_unescape, updated_at)
		VALUES (?1, ?2, ?3, ?4, ?5, CURRENT_TIMESTAMP)
		ON CONFLICT(tool_key) DO UPDATE SET
			content = excluded.content,
			indent = excluded.indent,
			opt_format = excluded.opt_format,
			opt_unescape = excluded.opt_unescape,
			updated_at = CURRENT_TIMESTAMP
		"#,
        params![
            state.tool_key,
            state.content,
            state.indent,
            i64::from(state.opt_format as u8),
            i64::from(state.opt_unescape as u8),
        ],
    )?;
    Ok(())
}

pub fn read_setting(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    let mut statement = conn.prepare("SELECT value FROM app_settings WHERE key = ?1")?;
    statement
        .query_row(params![key], |row| row.get(0))
        .optional()
}

pub fn write_setting(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
		"INSERT INTO app_settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
		params![key, value],
	)?;
    Ok(())
}

/// Deletes every upload whose retention has run out. Runs before reads and writes, so
/// expired payloads leave the database even though nobody sweeps on a timer.
pub fn purge_expired_uploads(conn: &Connection) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM shared_uploads WHERE expires_at IS NOT NULL AND expires_at <= datetime('now')",
        [],
    )
}

/// The UTC instant a retention of whole `days` runs out, in the same text format
/// `CURRENT_TIMESTAMP` writes, so the purge can compare the two directly.
pub fn expiry_timestamp(conn: &Connection, days: u32) -> rusqlite::Result<String> {
    conn.query_row(
        "SELECT datetime('now', ?1)",
        params![format!("+{days} days")],
        |row| row.get(0),
    )
}

/// The UTC instant right now, for payloads that are never written to the database.
pub fn now_timestamp(conn: &Connection) -> rusqlite::Result<String> {
    conn.query_row("SELECT datetime('now')", [], |row| row.get(0))
}

pub fn insert_shared_upload(
    conn: &Connection,
    filename: &str,
    content_type: &str,
    data: &[u8],
    expires_at: Option<&str>,
) -> Result<String, String> {
    purge_expired_uploads(conn).map_err(|error| error.to_string())?;
    let size = data.len() as i64;
    for _ in 0..8 {
        let id = Uuid::new_v4().to_string();
        match conn.execute(
            "INSERT INTO shared_uploads (id, filename, content_type, data, size, expires_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, filename, content_type, data, size, expires_at],
        ) {
            Ok(_) => return Ok(id),
            Err(rusqlite::Error::SqliteFailure(error, _))
                if error.code == ErrorCode::ConstraintViolation => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("Could not allocate a unique upload id".to_string())
}

pub fn read_shared_upload(conn: &Connection, id: &str) -> rusqlite::Result<Option<SharedUpload>> {
    let mut statement = conn.prepare(
        "SELECT id, filename, content_type, data, size, created_at, expires_at FROM shared_uploads WHERE id = ?1 AND (expires_at IS NULL OR expires_at > datetime('now'))",
    )?;
    statement
        .query_row(params![id], |row| {
            Ok(SharedUpload {
                id: row.get(0)?,
                filename: row.get(1)?,
                content_type: row.get(2)?,
                data: row.get(3)?,
                size: row.get(4)?,
                created_at: row.get(5)?,
                expires_at: row.get(6)?,
                stored: true,
            })
        })
        .optional()
}

/// Removes one upload. The share link is the only credential: whoever holds it may
/// delete the payload, so there is nothing to check beyond the id itself.
pub fn delete_shared_upload(conn: &Connection, id: &str) -> rusqlite::Result<bool> {
    Ok(conn.execute("DELETE FROM shared_uploads WHERE id = ?1", params![id])? > 0)
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_editor_state(
    db: tauri::State<'_, AppDb>,
    tool_key: String,
) -> Result<Option<EditorState>, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    read_editor_state(&connection, &tool_key).map_err(|error| error.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_editor_state(
    db: tauri::State<'_, AppDb>,
    tool_key: String,
    content: String,
    indent: i64,
    opt_format: bool,
    opt_unescape: bool,
) -> Result<(), String> {
    let state = EditorState {
        tool_key,
        content,
        indent,
        opt_format,
        opt_unescape,
    };
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    write_editor_state(&connection, &state).map_err(|error| error.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub fn get_setting(db: tauri::State<'_, AppDb>, key: String) -> Result<Option<String>, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    read_setting(&connection, &key).map_err(|error| error.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub fn set_setting(db: tauri::State<'_, AppDb>, key: String, value: String) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    write_setting(&connection, &key, &value).map_err(|error| error.to_string())
}

#[cfg(test)]
pub(crate) mod dbtests;
