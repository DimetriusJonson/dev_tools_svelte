use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::ser::PrettyFormatter;
use serde_json::Value;

#[derive(Debug, Serialize)]
pub struct ProcessResult {
    pub output_path: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

pub fn escape_xml_text(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    for character in input.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&apos;"),
            other => output.push(other),
        }
    }
    output
}

pub fn escape_json(input: &str) -> String {
    let quoted = serde_json::to_string(input).unwrap_or_else(|_| "\"\"".to_string());
    quoted[1..quoted.len() - 1].to_string()
}

pub(crate) fn decode_entities(input: &str) -> String {
    match quick_xml::escape::unescape(input) {
        Ok(value) => value.into_owned(),
        Err(_) => input.to_string(),
    }
}

pub fn unescape_json(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        if let Ok(inner) = serde_json::from_str::<String>(trimmed) {
            return inner;
        }
    }

    let mut output = String::with_capacity(input.len());
    let mut characters = input.chars().peekable();
    while let Some(character) = characters.next() {
        if character != '\\' {
            output.push(character);
            continue;
        }
        match characters.next() {
            Some('"') => output.push('"'),
            Some('\\') => output.push('\\'),
            Some('/') => output.push('/'),
            Some('b') => output.push('\u{0008}'),
            Some('f') => output.push('\u{000c}'),
            Some('n') => output.push('\n'),
            Some('r') => output.push('\r'),
            Some('t') => output.push('\t'),
            Some('u') => {
                let mut hex = String::new();
                for _ in 0..4 {
                    if let Some(next) = characters.next() {
                        hex.push(next);
                    }
                }
                match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    Some(decoded) => output.push(decoded),
                    None => {
                        output.push_str("\\u");
                        output.push_str(&hex);
                    }
                }
            }
            Some('x') => {
                let mut hex = String::new();
                for _ in 0..2 {
                    if let Some(next) = characters.next() {
                        hex.push(next);
                    }
                }
                match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    Some(decoded) => output.push(decoded),
                    None => {
                        output.push_str("\\x");
                        output.push_str(&hex);
                    }
                }
            }
            Some(other) => {
                output.push('\\');
                output.push(other);
            }
            None => output.push('\\'),
        }
    }
    output
}

pub(crate) struct JsonLayout {
    pad: String,
    parts: Vec<(usize, String)>,
    depth: usize,
    line_depth: usize,
    line: String,
    spacing: bool,
    in_string: bool,
    escaped: bool,
}

pub(crate) fn stream_json_pretty(input: &Path, output: &Path, indent: usize) -> Result<(), String> {
    let reader = BufReader::new(File::open(input).map_err(|error| error.to_string())?);
    let value: Value =
        serde_json::from_reader(reader).map_err(|error| format!("Invalid JSON: {error}"))?;

    let mut writer = BufWriter::new(File::create(output).map_err(|error| error.to_string())?);
    let indent_bytes = " ".repeat(indent.max(1)).into_bytes();
    let formatter = PrettyFormatter::with_indent(&indent_bytes);
    {
        let mut serializer = serde_json::Serializer::with_formatter(&mut writer, formatter);
        value
            .serialize(&mut serializer)
            .map_err(|error| error.to_string())?;
    }
    writer.flush().map_err(|error| error.to_string())?;
    Ok(())
}

pub(crate) fn stream_xml_pretty(input: &Path, output: &Path, indent: usize) -> Result<(), String> {
    let reader = BufReader::new(File::open(input).map_err(|error| error.to_string())?);
    let writer = BufWriter::new(File::create(output).map_err(|error| error.to_string())?);
    let mut writer = write_xml_pretty(reader, writer, indent)?;
    writer.flush().map_err(|error| error.to_string())?;
    Ok(())
}

pub(crate) fn write_temp(
    input: &Path,
    temp: &Path,
    mode: &str,
    indent: usize,
    do_format: bool,
    do_unescape: bool,
    do_escape: bool,
) -> Result<(), String> {
    if do_escape {
        let source = fs::read_to_string(input).map_err(|error| error.to_string())?;
        let escaped = escape_content(&source, mode)?;
        fs::write(temp, escaped).map_err(|error| error.to_string())?;
        return Ok(());
    }

    if !do_format && !do_unescape {
        fs::copy(input, temp).map_err(|error| error.to_string())?;
        return Ok(());
    }

    if !do_unescape {
        let streamed = match mode {
            "json" if do_format => stream_json_pretty(input, temp, indent).is_ok(),
            "xml" if do_format => stream_xml_pretty(input, temp, indent).is_ok(),
            _ => false,
        };
        if streamed {
            return Ok(());
        }
    }

    // Streaming could not parse the file: re-read it and format it tolerantly in memory.
    let source = fs::read_to_string(input).map_err(|error| error.to_string())?;
    let output = process_content(&source, mode, indent, do_format, do_unescape, false)?;
    fs::write(temp, output).map_err(|error| error.to_string())?;
    Ok(())
}

pub fn process_file(
    input_path: &str,
    output_path: &str,
    mode: &str,
    indent: usize,
    do_format: bool,
    do_unescape: bool,
    do_escape: bool,
) -> Result<ProcessResult, String> {
    let input = PathBuf::from(input_path);
    let destination = PathBuf::from(output_path);

    match mode {
        "json" | "xml" => {}
        other => return Err(format!("Unsupported mode: {other}")),
    }

    if let Some(parent) = destination.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
    }

    let file_name = destination
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".to_string());
    let temp = destination.with_file_name(format!(".{}.{}.tmp", file_name, std::process::id()));

    if let Err(error) = write_temp(
        &input,
        &temp,
        mode,
        indent,
        do_format,
        do_unescape,
        do_escape,
    ) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }

    fs::copy(&temp, &destination).map_err(|error| {
        let _ = fs::remove_file(&temp);
        error.to_string()
    })?;
    let _ = fs::remove_file(&temp);

    let bytes_in = fs::metadata(&input).map(|meta| meta.len()).unwrap_or(0);
    let bytes_out = fs::metadata(&destination)
        .map(|meta| meta.len())
        .unwrap_or(0);

    Ok(ProcessResult {
        output_path: destination.to_string_lossy().into_owned(),
        bytes_in,
        bytes_out,
    })
}

#[tauri::command(rename_all = "snake_case")]
pub async fn process_large_file(
    input_path: String,
    output_path: String,
    mode: String,
    indent: u8,
    do_format: bool,
    do_unescape: bool,
    do_escape: bool,
) -> Result<ProcessResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        process_file(
            &input_path,
            &output_path,
            &mode,
            indent as usize,
            do_format,
            do_unescape,
            do_escape,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command(rename_all = "snake_case")]
pub fn save_text_file(path: String, content: String) -> Result<(), String> {
    if let Some(parent) = Path::new(&path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
    }
    fs::write(path, content).map_err(|error| error.to_string())
}

pub(crate) mod format;
pub(crate) mod xml;

use xml::*;

#[cfg(test)]
pub(crate) mod processortests;
