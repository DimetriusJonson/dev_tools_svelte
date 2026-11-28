use super::*;
use crate::db;

fn memory_db() -> Connection {
    let connection = Connection::open_in_memory().expect("in-memory database");
    db::init_schema(&connection).expect("schema");
    connection
}

fn property(name: &str, value: &str) -> RestProperty {
    RestProperty {
        name: name.to_string(),
        value: value.to_string(),
    }
}

fn file_row(name: &str, path: &str, filename: &str) -> RestFileRow {
    RestFileRow {
        name: name.to_string(),
        path: path.to_string(),
        filename: filename.to_string(),
    }
}

fn row_counts(connection: &Connection) -> (i64, i64) {
    let files: i64 = connection
        .query_row("SELECT COUNT(*) FROM rest_request_files", [], |row| {
            row.get(0)
        })
        .expect("file count");
    let fields: i64 = connection
        .query_row("SELECT COUNT(*) FROM rest_request_multipart", [], |row| {
            row.get(0)
        })
        .expect("multipart count");
    (files, fields)
}

fn simple_draft(name: &str) -> RestRequestDraft {
    RestRequestDraft {
        project_id: None,
        name: name.to_string(),
        method: "GET".to_string(),
        url: "https://example.com".to_string(),
        body: String::new(),
        body_type: "json".to_string(),
        save_response: false,
        headers: vec![],
        form: vec![],
        multipart: vec![],
        files: vec![],
        ..Default::default()
    }
}

fn plain_values(entries: &[(&str, &str)]) -> VarValues {
    let mut values = VarValues::default();
    for (name, value) in entries {
        let key = name.to_ascii_lowercase();
        values.real.insert(key.clone(), value.to_string());
        values.masked.insert(key, value.to_string());
    }
    values
}

fn values_with_a_secret(secure: &[&str]) -> VarValues {
    let mut values = VarValues::default();
    for name in secure {
        let key = name.to_ascii_lowercase();
        values.real.insert(key.clone(), "s3cret".to_string());
        values.masked.insert(key, vars::SECRET_MASK.to_string());
    }
    values
}

fn prepare_headers_adds_the_default_headers_and_the_dump_keeps_them() {
    let url = normalize_rest_url("https://example.com/api").expect("url");
    let resolved = resolve_body("json", "", &[], &[], &[], "unused").expect("body");
    let headers = prepare_headers(&url, &[], &resolved, "json", None);
    let raw = build_raw_request("GET", &url, &headers, "");
    assert!(raw.contains("user-agent: WebDevUsefulTools Client"));
    assert!(raw.contains("accept-encoding: gzip"));
    assert!(raw.contains("host: example.com"));
    assert!(!raw.contains("content-length"));
}
#[test]
fn normalizes_urls() {
    assert_eq!(
        normalize_rest_url("example.com/test")
            .expect("url")
            .as_str(),
        "http://example.com/test"
    );
    assert_eq!(
        normalize_rest_url("https://example.com/a?b=1")
            .expect("url")
            .as_str(),
        "https://example.com/a?b=1"
    );
    // A `://` inside the query must not be mistaken for a scheme: the bare host
    // still needs its `http://` prefix, exactly like `services/rest.ts`.
    assert_eq!(
        normalize_rest_url("example.com/?next=http://y")
            .expect("url")
            .as_str(),
        "http://example.com/?next=http://y"
    );
    assert_eq!(
        normalize_rest_url("example.com:8080/x")
            .expect("url")
            .as_str(),
        "http://example.com:8080/x"
    );
    assert_eq!(
        normalize_rest_url("HTTP://Example.COM/Path")
            .expect("url")
            .as_str(),
        "http://example.com/Path"
    );
    assert!(normalize_rest_url("").is_err());
    assert!(normalize_rest_url("ftp://example.com").is_err());
}

#[test]
fn detects_languages() {
    assert_eq!(
        language_for_content_type("application/json; charset=utf-8").as_deref(),
        Some("json")
    );
    assert_eq!(
        language_for_content_type("application/xml").as_deref(),
        Some("xml")
    );
    assert_eq!(
        language_for_content_type("text/html").as_deref(),
        Some("html")
    );
    assert_eq!(
        language_for_content_type("text/plain").as_deref(),
        Some("text")
    );
    assert_eq!(language_for_content_type("application/octet-stream"), None);
    assert_eq!(language_for_body("", "<root/>").as_deref(), Some("xml"));
    assert_eq!(language_for_body("", "{\"a\":1}").as_deref(), Some("json"));
}

