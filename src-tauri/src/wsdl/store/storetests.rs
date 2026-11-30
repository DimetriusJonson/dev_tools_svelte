use rusqlite::Connection;

use crate::wsdl::SOAP_VERSION_11;

use super::*;

use crate::db::init_schema;

const SAMPLE: &str = r#"<wsdl:definitions xmlns:wsdl="http://schemas.xmlsoap.org/wsdl/"
  xmlns:soap="http://schemas.xmlsoap.org/wsdl/soap/"
  xmlns:xsd="http://www.w3.org/2001/XMLSchema"
  xmlns:tns="http://example.com/people"
  targetNamespace="http://example.com/people">
  <wsdl:types>
<xsd:schema targetNamespace="http://example.com/people">
  <xsd:element name="GetPerson" type="tns:GetPersonRequest"/>
  <xsd:element name="GetPersonResponse" type="tns:GetPersonResponse"/>
  <xsd:complexType name="GetPersonRequest">
    <xsd:sequence>
      <xsd:element name="id" type="xsd:int"/>
      <xsd:element name="comment" type="xsd:string" minOccurs="0"/>
    </xsd:sequence>
  </xsd:complexType>
  <xsd:complexType name="GetPersonResponse">
    <xsd:sequence>
      <xsd:element name="name" type="xsd:string"/>
    </xsd:sequence>
  </xsd:complexType>
</xsd:schema>
  </wsdl:types>
  <wsdl:message name="GetPersonInput">
<wsdl:part name="body" element="tns:GetPerson"/>
  </wsdl:message>
  <wsdl:message name="GetPersonOutput">
<wsdl:part name="body" element="tns:GetPersonResponse"/>
  </wsdl:message>
  <wsdl:portType name="PeoplePortType">
<wsdl:operation name="GetPerson">
  <wsdl:input message="tns:GetPersonInput"/>
  <wsdl:output message="tns:GetPersonOutput"/>
</wsdl:operation>
  </wsdl:portType>
  <wsdl:binding name="PeopleBinding" type="tns:PeoplePortType">
<soap:binding style="document" transport="http://schemas.xmlsoap.org/soap/http"/>
<wsdl:operation name="GetPerson">
  <soap:operation soapAction="urn:GetPerson" style="document"/>
  <wsdl:input><soap:body use="literal"/></wsdl:input>
  <wsdl:output><soap:body use="literal"/></wsdl:output>
</wsdl:operation>
  </wsdl:binding>
  <wsdl:service name="PeopleService">
<wsdl:port name="PeoplePort" binding="tns:PeopleBinding">
  <soap:address location="http://127.0.0.1:9000/soap"/>
</wsdl:port>
  </wsdl:service>
</wsdl:definitions>"#;

/// A second service carrying the same `name` attribute: WSDL allows it, and
/// it makes the deterministic service id collide — the case the transaction
/// has to survive.
const SAME_SERVICE_TWICE: &str = r#"  <wsdl:service name="PeopleService">
<wsdl:port name="OtherPort" binding="tns:PeopleBinding">
  <soap:address location="http://127.0.0.1:9001/soap"/>
</wsdl:port>
  </wsdl:service>
"#;

fn memory_db() -> Connection {
    let connection = Connection::open_in_memory().expect("in-memory database");
    init_schema(&connection).expect("schema");
    connection
}

fn address(text: &str) -> reqwest::Url {
    reqwest::Url::parse(text).expect("url")
}

fn persist(
    conn: &mut Connection,
    project_id: &str,
    location: &str,
    source: &str,
) -> WsdlImportResult {
    persist_with_reset(conn, project_id, location, source, false)
}

fn persist_with_reset(
    conn: &mut Connection,
    project_id: &str,
    location: &str,
    source: &str,
    reset_templates: bool,
) -> WsdlImportResult {
    let parsed = parse_wsdl(source).expect("parse");
    persist_file(
        conn,
        project_id,
        &address(location),
        source,
        &parsed,
        reset_templates,
    )
    .expect("persist")
}

