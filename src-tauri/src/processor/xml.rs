use std::io::{BufRead, Write};

use quick_xml::events::{BytesRef, BytesText, Event};
use quick_xml::{Reader, Writer};

use super::*;

use super::format::format_json_content;

pub(crate) fn general_ref_text(reference: &BytesRef<'_>) -> String {
    if let Ok(Some(character)) = reference.resolve_char_ref() {
        return character.to_string();
    }
    let raw = format!("&{};", reference.as_ref());
    decode_entities(&raw)
}

pub(crate) fn write_xml_pretty<R: BufRead, W: Write>(
    reader: R,
    writer: W,
    indent: usize,
) -> Result<W, String> {
    let mut xml_reader = Reader::from_reader(reader);
    xml_reader.config_mut().trim_text(false);
    let mut xml_writer = Writer::new_with_indent(writer, b' ', indent.max(1));
    let mut buffer = Vec::new();
    let mut roots = 0usize;
    let mut depth = 0usize;
    let mut open_names: Vec<String> = Vec::new();

    loop {
        let event = xml_reader
            .read_event_into(&mut buffer)
            .map_err(|error| format!("Invalid XML: {error}"))?;

        match event {
            Event::Eof => break,
            Event::Text(text) => {
                let decoded = decode_entities(text.as_ref());
                let trimmed = decoded.trim();
                if !trimmed.is_empty() {
                    // Loose text outside the root is what makes the browser report an error
                    // too, so the strict path refuses it and the caller re-indents tolerantly.
                    if depth == 0 {
                        return Err("Invalid XML: content outside the root element".to_string());
                    }
                    let escaped = escape_xml_text(trimmed);
                    xml_writer
                        .write_event(Event::Text(BytesText::from_escaped(&escaped)))
                        .map_err(|error| error.to_string())?;
                }
            }
            Event::GeneralRef(reference) => {
                if depth == 0 {
                    return Err("Invalid XML: content outside the root element".to_string());
                }
                let text = general_ref_text(&reference);
                let escaped = escape_xml_text(&text);
                xml_writer
                    .write_event(Event::Text(BytesText::from_escaped(&escaped)))
                    .map_err(|error| error.to_string())?;
            }
            Event::Start(element) => {
                let name = element.local_name().as_ref().to_string();
                if depth == 0 {
                    roots += 1;
                    if roots > 1 {
                        return Err(
                            "Invalid XML: document has more than one root element".to_string()
                        );
                    }
                }
                depth += 1;
                open_names.push(name);
                xml_writer
                    .write_event(Event::Start(element))
                    .map_err(|error| error.to_string())?;
            }
            Event::End(element) => {
                let name = element.local_name().as_ref().to_string();
                match open_names.iter().rev().position(|open| *open == name) {
                    Some(offset) => {
                        open_names.truncate(open_names.len() - offset - 1);
                        depth -= offset + 1;
                    }
                    None => return Err(format!("Invalid XML: </{name}> has no matching element")),
                }
                xml_writer
                    .write_event(Event::End(element))
                    .map_err(|error| error.to_string())?;
            }
            Event::Empty(element) => {
                if depth == 0 {
                    roots += 1;
                    if roots > 1 {
                        return Err(
                            "Invalid XML: document has more than one root element".to_string()
                        );
                    }
                }
                xml_writer
                    .write_event(Event::Empty(element))
                    .map_err(|error| error.to_string())?;
            }
            other => {
                xml_writer
                    .write_event(other)
                    .map_err(|error| error.to_string())?;
            }
        }

        buffer.clear();
    }

    if roots == 0 {
        return Err("Invalid XML: document has no root element".to_string());
    }
    if depth != 0 {
        let name = open_names.last().cloned().unwrap_or_default();
        return Err(format!("Invalid XML: <{name}> is not closed"));
    }

    Ok(xml_writer.into_inner())
}

#[derive(Clone, Debug)]
pub(crate) enum XmlToken<'a> {
    Open {
        name: &'a str,
        attrs: &'a str,
        self_closing: bool,
    },
    Close(&'a str),
    Raw(&'a str),
    Text(&'a str),
}

pub(crate) fn is_name_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte == b':'
}

pub(crate) fn is_name_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b':' | b'-')
}

/// Index of the `>` that ends a tag, ignoring `>` inside quoted attribute values.
pub(crate) fn tag_end(markup: &str, from: usize) -> Option<usize> {
    let bytes = markup.as_bytes();
    let mut quote: Option<u8> = None;
    let mut index = from;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(marker) => {
                if byte == marker {
                    quote = None;
                }
            }
            None => {
                if byte == b'"' || byte == b'\'' {
                    quote = Some(byte);
                } else if byte == b'>' {
                    return Some(index);
                }
            }
        }
        index += 1;
    }
    None
}

pub(crate) fn raw_token<'a>(
    markup: &'a str,
    index: usize,
    opener: &str,
    closer: &str,
) -> (XmlToken<'a>, usize) {
    let found = markup[index + opener.len()..].find(closer);
    let end = found
        .map(|offset| index + opener.len() + offset + closer.len())
        .unwrap_or(markup.len());
    (XmlToken::Raw(&markup[index..end]), end)
}