#[test]
fn reads_html_flavoured_types_and_html_documents() {
    // The HTML language is used for every subtype that says HTML, and XHTML is
    // matched before XML so it never lands on the XML language.
    for content_type in [
        "text/html; charset=utf-8",
        "application/xhtml+xml",
        "application/xhtml",
        "text/x-html",
    ] {
        assert_eq!(
            language_for_content_type(content_type).as_deref(),
            Some("html"),
            "{content_type}"
        );
    }
    assert_eq!(
        language_for_content_type("application/atom+xml").as_deref(),
        Some("xml")
    );
    // A body with no header is HTML when it carries an HTML tag or an HTML doctype.
    assert_eq!(
        language_for_body("", "<!DOCTYPE html><html><body>hi</body></html>").as_deref(),
        Some("html")
    );
    assert_eq!(
        language_for_body("", "<!doctype html>").as_deref(),
        Some("html")
    );
    assert_eq!(
        language_for_body("", "<!DOCTYPE html>").as_deref(),
        Some("html")
    );
    assert_eq!(
        language_for_body("", "<soap:Envelope/>").as_deref(),
        Some("xml")
    );
}

#[test]
fn parses_content_disposition() {
    assert_eq!(
        filename_from_content_disposition("attachment; filename=\"report.csv\""),
        Some("report.csv".to_string())
    );
    assert_eq!(
        filename_from_content_disposition("attachment; filename*=UTF-8''my%20file.txt"),
        Some("my file.txt".to_string())
    );
    // A quoted value keeps its semicolon instead of ending at the first one.
    assert_eq!(
        filename_from_content_disposition("attachment; filename=\"a;b.txt\""),
        Some("a;b.txt".to_string())
    );
    assert_eq!(
        filename_from_content_disposition("attachment; filename*=UTF-8''a%3Bb.txt"),
        Some("a;b.txt".to_string())
    );
    // The extended parameter wins over the plain one, whatever their order.
    assert_eq!(
        filename_from_content_disposition(
            "attachment; filename=\"fallback.txt\"; filename*=UTF-8''my%20file.txt"
        ),
        Some("my file.txt".to_string())
    );
    // A broken extended value keeps the text the server sent, like the browser.
    assert_eq!(
        filename_from_content_disposition("attachment; filename*=UTF-8''caf%E9.txt"),
        Some("caf%E9.txt".to_string())
    );
    assert_eq!(filename_from_content_disposition("inline"), None);
}

#[test]
fn only_the_disposition_type_marks_an_attachment() {
    assert!(is_attachment_disposition("attachment"));
    assert!(is_attachment_disposition(
        "ATTACHMENT; filename=\"report.csv\""
    ));
    // A filename that happens to contain the word is not the disposition type.
    assert!(!is_attachment_disposition(
        "inline; filename=\"attachment.pdf\""
    ));
    assert!(!is_attachment_disposition(""));
}

#[test]
fn builds_raw_request_with_defaults() {
    let url = normalize_rest_url("https://example.com/api?x=1").expect("url");
    let resolved = resolve_body("json", "{\"a\":1}", &[], &[], &[], "unused").expect("body");
    let headers = prepare_headers(&url, &[], &resolved, "json", None);
    let raw = build_raw_request("POST", &url, &headers, "{\"a\":1}");
    assert!(raw.starts_with("POST /api?x=1 HTTP/1.1\r\n"));
    assert!(raw.contains("host: example.com"));
    assert!(raw.contains("content-type: application/json"));
    assert!(raw.contains("content-length: 7"));
    assert!(raw.ends_with("{\"a\":1}"));
}

#[test]
fn status_line_keeps_version_and_reason() {
    assert_eq!(
        build_status_line(Version::HTTP_11, StatusCode::OK),
        "HTTP/1.1 200 OK"
    );
    assert_eq!(
        build_status_line(Version::HTTP_2, StatusCode::NOT_FOUND),
        "HTTP/2.0 404 Not Found"
    );
    // A code the RFCs never named has no reason phrase, so the line carries no
    // trailing space for the Raw response dump to keep.
    assert_eq!(
        build_status_line(Version::HTTP_11, StatusCode::from_u16(599).unwrap()),
        "HTTP/1.1 599"
    );
}

#[test]
fn encodes_form_rows_like_urlsearchparams() {
    let rows = vec![property("name", "John Doe"), property("tag", "a&b")];
    assert_eq!(encode_form_urlencoded(&rows), "name=John+Doe&tag=a%26b");
    assert_eq!(
        encode_form_urlencoded(&[property("q", "привет")]),
        "q=%D0%BF%D1%80%D0%B8%D0%B2%D0%B5%D1%82"
    );
    assert_eq!(encode_form_urlencoded(&[property("  ", "x")]), "");
    assert_eq!(encode_form_urlencoded(&[]), "");
}

