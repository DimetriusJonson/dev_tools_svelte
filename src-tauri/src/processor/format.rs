use serde::Serialize;
use serde_json::ser::PrettyFormatter;
use serde_json::Value;

use super::*;

impl JsonLayout {
    fn new(indent: usize) -> Self {
        Self {
            pad: " ".repeat(indent.max(1)),
            parts: Vec::new(),
            depth: 0,
            line_depth: 0,
            line: String::new(),
            spacing: false,
            in_string: false,
            escaped: false,
        }
    }

    fn commit(&mut self) {
        let text = self.line.trim();
        if !text.is_empty() {
            self.parts.push((self.line_depth, text.to_string()));
        }
        self.line.clear();
        self.spacing = false;
    }

    fn start_line(&mut self) {
        self.commit();
        self.line_depth = self.depth;
    }

    fn pending_space(&mut self) {
        if self.spacing {
            self.line.push(' ');
            self.spacing = false;
        }
    }

    fn word(&mut self, character: char) {
        self.pending_space();
        self.line.push(character);
    }

    fn finish(mut self) -> String {
        self.commit();
        self.parts
            .iter()
            .map(|(depth, text)| format!("{}{}", self.pad.repeat(*depth), text))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/**
 * Re-indents JSON that `serde_json` rejects: structural characters break lines, other
 * content stays verbatim, and unclosed brackets are not invented. Mirrors `prettyJsonTolerant`.
 */
pub fn format_json_tolerant(source: &str, indent: usize) -> Option<String> {
    let trimmed = source.trim_start();
    if !trimmed.starts_with('{') && !trimmed.starts_with('[') {
        return None;
    }

    let mut layout = JsonLayout::new(indent);
    for character in source.chars() {
        if layout.in_string {
            layout.line.push(character);
            if layout.escaped {
                layout.escaped = false;
            } else if character == '\\' {
                layout.escaped = true;
            } else if character == '"' {
                layout.in_string = false;
            }
            continue;
        }
        if character == '"' {
            layout.word(character);
            layout.in_string = true;
            continue;
        }
        if character.is_whitespace() {
            if character == '\n' || character == '\r' {
                layout.start_line();
                continue;
            }
            if !layout.line.trim().is_empty() {
                layout.spacing = true;
            }
            continue;
        }
        if character == '{' || character == '[' {
            layout.pending_space();
            layout.line.push(character);
            layout.depth += 1;
            layout.start_line();
            continue;
        }
        if character == '}' || character == ']' {
            layout.spacing = false;
            layout.depth = layout.depth.saturating_sub(1);
            layout.start_line();
            layout.line.push(character);
            continue;
        }
        if character == ',' {
            layout.spacing = false;
            layout.line.push(character);
            layout.start_line();
            continue;
        }
        if character == ':' {
            layout.spacing = false;
            layout.line.push(':');
            layout.spacing = true;
            continue;
        }
        layout.word(character);
    }

    Some(layout.finish())
}

pub(crate) fn parse_json_value(source: &str, do_unescape: bool) -> Result<Value, String> {
    let mut attempts = vec![source.to_string()];
    if do_unescape {
        let unescaped = unescape_json(source);
        if unescaped != source {
            attempts.push(unescaped);
        }
        let decoded = decode_entities(attempts.last().map(String::as_str).unwrap_or(source));
        if decoded != source && !attempts.contains(&decoded) {
            attempts.push(decoded);
        }
    }

    let mut last_error = String::from("Invalid JSON");
    for attempt in attempts {
        match serde_json::from_str::<Value>(&attempt) {
            Ok(mut value) => {
                if do_unescape {
                    if let Value::String(inner) = &value {
                        if let Ok(parsed) = serde_json::from_str::<Value>(inner) {
                            value = parsed;
                        }
                    }
                }
                return Ok(value);
            }
            Err(error) => last_error = format!("Invalid JSON: {error}"),
        }
    }
    Err(last_error)
}

/// Splits loose content before the first JSON bracket from the JSON body itself, so `aaa`
/// followed by a JSON document still gets formatted. Markup junk (`<`) is refused: an HTML
/// body has no JSON structure to re-indent. Mirrors `splitJsonJunk`.
pub(crate) fn split_json_junk(source: &str) -> Option<(&str, &str)> {
    let index = match (source.find('{'), source.find('[')) {
        (Some(brace), Some(bracket)) => brace.min(bracket),
        (Some(brace), None) => brace,
        (None, Some(bracket)) => bracket,
        (None, None) => return None,
    };
    let junk = &source[..index];
    let body = &source[index..];
    if junk.contains('<') {
        return None;
    }
    if !junk.trim().is_empty() && !body.contains('"') {
        return None;
    }
    Some((junk, body))
}

pub(crate) fn with_json_junk(junk: &str, body: String) -> String {
    let prefix = junk.trim_end();
    if prefix.is_empty() {
        body
    } else {
        format!("{prefix}\n{body}")
    }
}

/** Structural characters decide which unescape candidate is the better layout source. */
pub(crate) fn json_shape_score(source: &str) -> usize {
    source
        .chars()
        .filter(|character| matches!(character, '{' | '}' | '[' | ']' | '"'))
        .count()
}

/// Picks the candidate the tolerant layout runs on, mirroring `jsonTolerantCandidate`: only
/// candidates that split into junk + body count, and the last candidate with the highest
/// structural score wins a tie.
pub(crate) fn json_tolerant_candidate(candidates: &[String]) -> Option<&String> {
    let mut best: Option<&String> = None;
    let mut best_score = 0usize;
    for candidate in candidates {
        if split_json_junk(candidate).is_none() {
            continue;
        }
        let score = json_shape_score(candidate);
        if best.is_none() || score >= best_score {
            best = Some(candidate);
            best_score = score;
        }
    }
    best
}

pub(crate) fn serialize_json_value(value: &Value, indent: usize) -> Result<String, String> {
    let indent_bytes = " ".repeat(indent.max(1)).into_bytes();
    let formatter = PrettyFormatter::with_indent(&indent_bytes);
    let mut buffer = Vec::new();
    {
        let mut serializer = serde_json::Serializer::with_formatter(&mut buffer, formatter);
        value
            .serialize(&mut serializer)
            .map_err(|error| error.to_string())?;
    }
    String::from_utf8(buffer).map_err(|error| error.to_string())
}

pub(crate) fn json_unescape_candidates(source: &str, do_unescape: bool) -> Vec<String> {
    let mut candidates = vec![source.to_string()];
    if do_unescape {
        let unescaped = unescape_json(source);
        candidates.push(unescaped.clone());
        let decoded = decode_entities(&unescaped);
        if decoded != unescaped {
            candidates.push(decoded);
        }
    }
    candidates
}

pub(crate) fn format_json_content(
    source: &str,
    indent: usize,
    do_format: bool,
    do_unescape: bool,
) -> Result<String, String> {
    if !do_format && !do_unescape {
        return Ok(source.to_string());
    }

    if !do_format {
        return Ok(unescape_json(source));
    }

    let strict_error = match parse_json_value(source, do_unescape) {
        Ok(value) => return serialize_json_value(&value, indent),
        Err(error) => error,
    };

    let candidates = json_unescape_candidates(source, do_unescape);

    // Junk around a real JSON document is kept as its own line, and every candidate gets a
    // strict parse before any tolerant layout is allowed. This is the order `formatJsonText`
    // uses, so the same input formats the same way in the browser and in `process_large_file`.
    for candidate in &candidates {
        let Some((junk, body)) = split_json_junk(candidate) else {
            continue;
        };
        if let Ok(value) = parse_json_value(body, do_unescape) {
            return Ok(with_json_junk(junk, serialize_json_value(&value, indent)?));
        }
    }

    // Nothing parses: re-indent the candidate with the most structural characters, like
    // `jsonTolerantCandidate` on the client. The selector only scores candidates that split,
    // so the guards below cannot fire for a selected candidate.
    let Some(candidate) = json_tolerant_candidate(&candidates) else {
        return Err(strict_error);
    };
    let Some((junk, body)) = split_json_junk(candidate) else {
        return Err(strict_error);
    };
    let Some(formatted) = format_json_tolerant(body, indent) else {
        return Err(strict_error);
    };
    Ok(with_json_junk(junk, formatted))
}
