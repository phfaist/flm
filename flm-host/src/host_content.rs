//! The content of a file as the host services write it in their data: `{ "text": text }` for
//! UTF-8 text, or `{ "base64": text }` for any bytes, in the standard alphabet with padding.
//! The host services `cache`, `programs` and `download` share this form.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde_json::{Map, Value};

/// Why a content written as data is refused ([`content_bytes`]).
pub(crate) enum ContentShape {
    /// The value is neither `{ text }` nor `{ base64 }`.
    NotAForm,
    /// The text of `{ base64 }` is not base64 in the standard alphabet, with padding.
    InvalidBase64,
}

/// The bytes of the content `content`, written `{ text }` or `{ base64 }` in the standard
/// alphabet with padding. The host services `cache` and `programs` take the content of a
/// blob and of a file in this form.
#[allow(dead_code, reason = "the host service `download`, compiled alone, only writes contents")]
pub(crate) fn content_bytes(content: &Value) -> Result<Vec<u8>, ContentShape> {
    let Some(map) = content.as_object().filter(|map| map.len() == 1) else { return Err(ContentShape::NotAForm) };
    match (map.get("text"), map.get("base64")) {
        (Some(Value::String(text)), None) => Ok(text.clone().into_bytes()),
        (None, Some(Value::String(encoded))) => BASE64.decode(encoded).map_err(|_| ContentShape::InvalidBase64),
        _ => Err(ContentShape::NotAForm),
    }
}

/// The content `bytes` as data: `{ text }` when it is UTF-8, `{ base64 }` otherwise, in the
/// standard alphabet with padding. The host services `cache`, `programs` and `download`
/// answer the content of a blob, of a file and of a downloaded file in this form.
pub(crate) fn content_value(bytes: Vec<u8>) -> Value {
    let mut map = Map::new();
    match String::from_utf8(bytes) {
        Ok(text) => map.insert(String::from("text"), Value::String(text)),
        Err(error) => map.insert(String::from("base64"), Value::String(BASE64.encode(error.as_bytes()))),
    };
    Value::Object(map)
}