#[test]
fn form_table_has_priority_over_text_body() {
    let rows = vec![property("user", "a"), property("pass", "b")];
    let resolved = |body_type: &str, body: &str, form: &[RestProperty]| {
        resolve_body(body_type, body, form, &[], &[], "Boundary").expect("body")
    };
    let form = resolved("form", "{\"a\":1}", &rows);
    assert_eq!(form.dump, "user=a&pass=b");
    assert_eq!(form.wire, form.dump.as_bytes());
    assert_eq!(resolved("json", "{\"a\":1}", &rows).dump, "{\"a\":1}");
    assert_eq!(resolved("text", "plain", &rows).dump, "plain");
    assert_eq!(resolved("form", "{\"a\":1}", &[]).dump, "");
}

#[test]
fn prepare_call_uses_form_rows_and_their_content_type() {
    let call = prepare_call(
        "POST",
        "https://example.com/login",
        &[],
        "{\"ignored\":true}",
        "form",
        &[property("user", "a b"), property("pass", "c&d")],
        &[],
        &[],
        &VarValues::default(),
    )
    .expect("prepared call");
    assert_eq!(call.body, b"user=a+b&pass=c%26d".to_vec());
    assert!(call
        .raw_request
        .contains("content-type: application/x-www-form-urlencoded"));
    assert!(call
        .raw_request
        .contains(&format!("content-length: {}", call.body.len())));
    assert!(call.raw_request.ends_with("user=a+b&pass=c%26d"));
    assert!(!call.raw_request.contains("ignored"));
}

