//! Dynamic typed CRDT values and lossless conversions for FerroUI signals and grid cells.

use crate::error::{CrdtError, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Portable, deterministic value stored inside CRDT registers, maps, lists, table cells,
/// tree node fields, and presence metadata.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(tag = "t", content = "v")]
pub enum CrdtValue {
    #[default]
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    Bytes(Vec<u8>),
    List(Vec<CrdtValue>),
    Map(BTreeMap<String, CrdtValue>),
}

impl PartialEq for CrdtValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Int(a), Self::Int(b)) => a == b,
            // Compare finite floats canonically (treating -0.0 == 0.0) and non-finite by bits.
            (Self::Float(a), Self::Float(b)) => {
                if *a == 0.0 && *b == 0.0 {
                    true
                } else {
                    a.to_bits() == b.to_bits()
                }
            }
            (Self::String(a), Self::String(b)) => a == b,
            (Self::Bytes(a), Self::Bytes(b)) => a == b,
            (Self::List(a), Self::List(b)) => a == b,
            (Self::Map(a), Self::Map(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for CrdtValue {}

impl CrdtValue {
    /// Validates that any nested floating-point numbers are finite and nesting depth is bounded
    /// (rejecting NaN/Inf and deeply nested DoS payloads on the wire).
    pub fn validate(&self) -> Result<()> {
        self.validate_depth(0)
    }

    fn validate_depth(&self, depth: usize) -> Result<()> {
        if depth > crate::error::MAX_VALUE_DEPTH {
            return Err(CrdtError::LimitExceeded(format!(
                "CRDT value nesting exceeds maximum depth of {}",
                crate::error::MAX_VALUE_DEPTH
            )));
        }
        match self {
            Self::Float(v) if !v.is_finite() => Err(CrdtError::InvalidValue(
                "CRDT float values must be finite".into(),
            )),
            Self::List(items) => {
                for item in items {
                    item.validate_depth(depth + 1)?;
                }
                Ok(())
            }
            Self::Map(entries) => {
                for (k, v) in entries {
                    crate::error::validate_key(k, "map value key")?;
                    v.validate_depth(depth + 1)?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Returns `true` if the value is `Null`.
    #[inline]
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    /// Extracts a `bool` if this value is `CrdtValue::Bool`.
    #[inline]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(v) => Some(*v),
            _ => None,
        }
    }

    /// Extracts an `i64` if this value is `CrdtValue::Int`.
    #[inline]
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(v) => Some(*v),
            _ => None,
        }
    }

    /// Extracts an `f64` from either `CrdtValue::Float` or `CrdtValue::Int`.
    #[inline]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Float(v) => Some(*v),
            Self::Int(v) => Some(*v as f64),
            _ => None,
        }
    }

    /// Extracts a `&str` if this value is `CrdtValue::String`.
    #[inline]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    /// Extracts a byte slice if this value is `CrdtValue::Bytes`.
    #[inline]
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Bytes(b) => Some(b.as_slice()),
            _ => None,
        }
    }

    /// Formats the value into a human-readable string suitable for grid text cells.
    pub fn to_display_string(&self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Bool(b) => b.to_string(),
            Self::Int(n) => n.to_string(),
            Self::Float(f) => {
                if f.fract() == 0.0 && f.abs() < 1e15 {
                    format!("{f:.1}")
                } else {
                    format!("{f}")
                }
            }
            Self::String(s) => s.clone(),
            Self::Bytes(b) => format!("<{} bytes>", b.len()),
            Self::List(items) => format!("[{} items]", items.len()),
            Self::Map(map) => format!("{{{} keys}}", map.len()),
        }
    }

    /// Serializes any `Serialize` Rust value into a `CrdtValue` via JSON intermediate form.
    pub fn from_serde<T: Serialize>(value: &T) -> Result<Self> {
        let json = serde_json::to_value(value).map_err(|e| CrdtError::Codec(e.to_string()))?;
        Self::from_json_value(json)
    }

    /// Deserializes any `DeserializeOwned` Rust value from a `CrdtValue`.
    pub fn to_serde<T: DeserializeOwned>(&self) -> Result<T> {
        let json = self.to_json_value();
        serde_json::from_value(json).map_err(|e| CrdtError::Codec(e.to_string()))
    }

    fn from_json_value(value: serde_json::Value) -> Result<Self> {
        Self::from_json_value_depth(value, 0)
    }

    fn from_json_value_depth(value: serde_json::Value, depth: usize) -> Result<Self> {
        if depth > crate::error::MAX_VALUE_DEPTH {
            return Err(CrdtError::LimitExceeded(format!(
                "JSON CRDT value nesting exceeds maximum depth of {}",
                crate::error::MAX_VALUE_DEPTH
            )));
        }
        match value {
            serde_json::Value::Null => Ok(Self::Null),
            serde_json::Value::Bool(b) => Ok(Self::Bool(b)),
            serde_json::Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Ok(Self::Int(i))
                } else if let Some(f) = n.as_f64() {
                    if !f.is_finite() {
                        return Err(CrdtError::InvalidValue("non-finite JSON number".into()));
                    }
                    Ok(Self::Float(f))
                } else {
                    Err(CrdtError::InvalidValue("unsupported JSON number".into()))
                }
            }
            serde_json::Value::String(s) => Ok(Self::String(s)),
            serde_json::Value::Array(arr) => arr
                .into_iter()
                .map(|item| Self::from_json_value_depth(item, depth + 1))
                .collect::<Result<Vec<_>>>()
                .map(Self::List),
            serde_json::Value::Object(obj) => {
                let mut map = BTreeMap::new();
                for (k, v) in obj {
                    crate::error::validate_key(&k, "JSON map key")?;
                    map.insert(k, Self::from_json_value_depth(v, depth + 1)?);
                }
                Ok(Self::Map(map))
            }
        }
    }

    fn to_json_value(&self) -> serde_json::Value {
        match self {
            Self::Null => serde_json::Value::Null,
            Self::Bool(b) => serde_json::Value::Bool(*b),
            Self::Int(i) => serde_json::Value::Number((*i).into()),
            Self::Float(f) => serde_json::Number::from_f64(*f)
                .map_or(serde_json::Value::Null, serde_json::Value::Number),
            Self::String(s) => serde_json::Value::String(s.clone()),
            Self::Bytes(b) => serde_json::Value::Array(
                b.iter()
                    .map(|byte| serde_json::Value::Number((*byte).into()))
                    .collect(),
            ),
            Self::List(items) => {
                serde_json::Value::Array(items.iter().map(Self::to_json_value).collect())
            }
            Self::Map(entries) => {
                let mut obj = serde_json::Map::with_capacity(entries.len());
                for (k, v) in entries {
                    obj.insert(k.clone(), v.to_json_value());
                }
                serde_json::Value::Object(obj)
            }
        }
    }
}

