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
fn form_rows_are_stored_in_their_own_table() {
    let connection = memory_db();
    let body = "{\"q\":\"text buffer\"}".to_string();
    let rows = vec![property("q", "hello world"), property("page", "2")];

    let draft = RestRequestDraft {
        project_id: None,
        name: "Search".to_string(),
        method: "GET".to_string(),
        url: "https://example.com/search".to_string(),
        body: body.clone(),
        body_type: "json".to_string(),
        save_response: false,
        headers: vec![],
        form: rows.clone(),
        multipart: vec![],
        files: vec![],
        ..Default::default()
    };
    let created = create_rest_request(&connection, &draft).expect("request");

    let update = RestRequestUpdate {
        id: created.id.clone(),
        project_id: None,
        name: "Search".to_string(),
        method: "GET".to_string(),
        url: "https://example.com/search".to_string(),
        body: body.clone(),
        body_type: "form".to_string(),
        save_response: false,
        headers: vec![],
        form: rows.clone(),
        multipart: vec![],
        files: vec![],
        ..Default::default()
    };
    update_rest_request(&connection, &update).expect("update");

    let stored = read_rest_request(&connection, &created.id)
        .expect("read")
        .expect("present");
    assert_eq!(stored.body_type, "form");
    assert_eq!(stored.form, rows);
    // Selecting the Form-encode tab must not rewrite the JSON/XML/Text buffer.
    assert_eq!(stored.body, body);

    let form_rows: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM rest_request_form WHERE request_id = ?1",
            params![created.id],
            |row| row.get(0),
        )
        .expect("form row count");
    assert_eq!(form_rows, 2);

    let legacy_rows: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM rest_request_properties WHERE request_id = ?1 AND kind = 'form'",
            params![created.id],
            |row| row.get(0),
        )
        .expect("legacy property count");
    assert_eq!(legacy_rows, 0);
}

/** (file rows, field rows) still in the tables, to prove deletes clean up. */

#[test]
fn multipart_rows_survive_a_round_trip_a_duplicate_and_a_delete() {
    let connection = memory_db();
    let draft = RestRequestDraft {
        project_id: None,
        name: "Upload".to_string(),
        method: "POST".to_string(),
        url: "https://example.com/upload".to_string(),
        body: "{\"buffer\":\"untouched\"}".to_string(),
        body_type: "multipart".to_string(),
        save_response: false,
        headers: vec![],
        form: vec![property("encoded", "1")],
        multipart: vec![
            property("comment", "hello world"),
            property(" ", "dropped with a blank name"),
            property("flag", ""),
        ],
        files: vec![
            file_row("document", "/tmp/report.txt", "report.txt"),
            file_row(" ", "/tmp/anonymous.bin", ""),
        ],
        ..Default::default()
    };
    let created = create_rest_request(&connection, &draft).expect("request");

    let stored = read_rest_request(&connection, &created.id)
        .expect("read")
        .expect("present");
    assert_eq!(stored.body_type, "multipart");
    // Only named rows survive, in the order they were typed.
    assert_eq!(
        stored.multipart,
        vec![property("comment", "hello world"), property("flag", "")]
    );
    assert_eq!(
        stored.files,
        vec![file_row("document", "/tmp/report.txt", "report.txt")]
    );
    // Neither the JSON/XML/Text buffer nor the Form-encode table is rewritten.
    assert_eq!(stored.body, "{\"buffer\":\"untouched\"}");
    assert_eq!(stored.form, vec![property("encoded", "1")]);

    let duplicate = duplicate_rest_request(&connection, &created.id).expect("duplicate");
    assert_eq!(duplicate.body_type, "multipart");
    assert_eq!(duplicate.multipart, stored.multipart);
    assert_eq!(duplicate.files, stored.files);

    delete_rest_request(&connection, &created.id).expect("delete request");
    // Rows belong to a request, so deleting the source leaves the duplicate intact.
    assert_eq!(row_counts(&connection), (1, 2));
    delete_rest_request(&connection, &duplicate.id).expect("delete duplicate");
    // Both requests are gone, and their part rows went with them.
    assert_eq!(row_counts(&connection), (0, 0));
}

#[test]
fn updating_an_unknown_request_writes_nothing() {
    let connection = memory_db();
    let update = RestRequestUpdate {
        id: "missing".to_string(),
        project_id: None,
        name: "Ghost".to_string(),
        method: "POST".to_string(),
        url: "https://example.com".to_string(),
        body: String::new(),
        body_type: "multipart".to_string(),
        save_response: false,
        headers: vec![property("Accept", "*/*")],
        form: vec![property("encoded", "1")],
        multipart: vec![property("comment", "hello")],
        files: vec![file_row("document", "/tmp/report.txt", "report.txt")],
        ..Default::default()
    };
    assert!(update_rest_request(&connection, &update).is_err());
    // Child rows belong to a request that exists, so an unknown id leaves nothing
    // behind that no request can read or delete.
    assert_eq!(row_counts(&connection), (0, 0));
    for table in ["rest_request_properties", "rest_request_form"] {
        let count: i64 = connection
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .expect("row count");
        assert_eq!(count, 0, "{table}");
    }
}