#[test]
fn multipart_body_is_encoded_with_the_boundary_and_a_dump() {
    let directory = std::env::temp_dir().join(format!("rest-multipart-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&directory).expect("temp dir");
    let path = directory.join("report.txt");
    std::fs::write(&path, b"note content").expect("fixture");

    let files = vec![RestFileRow {
        name: "document".to_string(),
        path: path.display().to_string(),
        filename: String::new(),
    }];
    let fields = vec![property("comment", "hello world"), property(" ", "dropped")];
    let resolved = resolve_body("multipart", "{\"ignored\":1}", &[], &fields, &files, "BND")
        .expect("multipart body");

    let wire = String::from_utf8(resolved.wire.clone()).expect("text body");
    assert!(wire.contains("--BND\r\ncontent-disposition: form-data; name=\"comment\""));
    assert!(wire.contains("hello world"));
    assert!(!wire.contains("dropped"));
    assert!(wire.contains("filename=\"report.txt\""));
    assert!(wire.contains("content-type: text/plain"));
    assert!(wire.contains("note content"));
    assert!(wire.ends_with("--BND--\r\n"));

    // The dump keeps the same framing without the payload and reports its length.
    assert!(resolved.dump.contains("<bytes of "));
    assert!(!resolved.dump.contains("note content"));
    assert!(!resolved.dump.contains("ignored"));

    let call = prepare_call(
        "POST",
        "https://example.com/upload",
        &[property("content-type", "application/json")],
        "",
        "multipart",
        &[],
        &fields,
        &files,
        &VarValues::default(),
    )
    .expect("prepared call");
    // `prepare_call` generates its own boundary, so only the framing is comparable.
    let boundary = call
        .headers
        .iter()
        .find(|(name, _)| name.as_str() == "content-type")
        .map(|(_, value)| {
            value
                .to_str()
                .unwrap_or_default()
                .replace("multipart/form-data; boundary=", "")
        })
        .expect("content type");
    assert!(boundary.len() >= 8);
    let body = String::from_utf8(call.body.clone()).expect("utf8 body");
    assert!(body.contains(&format!(
        "--{boundary}\r\ncontent-disposition: form-data; name=\"comment\""
    )));
    assert!(body.contains("note content"));
    assert!(body.ends_with(&format!("--{boundary}--\r\n")));
    assert!(call.raw_request.contains(&format!(
        "content-type: multipart/form-data; boundary={boundary}"
    )));
    assert!(!call.raw_request.contains("application/json"));
    // The stored dump is the redacted text: its content-length describes that text,
    // not the wire body (whose length would leak the file size). 299 bytes of framing
    // and payload become a much shorter marker dump.
    let body_start = call
        .raw_request
        .find("\r\n\r\n")
        .map(|index| index + 4)
        .unwrap_or(0);
    let dump_text = &call.raw_request[body_start..];
    let declared_length = call
        .raw_request
        .lines()
        .find(|line| line.starts_with("content-length:"))
        .and_then(|line| line["content-length:".len()..].trim().parse::<usize>().ok());
    assert_eq!(declared_length, Some(dump_text.len()));
    assert_ne!(declared_length, Some(call.body.len()));
    assert_eq!(
        call.headers
            .iter()
            .filter(|(name, _)| name.as_str() == "content-type")
            .count(),
        1
    );

    // A file row with no path cannot be sent: nothing is invented for it.
    let missing = resolve_body(
        "multipart",
        "",
        &[],
        &[],
        &[RestFileRow {
            name: "document".to_string(),
            path: String::new(),
            filename: "gone.txt".to_string(),
        }],
        "BND",
    );
    assert!(missing.is_err());

    std::fs::remove_dir_all(&directory).ok();
}

#[test]
fn project_and_request_roundtrip() {
    let connection = memory_db();
    let project = create_rest_project(&connection, "Local API").expect("project");
    assert_eq!(
        list_rest_projects(&connection).expect("list"),
        vec![project.clone()]
    );

    let draft = RestRequestDraft {
        project_id: Some(project.id.clone()),
        name: "Login".to_string(),
        method: "POST".to_string(),
        url: "https://example.com/login".to_string(),
        body: "{\"user\":\"a\"}".to_string(),
        body_type: "json".to_string(),
        save_response: true,
        headers: vec![property("Accept", "application/json")],
        form: vec![],
        multipart: vec![],
        files: vec![],
        ..Default::default()
    };
    let created = create_rest_request(&connection, &draft).expect("request");
    assert_eq!(created.name, "Login");
    assert_eq!(created.headers, draft.headers);
    assert_eq!(created.body_type, "json");

    let update = RestRequestUpdate {
        id: created.id.clone(),
        project_id: created.project_id.clone(),
        name: "Login v2".to_string(),
        method: "POST".to_string(),
        url: "https://example.com/login".to_string(),
        body: "{}".to_string(),
        body_type: "json".to_string(),
        save_response: false,
        headers: vec![property("Accept", "text/plain")],
        form: vec![property("a", "1")],
        multipart: vec![],
        files: vec![],
        ..Default::default()
    };
    update_rest_request(&connection, &update).expect("update");
    let stored = read_rest_request(&connection, &created.id)
        .expect("read")
        .expect("present");
    assert_eq!(stored.name, "Login v2");
    assert_eq!(stored.headers, update.headers);
    assert_eq!(stored.form, update.form);

    save_rest_response(
        &connection,
        &created.id,
        "{\"ok\":true}",
        &[property("content-type", "application/json")],
        "POST /login HTTP/1.1",
        "HTTP/1.1 200 OK",
    )
    .expect("save response");
    let with_response = read_rest_request(&connection, &created.id)
        .expect("read")
        .expect("present");
    assert_eq!(
        with_response.response_body.as_deref(),
        Some("{\"ok\":true}")
    );
    assert_eq!(
        with_response.response_headers,
        vec![property("content-type", "application/json")]
    );
    assert_eq!(
        with_response.raw_request.as_deref(),
        Some("POST /login HTTP/1.1")
    );
    assert_eq!(
        with_response.response_status_line.as_deref(),
        Some("HTTP/1.1 200 OK")
    );

    clear_rest_response(&connection, &created.id).expect("clear");
    let cleared = read_rest_request(&connection, &created.id)
        .expect("read")
        .expect("present");
    assert_eq!(cleared.response_body, None);
    assert!(cleared.response_headers.is_empty());
    assert_eq!(cleared.response_status_line, None);
}

#[test]
fn open_tabs_round_trip_and_unknown_codes_fall_back_to_the_first_tab() {
    let connection = memory_db();
    let draft = RestRequestDraft {
        name: "Tabs".to_string(),
        request_tab: "Raw".to_string(),
        multipart_tab: "FILES".to_string(),
        response_tab: "not-a-tab".to_string(),
        ..Default::default()
    };
    let created = create_rest_request(&connection, &draft).expect("request");
    // Codes are stored lowercase, and a code the panel does not have reads as its
    // first tab rather than rendering a tab that does not exist.
    assert_eq!(created.request_tab, "raw");
    assert_eq!(created.multipart_tab, "files");
    assert_eq!(created.response_tab, "response");

    // A draft written before the tabs were stored names none of them.
    let legacy = create_rest_request(&connection, &simple_draft("Legacy")).expect("legacy");
    assert_eq!(legacy.request_tab, "headers");
    assert_eq!(legacy.multipart_tab, "fields");
    assert_eq!(legacy.response_tab, "response");

    let update = RestRequestUpdate {
        id: created.id.clone(),
        name: "Tabs".to_string(),
        request_tab: "cookies".to_string(),
        multipart_tab: "fields".to_string(),
        response_tab: "headers".to_string(),
        ..Default::default()
    };
    update_rest_request(&connection, &update).expect("update");
    let stored = read_rest_request(&connection, &created.id)
        .expect("read")
        .expect("present");
    assert_eq!(stored.request_tab, "cookies");
    assert_eq!(stored.multipart_tab, "fields");
    assert_eq!(stored.response_tab, "headers");

    // The copy of a request opens on the same tabs as its source.
    let duplicate = duplicate_rest_request(&connection, &created.id).expect("duplicate");
    assert_eq!(duplicate.request_tab, "cookies");
    assert_eq!(duplicate.multipart_tab, "fields");
    assert_eq!(duplicate.response_tab, "headers");
}
