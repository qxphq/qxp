//! Deterministic CBOR (§0.1).
//!
//! Encoding relies on `ciborium` writing shortest-form heads and definite
//! lengths, and on every struct in this crate declaring its fields in
//! deterministic key order (shorter keys first, then bytewise), with absent
//! optional fields skipped. `is_deterministic` checks that in tests.
//!
//! Decoding rejects input over the caller's bound before parsing, duplicate
//! keys of fields that are read (serde's `duplicate_field`), and trailing bytes.

use crate::{Error, Result};
use serde::{Serialize, de::DeserializeOwned};

pub use ciborium::Value;

pub fn to_vec<T: Serialize + ?Sized>(v: &T) -> Vec<u8> {
    let mut out = Vec::new();
    ciborium::into_writer(v, &mut out).expect("writing to a Vec cannot fail");
    out
}

/// Decodes `bytes` as `T`, rejecting input longer than `max`.
pub fn from_slice<T: DeserializeOwned>(bytes: &[u8], max: usize) -> Result<T> {
    if bytes.len() > max {
        return Err(Error::TooLarge("input"));
    }
    let mut rest = bytes;
    let v = ciborium::de::from_reader(&mut rest).map_err(|e: ciborium::de::Error<std::io::Error>| {
        let msg = e.to_string();
        if msg.contains("duplicate field") { Error::DuplicateKey("map key") } else { Error::Decode(msg) }
    })?;
    if !rest.is_empty() {
        return Err(Error::Decode("trailing bytes".into()));
    }
    Ok(v)
}

/// Converts a decoded `any` value into `T` (duplicate keys still rejected).
pub fn from_value<T: DeserializeOwned>(v: &Value) -> Result<T> {
    v.deserialized().map_err(|e| Error::Decode(e.to_string()))
}

/// Converts `T` into a `Value` that re-encodes to the same bytes.
pub fn to_value<T: Serialize>(v: &T) -> Value {
    Value::serialized(v).expect("qxp types always convert to a CBOR value")
}

/// True if `bytes` is one item in qxp's deterministic form (§0.1). Used to
/// check producers; receivers need not call it.
pub fn is_deterministic(bytes: &[u8]) -> bool {
    let Ok(v) = from_slice::<Value>(bytes, usize::MAX) else { return false };
    fn ok(v: &Value, depth: usize) -> bool {
        match v {
            Value::Integer(i) => i128::from(*i) >= 0,
            Value::Bytes(_) | Value::Text(_) | Value::Bool(_) | Value::Null => true,
            Value::Array(a) => depth < crate::bounds::DEPTH && a.iter().all(|x| ok(x, depth + 1)),
            Value::Map(m) => {
                depth < crate::bounds::DEPTH
                    && m.iter().all(|(k, x)| matches!(k, Value::Text(_)) && ok(x, depth + 1))
                    && m.windows(2).all(|w| to_vec(&w[0].0) < to_vec(&w[1].0))
            }
            _ => false,
        }
    }
    // Re-encoding catches non-shortest heads and indefinite lengths.
    ok(&v, 0) && to_vec(&v) == bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_deterministic_encodings() {
        assert!(!is_deterministic(&[0x18, 0x01]), "non-minimal int");
        assert!(!is_deterministic(&[0x9f, 0x01, 0xff]), "indefinite array");
        assert!(!is_deterministic(&[0xbf, 0x61, b'a', 0x01, 0xff]), "indefinite map");
        // Map keys out of order (b before a).
        assert!(!is_deterministic(&[0xa2, 0x61, b'b', 0x01, 0x61, b'a', 0x01]));
        // Non-text map key.
        assert!(!is_deterministic(&[0xa1, 0x01, 0x01]));
        // Negative integer.
        assert!(!is_deterministic(&[0x20]));
        // A key twice in one map (§0.1); the typed decode rejects it too
        // (tests/vectors.rs).
        assert!(!is_deterministic(&[0xa2, 0x61, b'a', 0x01, 0x61, b'a', 0x02]));
        // A float (half precision 0.0) and a tag: neither is qxp's CBOR.
        assert!(!is_deterministic(&[0xf9, 0x00, 0x00]));
        assert!(!is_deterministic(&[0xc0, 0x61, b'a']));
        // Nested past the depth bound.
        let deep: Vec<u8> = std::iter::repeat_n(0x81, crate::bounds::DEPTH + 1).chain([0x00]).collect();
        assert!(!is_deterministic(&deep));
        assert!(is_deterministic(&to_vec(&("a", 1))));
    }

    #[test]
    fn rejects_trailing_bytes() {
        let mut with_trailer = to_vec(&1u64);
        with_trailer.push(0);
        assert!(matches!(from_slice::<u64>(&with_trailer, usize::MAX), Err(Error::Decode(_))));
    }
}
