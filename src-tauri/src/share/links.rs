use std::net::Ipv4Addr;
use std::path::Path;

use tauri::Url;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_deep_link::DeepLinkExt;
use uuid::Uuid;

use crate::db::{self};

use super::*;

pub fn is_lan_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || (octets[0] == 100 && (64..=127).contains(&octets[1]))
}

pub fn normalize_server(raw: &str) -> Result<String, String> {
    let url = Url::parse(raw.trim()).map_err(|error| format!("Invalid server URL: {error}"))?;
    if url.scheme() != "http" {
        return Err("Share server must use http".to_string());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Share server must not contain credentials".to_string());
    }
    if url.port() != Some(SHARE_PORT) {
        return Err(format!("Share server must use port {SHARE_PORT}"));
    }
    if !matches!(url.path(), "" | "/") || url.query().is_some() || url.fragment().is_some() {
        return Err("Share server must be a bare origin".to_string());
    }
    let host = url
        .host_str()
        .ok_or_else(|| "Share server has no host".to_string())?;
    let ip: Ipv4Addr = host
        .parse()
        .map_err(|_| "Share server must be an IPv4 address".to_string())?;
    if !is_lan_ipv4(ip) {
        return Err("Share server must be on the local network".to_string());
    }
    Ok(format!("http://{ip}:{SHARE_PORT}"))
}

pub fn normalize_id(raw: &str) -> Result<String, String> {
    let parsed = Uuid::parse_str(raw.trim()).map_err(|_| "Invalid upload id".to_string())?;
    if parsed.get_version_num() != 4 {
        return Err("Invalid upload id".to_string());
    }
    Ok(parsed.to_string())
}

pub fn build_deep_link(server: &str, id: &str) -> Result<String, String> {
    let mut url = Url::parse(&format!("{SHARE_SCHEME}://view"))
        .map_err(|error| format!("Could not build share link: {error}"))?;
    url.query_pairs_mut()
        .append_pair("server", server)
        .append_pair("id", id);
    Ok(url.to_string())
}

pub fn parse_deep_link(raw: &str) -> Result<DeepLinkTarget, String> {
    let url = Url::parse(raw).map_err(|error| format!("Invalid deep link: {error}"))?;
    if url.scheme() != SHARE_SCHEME || url.host_str() != Some("view") {
        return Err("Unexpected deep link target".to_string());
    }
    if !matches!(url.path(), "" | "/") {
        return Err("Unexpected deep link path".to_string());
    }

    let mut server = None;
    let mut id = None;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "server" => server = Some(value.into_owned()),
            "id" => id = Some(value.into_owned()),
            _ => {}
        }
    }

    let server = normalize_server(&server.ok_or_else(|| "Deep link has no server".to_string())?)?;
    let id = normalize_id(&id.ok_or_else(|| "Deep link has no upload id".to_string())?)?;
    Ok(DeepLinkTarget { server, id })
}

pub fn language_for(content_type: &str, filename: &str) -> Option<&'static str> {
    let content_type = content_type.to_ascii_lowercase();
    let filename = filename.to_ascii_lowercase();

    if content_type.contains("json") || filename.ends_with(".json") {
        return Some("json");
    }
    if content_type.contains("xml") || filename.ends_with(".xml") {
        return Some("xml");
    }
    if content_type.starts_with("text/")
        || content_type.contains("javascript")
        || content_type.contains("yaml")
        || content_type.contains("toml")
        || [
            ".txt", ".md", ".log", ".csv", ".yaml", ".yml", ".toml", ".ini", ".cfg", ".conf",
            ".js", ".ts", ".css", ".html", ".sql",
        ]
        .iter()
        .any(|extension| filename.ends_with(extension))
    {
        return Some("text");
    }
    None
}

pub fn viewer_response(upload: &db::SharedUpload) -> SharedUploadResponse {
    let language = language_for(&upload.content_type, &upload.filename);
    let content = language.and_then(|_| String::from_utf8(upload.data.clone()).ok());

    let (viewer, language, content) = match (language, content) {
        (Some(language), Some(content)) => (
            "code".to_string(),
            Some(language.to_string()),
            Some(content),
        ),
        _ => ("binary".to_string(), None, None),
    };

    SharedUploadResponse {
        id: upload.id.clone(),
        filename: upload.filename.clone(),
        content_type: upload.content_type.clone(),
        size: upload.size,
        created_at: upload.created_at.clone(),
        viewer,
        language,
        content,
        raw_url: format!("/api/uploads/{}/raw", upload.id),
        stored: upload.stored,
        expires_at: upload.expires_at.clone(),
    }
}