fn edited(conn: &Connection, file_id: &str) -> i64 {
    edited_templates_count(conn, file_id).expect("count")
}

fn count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
        row.get::<_, i64>(0)
    })
    .expect("count")
}

fn row(name: &str, value: &str) -> RestProperty {
    RestProperty {
        name: name.to_string(),
        value: value.to_string(),
    }
}

#[test]
fn quotes_the_action_exactly_once() {
    assert_eq!(soap_action_for_call("urn:GetPerson"), "\"urn:GetPerson\"");
    assert_eq!(
        soap_action_for_call("\"urn:GetPerson\""),
        "\"urn:GetPerson\""
    );
    assert_eq!(soap_action_for_call(""), "");
}

#[test]
fn locks_the_mandatory_headers_of_both_versions() {
    let one_one = locked_headers(SOAP_VERSION_11, "urn:GetPerson");
    assert_eq!(
        one_one,
        vec![
            row("Content-Type", "text/xml; charset=utf-8"),
            row("SOAPAction", "\"urn:GetPerson\"")
        ]
    );
    // The action row of a 1.1 binding is always there, even with no action.
    assert_eq!(
        locked_headers(SOAP_VERSION_11, "")[1],
        row("SOAPAction", "")
    );

    let one_two = locked_headers(SOAP_VERSION_12, "urn:GetPerson");
    assert_eq!(
        one_two,
        vec![row(
            "Content-Type",
            "application/soap+xml; charset=utf-8; action=\"urn:GetPerson\""
        )]
    );
    assert_eq!(
        locked_headers(SOAP_VERSION_12, ""),
        vec![row("Content-Type", "application/soap+xml; charset=utf-8")]
    );

    assert_eq!(
        locked_header_names(SOAP_VERSION_11, "a"),
        vec!["content-type", "soapaction"]
    );
    assert_eq!(
        locked_header_names(SOAP_VERSION_12, "a"),
        vec!["content-type"]
    );
}

#[test]
fn drops_rows_that_clash_with_a_locked_name() {
    let editable = editable_for_save(
        SOAP_VERSION_11,
        "urn:GetPerson",
        &[
            row("  ", "discarded"),
            row("soapaction", "\"dup\""),
            row(" Content-Type ", "text/xml"),
            row("Authorization", "Basic x"),
        ],
    );
    assert_eq!(editable, vec![row("Authorization", "Basic x")]);

    // Mandatory rows come first and keep the order the user typed.
    let merged = merge_locked_headers(
        &locked_headers(SOAP_VERSION_12, "urn:GetPerson"),
        &[row("Accept", "text/xml"), row("", "noise")],
    );
    assert_eq!(
        merged,
        vec![
            row(
                "Content-Type",
                "application/soap+xml; charset=utf-8; action=\"urn:GetPerson\""
            ),
            row("Accept", "text/xml")
        ]
    );
}

#[test]
fn writes_the_tree_and_the_request_template() {
    let conn = memory_db();
    let mut conn = conn;
    let result = persist(&mut conn, "", "http://example.com/people?wsdl", SAMPLE);

    assert!(!result.reimported);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(result.summary.name, "people");
    assert_eq!(result.summary.source_url, "http://example.com/people?wsdl");
    assert_eq!(result.summary.services.len(), 1);

    let service = &result.summary.services[0];
    assert_eq!(service.name, "PeopleService");
    assert_eq!(service.operations.len(), 1);
    let operation = &service.operations[0];
    assert_eq!(operation.name, "GetPerson");
    assert_eq!(operation.soap_action, "urn:GetPerson");
    assert_eq!(operation.soap_version, SOAP_VERSION_11);
    assert_eq!(operation.endpoint_count, 1);

    let detail = select_operation_detail(&conn, &operation.id).expect("detail");
    assert_eq!(detail.input_element, "tns:GetPerson");
    assert_eq!(detail.output_element, "tns:GetPersonResponse");
    assert_eq!(detail.soap_version, SOAP_VERSION_11);
    assert!(detail.input_template.contains("<tns:GetPerson"));
    assert!(detail.input_template.contains("<id>?</id>"));
    // `minOccurs="0"` is a marker above a live element, not a commented block.
    assert!(
        detail
            .input_template
            .contains("  <comment>?</comment> <!--Optional-->"),
        "{}",
        detail.input_template
    );
    // A marker must stay one comment.
    assert!(
        !detail.input_template.contains("<!- -"),
        "{}",
        detail.input_template
    );
    assert_eq!(detail.endpoints[0].url, "http://127.0.0.1:9000/soap");
    assert_eq!(detail.endpoints[0].port_name, "PeoplePort");
    assert_eq!(detail.endpoints[0].soap_action, "urn:GetPerson");

    assert_eq!(count(&conn, "wsdl_files"), 1);
    assert_eq!(count(&conn, "wsdl_services"), 1);
    assert_eq!(count(&conn, "wsdl_operations"), 1);
    assert_eq!(count(&conn, "wsdl_endpoints"), 1);
}

