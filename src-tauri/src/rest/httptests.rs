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
fn form_and_multipart_values_are_substituted() {
    let values = plain_values(&[("name", "a b")]);
    let form = prepare_call(
        "POST",
        "https://example.com/p",
        &[],
        "",
        "form",
        &[property("field", "{{name}}")],
        &[],
        &[],
        &values,
    )
    .expect("form call");
    assert_eq!(form.body, b"field=a+b".to_vec());

    let directory = std::env::temp_dir().join(format!("rest-vars-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&directory).expect("temp dir");
    let path = directory.join("note.txt");
    std::fs::write(&path, b"payload").expect("fixture");
    let files = vec![RestFileRow {
        name: "document".to_string(),
        path: path.display().to_string(),
        filename: String::new(),
    }];

    let call = prepare_call(
        "POST",
        "https://example.com/p",
        &[],
        "",
        "multipart",
        &[],
        &[property("field", "{{name}}")],
        &files,
        &values,
    )
    .expect("multipart call");

    // The masked dump keeps the framing of the wire body and the length of the text it
    // shows, and never the file payload: the declared length matches the whole dump
    // text (whose multipart framing contains a blank line, so split on the first one).
    assert!(call.raw_request.contains("content-length: "));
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
    assert!(call.raw_request.contains("name=\"field\""));
    assert!(call.raw_request.contains("\r\n\r\na b\r\n"));
    assert!(String::from_utf8_lossy(&call.body).contains("a b"));
    assert!(!call.raw_request.contains("payload"));

    std::fs::remove_dir_all(&directory).ok();
}

#[test]
fn a_substituted_line_break_is_not_allowed_in_a_multipart_field() {
    let values = plain_values(&[("value", "one\r\ntwo")]);
    let error = prepare_call(
        "POST",
        "https://example.com/p",
        &[],
        "",
        "multipart",
        &[],
        &[property("field", "{{value}}")],
        &[],
        &values,
    )
    .unwrap_err();
    assert_eq!(error, "invalid-value:field=␍");
}

#[test]
fn a_substituted_line_break_is_not_allowed_in_a_header_value() {
    // The client validates the template text, so a secret that carries a line break is
    // only visible here: `http::HeaderValue` would refuse it with an unmapped text.
    let values = plain_values(&[("token", "a\r\nX-Injected: 1")]);
    let error = prepare_call(
        "POST",
        "https://example.com/p",
        &[property("Authorization", "Bearer {{token}}")],
        "",
        "json",
        &[],
        &[],
        &[],
        &values,
    )
    .unwrap_err();
    assert_eq!(error, "invalid-value:Authorization=␍");
}

#[test]
fn a_tab_stays_allowed_in_a_substituted_value() {
    let values = plain_values(&[("token", "a\tb")]);
    let call = prepare_call(
        "POST",
        "https://example.com/p",
        &[property("Authorization", "Bearer {{token}}")],
        "",
        "multipart",
        &[],
        &[property("field", "{{token}}")],
        &[],
        &values,
    )
    .expect("prepared call");
    assert!(call.headers.iter().any(|(_, value)| value == "Bearer a\tb"));
}

#[test]
fn an_unused_body_does_not_block_a_form_or_multipart_send() {
    let values = plain_values(&[("name", "value")]);
    // The buffer belongs to the JSON tab and never goes on the wire, so the template
    // in it names nothing that has to be resolved.
    let form = prepare_call(
        "POST",
        "https://example.com/p",
        &[],
        "{\"stale\":\"{{unused}}\"}",
        "form",
        &[property("field", "{{name}}")],
        &[],
        &[],
        &values,
    )
    .expect("form call");
    assert_eq!(form.body, b"field=value".to_vec());
    assert!(!form.raw_request.contains("stale"));

    let multipart = prepare_call(
        "POST",
        "https://example.com/p",
        &[],
        "{\"stale\":\"{{unused}}\"}",
        "multipart",
        &[],
        &[property("field", "{{name}}")],
        &[],
        &values,
    )
    .expect("multipart call");
    assert!(!multipart.raw_request.contains("unused"));
}

#[test]
fn a_leftover_file_row_does_not_block_a_json_send() {
    let values = plain_values(&[("dir", "/tmp")]);
    // The Form tables are only read when the Form tab is being sent, so a row kept
    // from an earlier multipart request cannot refuse a JSON body.
    let call = prepare_call(
        "POST",
        "https://example.com/p",
        &[],
        "{\"a\":1}",
        "json",
        &[],
        &[],
        &[file_row("document", "{{dir}}/note.txt", "note.txt")],
        &values,
    )
    .expect("json call");
    assert_eq!(call.body, b"{\"a\":1}".to_vec());
    assert!(!call.raw_request.contains("note.txt"));

    // The same row does refuse the multipart send that would write it verbatim.
    let error = prepare_call(
        "POST",
        "https://example.com/p",
        &[],
        "",
        "multipart",
        &[],
        &[],
        &[file_row("document", "{{dir}}/note.txt", "note.txt")],
        &values,
    )
    .unwrap_err();
    assert_eq!(error, "unresolved-template:dir");
}

#[test]
fn multipart_dump_length_matches_its_own_text_not_the_file_size() {
    let directory = std::env::temp_dir().join(format!("rest-dump-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&directory).expect("temp dir");
    let path = directory.join("report.txt");
    std::fs::write(&path, b"note content").expect("fixture");

    let files = vec![RestFileRow {
        name: "document".to_string(),
        path: path.display().to_string(),
        filename: String::new(),
    }];
    let call = prepare_call(
        "POST",
        "https://example.com/upload",
        &[],
        "",
        "multipart",
        &[],
        &[property("comment", "hello world")],
        &files,
        &VarValues::default(),
    )
    .expect("prepared call");

    // The stored dump shows the marker text, so its content-length must describe that
    // text: the wire length (with the real file bytes) would leak the file size and
    // disagree with the bytes the dump actually prints.
    // The stored dump is the redacted text: its content-length describes that whole
    // text, not the wire body (whose length would leak the file size).
    let body_start = call
        .raw_request
        .find("\r\n\r\n")
        .map(|index| index + 4)
        .unwrap_or(0);
    let dump_text = &call.raw_request[body_start..];
    let declared = call
        .raw_request
        .lines()
        .find(|line| line.starts_with("content-length:"))
        .and_then(|line| line["content-length:".len()..].trim().parse::<usize>().ok());
    assert_eq!(declared, Some(dump_text.len()));
    assert_ne!(declared, Some(call.body.len()));
    assert!(dump_text.contains("<bytes of "));

    std::fs::remove_dir_all(&directory).ok();
}

#[test]
fn duplicate_rest_request_falls_back_to_the_url_when_the_name_is_empty() {
    let connection = memory_db();
    let draft = RestRequestDraft {
        name: "".to_string(),
        url: "https://example.com/nameless".to_string(),
        ..simple_draft("Nameless")
    };
    let created = create_rest_request(&connection, &draft).expect("request");
    let duplicate = duplicate_rest_request(&connection, &created.id).expect("duplicate");
    assert_eq!(duplicate.name, "https://example.com/nameless");
}

#[test]
fn save_rest_response_stores_an_empty_status_line_as_null() {
    let connection = memory_db();
    let created = create_rest_request(&connection, &simple_draft("Status")).expect("request");
    save_rest_response(&connection, &created.id, "{}", &[], "POST /s HTTP/1.1", "").expect("save");
    let stored = read_rest_request(&connection, &created.id)
        .expect("read")
        .expect("present");
    assert_eq!(stored.response_status_line, None);
    assert_eq!(stored.response_body.as_deref(), Some("{}"));
}

#[test]
fn a_template_in_a_query_name_loads_no_values_and_is_refused() {
    let values = plain_values(&[("token", "x")]);
    let url = Url::parse("https://example.com/p?%7B%7Btoken%7D%7D=1").expect("url");
    assert!(referenced_var_names(&url, &[], "", "json", &[], &[]).is_empty());

    let error = prepare_call(
        "GET",
        "https://example.com/p?{{token}}=1",
        &[],
        "",
        "json",
        &[],
        &[],
        &[],
        &values,
    )
    .unwrap_err();
    assert_eq!(error, "unresolved-template:token");
}

#[test]
#[test]
fn form_encode_keeps_name_only_rows_and_drops_blank_name_rows() {
    // A row with a name but an empty value is sent as `name=`; a row with a value but
    // no name is dropped, exactly like the browser's `URLSearchParams` mirror and the
    // storage writers.
    assert_eq!(
        encode_form_urlencoded(&[property("a", ""), property("", "b"), property("c", "d")]),
        "a=&c=d"
    );
    assert_eq!(encode_form_urlencoded(&[property(" ", "x")]), "");
}

#[test]
fn host_header_names_the_port_when_one_is_given() {
    let url_with_port = normalize_rest_url("https://example.com:8443/api").expect("url");
    assert_eq!(host_header(&url_with_port), "example.com:8443");

    let url_without_port = normalize_rest_url("https://example.com/api").expect("url");
    assert_eq!(host_header(&url_without_port), "example.com");
}

#[test]
fn content_type_for_path_maps_known_extensions_and_falls_back() {
    assert_eq!(content_type_for_path(Path::new("report.csv")), "text/csv");
    assert_eq!(content_type_for_path(Path::new("photo.png")), "image/png");
    assert_eq!(
        content_type_for_path(Path::new("data")),
        "application/octet-stream"
    );
}

#[test]
fn sanitized_parameter_neutralises_quotes_backslashes_and_line_breaks() {
    assert!(sanitized_parameter("a\"b\\c").contains('_'));
    assert_eq!(sanitized_parameter("a\"b\\c"), "a_b_c".to_string());
    // A CR/LF pair becomes two spaces: each control character is neutralised on its own.
    assert_eq!(sanitized_parameter("one\r\ntwo"), "one  two".to_string());
    assert_eq!(sanitized_parameter("one\ntwo"), "one two".to_string());
    assert_eq!(sanitized_parameter("name"), "name".to_string());
}

#[test]
fn is_text_content_type_accepts_empty_and_text_like_types() {
    assert!(is_text_content_type(""));
    assert!(is_text_content_type("text/html; charset=utf-8"));
    assert!(is_text_content_type("application/json"));
    assert!(!is_text_content_type("application/octet-stream"));
    assert!(!is_text_content_type("image/png"));
}

#[test]
fn the_masked_dump_reports_its_own_length() {
    let values = values_with_a_secret(&["token"]);
    let call = prepare_call(
        "POST",
        "https://example.com/api",
        &[],
        "{\"token\":\"{{token}}\"}",
        "json",
        &[],
        &[],
        &[],
        &values,
    )
    .expect("prepared call");
    // The dump is a redacted artifact: a length of the real body would say how long
    // the secret is, and it would not match the masked text printed below it.
    let body_start = call
        .raw_request
        .find("\r\n\r\n")
        .map(|index| index + 4)
        .unwrap_or(0);
    let masked_text = &call.raw_request[body_start..];
    let masked = format!("{{\"token\":\"{}\"}}", vars::SECRET_MASK);
    assert_eq!(
        call.raw_request
            .lines()
            .find(|line| line.starts_with("content-length:"))
            .and_then(|line| line["content-length:".len()..].trim().parse::<usize>().ok()),
        Some(masked_text.len())
    );
    assert!(!call
        .raw_request
        .contains(&format!("content-length: {}", call.body.len())));
    assert_eq!(masked_text, masked);
}