impl fmt::Display for CrdtValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_display_string())
    }
}

/// Converts a typed Rust value into a [`CrdtValue`].
pub trait IntoCrdtValue {
    fn into_crdt_value(self) -> CrdtValue;
}

/// Attempts to decode a typed Rust value from a [`CrdtValue`].
pub trait FromCrdtValue: Sized {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self>;
}

impl IntoCrdtValue for CrdtValue {
    fn into_crdt_value(self) -> CrdtValue {
        self
    }
}
impl FromCrdtValue for CrdtValue {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self> {
        Some(value.clone())
    }
}

impl IntoCrdtValue for bool {
    fn into_crdt_value(self) -> CrdtValue {
        CrdtValue::Bool(self)
    }
}
impl FromCrdtValue for bool {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self> {
        value.as_bool()
    }
}

impl IntoCrdtValue for i32 {
    fn into_crdt_value(self) -> CrdtValue {
        CrdtValue::Int(i64::from(self))
    }
}
impl FromCrdtValue for i32 {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self> {
        value.as_i64().and_then(|v| i32::try_from(v).ok())
    }
}

impl IntoCrdtValue for i64 {
    fn into_crdt_value(self) -> CrdtValue {
        CrdtValue::Int(self)
    }
}
impl FromCrdtValue for i64 {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self> {
        value.as_i64()
    }
}

impl IntoCrdtValue for u32 {
    fn into_crdt_value(self) -> CrdtValue {
        CrdtValue::Int(i64::from(self))
    }
}
impl FromCrdtValue for u32 {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self> {
        value.as_i64().and_then(|v| u32::try_from(v).ok())
    }
}

impl IntoCrdtValue for u64 {
    fn into_crdt_value(self) -> CrdtValue {
        CrdtValue::Int(i64::try_from(self).unwrap_or(i64::MAX))
    }
}
impl FromCrdtValue for u64 {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self> {
        value.as_i64().and_then(|v| u64::try_from(v).ok())
    }
}

