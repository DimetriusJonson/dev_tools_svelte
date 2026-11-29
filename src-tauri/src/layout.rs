use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::AppDb;

/// Smallest pane a resizer may leave. A layout row whose value is below it — a hand-edited
/// database or a window smaller than the app's own minimum — reads back as this width.
pub const MIN_PANE_PX: i64 = 160;

/// A layout that has never been dragged has neither size, so the page keeps its own default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutSize {
    pub width: Option<i64>,
    pub height: Option<i64>,
}

/// A size below `MIN_PANE_PX` is stored as it, so a hand-edited row is not silently rewritten;
/// only the read clamps it. A negative size is dropped instead, because no pane can be negative.
fn usable(size: Option<i64>) -> Option<i64> {
    size.filter(|value| *value >= 0)
}

/// The row a request's own layout lives under. Both prefixes are spelled the same way in
/// `src/lib/services/layout.ts`, which is what builds them for the frontend.
pub const REQUEST_KEY_PREFIX: &str = "rest-request:";
pub const OPERATION_KEY_PREFIX: &str = "wsdl-operation:";

pub fn request_key(id: &str) -> String {
    REQUEST_KEY_PREFIX.to_string() + id
}

pub fn read_layout(conn: &Connection, key: &str) -> rusqlite::Result<LayoutSize> {
    let mut statement = conn.prepare("SELECT width, height FROM layout_state WHERE key = ?1")?;
    statement
        .query_row(params![key], |row| {
            Ok(LayoutSize {
                width: row.get::<_, Option<i64>>(0)?,
                height: row.get::<_, Option<i64>>(1)?,
            })
        })
        .optional()
        .map(|stored| {
            stored.unwrap_or(LayoutSize {
                width: None,
                height: None,
            })
        })
}

/// A stored size is only a hint: a row written while the window was wider may now leave a pane
/// narrower than the app allows, so both sizes are clamped on the way out.
pub fn read_layout_size(conn: &Connection, key: &str) -> rusqlite::Result<LayoutSize> {
    let stored = read_layout(conn, key)?;
    Ok(LayoutSize {
        width: stored.width.map(|value| value.max(MIN_PANE_PX)),
        height: stored.height.map(|value| value.max(MIN_PANE_PX)),
    })
}

/// One row per layout. A size of `None` is written as NULL, and a row with neither size is
/// removed, so a layout that was reset to its default stops occupying a row.
pub fn write_layout(
    conn: &Connection,
    key: &str,
    width: Option<i64>,
    height: Option<i64>,
) -> rusqlite::Result<()> {
    let width = usable(width);
    let height = usable(height);
    if width.is_none() && height.is_none() {
        conn.execute("DELETE FROM layout_state WHERE key = ?1", params![key])?;
        return Ok(());
    }
    conn.execute(
        r#"
		INSERT INTO layout_state (key, width, height, updated_at)
		VALUES (?1, ?2, ?3, CURRENT_TIMESTAMP)
		ON CONFLICT(key) DO UPDATE SET width = ?2, height = ?3, updated_at = CURRENT_TIMESTAMP
		"#,
        params![key, width, height],
    )?;
    Ok(())
}

/// A layout that is deleted with its request or operation must not leave a row behind.
pub fn delete_layout(conn: &Connection, key: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM layout_state WHERE key = ?1", params![key])?;
    Ok(())
}

#[tauri::command(rename = "get_layout", rename_all = "snake_case")]
pub fn cmd_get_layout(db: tauri::State<'_, AppDb>, key: String) -> Result<LayoutSize, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    read_layout_size(&connection, &key).map_err(|error| error.to_string())
}

