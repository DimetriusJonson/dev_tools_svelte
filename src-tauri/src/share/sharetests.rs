use super::links::{
    build_deep_link, language_for, normalize_server, parse_deep_link, viewer_response,
};
use super::*;

const ID: &str = "550e8400-e29b-41d4-a716-446655440000";

#[test]
fn builds_and_parses_deep_link() {
    let link = build_deep_link("http://192.168.1.10:3030", ID).expect("link");
    let parsed = parse_deep_link(&link).expect("parse");
    assert_eq!(
        parsed,
        DeepLinkTarget {
            server: "http://192.168.1.10:3030".to_string(),
            id: ID.to_string(),
        }
    );
}

#[test]
fn rejects_unsafe_links() {
    assert!(parse_deep_link(
        "https://view?server=http://192.168.1.10:3030&id=550e8400-e29b-41d4-a716-446655440000"
    )
    .is_err());
    assert!(parse_deep_link("webdev-useful-tools://view?server=http://8.8.8.8:3030&id=550e8400-e29b-41d4-a716-446655440000").is_err());
    assert!(parse_deep_link(
        "webdev-useful-tools://view?server=file://tmp&id=550e8400-e29b-41d4-a716-446655440000"
    )
    .is_err());
    assert!(parse_deep_link("webdev-useful-tools://view?server=http://192.168.1.10:4000&id=550e8400-e29b-41d4-a716-446655440000").is_err());
    assert!(
        parse_deep_link("webdev-useful-tools://view?server=http://192.168.1.10:3030&id=nope")
            .is_err()
    );
}

#[test]
fn detects_viewer_language() {
    assert_eq!(language_for("application/json", "data.bin"), Some("json"));
    assert_eq!(language_for("application/xml", "data.bin"), Some("xml"));
    assert_eq!(language_for("text/plain", "notes.bin"), Some("text"));
    assert_eq!(language_for("application/octet-stream", "data.bin"), None);
    assert_eq!(
        language_for("application/octet-stream", "README.md"),
        Some("text")
    );
}

#[test]
fn text_response_contains_content() {
    let upload = db::SharedUpload {
        id: ID.to_string(),
        filename: "data.json".to_string(),
        content_type: "application/json".to_string(),
        data: br#"{"a":1}"#.to_vec(),
        size: 7,
        created_at: "now".to_string(),
        expires_at: None,
        stored: true,
    };
    let response = viewer_response(&upload);
    assert_eq!(response.viewer, "code");
    assert_eq!(response.language.as_deref(), Some("json"));
    assert_eq!(response.content.as_deref(), Some(r#"{"a":1}"#));
    assert!(response.stored);
    assert_eq!(response.expires_at, None);
}

#[test]
fn binary_response_has_no_content() {
    let upload = db::SharedUpload {
        id: ID.to_string(),
        filename: "data.bin".to_string(),
        content_type: "application/octet-stream".to_string(),
        data: vec![0, 1, 2, 3],
        size: 4,
        created_at: "now".to_string(),
        expires_at: Some("2030-01-01 00:00:00".to_string()),
        stored: false,
    };
    let response = viewer_response(&upload);
    assert_eq!(response.viewer, "binary");
    assert_eq!(response.language, None);
    assert_eq!(response.content, None);
    assert_eq!(response.raw_url, format!("/api/uploads/{ID}/raw"));
    assert!(!response.stored);
    assert_eq!(response.expires_at.as_deref(), Some("2030-01-01 00:00:00"));
}

#[test]
fn parses_every_retention_option() {
    assert_eq!(parse_retention("none"), Some(Retention::Memory));
    assert_eq!(parse_retention("1D"), Some(Retention::Days(1)));
    assert_eq!(parse_retention(" 3d "), Some(Retention::Days(3)));
    assert_eq!(parse_retention("7d"), Some(Retention::Days(7)));
    assert_eq!(parse_retention("always"), Some(Retention::Always));
    assert_eq!(parse_retention(""), None);
    assert_eq!(parse_retention("30d"), None);
}

#[test]
fn memory_store_evicts_the_oldest_entry() {
    let uploads = MemoryUploads::default();
    let mut ids = Vec::new();
    for index in 0..=MAX_MEMORY_UPLOADS {
        let id = format!("{index:08}-{index:08}-{index:08}-{index:08}");
        uploads.insert(db::SharedUpload {
            id: id.clone(),
            filename: format!("{index}.txt"),
            content_type: "text/plain".to_string(),
            data: vec![index as u8],
            size: 1,
            created_at: "now".to_string(),
            expires_at: None,
            stored: false,
        });
        ids.push(id);
    }

    assert_eq!(uploads.len(), MAX_MEMORY_UPLOADS);
    assert_eq!(uploads.get(&ids[0]), None, "the oldest entry gave way");
    let newest = &ids[ids.len() - 1];
    assert!(uploads.get(newest).is_some());
    assert!(uploads.remove(newest), "the newest entry left on request");
    assert!(
        !uploads.remove(newest),
        "a second delete finds nothing to remove"
    );
    assert!(uploads.remove(&ids[ids.len() - 2]));
    assert_eq!(uploads.get(&ids[ids.len() - 2]), None);
    assert!(!uploads.remove("absent"));
}

#[test]
fn builds_a_link_without_a_token_and_ignores_stray_parameters() {
    let link = build_deep_link("http://192.168.1.10:3030", ID).expect("link");
    assert!(!link.contains("token"));
    let parsed = parse_deep_link(&format!("{link}&token=0123456789abcdef")).expect("parse");
    assert_eq!(parsed.server, "http://192.168.1.10:3030");
    assert_eq!(parsed.id, ID);
}

#[test]
fn rejects_public_server() {
    assert!(normalize_server("http://8.8.8.8:3030").is_err());
    assert!(normalize_server("http://192.168.1.10:3030").is_ok());
    assert!(normalize_server("http://127.0.0.1:3030").is_ok());
}

#[test]
fn pending_link_can_be_taken_once() {
    let pending = PendingDeepLink::default();
    pending.set(DeepLinkTarget {
        server: "http://192.168.1.10:3030".to_string(),
        id: ID.to_string(),
    });
    assert!(pending.take().is_some());
    assert!(pending.take().is_none());
}

#[test]
fn server_state_tracks_start_error_and_stop() {
    let state = ShareServerState::default();
    assert!(!state.snapshot().running);
    assert_eq!(state.snapshot().port, SHARE_PORT);

    let (sender, mut receiver) = watch::channel(false);
    state.mark_started(sender);
    let started = state.snapshot();
    assert!(started.running);
    assert_eq!(started.error, None);

    state.mark_error("port busy".to_string());
    let failed = state.snapshot();
    assert!(!failed.running);
    assert_eq!(failed.error.as_deref(), Some("port busy"));

    state.stop();
    assert!(*receiver.borrow_and_update());
}
