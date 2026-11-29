use rusqlite::{ffi, params, Connection, OptionalExtension};

pub(super) fn find_row(
    conn: &Connection,
    id: &str,
) -> Result<Option<(String, bool, String)>, String> {
    conn.query_row(
        "SELECT name, secure, value FROM global_vars WHERE id = ?1",
        params![id],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)? != 0,
                row.get::<_, String>(2)?,
            ))
        },
    )
    .optional()
    .map_err(|error| error.to_string())
}

/// A name already taken by another row, ignoring case.
pub(super) fn duplicate_name(
    conn: &Connection,
    name: &str,
    except_id: &str,
) -> Result<Option<String>, String> {
    let taken = conn
        .query_row(
            "SELECT name FROM global_vars WHERE name = ?1 COLLATE NOCASE AND id != ?2",
            params![name, except_id],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(taken)
}

/// The name check above is only a friendly early answer: two writes can pass it at the
/// same time, and then the unique index is what refuses the row. Its error text names
/// SQLite internals, so a constraint violation becomes the same code the check emits.
pub(super) fn duplicate_error(name: &str, error: rusqlite::Error) -> String {
    if let rusqlite::Error::SqliteFailure(ffi::Error { code, .. }, _) = &error {
        if *code == ffi::ErrorCode::ConstraintViolation {
            return format!("duplicate-name:{name}");
        }
    }
    error.to_string()
}

pub(super) fn count_rows(conn: &Connection) -> Result<i64, String> {
    conn.prepare("SELECT COUNT(*) FROM global_vars")
        .map_err(|error| error.to_string())?
        .query_row([], |row| row.get::<_, i64>(0))
        .map_err(|error| error.to_string())
}

pub(super) fn read_one(conn: &Connection, id: &str) -> Result<super::GlobalVar, String> {
    conn.query_row(
        "SELECT id, name, secure, value, created_at, updated_at FROM global_vars WHERE id = ?1",
        params![id],
        |row| {
            Ok(super::GlobalVar {
                id: row.get::<_, String>(0)?,
                name: row.get::<_, String>(1)?,
                secure: row.get::<_, i64>(2)? != 0,
                value: if row.get::<_, i64>(2)? != 0 {
                    None
                } else {
                    Some(row.get::<_, String>(3)?)
                },
                created_at: row.get::<_, String>(4)?,
                updated_at: row.get::<_, String>(5)?,
            })
        },
    )
    .optional()
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "Global variable not found".to_string())
}

pub fn list(conn: &Connection) -> Result<Vec<super::GlobalVar>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, name, secure, value, created_at, updated_at FROM global_vars ORDER BY name COLLATE NOCASE",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(super::GlobalVar {
                id: row.get::<_, String>(0)?,
                name: row.get::<_, String>(1)?,
                secure: row.get::<_, i64>(2)? != 0,
                // A secure row stores an empty column: the value lives in the keyring.
                value: if row.get::<_, i64>(2)? != 0 {
                    None
                } else {
                    Some(row.get::<_, String>(3)?)
                },
                created_at: row.get::<_, String>(4)?,
                updated_at: row.get::<_, String>(5)?,
            })
        })
        .map_err(|error| error.to_string())?;

    let mut vars = Vec::new();
    for row in rows {
        vars.push(row.map_err(|error| error.to_string())?);
    }
    Ok(vars)
}