pub fn list_network_interfaces() -> Vec<NetworkInterface> {
    let mut interfaces = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| match interface.addr {
            if_addrs::IfAddr::V4(address) if is_lan_ipv4(address.ip) => Some(NetworkInterface {
                name: interface.name,
                ip: address.ip.to_string(),
                url: format!("http://{}:{SHARE_PORT}", address.ip),
                is_loopback: address.ip.is_loopback(),
            }),
            _ => None,
        })
        .collect::<Vec<_>>();

    interfaces.sort_by(|left, right| {
        left.is_loopback
            .cmp(&right.is_loopback)
            .then_with(|| left.ip.cmp(&right.ip))
    });
    interfaces.dedup_by(|left, right| left.ip == right.ip);

    if interfaces.is_empty() {
        interfaces.push(NetworkInterface {
            name: "loopback".to_string(),
            ip: "127.0.0.1".to_string(),
            url: format!("http://127.0.0.1:{SHARE_PORT}"),
            is_loopback: true,
        });
    }

    interfaces
}

pub(crate) fn sanitize_filename(filename: &str) -> String {
    let name = filename
        .replace(['/', '\\', '\r', '\n', '"'], "_")
        .trim()
        .to_string();
    if name.is_empty() {
        "upload.bin".to_string()
    } else {
        name
    }
}

pub(crate) fn filename_from_path(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .map(|name| sanitize_filename(&name))
        .unwrap_or_else(|| "upload.bin".to_string())
}

pub(crate) fn content_type_from_path(path: &str) -> String {
    mime_guess::from_path(path)
        .first_or_octet_stream()
        .essence_str()
        .to_string()
}

pub(crate) fn validate_payload_size(size: usize) -> Result<(), String> {
    if size > MAX_UPLOAD_BYTES {
        Err(format!(
            "File is too large. Maximum size is {} MB",
            MAX_UPLOAD_BYTES / (1024 * 1024)
        ))
    } else {
        Ok(())
    }
}

pub(crate) fn upload_result(
    id: String,
    server: String,
    filename: String,
    size: u64,
    stored: bool,
    expires_at: Option<String>,
) -> Result<ShareUploadResult, String> {
    let link = build_deep_link(&server, &id)?;
    Ok(ShareUploadResult {
        id,
        link,
        server,
        filename,
        size,
        stored,
        expires_at,
    })
}

/// Stores the payload according to the retention the user picked. `Memory` never reaches
/// SQLite, so the entry disappears when the app closes and cannot be deleted by hand.
pub(crate) fn store_upload(
    store: &ShareStore,
    filename: String,
    content_type: String,
    data: &[u8],
    server: String,
    raw_retention: &str,
) -> Result<ShareUploadResult, String> {
    validate_payload_size(data.len())?;
    let retention =
        parse_retention(raw_retention).ok_or_else(|| "Unknown retention option".to_string())?;
    let size = data.len() as u64;

    if retention == Retention::Memory {
        let upload = {
            let connection = store.db.conn.lock().map_err(|error| error.to_string())?;
            db::SharedUpload {
                id: Uuid::new_v4().to_string(),
                filename: filename.clone(),
                content_type,
                data: data.to_vec(),
                size: size as i64,
                created_at: db::now_timestamp(&connection).map_err(|error| error.to_string())?,
                expires_at: None,
                stored: false,
            }
        };
        let id = upload.id.clone();
        store.memory.insert(upload);
        return upload_result(id, server, filename, size, false, None);
    }

    let (id, expires_at) = {
        let connection = store.db.conn.lock().map_err(|error| error.to_string())?;
        let expires_at = match retention {
            Retention::Days(days) => {
                Some(db::expiry_timestamp(&connection, days).map_err(|error| error.to_string())?)
            }
            Retention::Always | Retention::Memory => None,
        };
        let written = db::insert_shared_upload(
            &connection,
            &filename,
            &content_type,
            data,
            expires_at.as_deref(),
        )?;
        (written, expires_at)
    };
    upload_result(id, server, filename, size, true, expires_at)
}

pub(crate) fn focus_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub(crate) fn handle_deep_link_urls(app: &AppHandle, urls: Vec<Url>) {
    for url in urls {
        if let Ok(target) = parse_deep_link(url.as_str()) {
            if let Some(pending) = app.try_state::<PendingDeepLink>() {
                pending.set(target.clone());
            }
            focus_main_window(app);
            let _ = app.emit(DEEP_LINK_EVENT, target);
            break;
        }
    }
}

pub fn install_deep_link_handler(app: &AppHandle) {
    #[cfg(all(debug_assertions, any(target_os = "windows", target_os = "linux")))]
    if let Err(error) = app.deep_link().register_all() {
        eprintln!("Could not register deep link scheme: {error}");
    }

    if let Ok(Some(urls)) = app.deep_link().get_current() {
        handle_deep_link_urls(app, urls);
    }

    let app_handle = app.clone();
    app.deep_link().on_open_url(move |event| {
        handle_deep_link_urls(&app_handle, event.urls());
    });
}
