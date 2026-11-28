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

pub(crate) fn substitute_rows(
    rows: &[RestProperty],
    values: &HashMap<String, String>,
) -> Result<Vec<RestProperty>, String> {
    rows.iter()
        .map(|row| {
            Ok(RestProperty {
                name: row.name.clone(),
                value: vars::substitute(&row.value, values)?,
            })
        })
        .collect()
}

/// The JSON/XML/Text buffer is only part of the wire body when that tab is the one being
/// sent. Substituting a buffer the selected tab ignores would make a template nobody sends
/// block the request, which is the opposite of what `referenced_var_names` reports.

pub(crate) fn substitute_body(
    body: &str,
    body_type: &str,
    values: &HashMap<String, String>,
) -> Result<String, String> {
    if body_type == "form" || body_type == "multipart" {
        return Ok(body.to_string());
    }
    vars::substitute(body, values)
}

/// Names the variables that a request actually mentions. Query values are read decoded
/// because the client writes `{{ token }}` into the URL as `%7B%7Btoken%7D%7D`, and only
/// the body the selected tab produces is scanned, so an unused buffer with a broken
/// template does not block a send.

pub(crate) fn referenced_var_names(
    url: &Url,
    headers: &[RestProperty],
    body: &str,
    body_type: &str,
    form: &[RestProperty],
    multipart: &[RestProperty],
) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let add = |text: &str, names: &mut Vec<String>| {
        for name in vars::template_names(text) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    };

    for (_, value) in url.query_pairs() {
        add(&value, &mut names);
    }
    for header in headers {
        add(&header.value, &mut names);
    }
    match body_type {
        "form" => {
            for row in form {
                add(&row.value, &mut names);
            }
        }
        "multipart" => {
            for row in multipart {
                add(&row.value, &mut names);
            }
        }
        _ => add(body, &mut names),
    }
    names
}

/// A template in a place the resolver never touches would go on the wire as the literal
/// `{{ name }}`, so it is reported instead of silently sent. Part names and file rows are
/// written into the body verbatim, which is why they are checked too — but only when the
/// Form tab is what goes on the wire, because a leftover file row of another body type is
/// never sent and must not block the request.

pub(crate) fn reject_unsupported_templates(
    url: &Url,
    headers: &[RestProperty],
    body_type: &str,
    multipart: &[RestProperty],
    files: &[RestFileRow],
) -> Result<(), String> {
    if let Some(name) = vars::first_template_name(&vars::decoded_braces(url.path())) {
        return Err(format!("unresolved-template:{name}"));
    }
    for header in headers {
        if let Some(name) = vars::first_template_name(&header.name) {
            return Err(format!("unresolved-template:{name}"));
        }
    }
    if body_type != "multipart" {
        return Ok(());
    }
    for row in multipart {
        if let Some(name) = vars::first_template_name(&row.name) {
            return Err(format!("unresolved-template:{name}"));
        }
    }
    for file in files {
        for text in [&file.name, &file.path, &file.filename] {
            if let Some(name) = vars::first_template_name(text) {
                return Err(format!("unresolved-template:{name}"));
            }
        }
    }
    Ok(())
}

/// A template in the host or the port makes the URL unparseable, so `normalize_rest_url`
/// fails before `substitute_url` can name it. The client refuses the same request as an
/// unsupported template, so the backend reports the same thing instead of a port error.

pub(crate) fn normalize_url_with_vars(url: &str) -> Result<Url, String> {
    normalize_rest_url(url).map_err(|error| {
        let authority = url.split(['?', '#']).next().unwrap_or(url);
        match vars::first_template_name(&vars::decoded_braces(authority)) {
            Some(name) => format!("unresolved-template:{name}"),
            None => error,
        }
    })
}
