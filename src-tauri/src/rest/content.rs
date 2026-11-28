use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::header::{HeaderName, HeaderValue};
use reqwest::{Client, Method, StatusCode, Url, Version};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::db::AppDb;
use crate::vars::{self, VarValues};

use super::*;

pub(crate) const REQUEST_TIMEOUT_SECS: u64 = 120;

pub fn language_for_content_type(content_type: &str) -> Option<String> {
    let value = content_type.to_ascii_lowercase();
    if value.is_empty() {
        return None;
    }
    // The same rule as `detectLanguageFromContentType`: every subtype that says HTML is
    // HTML-flavoured, checked before XML so `application/xhtml+xml` never becomes XML.
    if value.contains("html") {
        return Some("html".to_string());
    }
    if value.contains("json") {
        return Some("json".to_string());
    }
    if value.contains("xml") {
        return Some("xml".to_string());
    }
    if value.starts_with("text/")
        || value.contains("javascript")
        || value.contains("ecmascript")
        || value.contains("x-www-form-urlencoded")
        || value.contains("yaml")
        || value.contains("csv")
        || value.contains("svg")
    {
        return Some("text".to_string());
    }
    None
}

pub fn language_for_body(content_type: &str, body: &str) -> Option<String> {
    if let Some(language) = language_for_content_type(content_type) {
        return Some(language);
    }
    let trimmed = body.trim_start();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('<') {
        // An HTML tag or an HTML doctype is HTML even without a `text/html` header;
        // other markup is better read by the XML language. Mirrors `detectLanguageFromHeaders`.
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("<html") || lower.starts_with("<!doctype html") {
            return Some("html".to_string());
        }
        return Some("xml".to_string());
    }
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return Some("json".to_string());
    }
    Some("text".to_string())
}

pub fn is_text_content_type(content_type: &str) -> bool {
    if content_type.trim().is_empty() {
        return true;
    }
    language_for_content_type(content_type).is_some()
}

/// Value of one `Content-Disposition` parameter, honouring a quoted string so a `;`
/// inside `filename="a;b.txt"` does not end the value. The surrounding quotes are
/// removed; nothing is unescaped, matching `dispositionParameter` in
/// `src/lib/utils/rest.ts`.

pub(crate) fn disposition_parameter<'a>(value: &'a str, name: &str) -> Option<&'a str> {
    let bytes = value.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        // Skip the separators between parameters.
        while index < bytes.len() && (bytes[index].is_ascii_whitespace() || bytes[index] == b';') {
            index += 1;
        }
        let key_start = index;
        while index < bytes.len() && bytes[index] != b'=' && bytes[index] != b';' {
            index += 1;
        }
        let key = value[key_start..index].trim();
        if index >= bytes.len() || bytes[index] == b';' {
            // A bare disposition type (`attachment`) or a parameter without a value.
            continue;
        }
        index += 1; // '='
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index < bytes.len() && bytes[index] == b'"' {
            index += 1;
            let value_start = index;
            let mut escaped = false;
            while index < bytes.len() {
                let byte = bytes[index];
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == b'"' {
                    break;
                }
                index += 1;
            }
            if key.eq_ignore_ascii_case(name) {
                return Some(&value[value_start..index]);
            }
            if index < bytes.len() {
                index += 1; // the closing quote
            }
        } else {
            let value_start = index;
            while index < bytes.len() && bytes[index] != b';' {
                index += 1;
            }
            if key.eq_ignore_ascii_case(name) {
                return Some(value[value_start..index].trim());
            }
        }
    }
    None
}

/// Strips the `UTF-8''` charset prefix of an RFC 5987 value, exactly like
/// `filenameFromDisposition` in `src/lib/utils/rest.ts`; any other charset stays part
/// of the text, so both sides answer the same for a value neither can decode.

pub(crate) fn strip_utf8_charset(value: &str) -> &str {
    match value.get(..7) {
        Some(prefix) if prefix.eq_ignore_ascii_case("UTF-8''") => &value[7..],
        _ => value,
    }
}

pub fn filename_from_content_disposition(value: &str) -> Option<String> {
    if let Some(raw) = disposition_parameter(value, "filename*") {
        let encoded = strip_utf8_charset(raw.trim());
        // Mirrors `filenameFromDisposition`: a broken extended value keeps the text
        // the server sent instead of falling back to the plain parameter.
        return match percent_decode(encoded) {
            Ok(decoded) if !decoded.is_empty() => Some(decoded),
            Ok(_) => None,
            Err(_) if encoded.is_empty() => None,
            Err(_) => Some(encoded.to_string()),
        };
    }
    if let Some(raw) = disposition_parameter(value, "filename") {
        let name = raw.trim().trim_matches('"').trim_matches('\'').trim();
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    None
}

/// True when the disposition type is `attachment`. Only the token before the first
/// `;` counts, so `inline; filename="attachment.pdf"` is not an attachment. Mirrors
/// `isAttachmentDisposition` in `src/lib/utils/rest.ts`.

pub(crate) fn is_attachment_disposition(value: &str) -> bool {
    value
        .split(';')
        .next()
        .unwrap_or(value)
        .trim()
        .eq_ignore_ascii_case("attachment")
}

pub(crate) fn percent_decode(value: &str) -> Result<String, ()> {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).map_err(|_| ())?;
            let byte = u8::from_str_radix(hex, 16).map_err(|_| ())?;
            output.push(byte);
            index += 3;
        } else {
            output.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(output).map_err(|_| ())
}

