use reqwest::Url;

use super::template::{decoded_braces, first_template_name, has_template, substitute};

/// Substitutes inside the query values only. Host, path and parameter names are not
/// template positions, so a template there is reported instead of being sent literally.
/// The URL is rebuilt only when a value actually changed, which keeps an untouched URL
/// byte-identical.
pub fn substitute_url(
    url: &Url,
    values: &std::collections::HashMap<String, String>,
) -> Result<Url, String> {
    if has_template(url.host_str().unwrap_or_default()) {
        return Err("unresolved-template:host".to_string());
    }
    if let Some(name) = first_template_name(&decoded_braces(url.path())) {
        return Err(format!("unresolved-template:{name}"));
    }
    let Some(raw_query) = url.query() else {
        return Ok(url.clone());
    };

    // The raw segments are what gets written back, so a pair whose value did not change
    // keeps the spelling the user typed: a bare flag gains no `=`, an empty pair survives
    // and an existing `%20` is not rewritten as `+`. `form_decode` is the decoding
    // `query_pairs` would apply, which is the form a template typed into the Query table
    // arrives in.
    let segments: Vec<&str> = raw_query.split('&').collect();

    let mut rebuilt: Vec<String> = Vec::with_capacity(segments.len());
    let mut changed = false;
    for segment in segments {
        let (raw_name, raw_value) = match segment.split_once('=') {
            Some((name, value)) => (name, value),
            None => (segment, ""),
        };
        if let Some(inner) = first_template_name(&form_decode(raw_name)) {
            return Err(format!("unresolved-template:{inner}"));
        }
        let value = form_decode(raw_value);
        let replaced = substitute(&value, values)?;
        if replaced == value {
            rebuilt.push(segment.to_string());
            continue;
        }
        changed = true;
        rebuilt.push(format!("{raw_name}={}", form_encode(&replaced)));
    }

    if !changed {
        return Ok(url.clone());
    }
    let mut result = url.clone();
    result.set_query(Some(&rebuilt.join("&")));
    Ok(result)
}

/// Form encoding of a substituted query value, the same rules `query_pairs_mut` applies:
/// alphanumerics and `*`, `-`, `.`, `_` stay, a space becomes `+`, everything else is
/// percent-escaped with uppercase hex.
pub(super) fn form_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                encoded.push(byte as char);
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// The decoding `query_pairs` applies: `+` is a space and a complete `%XX` escape becomes
/// its byte, so a template typed into the Query table arrives in the form `substitute`
/// reads. An incomplete escape stays literal.
pub(super) fn form_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3])
                    .ok()
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok());
                match hex {
                    Some(byte) => {
                        decoded.push(byte);
                        index += 3;
                    }
                    None => {
                        decoded.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}
