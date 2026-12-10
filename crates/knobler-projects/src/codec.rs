//! Internal JSON encoding/decoding helpers over `knobler_proto::json`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use knobler_proto::json::{Object, Value, Wire};

use crate::{Error, Result};

pub(crate) fn parse_object(bytes: &[u8]) -> Result<Object> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Error::Invalid("stored JSON payload is not UTF-8".into()))?;
    let value = Value::parse(text)
        .map_err(|error| Error::Invalid(format!("invalid JSON payload: {error}")))?;
    value
        .as_object()
        .cloned()
        .map_err(|error| Error::Invalid(format!("expected JSON object: {error}")))
}

pub(crate) fn to_json_bytes(object: Object) -> Vec<u8> {
    Value::Object(object).to_json().into_bytes()
}

pub(crate) fn req_str(object: &Object, key: &str) -> Result<String> {
    opt_str(object, key)?
        .ok_or_else(|| Error::Invalid(format!("missing required field '{key}'")))
}

pub(crate) fn opt_str(object: &Object, key: &str) -> Result<Option<String>> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => String::decode(value)
            .map(Some)
            .map_err(|error| Error::Invalid(format!("field '{key}': {error}"))),
    }
}

pub(crate) fn req_bool(object: &Object, key: &str) -> Result<bool> {
    let value = object
        .get(key)
        .ok_or_else(|| Error::Invalid(format!("missing required field '{key}'")))?;
    bool::decode(value).map_err(|error| Error::Invalid(format!("field '{key}': {error}")))
}

pub(crate) fn req_u32(object: &Object, key: &str) -> Result<u32> {
    let raw = req_u64(object, key)?;
    u32::try_from(raw)
        .map_err(|_| Error::Invalid(format!("field '{key}': out of u32 range")))
}

pub(crate) fn opt_u32(object: &Object, key: &str) -> Result<Option<u32>> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let raw = u64::decode(value)
                .map_err(|error| Error::Invalid(format!("field '{key}': {error}")))?;
            u32::try_from(raw)
                .map(Some)
                .map_err(|_| Error::Invalid(format!("field '{key}': out of u32 range")))
        }
    }
}

pub(crate) fn req_u64(object: &Object, key: &str) -> Result<u64> {
    let value = object
        .get(key)
        .ok_or_else(|| Error::Invalid(format!("missing required field '{key}'")))?;
    u64::decode(value).map_err(|error| Error::Invalid(format!("field '{key}': {error}")))
}

pub(crate) fn req_string_vec(object: &Object, key: &str) -> Result<Vec<String>> {
    let value = object
        .get(key)
        .ok_or_else(|| Error::Invalid(format!("missing required field '{key}'")))?;
    Vec::<String>::decode(value)
        .map_err(|error| Error::Invalid(format!("field '{key}': {error}")))
}

pub(crate) fn req_path(object: &Object, key: &str) -> Result<PathBuf> {
    Ok(PathBuf::from(req_str(object, key)?))
}

pub(crate) fn path_to_string(path: &Path) -> Result<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| Error::Invalid(format!("non-UTF-8 path: {}", path.display())))
}

pub(crate) fn encode_path(path: &Path) -> Result<Value> {
    Ok(Value::String(path_to_string(path)?))
}

pub(crate) fn encode_string_vec(values: &[String]) -> Value {
    Value::Array(values.iter().cloned().map(Value::String).collect())
}

pub(crate) fn encode_string_set(values: &BTreeSet<String>) -> Value {
    Value::Array(values.iter().cloned().map(Value::String).collect())
}

pub(crate) fn encode_path_map(map: &BTreeMap<String, PathBuf>) -> Result<Value> {
    let mut object = Object::new();
    for (key, path) in map {
        object.insert(key.clone(), encode_path(path)?);
    }
    Ok(Value::Object(object))
}

pub(crate) fn decode_path_map(object: &Object, key: &str) -> Result<BTreeMap<String, PathBuf>> {
    let value = object
        .get(key)
        .ok_or_else(|| Error::Invalid(format!("missing required field '{key}'")))?;
    let map_obj = value
        .as_object()
        .map_err(|error| Error::Invalid(format!("field '{key}': {error}")))?;
    let mut out = BTreeMap::new();
    for (entry_key, entry_val) in map_obj {
        let s = String::decode(entry_val)
            .map_err(|error| Error::Invalid(format!("field '{key}.{entry_key}': {error}")))?;
        out.insert(entry_key.clone(), PathBuf::from(s));
    }
    Ok(out)
}

pub(crate) fn encode_string_map(map: &BTreeMap<String, String>) -> Value {
    let mut object = Object::new();
    for (key, value) in map {
        object.insert(key.clone(), Value::String(value.clone()));
    }
    Value::Object(object)
}

pub(crate) fn decode_string_map(object: &Object, key: &str) -> Result<BTreeMap<String, String>> {
    let value = object
        .get(key)
        .ok_or_else(|| Error::Invalid(format!("missing required field '{key}'")))?;
    let map_obj = value
        .as_object()
        .map_err(|error| Error::Invalid(format!("field '{key}': {error}")))?;
    let mut out = BTreeMap::new();
    for (entry_key, entry_val) in map_obj {
        let s = String::decode(entry_val)
            .map_err(|error| Error::Invalid(format!("field '{key}.{entry_key}': {error}")))?;
        out.insert(entry_key.clone(), s);
    }
    Ok(out)
}