pub(crate) fn header_value(headers: &[RestProperty], name: &str) -> String {
    headers
        .iter()
        .find(|header| header.name.eq_ignore_ascii_case(name))
        .map(|header| header.value.clone())
        .unwrap_or_default()
}

pub(crate) fn has_header(headers: &[RestProperty], name: &str) -> bool {
    headers
        .iter()
        .any(|header| header.name.eq_ignore_ascii_case(name))
}

/// Content type of a body. A multipart body always carries its boundary, so the
/// client can never supply a wrong one by hand.

pub(crate) fn default_content_type(body_type: &str, boundary: Option<&str>) -> String {
    match body_type {
        "json" => "application/json".to_string(),
        "xml" => "application/xml".to_string(),
        "form" => "application/x-www-form-urlencoded".to_string(),
        "multipart" => format!(
            "multipart/form-data; boundary={}",
            boundary.unwrap_or(MULTIPART_BOUNDARY_PLACEHOLDER)
        ),
        _ => "text/plain".to_string(),
    }
}

/// Stands in for the boundary in a raw dump whose boundary is not chosen yet.

pub(crate) fn content_type_for_path(path: &Path) -> String {
    mime_guess::from_path(path)
        .first_raw()
        .unwrap_or("application/octet-stream")
        .to_string()
}

/// Last segment of a POSIX or Windows path.

pub(crate) fn filename_of(path: &str) -> String {
    let trimmed = path.trim_end_matches(|char| char == '/' || char == '\\');
    match trimmed.rfind(|char| char == '/' || char == '\\') {
        Some(index) => trimmed[index + 1..].to_string(),
        None => trimmed.to_string(),
    }
}

/// Name a file part carries on the wire: the alias the user kept, else the picked
/// path's file name.

pub(crate) fn file_part_filename(file: &RestFileRow) -> String {
    if !file.filename.trim().is_empty() {
        return file.filename.trim().to_string();
    }
    filename_of(file.path.trim())
}

/// Part names and filenames are written inside the quoting of
/// `Content-Disposition`, so the quote delimiter and the framing characters are
/// neutralised instead of breaking the header.

pub(crate) fn sanitized_parameter(value: &str) -> String {
    value
        .chars()
        .map(|char| match char {
            '"' | '\\' => '_',
            '\r' | '\n' => ' ',
            other => other,
        })
        .collect()
}

/// RFC 5987 `attr-char`: characters a `filename*` may carry unescaped. A filename
/// outside that set additionally gets the extended parameter, as the client does.

pub(crate) fn is_attr_char(char: char) -> bool {
    char.is_ascii_alphanumeric()
        || matches!(
            char,
            ' ' | '!'
                | '#'
                | '$'
                | '%'
                | '&'
                | '\''
                | '*'
                | '+'
                | '-'
                | '.'
                | '^'
                | '_'
                | '`'
                | '|'
                | '~'
                | '@'
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
        )
}

pub(crate) fn needs_extended_filename(filename: &str) -> bool {
    !filename.is_empty() && !filename.chars().all(is_attr_char)
}

/// Same percent set as `encodeURIComponent`, which the client writes in its preview.

pub(crate) fn percent_encode_attr(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        let char = *byte as char;
        if byte.is_ascii_alphanumeric()
            || matches!(char, '-' | '_' | '.' | '~' | '!' | '*' | '\'' | '(' | ')')
        {
            out.push(char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub(crate) fn file_disposition(name: &str, filename: &str) -> String {
    let mut line = format!(
        "content-disposition: form-data; name=\"{}\"; filename=\"{}\"",
        sanitized_parameter(name),
        sanitized_parameter(filename)
    );
    if needs_extended_filename(filename) {
        line.push_str(&format!(
            "; filename*=UTF-8''{}",
            percent_encode_attr(filename)
        ));
    }
    line
}

/// A value that carries a control character stops being one line, so a substituted
/// secret could open a new part in the body or a second header on the wire. The client
/// validates the template text, never the value behind it, so this runs on resolved text.
/// HTAB stays legal, exactly as `utils/rest.ts::CONTROL_CHARACTER` and
/// `http::HeaderValue` allow it.

pub(crate) fn check_resolved_value(field: &str, value: &str) -> Result<(), String> {
    let character = value
        .chars()
        .find(|candidate| *candidate != '\t' && candidate.is_ascii_control());
    match character {
        Some(found) => Err(format!(
            "invalid-value:{field}={}",
            describe_control_character(found)
        )),
        None => Ok(()),
    }
}

/// The printable text of a control character, so an error names what was found. Uses the
/// same glyphs as `utils/rest.ts::describeCharacter`; HTAB and SP never reach here because
/// both are allowed on the wire.

pub(crate) fn describe_control_character(character: char) -> String {
    match character {
        '\r' => "␍".to_string(),
        '\n' => "␊".to_string(),
        other => format!("U+{:04X}", character as u32),
    }
}

/// Header rows are resolved before `http::HeaderValue` sees them: that type also refuses
/// a line break, but with a text no error mapping knows.

pub(crate) fn check_resolved_headers(headers: &[RestProperty]) -> Result<(), String> {
    for header in headers {
        check_resolved_value(header.name.trim(), &header.value)?;
    }
    Ok(())
}
