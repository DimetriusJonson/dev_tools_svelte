use rusqlite::{params, Connection, OptionalExtension};

use super::VarValues;
use crate::vars::SECRET_MASK;

/// Reads the values of the variables a request mentions. A name with no row, or a
/// secure row whose keyring entry is gone, is an error rather than an empty string: a
/// request must never silently send `{{ token }}` or an empty token.
pub fn load_values(
    conn: &Connection,
    secrets: &dyn super::SecretStore,
    referenced: &[String],
) -> Result<super::VarValues, String> {
    let mut values = VarValues::default();
    for name in referenced {
        let key = name.to_ascii_lowercase();
        if values.real.contains_key(&key) {
            continue;
        }
        let row = conn
            .query_row(
                "SELECT id, secure, value FROM global_vars WHERE name = ?1 COLLATE NOCASE",
                params![name],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)? != 0,
                        row.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(|error| error.to_string())?;

        match row {
            None => return Err(format!("unknown-var:{key}")),
            Some((id, secure, plain)) => {
                if secure {
                    let secret = secrets
                        .get(&id)?
                        .filter(|secret| !secret.is_empty())
                        .ok_or_else(|| format!("secret-missing:{key}"))?;
                    values.real.insert(key.clone(), secret);
                    values.masked.insert(key, SECRET_MASK.to_string());
                } else {
                    values.real.insert(key.clone(), plain.clone());
                    values.masked.insert(key, plain);
                }
            }
        }
    }
    Ok(values)
}
