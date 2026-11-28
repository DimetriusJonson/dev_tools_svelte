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

pub(crate) const MULTIPART_BOUNDARY_PLACEHOLDER: &str = "BoundaryPlaceholder";

/// Media type of a file part: the desktop counterpart of
/// `utils/rest.ts::contentTypeForFilename`.

pub fn encode_multipart(
    fields: &[RestProperty],
    files: &[RestFileRow],
    boundary: &str,
) -> Result<Vec<u8>, String> {
    let mut out: Vec<u8> = Vec::new();
    for field in fields {
        if field.name.trim().is_empty() {
            continue;
        }
        check_resolved_value(field.name.trim(), &field.value)?;
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        out.extend_from_slice(
            format!(
                "content-disposition: form-data; name=\"{}\"\r\n\r\n",
                sanitized_parameter(field.name.trim())
            )
            .as_bytes(),
        );
        out.extend_from_slice(field.value.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    for file in files {
        if file.name.trim().is_empty() {
            continue;
        }
        let path = file.path.trim();
        if path.is_empty() {
            return Err(
                "This file is not available on this machine. Pick it again before sending."
                    .to_string(),
            );
        }
        let bytes =
            std::fs::read(path).map_err(|error| format!("Could not read {path}: {error}"))?;
        let filename = file_part_filename(file);
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        out.extend_from_slice(file_disposition(file.name.trim(), &filename).as_bytes());
        out.extend_from_slice(
            format!(
                "\r\ncontent-type: {}\r\n\r\n",
                content_type_for_path(Path::new(path))
            )
            .as_bytes(),
        );
        out.extend_from_slice(&bytes);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Ok(out)
}

/// Raw-request dump of a multipart body. File payloads are replaced by a marker: the
/// dump is stored as text, so a binary blob would not survive it. Mirrors
/// `utils/rest.ts::buildMultipartPreview`.

pub fn multipart_dump(fields: &[RestProperty], files: &[RestFileRow], boundary: &str) -> String {
    let mut out = String::new();
    for field in fields {
        if field.name.trim().is_empty() {
            continue;
        }
        out.push_str(&format!("--{boundary}\r\n"));
        out.push_str(&format!(
            "content-disposition: form-data; name=\"{}\"\r\n\r\n",
            sanitized_parameter(field.name.trim())
        ));
        out.push_str(&field.value);
        out.push_str("\r\n");
    }
    for file in files {
        if file.name.trim().is_empty() {
            continue;
        }
        let path = file.path.trim();
        let filename = file_part_filename(file);
        let guess = if path.is_empty() { &filename } else { path };
        out.push_str(&format!("--{boundary}\r\n"));
        out.push_str(&file_disposition(file.name.trim(), &filename));
        out.push_str(&format!(
            "\r\ncontent-type: {}\r\n\r\n",
            content_type_for_path(Path::new(guess))
        ));
        if path.is_empty() {
            out.push_str(&format!("<bytes of {filename}, not loaded>\r\n"));
        } else {
            out.push_str(&format!("<bytes of {path}>\r\n"));
        }
    }
    out.push_str(&format!("--{boundary}--\r\n"));
    out
}

/// Percent-encode set of `application/x-www-form-urlencoded`: unreserved ASCII plus
/// `*` stays literal, spaces become `+`, every other byte becomes `%XX`. Mirrors
/// `URLSearchParams.toString()` used by the frontend.

pub(crate) fn encode_form_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Serialises the Form-encode table into a request body. Rows with a blank name are
/// skipped, matching how they are persisted in `rest_request_form`.

pub fn encode_form_urlencoded(rows: &[RestProperty]) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(rows.len());
    for row in rows {
        if row.name.trim().is_empty() {
            continue;
        }
        parts.push(format!(
            "{}={}",
            encode_form_value(&row.name),
            encode_form_value(&row.value)
        ));
    }
    parts.join("&")
}

/// Body that goes on the wire, plus the text version of the same body for the raw
/// dump. A multipart dump replaces file payloads with a marker, because the dump is
/// stored as text and binary bytes would not survive that.

pub struct ResolvedBody {
    pub wire: Vec<u8>,
    pub dump: String,
}

/// Chooses the body that goes on the wire. The Form-encode table and the Form tab's
/// tables have their own storage and take priority whenever their tab is selected;
/// the JSON/XML/Text buffer is then ignored and never modified.

pub fn resolve_body(
    body_type: &str,
    body: &str,
    form: &[RestProperty],
    multipart: &[RestProperty],
    files: &[RestFileRow],
    boundary: &str,
) -> Result<ResolvedBody, String> {
    if body_type == "multipart" {
        return Ok(ResolvedBody {
            wire: encode_multipart(multipart, files, boundary)?,
            dump: multipart_dump(multipart, files, boundary),
        });
    }
    let text = if body_type == "form" {
        encode_form_urlencoded(form)
    } else {
        body.to_string()
    };
    Ok(ResolvedBody {
        wire: text.clone().into_bytes(),
        dump: text,
    })
}

pub(crate) fn multipart_boundary() -> String {
    Uuid::new_v4().to_string()
}
