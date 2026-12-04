//! The Trongoscript value type.
//!
//! Trongoscript values are `serde_json::Value` directly, which makes
//! conversion to/from JSON, YAML, and TOML trivial and keeps the public
//! surface small.

pub use serde_json::Value;

/// Render a `Value` as a human-readable string (used by the template mode
/// and string-coercion contexts).
pub fn to_display_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

/// Truthiness rules: `nil` and `false` are falsy; everything else is truthy.
pub fn is_truthy(v: &Value) -> bool {
    !matches!(v, Value::Null | Value::Bool(false))
}

/// Sentinel key used to encode a Trongoscript function value inside the
/// JSON-shaped [`Value`] tree. A function value is a one-key object
/// `{"__trongo_fn__": <handle>}` where `<handle>` indexes into
/// `Context::fns`. Encoding functions this way keeps `Value` compatible
/// with `serde_json::Value` (the public surface of the crate) while
/// allowing first-class closures internally.
pub const FN_TAG: &str = "__trongo_fn__";

/// Build a function-handle [`Value`] for a closure registered at `handle`.
pub fn make_fn_value(handle: usize) -> Value {
    let mut m = serde_json::Map::new();
    m.insert(FN_TAG.to_string(), Value::Number((handle as u64).into()));
    Value::Object(m)
}

/// If `v` is a function-handle value, return the registered handle.
pub fn fn_handle(v: &Value) -> Option<usize> {
    let obj = v.as_object()?;
    if obj.len() != 1 {
        return None;
    }
    obj.get(FN_TAG).and_then(|h| h.as_u64()).map(|h| h as usize)
}

/// True if `v` is a function-handle value.
pub fn is_function(v: &Value) -> bool {
    fn_handle(v).is_some()
}

// `num_from_f64` (f64 -> int-preferring JSON number) lives in
// `trongoscript-stdlib`, the single source of truth shared by all builtins.
pub use trongoscript_stdlib::num_from_f64;

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    #[test]
    fn display_string_of_scalars() {
        assert_eq!(to_display_string(&Value::Null), "");
        assert_eq!(to_display_string(&json!(true)), "true");
        assert_eq!(to_display_string(&json!(false)), "false");
        assert_eq!(to_display_string(&json!(42)), "42");
        assert_eq!(to_display_string(&json!(-1.5)), "-1.5");
        assert_eq!(to_display_string(&json!("plain")), "plain");
    }

    #[test]
    fn display_string_does_not_quote_strings() {
        assert_eq!(to_display_string(&json!("a \"q\"")), "a \"q\"");
    }

    #[test]
    fn display_string_of_collections_is_compact_json() {
        assert_eq!(to_display_string(&json!([1, "a", null])), r#"[1,"a",null]"#);
        assert_eq!(to_display_string(&json!({"k": [true]})), r#"{"k":[true]}"#);
    }

    #[test]
    fn truthiness() {
        assert!(!is_truthy(&Value::Null));
        assert!(!is_truthy(&json!(false)));
        for v in [json!(true), json!(0), json!(""), json!([]), json!({})] {
            assert!(is_truthy(&v), "{:?} should be truthy", v);
        }
    }

    #[test]
    fn fn_value_round_trips_its_handle() {
        for h in [0usize, 1, 7, 1_000_000] {
            let v = make_fn_value(h);
            assert_eq!(fn_handle(&v), Some(h));
            assert!(is_function(&v));
        }
    }

    #[test]
    fn objects_with_extra_keys_are_not_functions() {
        let v = json!({FN_TAG: 1, "other": 2});
        assert_eq!(fn_handle(&v), None);
        assert!(!is_function(&v));
    }

    #[test]
    fn tag_with_a_non_integer_handle_is_not_a_function() {
        assert_eq!(fn_handle(&json!({FN_TAG: "1"})), None);
        assert_eq!(fn_handle(&json!({FN_TAG: -1})), None);
        assert_eq!(fn_handle(&json!({FN_TAG: 1.5})), None);
    }

    #[test]
    fn non_objects_are_not_functions() {
        for v in [
            json!(null),
            json!(3),
            json!("f"),
            json!([FN_TAG]),
            json!({}),
        ] {
            assert!(!is_function(&v), "{:?}", v);
        }
    }
}

// Copyright (c) 2026 Durable Programming, LLC.
