//! Small shared helpers: Rust naming, JSON merge utilities and string sanitising.

use serde_json::{Map, Value};

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "typeof", "unsized", "virtual", "yield", "try", "gen",
];

pub fn is_rust_keyword(word: &str) -> bool {
    RUST_KEYWORDS.contains(&word)
}

/// Split an arbitrary identifier-ish string into lowercase/uppercase words.
pub fn split_words(input: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = input.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_alphanumeric() {
            let prev = if i > 0 { Some(chars[i - 1]) } else { None };
            let next = chars.get(i + 1).copied();
            let boundary = if !current.is_empty() {
                let prev_alnum = prev.is_some_and(|p| p.is_ascii_alphanumeric());
                prev_alnum
                    && c.is_ascii_uppercase()
                    && (chars[i - 1].is_ascii_lowercase()
                        || next.is_some_and(|n| n.is_ascii_lowercase()))
            } else {
                false
            };
            if boundary {
                words.push(std::mem::take(&mut current));
            }
            current.push(c);
        } else if !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// Convert any identifier to `PascalCase`.
pub fn to_pascal_case(input: &str) -> String {
    let mut out = String::new();
    for word in split_words(input) {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(&chars.as_str().to_lowercase());
        }
    }
    out
}

/// Convert any identifier to `snake_case`.
pub fn to_snake_case(input: &str) -> String {
    let words = split_words(input);
    let mut out = words
        .iter()
        .map(|w| w.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join("_");
    if out.is_empty() {
        out.push_str("item");
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    if is_rust_keyword(&out) {
        out.push('_');
    }
    out
}

/// Sanitise a name into a valid Rust struct identifier (`PascalCase`).
pub fn rust_struct_name(input: &str) -> String {
    let mut name = to_pascal_case(input);
    if name.is_empty() {
        name.push_str("Component");
    }
    if name.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        name.insert(0, '_');
    }
    if is_rust_keyword(&name) {
        name.push('_');
    }
    name
}

/// Sanitise a name into a valid Rust value/field identifier (`snake_case`).
pub fn rust_ident(input: &str) -> String {
    let mut name = to_snake_case(input);
    if name.is_empty() {
        name.push_str("node");
    }
    if name.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        name.insert(0, '_');
    }
    if is_rust_keyword(&name) {
        name.push('_');
    }
    name
}

/// Check whether `name` is already a valid non-keyword Rust identifier.
pub fn is_valid_rust_ident(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first == '_' || first.is_ascii_alphabetic()) {
        return false;
    }
    if !chars.all(|c| c == '_' || c.is_ascii_alphanumeric()) {
        return false;
    }
    !is_rust_keyword(name)
}

/// Ensure a name is a valid snake_case identifier for state variables/handlers.
pub fn valid_var_name(name: &str) -> bool {
    is_valid_rust_ident(name) && name.chars().all(|c| !c.is_ascii_uppercase())
}