#[test]
fn keeps_ids_and_saved_state_through_a_reimport() {
    let conn = memory_db();
    let mut conn = conn;
    let first = persist(&mut conn, "", "http://example.com/people?wsdl", SAMPLE);
    let operation_id = first.summary.services[0].operations[0].id.clone();
    let endpoint_id = select_operation_detail(&conn, &operation_id)
        .expect("detail")
        .endpoints[0]
        .id
        .clone();

    // The user edits the body and adds a header; the ids must not move.
    persist_state(
        &conn,
        &WsdlOperationInput {
            operation_id: operation_id.clone(),
            endpoint_id: endpoint_id.clone(),
            request_body: "<edited/>".to_string(),
            headers: vec![row("Accept", "text/xml")],
            save_response: true,
        },
    )
    .expect("state");

    let again = persist(&mut conn, "", "http://example.com/people?wsdl", SAMPLE);
    assert!(again.reimported);
    assert_eq!(again.summary.id, first.summary.id);
    assert_eq!(again.summary.services[0].id, first.summary.services[0].id);
    assert_eq!(again.summary.services[0].operations[0].id, operation_id);

    let detail = select_operation_detail(&conn, &operation_id).expect("detail");
    assert_eq!(detail.state.request_body, "<edited/>");
    assert_eq!(detail.state.endpoint_id, endpoint_id);
    assert_eq!(detail.endpoints[0].id, endpoint_id);
    assert!(detail.state.save_response);
    // The mandatory rows are recomputed, the user row is kept behind them.
    assert_eq!(
        detail.state.headers,
        vec![
            row("Content-Type", "text/xml; charset=utf-8"),
            row("SOAPAction", "\"urn:GetPerson\""),
            row("Accept", "text/xml")
        ]
    );
    // The re-import replaced the tree but never stacked a second state row.
    assert_eq!(count(&conn, "wsdl_operation_state"), 1);
    assert_eq!(count(&conn, "wsdl_endpoints"), 1);
}

#[test]
fn keeps_a_different_url_as_its_own_file() {
    let conn = memory_db();
    let mut conn = conn;
    persist(&mut conn, "", "http://example.com/a?wsdl", SAMPLE);
    let second = persist(&mut conn, "", "http://example.com/b?wsdl", SAMPLE);
    assert!(!second.reimported);
    assert_eq!(count(&conn, "wsdl_files"), 2);

    // The same URL inside a project is a re-import, in another project it is
    // a second file: the dedupe key is the pair, not the URL alone.
    let project = insert_project(&conn, "Demo").expect("project");
    let moved = persist(&mut conn, &project.id, "http://example.com/a?wsdl", SAMPLE);
    assert!(!moved.reimported);
    assert_eq!(moved.summary.project_id, project.id);
    assert_eq!(count(&conn, "wsdl_files"), 3);

    let back = persist(&mut conn, &project.id, "http://example.com/a?wsdl", SAMPLE);
    assert!(back.reimported);
    assert_eq!(count(&conn, "wsdl_files"), 3);
    assert_eq!(select_files(&conn).expect("files").len(), 3);
}

