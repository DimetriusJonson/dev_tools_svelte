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

pub(crate) fn host_header(url: &Url) -> String {
    match (url.host_str(), url.port()) {
        (Some(host), Some(port)) => format!("{host}:{port}"),
        (Some(host), None) => host.to_string(),
        _ => String::new(),
    }
}

pub(crate) fn prepare_headers(
    url: &Url,
    headers: &[RestProperty],
    resolved: &ResolvedBody,
    body_type: &str,
    boundary: Option<&str>,
) -> Vec<RestProperty> {
    let mut prepared = headers
        .iter()
        .filter(|header| !header.name.trim().is_empty())
        .cloned()
        .collect::<Vec<_>>();

    if !has_header(&prepared, "user-agent") {
        prepared.push(RestProperty {
            name: "user-agent".to_string(),
            value: DEFAULT_USER_AGENT.to_string(),
        });
    }
    if !has_header(&prepared, "accept-encoding") {
        prepared.push(RestProperty {
            name: "accept-encoding".to_string(),
            value: "gzip".to_string(),
        });
    }
    if !has_header(&prepared, "host") {
        prepared.push(RestProperty {
            name: "host".to_string(),
            value: host_header(url),
        });
    }
    if !resolved.wire.is_empty() {
        // A multipart body must carry the boundary the bytes were built with, so a
        // hand-typed Content-Type is replaced rather than kept.
        if body_type == "multipart" {
            prepared.retain(|header| !header.name.eq_ignore_ascii_case("content-type"));
        }
        if !has_header(&prepared, "content-type") {
            prepared.push(RestProperty {
                name: "content-type".to_string(),
                value: default_content_type(body_type, boundary),
            });
        }
        if !has_header(&prepared, "content-length") {
            prepared.push(RestProperty {
                name: "content-length".to_string(),
                value: resolved.wire.len().to_string(),
            });
        }
    }

    prepared
}

pub fn build_raw_request(method: &str, url: &Url, headers: &[RestProperty], body: &str) -> String {
    let query = url
        .query()
        .map(|value| format!("?{value}"))
        .unwrap_or_default();
    let mut path = url.path().to_string();
    if path.is_empty() {
        path = "/".to_string();
    }
    let mut lines = vec![format!("{method} {path}{query} HTTP/1.1")];
    for header in headers {
        lines.push(format!("{}: {}", header.name, header.value));
    }
    let mut raw = lines.join("\r\n");
    raw.push_str("\r\n\r\n");
    raw.push_str(body);
    raw
}

/// The status line the server answered with, e.g. `HTTP/1.1 200 OK`. It is the first
/// line of the Raw response dump and the only part of a response that is not otherwise
/// stored, so it travels to SQLite with the saved body and headers.
///
/// `Version`'s `Display` is not implemented in the `http` crate; `Debug` prints the
/// protocol token (`HTTP/1.1`, `HTTP/2.0`), which is what the wire format wants.

pub fn build_status_line(version: Version, status: StatusCode) -> String {
    match status.canonical_reason() {
        Some(reason) => format!("{version:?} {} {reason}", status.as_u16()),
        // A non-standard code has no reason phrase: keep the line free of a trailing space.
        None => format!("{version:?} {}", status.as_u16()),
    }
}

pub(crate) fn build_headers_map(
    headers: &[RestProperty],
) -> Result<Vec<(HeaderName, HeaderValue)>, String> {
    let mut result = Vec::with_capacity(headers.len());
    for header in headers {
        let name = HeaderName::from_bytes(header.name.trim().as_bytes())
            .map_err(|_| format!("Invalid header name: {}", header.name))?;
        let value = HeaderValue::from_str(&header.value)
            .map_err(|_| format!("Invalid header value for {}", header.name))?;
        result.push((name, value));
    }
    Ok(result)
}

pub(crate) fn build_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|error| format!("Could not create HTTP client: {error}"))
}