pub(crate) fn read_tag(markup: &str, index: usize) -> Option<(XmlToken<'_>, usize)> {
    let bytes = markup.as_bytes();
    let closing = markup[index..].starts_with("</");
    let start = index + if closing { 2 } else { 1 };
    if !is_name_start(bytes.get(start).copied().unwrap_or(b' ')) {
        return None;
    }

    let mut cursor = start;
    while cursor < bytes.len() && is_name_char(bytes[cursor]) {
        cursor += 1;
    }
    let name = &markup[start..cursor];
    let end = tag_end(markup, cursor)?;

    if closing {
        return Some((XmlToken::Close(name), end + 1));
    }

    let raw = &markup[index..end + 1];
    let self_closing = raw.ends_with("/>");
    let attrs = if self_closing {
        &raw[name.len() + 1..raw.len() - 2]
    } else {
        &raw[name.len() + 1..raw.len() - 1]
    };
    Some((
        XmlToken::Open {
            name,
            attrs,
            self_closing,
        },
        end + 1,
    ))
}

/// Reads one markup construct, or `None` when `<` at `index` is only text.
pub(crate) fn markup_token(markup: &str, index: usize) -> Option<(XmlToken<'_>, usize)> {
    let rest = &markup[index..];
    if rest.starts_with("<!--") {
        return Some(raw_token(markup, index, "<!--", "-->"));
    }
    if rest.starts_with("<![CDATA[") {
        return Some(raw_token(markup, index, "<![CDATA[", "]]>"));
    }
    if rest.starts_with("<?") {
        return Some(raw_token(markup, index, "<?", "?>"));
    }
    if rest.starts_with("<!") {
        return Some(raw_token(markup, index, "<!", ">"));
    }
    read_tag(markup, index)
}

/// Splits markup into tokens without validating it.
pub(crate) fn tokenize_xml(markup: &str) -> Vec<XmlToken<'_>> {
    let bytes = markup.as_bytes();
    let mut tokens: Vec<XmlToken<'_>> = Vec::new();
    let mut index = 0usize;
    let mut text_start = 0usize;

    while index < bytes.len() {
        if bytes[index] == b'<' {
            if let Some((token, end)) = markup_token(markup, index) {
                if index > text_start {
                    tokens.push(XmlToken::Text(&markup[text_start..index]));
                }
                tokens.push(token);
                index = end;
                text_start = end;
                continue;
            }
        }
        index += 1;
    }

    if bytes.len() > text_start {
        tokens.push(XmlToken::Text(&markup[text_start..]));
    }
    tokens
}

pub(crate) fn markup_token_count(markup: &str) -> usize {
    tokenize_xml(markup)
        .iter()
        .filter(|token| !matches!(token, XmlToken::Text(_)))
        .count()
}

pub(crate) struct XmlNode {
    kind: XmlNodeType,
    children: Vec<usize>,
}

pub(crate) enum XmlNodeType {
    Text { text: String, verbatim: bool },
    Raw { text: String, block: bool },
    Element { name: String, attrs: String },
}

/**
 * Builds a tree from unvalidated tokens: unmatched closing tags pop the stack (unclosed
 * elements close where their parent does), and a stray closing tag stays as content.
 */
