use tauri::{AppHandle, State};

use crate::vars::{
    create, delete, list, reveal, update, GlobalVar, GlobalVarInput, KeyringSecrets,
};

#[tauri::command(rename = "list_global_vars", rename_all = "snake_case")]
pub fn cmd_list_global_vars(db: State<'_, crate::db::AppDb>) -> Result<Vec<GlobalVar>, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    list(&connection)
}

#[tauri::command(rename = "create_global_var", rename_all = "snake_case")]
pub fn cmd_create_global_var(
    db: State<'_, crate::db::AppDb>,
    app: AppHandle,
    name: String,
    secure: bool,
    value: Option<String>,
) -> Result<GlobalVar, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    create(
        &connection,
        &KeyringSecrets::new(app),
        &GlobalVarInput {
            name,
            secure,
            value,
        },
    )
}

#[tauri::command(rename = "update_global_var", rename_all = "snake_case")]
pub fn cmd_update_global_var(
    db: State<'_, crate::db::AppDb>,
    app: AppHandle,
    id: String,
    name: String,
    secure: bool,
    value: Option<String>,
) -> Result<GlobalVar, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    update(
        &connection,
        &KeyringSecrets::new(app),
        &id,
        &GlobalVarInput {
            name,
            secure,
            value,
        },
    )
}

#[tauri::command(rename = "delete_global_var", rename_all = "snake_case")]
pub fn cmd_delete_global_var(
    db: State<'_, crate::db::AppDb>,
    app: AppHandle,
    id: String,
) -> Result<(), String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    delete(&connection, &KeyringSecrets::new(app), &id)
}

#[tauri::command(rename = "reveal_global_var", rename_all = "snake_case")]
pub fn cmd_reveal_global_var(
    db: State<'_, crate::db::AppDb>,
    app: AppHandle,
    id: String,
) -> Result<String, String> {
    let connection = db.conn.lock().map_err(|error| error.to_string())?;
    reveal(&connection, &KeyringSecrets::new(app), &id)
}
