use std::collections::HashMap;

/// The template starting exactly at `start`: its lowercase name and the index just
/// after the closing braces. Anything that is not a valid name (`{{ a b }}`, `{{a}}}`
/// nesting) is not a template.
pub(super) fn template_at(chars: &[char], start: usize) -> Option<(String, usize)> {
    if start + 1 >= chars.len() || chars[start] != '{' || chars[start + 1] != '{' {
        return None;
    }
    let mut index = start + 2;
    while index + 1 < chars.len() {
        if chars[index] == '}' && chars[index + 1] == '}' {
            let inner: String = chars[start + 2..index].iter().collect();
            let name = inner.trim();
            if is_valid_name(name) {
                return Some((name.to_ascii_lowercase(), index + 2));
            }
            return None;
        }
        index += 1;
    }
    None
}

/// Every distinct variable name referenced by `text`, in the order it appears.
pub fn template_names(text: &str) -> Vec<String> {
    if !text.contains("{{") {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut names: Vec<String> = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if let Some((name, next)) = template_at(&chars, index) {
            if !names.contains(&name) {
                names.push(name);
            }
            index = next;
        } else {
            index += 1;
        }
    }
    names
}

pub fn has_template(text: &str) -> bool {
    !template_names(text).is_empty()
}

/// One pass over `text`: a `{{ name }}` is replaced by its value, and a value is never
/// scanned again, so a value containing `{{other}}` stays literal.
pub fn substitute(text: &str, values: &HashMap<String, String>) -> Result<String, String> {
    if !text.contains("{{") {
        return Ok(text.to_string());
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < chars.len() {
        if let Some((name, next)) = template_at(&chars, index) {
            match values.get(&name) {
                Some(value) => {
                    out.push_str(value);
                    index = next;
                }
                None => return Err(format!("unknown-var:{name}")),
            }
        } else {
            out.push(chars[index]);
            index += 1;
        }
    }
    Ok(out)
}

/// `Url::parse()` keeps `{` and `}` percent-encoded, so a template typed in the path
/// reaches any scanner as `%7B%7Bname%7D%7D`. Only the braces are decoded here: the path
/// is never a template position, this is the check that says so.
pub fn decoded_braces(text: &str) -> String {
    text.replace("%7B", "{")
        .replace("%7b", "{")
        .replace("%7D", "}")
        .replace("%7d", "}")
}

pub fn first_template_name(text: &str) -> Option<String> {
    template_names(text).first().cloned()
}

pub(super) fn is_valid_name(name: &str) -> bool {
    if name.is_empty() || name.chars().count() > super::MAX_NAME_CHARS {
        return false;
    }
    let mut chars = name.chars();
    let first = match chars.next() {
        Some(char) => char,
        None => return false,
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|char| char.is_ascii_alphanumeric() || char == '_')
}