pub(crate) fn build_tolerant_tree(tokens: &[XmlToken<'_>]) -> (Vec<XmlNode>, Vec<usize>) {
    let mut arena: Vec<XmlNode> = Vec::new();
    let mut root: Vec<usize> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();

    for token in tokens {
        if let XmlToken::Close(name) = token {
            let mut matched: Option<usize> = None;
            for (position, &index) in stack.iter().enumerate().rev() {
                if let XmlNodeType::Element { name: element, .. } = &arena[index].kind {
                    if element == name {
                        matched = Some(position);
                        break;
                    }
                }
            }
            match matched {
                Some(position) => stack.truncate(position),
                None => {
                    let node = XmlNode {
                        kind: XmlNodeType::Raw {
                            text: format!("</{name}>"),
                            block: true,
                        },
                        children: Vec::new(),
                    };
                    let index = arena.len();
                    arena.push(node);
                    match stack.last().copied() {
                        Some(parent) => arena[parent].children.push(index),
                        None => root.push(index),
                    }
                }
            }
            continue;
        }

        let node = match token {
            XmlToken::Text(text) => XmlNode {
                kind: XmlNodeType::Text {
                    text: (*text).to_string(),
                    verbatim: true,
                },
                children: Vec::new(),
            },
            XmlToken::Raw(text) => XmlNode {
                kind: XmlNodeType::Raw {
                    text: (*text).to_string(),
                    block: text.starts_with("<!--"),
                },
                children: Vec::new(),
            },
            XmlToken::Open { name, attrs, .. } => XmlNode {
                kind: XmlNodeType::Element {
                    name: (*name).to_string(),
                    attrs: (*attrs).to_string(),
                },
                children: Vec::new(),
            },
            XmlToken::Close(_) => unreachable!("handled above"),
        };

        let index = arena.len();
        arena.push(node);
        match stack.last().copied() {
            Some(parent) => arena[parent].children.push(index),
            None => root.push(index),
        }
        if matches!(
            token,
            XmlToken::Open {
                self_closing: false,
                ..
            }
        ) {
            stack.push(index);
        }
    }

    (arena, root)
}

pub(crate) fn text_body(text: &str, verbatim: bool) -> String {
    let trimmed = text.trim();
    if verbatim {
        trimmed.to_string()
    } else {
        escape_xml_text(trimmed)
    }
}

pub(crate) fn serialize_virtual(
    arena: &[XmlNode],
    index: usize,
    depth: usize,
    pad: &str,
    block: bool,
) -> String {
    let node = &arena[index];
    let indent = pad.repeat(depth);

    match &node.kind {
        XmlNodeType::Text { text, verbatim } => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return if block { String::new() } else { text.clone() };
            }
            format!("{indent}{}", text_body(trimmed, *verbatim))
        }
        XmlNodeType::Raw { text, .. } => format!("{indent}{text}"),
        XmlNodeType::Element { name, attrs } => {
            let open = format!("<{name}{attrs}");
            let children: Vec<usize> = node
                .children
                .iter()
                .copied()
                .filter(|&child| match &arena[child].kind {
                    XmlNodeType::Text { text, .. } => !text.trim().is_empty(),
                    _ => true,
                })
                .collect();

            if children.is_empty() {
                return format!("{indent}{open}/>");
            }

            let has_block_child = children.iter().any(|&child| match &arena[child].kind {
                XmlNodeType::Element { .. } => true,
                XmlNodeType::Raw { block, .. } => *block,
                XmlNodeType::Text { .. } => false,
            });

            if !has_block_child {
                let inner = children
                    .iter()
                    .map(|&child| match &arena[child].kind {
                        XmlNodeType::Text { text, verbatim } => text_body(text, *verbatim),
                        XmlNodeType::Raw { text, .. } => text.clone(),
                        XmlNodeType::Element { .. } => String::new(),
                    })
                    .collect::<String>();
                return format!("{indent}{open}>{inner}</{name}>");
            }

            let inner = children
                .iter()
                .map(|&child| serialize_virtual(arena, child, depth + 1, pad, true))
                .filter(|value| !value.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            format!("{indent}{open}>\n{inner}\n{indent}</{name}>")
        }
    }
}

/// Re-indents markup that `quick-xml` rejects. `None` when the text has no markup at all.
pub fn format_xml_tolerant(source: &str, indent: usize) -> Option<String> {
    let tokens = tokenize_xml(source);
    if tokens
        .iter()
        .all(|token| matches!(token, XmlToken::Text(_)))
    {
        return None;
    }

    let pad = " ".repeat(indent.max(1));
    let (arena, root) = build_tolerant_tree(&tokens);
    let parts: Vec<String> = root
        .iter()
        .map(|&child| {
            serialize_virtual(&arena, child, 0, &pad, false)
                .trim()
                .to_string()
        })
        .filter(|value| !value.is_empty())
        .collect();
    Some(parts.join("\n"))
}

pub(crate) fn format_xml_content(
    source: &str,
    indent: usize,
    do_format: bool,
    do_unescape: bool,
) -> Result<String, String> {
    if !do_format && !do_unescape {
        return Ok(source.to_string());
    }

    if !do_format {
        return Ok(decode_entities(source));
    }

    let mut candidates = vec![source.to_string()];
    if do_unescape {
        let decoded = decode_entities(source);
        if decoded != source {
            candidates.push(decoded);
        }
    }

    let mut last_error = String::from("Invalid XML: document has no root element");
    for candidate in &candidates {
        match write_xml_pretty(candidate.as_bytes(), Vec::new(), indent) {
            Ok(buffer) => return String::from_utf8(buffer).map_err(|error| error.to_string()),
            Err(error) => last_error = error,
        }
    }

    // Malformed markup is still worth formatting: re-indent the most markup-like candidate.
    let mut best: Option<&String> = None;
    let mut best_count = 0usize;
    for candidate in &candidates {
        let count = markup_token_count(candidate);
        if count > best_count {
            best_count = count;
            best = Some(candidate);
        }
    }
    if let Some(candidate) = best {
        if let Some(formatted) = format_xml_tolerant(candidate, indent) {
            return Ok(formatted);
        }
    }

    Err(last_error)
}

pub fn escape_content(source: &str, mode: &str) -> Result<String, String> {
    match mode {
        "json" => Ok(escape_json(source)),
        "xml" => Ok(escape_xml_text(source)),
        other => Err(format!("Unsupported mode: {other}")),
    }
}

pub fn process_content(
    source: &str,
    mode: &str,
    indent: usize,
    do_format: bool,
    do_unescape: bool,
    do_escape: bool,
) -> Result<String, String> {
    if do_escape {
        return escape_content(source, mode);
    }

    match mode {
        "json" => format_json_content(source, indent, do_format, do_unescape),
        "xml" => format_xml_content(source, indent, do_format, do_unescape),
        other => Err(format!("Unsupported mode: {other}")),
    }
}
