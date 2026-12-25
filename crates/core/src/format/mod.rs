use url::Url;

use crate::model::{KeyValueRow, ResponseBodyData};

/// Normalize a user-entered URL string by prepending `http://` if no scheme is present.
pub fn normalize_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    }
}

/// Extract query parameters from a URL string into `KeyValueRow` items.
/// Preserves existing disabled rows that are not present in the URL query string.
pub fn parse_query_params(raw_url: &str) -> Vec<KeyValueRow> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let normalized = normalize_url(trimmed);
    let Ok(parsed) = Url::parse(&normalized) else {
        return parse_query_fallback(trimmed);
    };

    parsed
        .query_pairs()
        .map(|(k, v)| KeyValueRow::new(k.into_owned(), v.into_owned()))
        .collect()
}

fn parse_query_fallback(raw: &str) -> Vec<KeyValueRow> {
    let Some((_, rest)) = raw.split_once('?') else {
        return Vec::new();
    };
    let query = rest.split('#').next().unwrap_or(rest);
    url::form_urlencoded::parse(query.as_bytes())
        .map(|(k, v)| KeyValueRow::new(k.into_owned(), v.into_owned()))
        .collect()
}

/// Rebuild a URL string using only enabled, non-empty-key query parameters.
/// Preserves the user's scheme (or lack of scheme) and any `#fragment`.
pub fn apply_query_params(raw_url: &str, params: &[KeyValueRow]) -> String {
    let trimmed = raw_url.trim();
    let active_pairs: Vec<(&str, &str)> = params
        .iter()
        .filter(|row| row.enabled && !row.key.is_empty())
        .map(|row| (row.key.as_str(), row.value.as_str()))
        .collect();

    if trimmed.is_empty() {
        if active_pairs.is_empty() {
            return String::new();
        }
        let encoded = encode_query_pairs(&active_pairs);
        return format!("?{encoded}");
    }

    let (before_fragment, fragment) = match trimmed.split_once('#') {
        Some((before, frag)) => (before, Some(frag)),
        None => (trimmed, None),
    };

    let base = before_fragment
        .split_once('?')
        .map(|(prefix, _)| prefix)
        .unwrap_or(before_fragment);

    let mut out = String::from(base);
    if !active_pairs.is_empty() {
        out.push('?');
        out.push_str(&encode_query_pairs(&active_pairs));
    }
    if let Some(frag) = fragment {
        out.push('#');
        out.push_str(frag);
    }
    out
}

fn encode_query_pairs(pairs: &[(&str, &str)]) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (key, value) in pairs {
        serializer.append_pair(key, value);
    }
    serializer.finish()
}

/// Pretty-print a JSON string with 2-space indentation.
pub fn prettify_json(raw: &str) -> Result<String, serde_json::Error> {
    let value: serde_json::Value = serde_json::from_str(raw)?;
    serde_json::to_string_pretty(&value)
}

/// Determine the syntax-highlighting language from `Content-Type` header and body content.
pub fn detect_body_language(content_type: Option<&str>, body_text: &str) -> &'static str {
    if let Some(ct) = content_type {
        let lower = ct.to_ascii_lowercase();
        if lower.contains("json") {
            return "json";
        }
        if lower.contains("html") {
            return "html";
        }
        if lower.contains("xml") || lower.contains("svg") {
            return "xml";
        }
        if lower.contains("javascript") {
            return "javascript";
        }
        if lower.contains("css") {
            return "css";
        }
    }

    let trimmed = body_text.trim_start();
    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && serde_json::from_str::<serde_json::Value>(trimmed).is_ok()
    {
        return "json";
    }
    if trimmed.starts_with("<!DOCTYPE html") || trimmed.starts_with("<html") {
        return "html";
    }
    if trimmed.starts_with("<?xml") || trimmed.starts_with('<') {
        return "xml";
    }
    "plaintext"
}