impl IntoCrdtValue for usize {
    fn into_crdt_value(self) -> CrdtValue {
        CrdtValue::Int(i64::try_from(self).unwrap_or(i64::MAX))
    }
}
impl FromCrdtValue for usize {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self> {
        value.as_i64().and_then(|v| usize::try_from(v).ok())
    }
}

impl IntoCrdtValue for f32 {
    fn into_crdt_value(self) -> CrdtValue {
        CrdtValue::Float(f64::from(self))
    }
}
impl FromCrdtValue for f32 {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self> {
        value.as_f64().map(|v| v as f32)
    }
}

impl IntoCrdtValue for f64 {
    fn into_crdt_value(self) -> CrdtValue {
        CrdtValue::Float(self)
    }
}
impl FromCrdtValue for f64 {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self> {
        value.as_f64()
    }
}

impl IntoCrdtValue for String {
    fn into_crdt_value(self) -> CrdtValue {
        CrdtValue::String(self)
    }
}
impl FromCrdtValue for String {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self> {
        match value {
            CrdtValue::String(s) => Some(s.clone()),
            _ => None,
        }
    }
}

impl IntoCrdtValue for &str {
    fn into_crdt_value(self) -> CrdtValue {
        CrdtValue::String(self.to_owned())
    }
}

impl<T: IntoCrdtValue> IntoCrdtValue for Option<T> {
    fn into_crdt_value(self) -> CrdtValue {
        match self {
            Some(v) => v.into_crdt_value(),
            None => CrdtValue::Null,
        }
    }
}

impl<T: FromCrdtValue> FromCrdtValue for Option<T> {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self> {
        match value {
            CrdtValue::Null => Some(None),
            other => T::from_crdt_value(other).map(Some),
        }
    }
}

impl<T: IntoCrdtValue> IntoCrdtValue for Vec<T> {
    fn into_crdt_value(self) -> CrdtValue {
        CrdtValue::List(
            self.into_iter()
                .map(IntoCrdtValue::into_crdt_value)
                .collect(),
        )
    }
}

impl<T: FromCrdtValue> FromCrdtValue for Vec<T> {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self> {
        match value {
            CrdtValue::List(items) => items.iter().map(T::from_crdt_value).collect(),
            _ => None,
        }
    }
}

impl<T: IntoCrdtValue> IntoCrdtValue for BTreeMap<String, T> {
    fn into_crdt_value(self) -> CrdtValue {
        CrdtValue::Map(
            self.into_iter()
                .map(|(k, v)| (k, v.into_crdt_value()))
                .collect(),
        )
    }
}

impl<T: FromCrdtValue> FromCrdtValue for BTreeMap<String, T> {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self> {
        match value {
            CrdtValue::Map(entries) => {
                let mut out = BTreeMap::new();
                for (k, v) in entries {
                    out.insert(k.clone(), T::from_crdt_value(v)?);
                }
                Some(out)
            }
            _ => None,
        }
    }
}

/// Wrapper that stores any `Serialize + DeserializeOwned` Rust struct inside a [`CrdtValue`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JsonCrdt<T>(pub T);

impl<T: Serialize> IntoCrdtValue for JsonCrdt<T> {
    fn into_crdt_value(self) -> CrdtValue {
        CrdtValue::from_serde(&self.0).unwrap_or(CrdtValue::Null)
    }
}

impl<T: DeserializeOwned> FromCrdtValue for JsonCrdt<T> {
    fn from_crdt_value(value: &CrdtValue) -> Option<Self> {
        value.to_serde::<T>().ok().map(Self)
    }
}

/// Convenience conversion from common Rust literals into [`CrdtValue`].
impl From<bool> for CrdtValue {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}
impl From<i32> for CrdtValue {
    fn from(v: i32) -> Self {
        Self::Int(i64::from(v))
    }
}
impl From<i64> for CrdtValue {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}
impl From<f32> for CrdtValue {
    fn from(v: f32) -> Self {
        Self::Float(f64::from(v))
    }
}
impl From<f64> for CrdtValue {
    fn from(v: f64) -> Self {
        Self::Float(v)
    }
}
impl From<&str> for CrdtValue {
    fn from(v: &str) -> Self {
        Self::String(v.to_owned())
    }
}
impl From<String> for CrdtValue {
    fn from(v: String) -> Self {
        Self::String(v)
    }
}
impl From<Vec<u8>> for CrdtValue {
    fn from(v: Vec<u8>) -> Self {
        Self::Bytes(v)
    }
}