#[tauri::command(rename = "save_layout", rename_all = "snake_case")]
pub fn cmd_save_layout(
    db: tauri::State<'_, AppDb>,
    key: String,
    width: Option<i64>,
    height: Option<i64>,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    write_layout(&connection, &key, width, height).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        Connection::open_in_memory().unwrap()
    }

    #[test]
    fn a_layout_that_was_never_dragged_has_no_size() {
        let conn = db();
        crate::db::init_schema(&conn).unwrap();
        assert_eq!(
            read_layout_size(&conn, "rest-request:missing").unwrap(),
            LayoutSize {
                width: None,
                height: None
            }
        );
    }

    #[test]
    fn a_layout_keeps_both_sizes_and_replacing_it_does_not_add_a_row() {
        let conn = db();
        crate::db::init_schema(&conn).unwrap();
        write_layout(&conn, "rest-request:1", Some(420), Some(300)).unwrap();
        write_layout(&conn, "rest-request:1", Some(500), Some(300)).unwrap();
        assert_eq!(
            read_layout_size(&conn, "rest-request:1").unwrap(),
            LayoutSize {
                width: Some(500),
                height: Some(300)
            }
        );
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM layout_state", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 1);
    }

    #[test]
    fn a_layout_can_store_only_the_size_its_resizer_has() {
        let conn = db();
        crate::db::init_schema(&conn).unwrap();
        write_layout(&conn, "xml", Some(360), None).unwrap();
        write_layout(&conn, "url", None, Some(240)).unwrap();
        assert_eq!(
            read_layout_size(&conn, "xml").unwrap(),
            LayoutSize {
                width: Some(360),
                height: None
            }
        );
        assert_eq!(
            read_layout_size(&conn, "url").unwrap(),
            LayoutSize {
                width: None,
                height: Some(240)
            }
        );
    }

    #[test]
    fn a_size_below_the_minimum_reads_back_as_the_minimum() {
        let conn = db();
        crate::db::init_schema(&conn).unwrap();
        write_layout(&conn, "wsdl-operation:1", Some(40), Some(60)).unwrap();
        assert_eq!(
            read_layout_size(&conn, "wsdl-operation:1").unwrap(),
            LayoutSize {
                width: Some(MIN_PANE_PX),
                height: Some(MIN_PANE_PX)
            }
        );
    }

    #[test]
    fn a_negative_size_is_dropped_rather_than_stored() {
        let conn = db();
        crate::db::init_schema(&conn).unwrap();
        write_layout(&conn, "rest-explorer", Some(-5), Some(300)).unwrap();
        assert_eq!(
            read_layout_size(&conn, "rest-explorer").unwrap(),
            LayoutSize {
                width: None,
                height: Some(300)
            }
        );
    }

    #[test]
    fn resetting_a_layout_removes_its_row() {
        let conn = db();
        crate::db::init_schema(&conn).unwrap();
        write_layout(&conn, "rest-request:1", Some(420), Some(300)).unwrap();
        write_layout(&conn, "rest-request:1", None, None).unwrap();
        assert_eq!(
            read_layout_size(&conn, "rest-request:1").unwrap(),
            LayoutSize {
                width: None,
                height: None
            }
        );
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM layout_state", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 0);
    }

    #[test]
    fn deleting_a_layout_takes_the_row_with_it() {
        let conn = db();
        crate::db::init_schema(&conn).unwrap();
        write_layout(&conn, "wsdl-operation:1", Some(420), Some(300)).unwrap();
        delete_layout(&conn, "wsdl-operation:1").unwrap();
        assert_eq!(
            read_layout_size(&conn, "wsdl-operation:1").unwrap(),
            LayoutSize {
                width: None,
                height: None
            }
        );
    }

    #[test]
    fn adds_the_layout_table_to_an_older_database() {
        let conn = db();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE rest_requests (id TEXT PRIMARY KEY, project_id TEXT, name TEXT NOT NULL,
              method TEXT NOT NULL, url TEXT NOT NULL, body TEXT NOT NULL, body_type TEXT NOT NULL,
              save_response INTEGER NOT NULL, response_body TEXT, response_headers TEXT NOT NULL,
              raw_request TEXT, request_tab TEXT NOT NULL, multipart_tab TEXT NOT NULL,
              response_tab TEXT NOT NULL, response_status_line TEXT, sort_order INTEGER NOT NULL,
              created_at DATETIME, updated_at DATETIME);",
        )
        .unwrap();
        crate::db::init_schema(&conn).unwrap();
        write_layout(&conn, "rest-request:1", Some(420), Some(300)).unwrap();
        assert_eq!(
            read_layout_size(&conn, "rest-request:1").unwrap().width,
            Some(420)
        );
    }
}