/// Classify raw response bytes as text (with optional pretty-printed JSON) or binary.
pub fn decode_response_body(bytes: &[u8], content_type: Option<&str>) -> ResponseBodyData {
    let is_explicit_binary = content_type.is_some_and(|ct| {
        let lower = ct.to_ascii_lowercase();
        lower.starts_with("image/")
            || lower.starts_with("audio/")
            || lower.starts_with("video/")
            || lower.starts_with("font/")
            || lower.contains("octet-stream")
            || lower.contains("pdf")
            || lower.contains("zip")
            || lower.contains("wasm")
    });

    if !is_explicit_binary && let Ok(raw) = std::str::from_utf8(bytes) {
        let language = detect_body_language(content_type, raw);
        let pretty = if language == "json" {
            prettify_json(raw).ok()
        } else {
            None
        };
        return ResponseBodyData::Text {
            raw: raw.to_string(),
            pretty,
            language: language.to_string(),
        };
    }

    let preview_len = bytes.len().min(256);
    let mut hex_lines = Vec::new();
    for (idx, chunk) in bytes[..preview_len].chunks(16).enumerate() {
        let hex: String = chunk
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join(" ");
        let ascii: String = chunk
            .iter()
            .map(|&b| {
                if b.is_ascii_graphic() || b == b' ' {
                    b as char
                } else {
                    '.'
                }
            })
            .collect();
        hex_lines.push(format!("{:04x}  {:<47}  {}", idx * 16, hex, ascii));
    }

    ResponseBodyData::Binary {
        byte_len: bytes.len(),
        content_type: content_type
            .unwrap_or("application/octet-stream")
            .to_string(),
        preview_hex: hex_lines.join("\n"),
        bytes: bytes.to_vec(),
    }
}

/// Format a byte count into a compact human-readable label (e.g. `842 B`, `14.2 KB`).
pub fn format_bytes(bytes: usize) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;

    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.2} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

/// Format an elapsed duration in milliseconds into a compact label (e.g. `42 ms`, `1.24 s`).
pub fn format_duration(elapsed_ms: u128) -> String {
    if elapsed_ms < 1000 {
        format!("{elapsed_ms} ms")
    } else {
        format!("{:.2} s", elapsed_ms as f64 / 1000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_url_adds_scheme_when_missing() {
        assert_eq!(
            normalize_url("localhost:8080/api"),
            "http://localhost:8080/api"
        );
        assert_eq!(
            normalize_url("https://api.example.com/v1"),
            "https://api.example.com/v1"
        );
        assert_eq!(normalize_url("   "), "");
    }

    #[test]
    fn test_parse_and_apply_query_params_roundtrip() {
        let rows = parse_query_params("https://api.example.com/users?page=2&tag=rust&tag=gpui#top");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].key, "page");
        assert_eq!(rows[0].value, "2");
        assert_eq!(rows[1].key, "tag");
        assert_eq!(rows[1].value, "rust");
        assert_eq!(rows[2].key, "tag");
        assert_eq!(rows[2].value, "gpui");

        let mut modified = rows;
        modified[1].enabled = false;
        let updated = apply_query_params(
            "https://api.example.com/users?page=2&tag=rust&tag=gpui#top",
            &modified,
        );
        assert_eq!(updated, "https://api.example.com/users?page=2&tag=gpui#top");
    }

    #[test]
    fn test_apply_query_params_removes_question_mark_when_empty() {
        let updated = apply_query_params("https://example.com/items?a=1", &[]);
        assert_eq!(updated, "https://example.com/items");
    }

    #[test]
    fn test_prettify_json_and_language_detection() {
        let pretty = prettify_json(r#"{"a":1,"b":[true,null]}"#).unwrap();
        assert!(pretty.contains("\n  \"a\": 1,"));
        assert_eq!(
            detect_body_language(Some("application/json; charset=utf-8"), "{}"),
            "json"
        );
        assert_eq!(detect_body_language(None, r#"{"hello":"world"}"#), "json");
        assert_eq!(
            detect_body_language(Some("text/html"), "<html></html>"),
            "html"
        );
        assert_eq!(detect_body_language(None, "plain text"), "plaintext");
    }

    #[test]
    fn test_decode_response_body_binary_vs_text() {
        let json_body = decode_response_body(br#"{"ok":true}"#, Some("application/json"));
        match json_body {
            ResponseBodyData::Text {
                pretty, language, ..
            } => {
                assert_eq!(language, "json");
                assert!(pretty.unwrap().contains("\"ok\": true"));
            }
            _ => panic!("expected text response"),
        }

        let bin_body = decode_response_body(&[0x89, 0x50, 0x4e, 0x47, 0xff], Some("image/png"));
        assert!(bin_body.is_binary());
        assert!(bin_body.as_text(true).contains("89 50 4e 47 ff"));
    }

    #[test]
    fn test_format_bytes_and_duration() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_bytes(3 * 1024 * 1024), "3.00 MB");
        assert_eq!(format_duration(42), "42 ms");
        assert_eq!(format_duration(1520), "1.52 s");
    }
}
