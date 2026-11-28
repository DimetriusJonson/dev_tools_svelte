use super::xml::{escape_content, process_content};
use super::*;

#[test]
fn formats_json_with_exact_indent() {
    let source = r#"{"userId":1042,"roles":["admin","editor"]}"#;
    let output = process_content(source, "json", 3, true, false, false).expect("json");
    assert_eq!(
        output,
        "{\n   \"userId\": 1042,\n   \"roles\": [\n      \"admin\",\n      \"editor\"\n   ]\n}"
    );
}

#[test]
fn unescapes_json_payloads() {
    let source = r#"{\"userId\":1042,\"name\":\"alex\"}"#;
    let output = process_content(source, "json", 2, true, true, false).expect("json");
    assert!(output.contains("\"userId\": 1042"));
    assert!(output.contains("\"name\": \"alex\""));
}

#[test]
fn unescapes_json_strings_that_contain_json() {
    let source = r#""{\"a\":1}""#;
    let output = process_content(source, "json", 2, true, true, false).expect("json");
    assert_eq!(output, "{\n  \"a\": 1\n}");
}

#[test]
fn formats_invalid_json_tolerantly() {
    assert_eq!(
        process_content("{invalid", "json", 2, true, true, false).expect("tolerant json"),
        "{\n  invalid"
    );
    assert_eq!(
        process_content(r#"{"a":1,}"#, "json", 2, true, false, false).expect("trailing comma"),
        "{\n  \"a\": 1,\n}"
    );
    assert_eq!(
        process_content("[{\"a\":[1,2]", "json", 2, true, false, false).expect("unclosed"),
        "[\n  {\n    \"a\": [\n      1,\n      2\n    ]"
    );
}

#[test]
fn re_indents_the_candidate_with_more_structural_characters() {
    // The decoded candidate `{"a}` scores more structural characters than the entity-text
    // source, so it is the layout source. `formatters.test.ts` asserts the same output.
    assert_eq!(
        process_content("{&quot;a}", "json", 2, true, true, false).expect("tolerant json"),
        "{\n  \"a}"
    );
}

#[test]
fn formats_json_with_junk_before_the_document() {
    let source = "aaa\n{\"userId\":1042,\"isActive\":true,\"roles\":[\"admin\",\"editor\"]}";
    assert_eq!(
        process_content(source, "json", 2, true, false, false).expect("junk prefix"),
        "aaa\n{\n  \"userId\": 1042,\n  \"isActive\": true,\n  \"roles\": [\n    \"admin\",\n    \"editor\"\n  ]\n}"
    );
    assert_eq!(
        process_content("{\"a\":1,,}\nbbb", "json", 2, true, false, false).expect("broken body"),
        "{\n  \"a\": 1,\n  ,\n}\nbbb"
    );
}

#[test]
fn rejects_text_that_is_not_json() {
    assert!(process_content("hello world", "json", 2, true, true, false).is_err());
    assert!(process_content("<!DOCTYPE html><html>", "json", 2, true, true, false).is_err());
    assert!(process_content(
        "<html><body>{ a }</body></html>",
        "json",
        2,
        true,
        false,
        false
    )
    .is_err());
    assert!(process_content("Error occurred in {module}", "json", 2, true, false, false).is_err());
}

#[test]
fn formats_xml_with_declaration_and_escaped_apostrophe() {
    let source = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><catalog><book id=\"bk101\"><author>Gambardella, Matthew</author><title>XML Developer's Guide</title></book></catalog>";
    let output = process_content(source, "xml", 2, true, false, false).expect("xml");
    assert_eq!(
			output,
			"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<catalog>\n  <book id=\"bk101\">\n    <author>Gambardella, Matthew</author>\n    <title>XML Developer&apos;s Guide</title>\n  </book>\n</catalog>"
		);
}

#[test]
fn formats_escaped_xml_after_unescape() {
    let source = "&lt;root&gt;&lt;a&gt;1&lt;/a&gt;&lt;b/&gt;&lt;/root&gt;";
    let output = process_content(source, "xml", 2, true, true, false).expect("xml");
    assert_eq!(output, "<root>\n  <a>1</a>\n  <b/>\n</root>");
}

#[test]
fn formats_invalid_xml_tolerantly() {
    let source = "aaa\n<?xml version=\"1.0\" encoding=\"UTF-8\"?><catalog><book id=\"bk101\"><title>XML Developer's Guide</title></book></catalog>";
    let output = process_content(source, "xml", 2, true, false, false).expect("tolerant xml");
    assert_eq!(
        output,
        "aaa\n<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<catalog>\n  <book id=\"bk101\">\n    <title>XML Developer's Guide</title>\n  </book>\n</catalog>"
    );
    assert_eq!(
        process_content("<root><a></root>", "xml", 2, true, false, false).expect("mismatched"),
        "<root>\n  <a/>\n</root>"
    );
    assert_eq!(
        process_content("<a><b><c>d", "xml", 2, true, false, false).expect("unclosed"),
        "<a>\n  <b>\n    <c>d</c>\n  </b>\n</a>"
    );
    assert_eq!(
        process_content("&lt;root&gt;&lt;a&gt;1", "xml", 2, true, true, false).expect("escaped"),
        "<root>\n  <a>1</a>\n</root>"
    );
}

#[test]
fn keeps_invalid_xml_markup_verbatim_in_tolerant_mode() {
    let output = process_content(
        "<a title=\"x &amp; y\">a &lt; b</a><oops>",
        "xml",
        2,
        true,
        false,
        false,
    )
    .expect("tolerant xml");
    assert_eq!(output, "<a title=\"x &amp; y\">a &lt; b</a>\n<oops/>");
}

#[test]
fn rejects_text_that_is_not_xml() {
    assert!(process_content("hello world", "xml", 2, true, true, false).is_err());
    assert!(process_content("&lt;root&gt;&lt;a&gt;1", "xml", 2, true, false, false).is_err());
}

#[test]
fn escapes_content_for_both_modes() {
    assert_eq!(
        escape_content("<a>1</a>", "xml").unwrap(),
        "&lt;a&gt;1&lt;/a&gt;"
    );
    assert_eq!(
        escape_content("{\"a\":1}", "json").unwrap(),
        "{\\\"a\\\":1}"
    );
}

#[test]
fn unescape_json_handles_common_sequences() {
    assert_eq!(unescape_json(r#"a\nb\tc\"d"#), "a\nb\tc\"d");
    assert_eq!(unescape_json(r#""{\"a\":1}""#), "{\"a\":1}");
}

#[test]
fn process_file_writes_output() {
    let unique = format!(
        "webdev-tools-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let directory = std::env::temp_dir().join(unique);
    fs::create_dir_all(&directory).expect("temp dir");
    let input = directory.join("input.json");
    let output = directory.join("output.json");
    fs::write(&input, r#"{"a":1,"b":[1,2]}"#).expect("write input");

    let result = process_file(
        input.to_str().unwrap(),
        output.to_str().unwrap(),
        "json",
        2,
        true,
        false,
        false,
    )
    .expect("process");
    assert!(result.bytes_in > 0);
    let formatted = fs::read_to_string(&output).expect("read output");
    assert_eq!(
        formatted,
        "{\n  \"a\": 1,\n  \"b\": [\n    1,\n    2\n  ]\n}"
    );

    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn process_file_formats_invalid_markup() {
    let unique = format!(
        "webdev-tools-tolerant-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let directory = std::env::temp_dir().join(unique);
    fs::create_dir_all(&directory).expect("temp dir");
    let input = directory.join("input.xml");
    let output = directory.join("output.xml");
    fs::write(&input, "<root><a></root>").expect("write input");

    let result = process_file(
        input.to_str().unwrap(),
        output.to_str().unwrap(),
        "xml",
        2,
        true,
        false,
        false,
    )
    .expect("tolerant file format");
    assert!(result.bytes_out > result.bytes_in);
    assert_eq!(
        fs::read_to_string(&output).expect("read output"),
        "<root>\n  <a/>\n</root>"
    );

    let _ = fs::remove_dir_all(&directory);
}