#[test]
fn deletes_a_file_with_everything_below_it() {
    let conn = memory_db();
    let mut conn = conn;
    let kept = persist(&mut conn, "", "http://example.com/keep?wsdl", SAMPLE);
    let gone = persist(&mut conn, "", "http://example.com/gone?wsdl", SAMPLE);

    let gone_operation = gone.summary.services[0].operations[0].id.clone();
    let kept_operation = kept.summary.services[0].operations[0].id.clone();
    select_operation_detail(&conn, &gone_operation).expect("detail");
    select_operation_detail(&conn, &kept_operation).expect("detail");
    assert_eq!(count(&conn, "wsdl_operation_state"), 2);

    remove_file(&conn, &gone.summary.id).expect("remove");

    assert_eq!(count(&conn, "wsdl_files"), 1);
    assert_eq!(count(&conn, "wsdl_services"), 1);
    assert_eq!(count(&conn, "wsdl_operations"), 1);
    assert_eq!(count(&conn, "wsdl_endpoints"), 1);
    // The state of a file whose ids can no longer be resolved goes with it.
    assert_eq!(count(&conn, "wsdl_operation_state"), 1);
    assert!(select_operation_detail(&conn, &gone_operation).is_err());
    assert_eq!(
        select_operation_detail(&conn, &kept_operation)
            .expect("kept detail")
            .id,
        kept_operation
    );
}

#[test]
fn deletes_a_project_and_the_files_it_holds() {
    let conn = memory_db();
    let mut conn = conn;
    let project = insert_project(&conn, "Demo").expect("project");
    persist(&mut conn, &project.id, "http://example.com/a?wsdl", SAMPLE);
    persist(&mut conn, &project.id, "http://example.com/b?wsdl", SAMPLE);
    persist(&mut conn, "", "http://example.com/loose?wsdl", SAMPLE);

    remove_project(&conn, &project.id).expect("remove project");

    assert_eq!(count(&conn, "wsdl_projects"), 0);
    assert_eq!(count(&conn, "wsdl_files"), 1);
    assert_eq!(count(&conn, "wsdl_services"), 1);
    assert_eq!(count(&conn, "wsdl_operations"), 1);
    // A file with no project is NULL, not an orphan of the deleted one.
    assert_eq!(select_files(&conn).expect("files")[0].project_id, "");
}

#[test]
fn writes_nothing_when_the_document_cannot_be_stored() {
    let conn = memory_db();
    let mut conn = conn;
    // Two services with the same name make the deterministic id collide.
    let source = SAMPLE.replace(
        "</wsdl:definitions>",
        &format!("{SAME_SERVICE_TWICE}</wsdl:definitions>"),
    );
    let parsed = parse_wsdl(&source).expect("parse");
    assert_eq!(parsed.services.len(), 2);

    let error = persist_file(
        &mut conn,
        "",
        &address("http://example.com/twice?wsdl"),
        &source,
        &parsed,
        false,
    )
    .expect_err("collision");
    assert!(
        error.contains("UNIQUE") || error.contains("PRIMARY KEY"),
        "{error}"
    );

    // The transaction rolled back: no half-written tree, no file row.
    assert_eq!(count(&conn, "wsdl_files"), 0);
    assert_eq!(count(&conn, "wsdl_services"), 0);
    assert_eq!(count(&conn, "wsdl_operations"), 0);
    assert_eq!(count(&conn, "wsdl_endpoints"), 0);
    assert_eq!(select_files(&conn).expect("files").len(), 0);
}

