//! A small JSON value with its keys in the order they are added, and its writer: the files of the
//! model are compared as text (`--check`), so their bytes depend on nothing but the code.

use std::fmt::Write as _;

/// A JSON value. Objects keep the order of their keys.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// An empty object.
    pub fn object() -> Json {
        Json::Object(Vec::new())
    }

    /// Adds `key` to an object (ignored for other values), builder style.
    pub fn with(mut self, key: &str, value: impl Into<Json>) -> Json {
        self.set(key, value);
        self
    }

    /// Adds `key` unless `value` is empty (an empty string or array, `false`, `null`).
    pub fn with_some(mut self, key: &str, value: impl Into<Json>) -> Json {
        let value = value.into();
        if !value.is_empty() {
            self.set(key, value);
        }
        self
    }

    /// Adds or replaces `key` of an object.
    pub fn set(&mut self, key: &str, value: impl Into<Json>) {
        if let Json::Object(entries) = self {
            let value = value.into();
            match entries.iter_mut().find(|(name, _)| name == key) {
                Some(entry) => entry.1 = value,
                None => entries.push((key.to_string(), value)),
            }
        }
    }

    /// Whether the value is empty: `null`, `false`, an empty string, array or object.
    pub fn is_empty(&self) -> bool {
        match self {
            Json::Null | Json::Bool(false) => true,
            Json::Str(text) => text.is_empty(),
            Json::Array(items) => items.is_empty(),
            Json::Object(entries) => entries.is_empty(),
            _ => false,
        }
    }

    /// The value on one line, with no spaces.
    pub fn compact(&self) -> String {
        let mut out = String::new();
        self.write_compact(&mut out);
        out
    }

    pub fn write_compact(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Json::Int(value) => {
                let _ = write!(out, "{value}");
            }
            Json::Str(text) => quote_into(text, out),
            Json::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write_compact(out);
                }
                out.push(']');
            }
            Json::Object(entries) => {
                out.push('{');
                for (index, (key, value)) in entries.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    quote_into(key, out);
                    out.push(':');
                    value.write_compact(out);
                }
                out.push('}');
            }
        }
    }

    /// The value with one key of the top object per line and each element of the arrays of the
    /// top object on a line of its own: a change of one item is a change of one line.
    pub fn lines(&self) -> String {
        let mut out = String::new();
        match self {
            Json::Object(entries) => {
                out.push_str("{\n");
                for (index, (key, value)) in entries.iter().enumerate() {
                    out.push(' ');
                    quote_into(key, &mut out);
                    out.push_str(": ");
                    match value {
                        Json::Array(items) if !items.is_empty() => {
                            out.push_str("[\n");
                            for (position, item) in items.iter().enumerate() {
                                out.push_str("  ");
                                item.write_compact(&mut out);
                                if position + 1 < items.len() {
                                    out.push(',');
                                }
                                out.push('\n');
                            }
                            out.push_str(" ]");
                        }
                        _ => value.write_compact(&mut out),
                    }
                    if index + 1 < entries.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push_str("}\n");
            }
            other => {
                other.write_compact(&mut out);
                out.push('\n');
            }
        }
        out
    }
}

/// Writes `text` as a JSON string: the escapes of `json.dumps(..., ensure_ascii=False)`.
pub fn quote_into(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            ch if (ch as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", ch as u32);
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

impl From<bool> for Json {
    fn from(value: bool) -> Self {
        Json::Bool(value)
    }
}

impl From<i64> for Json {
    fn from(value: i64) -> Self {
        Json::Int(value)
    }
}

impl From<usize> for Json {
    fn from(value: usize) -> Self {
        Json::Int(value as i64)
    }
}

impl From<u32> for Json {
    fn from(value: u32) -> Self {
        Json::Int(i64::from(value))
    }
}

impl From<&str> for Json {
    fn from(value: &str) -> Self {
        Json::Str(value.to_string())
    }
}

impl From<String> for Json {
    fn from(value: String) -> Self {
        Json::Str(value)
    }
}

impl From<&String> for Json {
    fn from(value: &String) -> Self {
        Json::Str(value.clone())
    }
}

impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(value: Option<T>) -> Self {
        value.map_or(Json::Null, Into::into)
    }
}

impl<T: Into<Json>> From<Vec<T>> for Json {
    fn from(value: Vec<T>) -> Self {
        Json::Array(value.into_iter().map(Into::into).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_are_escaped_as_python_writes_them() {
        assert_eq!(
            Json::from("a\"b\\c\nd\u{1}é").compact(),
            "\"a\\\"b\\\\c\\nd\\u0001é\""
        );
    }

    #[test]
    fn objects_keep_their_order_and_arrays_go_one_element_a_line() {
        let value = Json::object()
            .with("b", 1i64)
            .with("a", vec![Json::from(true), Json::Null])
            .with_some("c", "");
        assert_eq!(value.compact(), "{\"b\":1,\"a\":[true,null]}");
        assert_eq!(
            value.lines(),
            "{\n \"b\": 1,\n \"a\": [\n  true,\n  null\n ]\n}\n"
        );
    }
}
