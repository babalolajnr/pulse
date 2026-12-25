use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Standard HTTP request methods supported in the request builder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    #[default]
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
}

impl HttpMethod {
    pub const ALL: [HttpMethod; 7] = [
        HttpMethod::Get,
        HttpMethod::Post,
        HttpMethod::Put,
        HttpMethod::Patch,
        HttpMethod::Delete,
        HttpMethod::Head,
        HttpMethod::Options,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
            HttpMethod::Head => "HEAD",
            HttpMethod::Options => "OPTIONS",
        }
    }

    pub fn to_reqwest(self) -> reqwest::Method {
        match self {
            HttpMethod::Get => reqwest::Method::GET,
            HttpMethod::Post => reqwest::Method::POST,
            HttpMethod::Put => reqwest::Method::PUT,
            HttpMethod::Patch => reqwest::Method::PATCH,
            HttpMethod::Delete => reqwest::Method::DELETE,
            HttpMethod::Head => reqwest::Method::HEAD,
            HttpMethod::Options => reqwest::Method::OPTIONS,
        }
    }
}

impl fmt::Display for HttpMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A toggleable key-value entry used for query parameters, headers, and form fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyValueRow {
    pub id: Uuid,
    pub enabled: bool,
    pub key: String,
    pub value: String,
    #[serde(default)]
    pub description: String,
}

impl KeyValueRow {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            enabled: true,
            key: key.into(),
            value: value.into(),
            description: String::new(),
        }
    }

    pub fn empty() -> Self {
        Self::new("", "")
    }

    pub fn is_blank(&self) -> bool {
        self.key.trim().is_empty() && self.value.trim().is_empty()
    }
}

/// Content type hint for raw text request bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RawBodyKind {
    #[default]
    Json,
    Xml,
    Html,
    Text,
}

impl RawBodyKind {
    pub const ALL: [RawBodyKind; 4] = [
        RawBodyKind::Json,
        RawBodyKind::Xml,
        RawBodyKind::Html,
        RawBodyKind::Text,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            RawBodyKind::Json => "JSON",
            RawBodyKind::Xml => "XML",
            RawBodyKind::Html => "HTML",
            RawBodyKind::Text => "Text",
        }
    }

    pub fn content_type(&self) -> &'static str {
        match self {
            RawBodyKind::Json => "application/json",
            RawBodyKind::Xml => "application/xml",
            RawBodyKind::Html => "text/html",
            RawBodyKind::Text => "text/plain",
        }
    }

    pub fn editor_language(&self) -> &'static str {
        match self {
            RawBodyKind::Json => "json",
            RawBodyKind::Xml => "xml",
            RawBodyKind::Html => "html",
            RawBodyKind::Text => "plaintext",
        }
    }
}

/// Body payload mode for an HTTP request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RequestBody {
    #[default]
    None,
    Raw {
        kind: RawBodyKind,
        content: String,
    },
    FormUrlEncoded {
        fields: Vec<KeyValueRow>,
    },
}

impl RequestBody {
    pub fn is_empty(&self) -> bool {
        match self {
            RequestBody::None => true,
            RequestBody::Raw { content, .. } => content.trim().is_empty(),
            RequestBody::FormUrlEncoded { fields } => {
                !fields.iter().any(|r| r.enabled && !r.key.trim().is_empty())
            }
        }
    }

    pub fn default_content_type(&self) -> Option<&'static str> {
        match self {
            RequestBody::None => None,
            RequestBody::Raw { kind, .. } => Some(kind.content_type()),
            RequestBody::FormUrlEncoded { .. } => Some("application/x-www-form-urlencoded"),
        }
    }
}

/// Serializable HTTP request specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpRequestSpec {
    pub id: Uuid,
    pub name: String,
    pub method: HttpMethod,
    pub url: String,
    #[serde(default)]
    pub params: Vec<KeyValueRow>,
    #[serde(default)]
    pub headers: Vec<KeyValueRow>,
    #[serde(default)]
    pub body: RequestBody,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

impl HttpRequestSpec {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            method: HttpMethod::Get,
            url: String::new(),
            params: Vec::new(),
            headers: vec![KeyValueRow::new("Accept", "application/json, */*")],
            body: RequestBody::None,
            timeout_ms: Some(30_000),
        }
    }

    pub fn display_title(&self) -> String {
        let trimmed_name = self.name.trim();
        if !trimmed_name.is_empty() && trimmed_name != "Untitled Request" {
            return trimmed_name.to_string();
        }
        let trimmed_url = self.url.trim();
        if trimmed_url.is_empty() {
            return "Untitled Request".to_string();
        }
        let without_scheme = trimmed_url
            .strip_prefix("https://")
            .or_else(|| trimmed_url.strip_prefix("http://"))
            .unwrap_or(trimmed_url);
        without_scheme.to_string()
    }
}

/// Decoded HTTP response body, distinguishing UTF-8 text from binary payloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResponseBodyData {
    Text {
        raw: String,
        pretty: Option<String>,
        language: String,
    },
    Binary {
        byte_len: usize,
        content_type: String,
        preview_hex: String,
        #[serde(default)]
        bytes: Vec<u8>,
    },
}

impl ResponseBodyData {
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            Self::Text { raw, .. } => raw.as_bytes().to_vec(),
            Self::Binary { bytes, .. } => bytes.clone(),
        }
    }

    pub fn as_text(&self, pretty_mode: bool) -> String {
        match self {
            ResponseBodyData::Text { raw, pretty, .. } => {
                if pretty_mode {
                    pretty.clone().unwrap_or_else(|| raw.clone())
                } else {
                    raw.clone()
                }
            }
            ResponseBodyData::Binary {
                byte_len,
                content_type,
                preview_hex,
                ..
            } => format!(
                "Binary response ({byte_len} bytes, {content_type})\n\nHex preview (first 256 bytes):\n{preview_hex}"
            ),
        }
    }

    pub fn language(&self) -> &str {
        match self {
            ResponseBodyData::Text { language, .. } => language.as_str(),
            ResponseBodyData::Binary { .. } => "plaintext",
        }
    }

    pub fn is_binary(&self) -> bool {
        matches!(self, ResponseBodyData::Binary { .. })
    }
}

/// Complete HTTP response captured from an executed request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpResponseData {
    pub status: u16,
    pub status_text: String,
    pub version: String,
    pub final_url: String,
    pub headers: Vec<(String, String)>,
    /// Original header values, including those which cannot be represented as UTF-8.
    #[serde(default)]
    pub raw_headers: Vec<(String, Vec<u8>)>,
    pub body: ResponseBodyData,
    pub size_bytes: usize,
    pub elapsed_ms: u128,
}

impl HttpResponseData {
    pub fn header_value(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}
