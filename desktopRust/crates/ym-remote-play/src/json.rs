//! The JVM app's lenient JSON readers (`projectcommon.json`): a number field also reads from a string holding
//! one, a string field only from a string.

use serde_json::{Map, Value};

pub type JsonObject = Map<String, Value>;

fn content(value: &Value) -> Option<std::borrow::Cow<'_, str>> {
    match value {
        Value::String(text) => Some(std::borrow::Cow::Borrowed(text)),
        Value::Number(number) => Some(std::borrow::Cow::Owned(number.to_string())),
        Value::Bool(flag) => Some(std::borrow::Cow::Owned(flag.to_string())),
        _ => None,
    }
}

pub fn string_of(value: &Value) -> Option<&str> {
    value.as_str()
}

pub fn long_of(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        _ => content(value)?.parse().ok(),
    }
}

pub fn string(json: &JsonObject, key: &str) -> Option<String> {
    json.get(key).and_then(string_of).map(str::to_owned)
}

pub fn long(json: &JsonObject, key: &str) -> Option<i64> {
    json.get(key).and_then(long_of)
}

pub fn int(json: &JsonObject, key: &str) -> Option<i32> {
    match json.get(key)? {
        Value::Number(number) => number.as_i64().and_then(|value| i32::try_from(value).ok()),
        value => content(value)?.parse().ok(),
    }
}

pub fn double_of(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        _ => content(value)?.parse().ok(),
    }
}

pub fn double(json: &JsonObject, key: &str) -> Option<f64> {
    json.get(key).and_then(double_of)
}

pub fn boolean(json: &JsonObject, key: &str) -> Option<bool> {
    let text = content(json.get(key)?)?;
    if text.eq_ignore_ascii_case("true") {
        Some(true)
    } else if text.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

pub fn object<'a>(json: &'a JsonObject, key: &str) -> Option<&'a JsonObject> {
    json.get(key)?.as_object()
}

pub fn array<'a>(json: &'a JsonObject, key: &str) -> Option<&'a Vec<Value>> {
    json.get(key)?.as_array()
}

pub fn objects<'a>(json: &'a JsonObject, key: &str) -> impl Iterator<Item = &'a JsonObject> {
    array(json, key).into_iter().flatten().filter_map(Value::as_object)
}

/// The longs of array `key`; `None` when it is absent or any of it is not a long.
pub fn longs(json: &JsonObject, key: &str) -> Option<Vec<i64>> {
    array(json, key)?.iter().map(long_of).collect()
}

pub fn is_absent(json: &JsonObject, key: &str) -> bool {
    matches!(json.get(key), None | Some(Value::Null))
}

/// okio's `decodeBase64`: either alphabet, padded or not, white space skipped; `None` when it is not base64.
pub fn decode_base64(text: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
    const LENIENT: GeneralPurpose = GeneralPurpose::new(
        &base64::alphabet::URL_SAFE,
        GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::RequireNone)
            .with_decode_allow_trailing_bits(true),
    );
    let mut cleaned: String = text
        .chars()
        .filter(|char| !matches!(char, ' ' | '\n' | '\r' | '\t'))
        .map(|char| match char {
            '+' => '-',
            '/' => '_',
            other => other,
        })
        .collect();
    while cleaned.ends_with('=') {
        cleaned.pop();
    }
    LENIENT.decode(cleaned).ok()
}

/// Base64url without padding, as every record and hello carries its bytes.
pub fn encode_base64_url(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}