#[derive(Debug)]
pub(crate) struct PreparedCall {
    pub(crate) method: Method,
    pub(crate) url: Url,
    pub(crate) headers: Vec<(HeaderName, HeaderValue)>,
    pub(crate) body: Vec<u8>,
    pub(crate) raw_request: String,
}

/// A boundary that cannot appear inside the body it separates: a fresh UUID.

#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_call(
    method: &str,
    url: &str,
    headers: &[RestProperty],
    body: &str,
    body_type: &str,
    form: &[RestProperty],
    multipart: &[RestProperty],
    files: &[RestFileRow],
    values: &VarValues,
) -> Result<PreparedCall, String> {
    let parsed = normalize_url_with_vars(url)?;
    reject_unsupported_templates(&parsed, headers, body_type, multipart, files)?;
    let method = Method::from_bytes(method.trim().to_ascii_uppercase().as_bytes())
        .map_err(|_| format!("Invalid HTTP method: {method}"))?;
    let boundary = match body_type {
        "multipart" => Some(multipart_boundary()),
        _ => None,
    };
    let boundary_for_body = boundary
        .as_deref()
        .unwrap_or(MULTIPART_BOUNDARY_PLACEHOLDER);

    // The wire gets the real values; the dump is built from the masked map so a safe
    // variable never reaches SQLite as text.
    let real_url = vars::substitute_url(&parsed, &values.real)?;
    let masked_url = vars::substitute_url(&parsed, &values.masked)?;
    let real_headers = substitute_rows(headers, &values.real)?;
    check_resolved_headers(&real_headers)?;
    let masked_headers = substitute_rows(headers, &values.masked)?;
    let real_body = substitute_body(body, body_type, &values.real)?;
    let masked_body = substitute_body(body, body_type, &values.masked)?;
    let real_form = substitute_rows(form, &values.real)?;
    let masked_form = substitute_rows(form, &values.masked)?;
    let real_multipart = substitute_rows(multipart, &values.real)?;
    let masked_multipart = substitute_rows(multipart, &values.masked)?;

    let resolved = resolve_body(
        body_type,
        &real_body,
        &real_form,
        &real_multipart,
        files,
        boundary_for_body,
    )?;
    // Same boundary, only the values are masked. The dump is a redacted artifact, so its
    // own `Content-Length` describes the text it shows: the real body length would be a
    // fact about the secret that ends up in SQLite. For a multipart body the dump text
    // replaces file payloads with markers, so the dump headers are built from a body
    // whose wire length is the dump text length.
    let masked_resolved = resolve_body(
        body_type,
        &masked_body,
        &masked_form,
        &masked_multipart,
        files,
        boundary_for_body,
    )?;
    let dump_body = ResolvedBody {
        wire: masked_resolved.dump.as_bytes().to_vec(),
        dump: masked_resolved.dump.clone(),
    };
    let prepared = prepare_headers(
        &real_url,
        &real_headers,
        &resolved,
        body_type,
        boundary.as_deref(),
    );
    let dump_headers = prepare_headers(
        &masked_url,
        &masked_headers,
        &dump_body,
        body_type,
        boundary.as_deref(),
    );
    let wire_headers = prepared
        .iter()
        .filter(|header| {
            !header.name.eq_ignore_ascii_case("host")
                && !header.name.eq_ignore_ascii_case("content-length")
        })
        .cloned()
        .collect::<Vec<_>>();
    let header_map = build_headers_map(&wire_headers)?;
    let raw_request = build_raw_request(
        method.as_str(),
        &masked_url,
        &dump_headers,
        &masked_resolved.dump,
    );
    Ok(PreparedCall {
        method,
        url: real_url,
        headers: header_map,
        body: resolved.wire,
        raw_request,
    })
}

pub(crate) fn response_headers(response: &reqwest::Response) -> Vec<RestProperty> {
    response
        .headers()
        .iter()
        .map(|(name, value)| RestProperty {
            name: name.as_str().to_string(),
            value: value.to_str().unwrap_or("").to_string(),
        })
        .collect()
}