/// Escape a Rust string literal.
pub fn rust_string_literal(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Shallow-merge a JSON object patch into a base value. Returns an error when
/// `patch` is not an object. `null` values reset optional fields.
pub fn merge_object(base: &Value, patch: &Value) -> Result<Value, String> {
    let Some(patch_obj) = patch.as_object() else {
        return Err("patch must be a JSON object".to_string());
    };
    let mut merged = base.as_object().cloned().unwrap_or_default();
    for (key, value) in patch_obj {
        if value.is_null() {
            merged.remove(key);
        } else {
            merged.insert(key.clone(), value.clone());
        }
    }
    Ok(Value::Object(merged))
}

/// RFC 7386 JSON merge patch. Objects merge recursively; `null` deletes.
pub fn json_merge_patch(target: &Value, patch: &Value) -> Value {
    match patch {
        Value::Object(patch_obj) => {
            let mut result = match target {
                Value::Object(obj) => obj.clone(),
                _ => Map::new(),
            };
            for (key, value) in patch_obj {
                if value.is_null() {
                    result.remove(key);
                } else {
                    let existing = result.get(key).cloned().unwrap_or(Value::Null);
                    result.insert(key.clone(), json_merge_patch(&existing, value));
                }
            }
            Value::Object(result)
        }
        other => other.clone(),
    }
}

/// Build the inverse of an RFC 7386 merge patch against `target` (the document
/// *before* the patch was applied), so applying the inverse restores `target`.
pub fn inverse_merge_patch(target: &Value, patch: &Value) -> Value {
    match patch {
        Value::Object(patch_obj) => {
            let mut inverse = Map::new();
            for (key, value) in patch_obj {
                let old_value = target.get(key);
                if value.is_null() {
                    if let Some(old) = old_value {
                        inverse.insert(key.clone(), old.clone());
                    }
                } else if value.is_object() {
                    match old_value {
                        Some(Value::Object(old_obj)) => {
                            inverse.insert(
                                key.clone(),
                                inverse_merge_patch(&Value::Object(old_obj.clone()), value),
                            );
                        }
                        Some(old) => {
                            inverse.insert(key.clone(), old.clone());
                        }
                        None => {
                            inverse.insert(key.clone(), Value::Null);
                        }
                    }
                } else {
                    inverse.insert(
                        key.clone(),
                        old_value.cloned().unwrap_or(Value::Null),
                    );
                }
            }
            Value::Object(inverse)
        }
        Value::Null => target.clone(),
        _ => target.clone(),
    }
}

/// Produce a deterministic UUID from a namespace number and index. Handy for
/// stable template node ids and tests.
pub fn det_uuid(namespace: u128, index: u128) -> uuid::Uuid {
    uuid::Uuid::from_u128((namespace << 64) | index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn casing_helpers_handle_common_shapes() {
        assert_eq!(to_pascal_case("settings_panel"), "SettingsPanel");
        assert_eq!(to_pascal_case("data table dashboard"), "DataTableDashboard");
        assert_eq!(to_pascal_case("VStack"), "VStack");
        assert_eq!(to_snake_case("SettingsPanel"), "settings_panel");
        assert_eq!(to_snake_case("HTTPServer"), "http_server");
        assert_eq!(rust_struct_name("123 card"), "_123Card");
        assert_eq!(rust_ident("type"), "type_");
        assert_eq!(rust_ident("on_submit"), "on_submit");
        assert!(is_valid_rust_ident("search_query"));
        assert!(!is_valid_rust_ident("Search Query"));
        assert!(valid_var_name("is_loading"));
        assert!(!valid_var_name("isLoading"));
    }

    #[test]
    fn rust_string_literal_escapes() {
        assert_eq!(rust_string_literal("a\"b\nc\\"), "\"a\\\"b\\nc\\\\\"");
    }

    #[test]
    fn merge_patch_inverse_round_trips() {
        let target = json!({
            "light": {"bg.surface": "#fff", "fg.primary": "#111"},
            "extra": {"a": 1, "b": 2},
            "radius": {"md": 8.0}
        });
        let patch = json!({
            "light": {"bg.surface": "#000", "fg.muted": "#777"},
            "extra": null,
            "spacing": {"md": 14.0}
        });
        let patched = json_merge_patch(&target, &patch);
        assert_eq!(patched["light"]["bg.surface"], "#000");
        assert_eq!(patched["light"]["fg.muted"], "#777");
        assert!(patched.get("extra").is_none());
        assert_eq!(patched["radius"]["md"], 8.0);
        let inverse = inverse_merge_patch(&target, &patch);
        let restored = json_merge_patch(&patched, &inverse);
        assert_eq!(restored, target);
    }

    #[test]
    fn merge_object_replaces_and_removes_null_keys() {
        let base = json!({"label": "Save", "disabled": true});
        let merged = merge_object(&base, &json!({"label": "Cancel", "disabled": null})).unwrap();
        assert_eq!(merged, json!({"label": "Cancel"}));
        assert!(merge_object(&base, &json!([1, 2])).is_err());
    }
}