#[test]
fn duplicates_and_deletes_requests() {
    let connection = memory_db();
    let project = create_rest_project(&connection, "P").expect("project");
    let draft = RestRequestDraft {
        project_id: Some(project.id.clone()),
        name: "Request".to_string(),
        method: "GET".to_string(),
        url: "https://example.com".to_string(),
        body: String::new(),
        body_type: "json".to_string(),
        save_response: false,
        headers: vec![property("Accept", "*/*")],
        form: vec![],
        multipart: vec![],
        files: vec![],
        ..Default::default()
    };
    let created = create_rest_request(&connection, &draft).expect("request");
    let duplicate = duplicate_rest_request(&connection, &created.id).expect("duplicate");
    assert_eq!(duplicate.name, "Request copy");
    assert_eq!(duplicate.headers, created.headers);
    assert_eq!(list_rest_requests(&connection).expect("list").len(), 2);

    delete_rest_project(&connection, &project.id).expect("delete project");
    let unassigned = list_rest_requests(&connection).expect("list");
    assert_eq!(unassigned.len(), 2);
    assert!(unassigned
        .iter()
        .all(|request| request.project_id.is_none()));

    delete_rest_request(&connection, &created.id).expect("delete request");
    assert_eq!(list_rest_requests(&connection).expect("list").len(), 1);
}

#[test]
fn keeps_projects_and_requests_in_creation_order() {
    let connection = memory_db();
    let first = create_rest_project(&connection, "First").expect("project");
    let second = create_rest_project(&connection, "Second").expect("project");
    assert_eq!(
        list_rest_projects(&connection).expect("list"),
        vec![first.clone(), second.clone()]
    );

    let a = create_rest_request(&connection, &simple_draft("Alpha")).expect("alpha");
    let b = create_rest_request(&connection, &simple_draft("Beta")).expect("beta");
    let c = create_rest_request(&connection, &simple_draft("Gamma")).expect("gamma");
    let listed = list_rest_requests(&connection).expect("list");
    assert_eq!(listed, vec![a.clone(), b.clone(), c.clone()]);

    // Editing a request must not move it in the list.
    rename_rest_request(&connection, &a.id, "Alpha v2").expect("rename");
    let renamed = list_rest_requests(&connection).expect("list");
    assert_eq!(renamed[0].name, "Alpha v2");

    // Deleting the middle request keeps the other two in their relative order.
    delete_rest_request(&connection, &b.id).expect("delete beta");
    let after_delete = list_rest_requests(&connection).expect("list");
    assert_eq!(after_delete.len(), 2);
    assert_eq!(after_delete[0].id, a.id);
    assert_eq!(after_delete[1].id, c.id);
}

#[tokio::test]
async fn cancel_state_signals_only_the_running_request() {
    let cancel = RestCancelState::default();
    assert!(
        !cancel.cancel(),
        "nothing runs, so there is nothing to abort"
    );

    let (id, receiver) = cancel.begin();
    assert!(cancel.cancel(), "the running request is aborted");
    receiver
        .await
        .expect("the abort signal reached the awaiting request");

    // The first cancel took the slot, so a second one finds nothing.
    assert!(!cancel.cancel(), "the slot was already taken");
    cancel.clear(id);
    assert!(!cancel.cancel(), "clearing leaves nothing behind");
}

#[tokio::test]
async fn concurrent_requests_do_not_abort_each_other() {
    use tokio::sync::oneshot::error::TryRecvError;

    let cancel = RestCancelState::default();
    let (first_id, mut first) = cancel.begin();
    let (_second_id, mut second) = cancel.begin();

    // Starting a second call keeps the first sender alive, so the first receiver
    // is still waiting rather than answering `Closed`.
    assert!(matches!(first.try_recv(), Err(TryRecvError::Empty)));

    // A call that finished must not abort a call started after it.
    cancel.clear(first_id);
    assert!(matches!(second.try_recv(), Err(TryRecvError::Empty)));

    assert!(cancel.cancel(), "the second call is still cancellable");
    assert!(second.try_recv().is_ok(), "and receives the abort signal");
}

#[test]
fn variables_are_substituted_in_query_headers_and_body() {
    let values = values_with_a_secret(&["token"]);
    let call = prepare_call(
        "POST",
        "https://example.com/api?a=%7B%7Btoken%7D%7D",
        &[property("Authorization", "Bearer {{ token }}")],
        "{\"token\":\"{{token}}\"}",
        "json",
        &[],
        &[],
        &[],
        &values,
    )
    .expect("prepared call");

    assert_eq!(call.url.to_string(), "https://example.com/api?a=s3cret");
    assert_eq!(call.body, "{\"token\":\"s3cret\"}".as_bytes().to_vec());
    assert!(call
        .headers
        .iter()
        .any(|(name, value)| name.as_str() == "authorization" && value == "Bearer s3cret"));

    // The stored dump shows the template as a mask, never the real secret.
    assert!(call.raw_request.contains("Bearer ********"));
    assert!(!call.raw_request.contains("s3cret"));
}