#[test]
fn opens_an_operation_with_the_template_and_the_locked_headers() {
    let conn = memory_db();
    let mut conn = conn;
    let result = persist(&mut conn, "", "http://example.com/people?wsdl", SAMPLE);
    let operation_id = result.summary.services[0].operations[0].id.clone();

    // The state row does not exist until the operation is opened.
    assert_eq!(count(&conn, "wsdl_operation_state"), 0);
    let first = select_operation_detail(&conn, &operation_id).expect("detail");
    assert_eq!(count(&conn, "wsdl_operation_state"), 1);

    assert_eq!(first.state.request_body, first.input_template);
    assert_eq!(first.state.endpoint_id, first.endpoints[0].id);
    assert_eq!(
        first.state.headers,
        locked_headers(SOAP_VERSION_11, "urn:GetPerson")
    );
    assert!(!first.state.save_response);
    assert_eq!(first.soap_version, SOAP_VERSION_11);

    // Reading it twice does not create a second row or duplicate headers.
    let again = select_operation_detail(&conn, &operation_id).expect("detail");
    assert_eq!(again.state, first.state);
    assert_eq!(count(&conn, "wsdl_operation_state"), 1);
}

#[test]
fn clears_an_endpoint_of_another_operation_and_its_locked_row() {
    let conn = memory_db();
    let mut conn = conn;
    let first = persist(&mut conn, "", "http://example.com/a?wsdl", SAMPLE);
    let second = persist(&mut conn, "", "http://example.com/b?wsdl", SAMPLE);
    let operation_id = first.summary.services[0].operations[0].id.clone();
    let foreign = second.summary.services[0].operations[0].id.clone();

    persist_state(
        &conn,
        &WsdlOperationInput {
            operation_id: operation_id.clone(),
            endpoint_id: foreign,
            request_body: "<a/>".to_string(),
            headers: vec![row("SOAPAction", "\"stale\"")],
            save_response: false,
        },
    )
    .expect("state");

    let detail = select_operation_detail(&conn, &operation_id).expect("detail");
    // A selected endpoint the operation does not own is dropped, so the
    // version falls back to the first endpoint of this operation.
    assert_eq!(detail.state.endpoint_id, detail.endpoints[0].id);
    assert_eq!(detail.state.request_body, "<a/>");
    // The stale action row is gone: the stored one is rebuilt from the file.
    assert_eq!(
        detail.state.headers,
        locked_headers(SOAP_VERSION_11, "urn:GetPerson")
    );
}

#[test]
fn response_and_request_do_not_overwrite_each_other() {
    let conn = memory_db();
    let mut conn = conn;
    let result = persist(&mut conn, "", "http://example.com/people?wsdl", SAMPLE);
    let operation_id = result.summary.services[0].operations[0].id.clone();

    persist_state(
        &conn,
        &WsdlOperationInput {
            operation_id: operation_id.clone(),
            endpoint_id: String::new(),
            request_body: "<request/>".to_string(),
            headers: vec![row("Accept", "text/xml")],
            save_response: true,
        },
    )
    .expect("state");

    store_response(
        &conn,
        &operation_id,
        "<fault/>",
        &[row("Content-Type", "text/xml; charset=utf-8")],
        "POST /soap HTTP/1.1",
        "HTTP/1.1 500 Internal Server Error",
    )
    .expect("response");

    let stored = read_state(&conn, &operation_id)
        .expect("state")
        .expect("row");
    assert_eq!(stored.request_body, "<request/>");
    assert_eq!(stored.response_body, "<fault/>");
    assert_eq!(stored.raw_request, "POST /soap HTTP/1.1");
    assert_eq!(stored.response_headers.len(), 1);
    assert_eq!(
        stored.response_status_line,
        "HTTP/1.1 500 Internal Server Error"
    );

    // The request stays when the response is cleared, and the other way round.
    drop_response(&conn, &operation_id).expect("clear");
    let cleared = read_state(&conn, &operation_id)
        .expect("state")
        .expect("row");
    assert_eq!(cleared.response_body, "");
    assert!(cleared.response_headers.is_empty());
    assert_eq!(cleared.raw_request, "");
    assert_eq!(cleared.response_status_line, "");
    assert_eq!(cleared.request_body, "<request/>");

    persist_state(
        &conn,
        &WsdlOperationInput {
            operation_id: operation_id.clone(),
            endpoint_id: String::new(),
            request_body: "<second/>".to_string(),
            headers: Vec::new(),
            save_response: false,
        },
    )
    .expect("state again");
    let kept = read_state(&conn, &operation_id)
        .expect("state")
        .expect("row");
    assert_eq!(kept.request_body, "<second/>");
    assert_eq!(kept.response_body, "");
    assert!(!kept.save_response);
}

