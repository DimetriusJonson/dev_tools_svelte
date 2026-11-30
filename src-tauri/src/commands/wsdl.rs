#![allow(unused_imports)]
use crate::db::AppDb;
use crate::rest::RestProperty;
use crate::wsdl::store;
use crate::wsdl::*;

#[tauri::command(rename = "list_wsdl_projects", rename_all = "snake_case")]
pub(crate) fn cmd_list_wsdl_projects(
    db: tauri::State<'_, AppDb>,
) -> Result<Vec<WsdlProject>, String> {
    store::list_projects(db)
}

#[tauri::command(rename = "create_wsdl_project", rename_all = "snake_case")]
pub(crate) fn cmd_create_wsdl_project(
    db: tauri::State<'_, AppDb>,
    name: String,
) -> Result<WsdlProject, String> {
    store::create_project(db, name)
}

#[tauri::command(rename = "rename_wsdl_project", rename_all = "snake_case")]
pub(crate) fn cmd_rename_wsdl_project(
    db: tauri::State<'_, AppDb>,
    id: String,
    name: String,
) -> Result<(), String> {
    store::rename_project(db, id, name)
}

#[tauri::command(rename = "delete_wsdl_project", rename_all = "snake_case")]
pub(crate) fn cmd_delete_wsdl_project(
    db: tauri::State<'_, AppDb>,
    id: String,
) -> Result<(), String> {
    store::delete_project(db, id)
}

#[tauri::command(rename = "list_wsdl_files", rename_all = "snake_case")]
pub(crate) fn cmd_list_wsdl_files(
    db: tauri::State<'_, AppDb>,
) -> Result<Vec<WsdlFileSummary>, String> {
    store::list_files(db)
}

#[tauri::command(rename = "import_wsdl", rename_all = "snake_case")]
pub(crate) async fn cmd_import_wsdl(
    db: tauri::State<'_, AppDb>,
    cancel: tauri::State<'_, WsdlFetchState>,
    project_id: String,
    url: String,
    reset_templates: Option<bool>,
) -> Result<WsdlImportResult, String> {
    store::import_file(
        db,
        cancel,
        project_id,
        url,
        reset_templates.unwrap_or(false),
    )
    .await
}

#[tauri::command(rename = "count_wsdl_edited_templates", rename_all = "snake_case")]
pub(crate) fn cmd_count_wsdl_edited_templates(
    db: tauri::State<'_, AppDb>,
    id: String,
) -> Result<i64, String> {
    store::count_edited_templates(db, id)
}

#[tauri::command(rename = "delete_wsdl_file", rename_all = "snake_case")]
pub(crate) fn cmd_delete_wsdl_file(db: tauri::State<'_, AppDb>, id: String) -> Result<(), String> {
    store::delete_file(db, id)
}

#[tauri::command(rename = "cancel_wsdl_fetch", rename_all = "snake_case")]
pub(crate) fn cmd_cancel_wsdl_fetch(cancel: tauri::State<'_, WsdlFetchState>) -> bool {
    if cancel.cancel() {
        return true;
    }
    cancel.queue_cancellation();
    true
}

#[tauri::command(rename = "get_wsdl_operation", rename_all = "snake_case")]
pub(crate) fn cmd_get_wsdl_operation(
    db: tauri::State<'_, AppDb>,
    operation_id: String,
) -> Result<WsdlOperationDetail, String> {
    store::get_operation(db, operation_id)
}

#[tauri::command(rename = "save_wsdl_operation_state", rename_all = "snake_case")]
pub(crate) fn cmd_save_wsdl_operation_state(
    db: tauri::State<'_, AppDb>,
    operation_id: String,
    endpoint_id: String,
    request_body: String,
    headers: Vec<RestProperty>,
    save_response: bool,
) -> Result<(), String> {
    store::save_operation_state(
        db,
        WsdlOperationInput {
            operation_id,
            endpoint_id,
            request_body,
            headers,
            save_response,
        },
    )
}

#[tauri::command(rename = "save_wsdl_response", rename_all = "snake_case")]
pub(crate) fn cmd_save_wsdl_response(
    db: tauri::State<'_, AppDb>,
    operation_id: String,
    body: String,
    headers: Vec<RestProperty>,
    raw_request: String,
    status_line: Option<String>,
) -> Result<(), String> {
    store::save_response(db, operation_id, body, headers, raw_request, status_line)
}

#[tauri::command(rename = "clear_wsdl_response", rename_all = "snake_case")]
pub(crate) fn cmd_clear_wsdl_response(
    db: tauri::State<'_, AppDb>,
    operation_id: String,
) -> Result<(), String> {
    store::clear_response(db, operation_id)
}