#[test]
fn a_query_value_is_reencoded_after_substitution() {
    let values = plain_values(&[("q", "hello world")]);
    let call = prepare_call(
        "GET",
        "https://example.com/search?q={{q}}&keep=a%20b",
        &[],
        "",
        "json",
        &[],
        &[],
        &[],
        &values,
    )
    .expect("prepared call");
    // `form_decode` reads both the `+` and the `%20` spellings, and only the pair the
    // substitution changed is re-encoded: a space in the new value becomes `+`, while
    // a pair nobody touched keeps the escape the user wrote.
    assert_eq!(
        call.url.to_string(),
        "https://example.com/search?q=hello+world&keep=a%20b"
    );
}

#[test]
fn a_request_without_variables_is_left_exact() {
    let call = prepare_call(
        "GET",
        "https://example.com/p?a=b%20c&d=+x",
        &[],
        "",
        "json",
        &[],
        &[],
        &[],
        &VarValues::default(),
    )
    .expect("prepared call");
    assert_eq!(call.url.to_string(), "https://example.com/p?a=b%20c&d=+x");
}

#[test]
fn an_unknown_variable_blocks_the_request() {
    let error = prepare_call(
        "POST",
        "https://example.com/p",
        &[],
        "{\"a\":\"{{missing}}\"}",
        "json",
        &[],
        &[],
        &[],
        &VarValues::default(),
    )
    .unwrap_err();
    assert_eq!(error, "unknown-var:missing");
}

#[test]
fn a_template_in_an_unsupported_place_is_reported() {
    let values = plain_values(&[("segment", "example.com")]);
    let path_error = prepare_call(
        "GET",
        "https://example.com/{{segment}}",
        &[],
        "",
        "json",
        &[],
        &[],
        &[],
        &values,
    )
    .unwrap_err();
    assert_eq!(path_error, "unresolved-template:segment");

    let name_error = prepare_call(
        "GET",
        "https://example.com/p",
        &[property("{{segment}}", "value")],
        "",
        "json",
        &[],
        &[],
        &[],
        &values,
    )
    .unwrap_err();
    assert_eq!(name_error, "unresolved-template:segment");
}

#[test]
fn a_template_in_the_port_is_reported_as_an_unsupported_template() {
    // A brace in the port makes the URL unparseable, so the failure arrives before
    // the resolver runs. The client already refuses it as a template, and the
    // backend must name the same problem rather than a port number.
    let error = prepare_call(
        "GET",
        "https://example.com:{{port}}/p",
        &[],
        "",
        "json",
        &[],
        &[],
        &[],
        &plain_values(&[("port", "8080")]),
    )
    .unwrap_err();
    assert_eq!(error, "unresolved-template:port");

    // A URL that is simply malformed still reports why, with no template invented.
    let malformed = prepare_call(
        "GET",
        "https://ex ample.com/p",
        &[],
        "",
        "json",
        &[],
        &[],
        &[],
        &VarValues::default(),
    )
    .unwrap_err();
    assert!(malformed.starts_with("Invalid URL"), "{malformed}");
}

#[test]
fn a_request_that_only_references_unsupported_places_loads_no_values() {
    // Nothing is read from the store for a request that is refused anyway, so the
    // scanner must stay scoped to the positions the resolver actually substitutes.
    let url = Url::parse("https://example.com/%7b%7btoken%7d%7d?a=1").expect("url");
    assert!(referenced_var_names(&url, &[], "", "json", &[], &[]).is_empty());

    let url = Url::parse("https://example.com/p?a=%7B%7Btoken%7D%7D").expect("url");
    assert_eq!(
        referenced_var_names(&url, &[], "", "json", &[], &[]),
        vec!["token".to_string()]
    );
}

#[test]
fn a_template_in_a_query_name_or_a_part_name_is_reported() {
    let values = plain_values(&[("token", "x")]);

    let query_error = prepare_call(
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
    assert_eq!(query_error, "unresolved-template:token");

    // The Query table writes the name percent-encoded, and `query_pairs` decodes it
    // back, so both spellings are caught.
    let encoded_error = prepare_call(
        "GET",
        "https://example.com/p?%7B%7Btoken%7D%7D=1",
        &[],
        "",
        "json",
        &[],
        &[],
        &[],
        &values,
    )
    .unwrap_err();
    assert_eq!(encoded_error, "unresolved-template:token");

    let part_error = prepare_call(
        "POST",
        "https://example.com/p",
        &[],
        "",
        "multipart",
        &[],
        &[property("{{token}}", "value")],
        &[],
        &values,
    )
    .unwrap_err();
    assert_eq!(part_error, "unresolved-template:token");

    let file_error = prepare_call(
        "POST",
        "https://example.com/p",
        &[],
        "",
        "multipart",
        &[],
        &[],
        &[file_row("part", "{{token}}/report.pdf", "report.pdf")],
        &values,
    )
    .unwrap_err();
    assert_eq!(file_error, "unresolved-template:token");
}