#[test]
fn counts_only_the_bodies_the_user_wrote() {
    let conn = memory_db();
    let mut conn = conn;
    let file = persist(&mut conn, "", "http://example.com/people?wsdl", SAMPLE);
    let operation_id = file.summary.services[0].operations[0].id.clone();

    // Nothing was opened, so nothing can have been edited.
    assert_eq!(edited(&conn, &file.summary.id), 0);

    // Opening writes the generated template, which is not an edit.
    let detail = select_operation_detail(&conn, &operation_id).expect("detail");
    assert_eq!(detail.state.request_body, detail.input_template);
    assert_eq!(edited(&conn, &file.summary.id), 0);

    persist_state(
        &conn,
        &WsdlOperationInput {
            operation_id: operation_id.clone(),
            endpoint_id: detail.state.endpoint_id.clone(),
            request_body: "<edited/>".to_string(),
            headers: Vec::new(),
            save_response: false,
        },
    )
    .expect("state");
    assert_eq!(edited(&conn, &file.summary.id), 1);

    // An emptied body is not text worth keeping either.
    persist_state(
        &conn,
        &WsdlOperationInput {
            operation_id: operation_id.clone(),
            endpoint_id: detail.state.endpoint_id.clone(),
            request_body: "  ".to_string(),
            headers: Vec::new(),
            save_response: false,
        },
    )
    .expect("state again");
    assert_eq!(edited(&conn, &file.summary.id), 0);
}

#[test]
fn a_refresh_rewrites_the_bodies_only_when_the_user_agreed() {
    let conn = memory_db();
    let mut conn = conn;
    let file = persist(&mut conn, "", "http://example.com/people?wsdl", SAMPLE);
    let operation_id = file.summary.services[0].operations[0].id.clone();
    let detail = select_operation_detail(&conn, &operation_id).expect("detail");
    let endpoint_id = detail.endpoints[0].id.clone();

    persist_state(
        &conn,
        &WsdlOperationInput {
            operation_id: operation_id.clone(),
            endpoint_id: endpoint_id.clone(),
            request_body: "<edited/>".to_string(),
            headers: vec![row("Accept", "text/xml")],
            save_response: true,
        },
    )
    .expect("state");
    assert_eq!(edited(&conn, &file.summary.id), 1);

    // «Нет»: the tree is rewritten, the typed body and the chosen endpoint stay.
    persist_with_reset(
        &mut conn,
        "",
        "http://example.com/people?wsdl",
        SAMPLE,
        false,
    );
    let kept = select_operation_detail(&conn, &operation_id).expect("kept detail");
    assert_eq!(kept.state.request_body, "<edited/>");
    assert_eq!(kept.state.endpoint_id, endpoint_id);
    assert!(kept.state.save_response);
    assert_eq!(edited(&conn, &file.summary.id), 1);

    // «Да»: every body of the file becomes the freshly generated template again.
    persist_with_reset(
        &mut conn,
        "",
        "http://example.com/people?wsdl",
        SAMPLE,
        true,
    );
    let reset = select_operation_detail(&conn, &operation_id).expect("reset detail");
    assert_eq!(reset.state.request_body, reset.input_template);
    assert_eq!(edited(&conn, &file.summary.id), 0);
    // Only the body is rewritten: the endpoint and the user header survive.
    assert_eq!(reset.state.endpoint_id, endpoint_id);
    assert_eq!(
        reset.state.headers,
        vec![
            row("Content-Type", "text/xml; charset=utf-8"),
            row("SOAPAction", "\"urn:GetPerson\""),
            row("Accept", "text/xml")
        ]
    );
    assert_eq!(count(&conn, "wsdl_operation_state"), 1);
}
