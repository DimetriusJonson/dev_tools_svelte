use rusqlite::{params, Connection};
use uuid::Uuid;

use super::db::{count_rows, duplicate_error, duplicate_name, find_row, read_one};
use super::secret::check_secret_size;
use super::{GlobalVar, GlobalVarInput, SecretStore};

fn validate_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if !super::template::is_valid_name(trimmed) {
        return Err(format!("invalid-name:{trimmed}"));
    }
    Ok(trimmed.to_string())
}

pub fn create(
    conn: &Connection,
    secrets: &dyn SecretStore,
    input: &GlobalVarInput,
) -> Result<GlobalVar, String> {
    let name = validate_name(&input.name)?;
    if duplicate_name(conn, &name, "")?.is_some() {
        return Err(format!("duplicate-name:{name}"));
    }

    let id = Uuid::new_v4().to_string();
    let value = input.value.clone().unwrap_or_default();

    if input.secure {
        check_secret_size(&value)?;
        // An empty secret is not written to the store: there is nothing to keep, and a
        // send that later reads it must fail loudly instead of sending an empty token.
        if !value.is_empty() {
            secrets.set(&id, &value)?;
        }
        if let Err(error) = conn.execute(
            "INSERT INTO global_vars (id, name, secure, value, sort_order) VALUES (?1, ?2, 1, '', ?3)",
            params![id, name, count_rows(conn)?],
        ) {
            // The keyring entry would otherwise outlive the row that names it.
            secrets.delete(&id).ok();
            return Err(duplicate_error(&name, error));
        }
    } else {
        conn.execute(
            "INSERT INTO global_vars (id, name, secure, value, sort_order) VALUES (?1, ?2, 0, ?3, ?4)",
            params![id, name, value, count_rows(conn)?],
        )
        .map_err(|error| duplicate_error(&name, error))?;
    }

    read_one(conn, &id)
}

pub fn update(
    conn: &Connection,
    secrets: &dyn SecretStore,
    id: &str,
    input: &GlobalVarInput,
) -> Result<GlobalVar, String> {
    let existing = match find_row(conn, id)? {
        Some(row) => row,
        None => return Err("Global variable not found".to_string()),
    };
    let (current_name, was_secure, current_value) = existing;
    let name = validate_name(&input.name)?;
    if duplicate_name(conn, &name, id)?.is_some() {
        return Err(format!("duplicate-name:{name}"));
    }

    // Renaming never touches the keyring: the account is the id, not the name.
    if was_secure && input.secure {
        if let Some(value) = &input.value {
            check_secret_size(value)?;
            if value.is_empty() {
                // Clearing a revealed secret erases the entry: the row now has no secret
                // and refuses to be sent until one is typed again.
                secrets.delete(id).ok();
            } else {
                secrets.set(id, value)?;
            }
        }
        conn.execute(
            "UPDATE global_vars SET name = ?1, secure = 1, value = '', updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
            params![name, id],
        )
        .map_err(|error| duplicate_error(&name, error))?;
        return read_one(conn, id);
    }

    if was_secure && !input.secure {
        // secure -> plain: the secret is pulled into SQLite on purpose, then erased.
        // The column has no size limit, so the keyring's limit no longer applies here.
        let value = match &input.value {
            Some(value) => value.clone(),
            None => secrets
                .get(id)?
                .ok_or_else(|| format!("secret-missing:{current_name}"))?,
        };
        conn.execute(
            "UPDATE global_vars SET name = ?1, secure = 0, value = ?2, updated_at = CURRENT_TIMESTAMP WHERE id = ?3",
            params![name, value, id],
        )
        .map_err(|error| duplicate_error(&name, error))?;
        // The row is already plain, so a failed erase is not reported: a repeated
        // delete of the same account is idempotent.
        secrets.delete(id).ok();
        return read_one(conn, id);
    }

    if !was_secure && input.secure {
        // plain -> secure: the value moves into the keyring before the column is emptied.
        let value = input.value.clone().unwrap_or_else(|| current_value.clone());
        check_secret_size(&value)?;
        if !value.is_empty() {
            secrets.set(id, &value)?;
        }
        if let Err(error) = conn.execute(
            "UPDATE global_vars SET name = ?1, secure = 1, value = '', updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
            params![name, id],
        ) {
            secrets.delete(id).ok();
            return Err(duplicate_error(&name, error));
        }
        return read_one(conn, id);
    }

    let value = input.value.clone().unwrap_or_else(|| current_value.clone());
    conn.execute(
        "UPDATE global_vars SET name = ?1, secure = 0, value = ?2, updated_at = CURRENT_TIMESTAMP WHERE id = ?3",
        params![name, value, id],
    )
    .map_err(|error| duplicate_error(&name, error))?;
    read_one(conn, id)
}

pub fn delete(conn: &Connection, secrets: &dyn SecretStore, id: &str) -> Result<(), String> {
    let existing = match find_row(conn, id)? {
        Some(row) => row,
        None => return Err("Global variable not found".to_string()),
    };
    // `delete_credential` answers "not found" for a secure row that never got a secret,
    // which is not an error. A store that cannot be reached still loses the row: the
    // account is keyed by an id nothing references any more.
    if existing.1 {
        secrets.delete(id).ok();
    }
    conn.execute("DELETE FROM global_vars WHERE id = ?1", params![id])
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn reveal(conn: &Connection, secrets: &dyn SecretStore, id: &str) -> Result<String, String> {
    let (_name, secure, value) = match find_row(conn, id)? {
        Some(row) => row,
        None => return Err("Global variable not found".to_string()),
    };
    if !secure {
        return Ok(value);
    }
    // A row whose secret was cleared has no entry; answering with an empty string lets the
    // page show an empty field to type it into. `load_values` is where a missing secret
    // stops a request.
    Ok(secrets.get(id)?.unwrap_or_default())
}
