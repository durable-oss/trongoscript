//! Logic / equality / type-predicate builtins.

use crate::{inventory, Builtin, BuiltinResult, Value};

fn eq(args: &[Value]) -> BuiltinResult {
    if args.is_empty() {
        return Ok(Value::Bool(true));
    }
    let first = &args[0];
    Ok(Value::Bool(args.iter().all(|v| v == first)))
}

fn neq(args: &[Value]) -> BuiltinResult {
    Ok(Value::Bool(args[0] != args[1]))
}

fn not(args: &[Value]) -> BuiltinResult {
    Ok(Value::Bool(!truthy(&args[0])))
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        _ => true,
    }
}

fn nil_q(args: &[Value]) -> BuiltinResult {
    Ok(Value::Bool(matches!(&args[0], Value::Null)))
}

fn bool_q(args: &[Value]) -> BuiltinResult {
    Ok(Value::Bool(matches!(&args[0], Value::Bool(_))))
}

fn number_q(args: &[Value]) -> BuiltinResult {
    Ok(Value::Bool(matches!(&args[0], Value::Number(_))))
}

fn string_q(args: &[Value]) -> BuiltinResult {
    Ok(Value::Bool(matches!(&args[0], Value::String(_))))
}

fn list_q(args: &[Value]) -> BuiltinResult {
    Ok(Value::Bool(matches!(&args[0], Value::Array(_))))
}

fn map_q(args: &[Value]) -> BuiltinResult {
    Ok(Value::Bool(matches!(&args[0], Value::Object(_))))
}

fn empty_q(args: &[Value]) -> BuiltinResult {
    let b = match &args[0] {
        Value::Null => true,
        Value::Array(a) => a.is_empty(),
        Value::Object(m) => m.is_empty(),
        Value::String(s) => s.is_empty(),
        _ => false,
    };
    Ok(Value::Bool(b))
}

/// Every builtin this module defines.
///
/// This slice, not the `inventory::submit!` calls below, is what makes
/// the module work on `wasm32-unknown-unknown`: inventory registers
/// through a link section, and nothing in a wasm build references these
/// functions by name, so the linker drops them before the constructors
/// that would have registered them ever run. Naming them in an ordinary
/// `static` keeps them alive and makes registration a plain array walk.
///
/// The `inventory::submit!` calls stay so a host can still add builtins
/// that way on a native target.
pub static BUILTINS: &[Builtin] = &[
    Builtin::variadic("=", eq),
    Builtin::new("not=", 2, 2, neq),
    Builtin::new("not", 1, 1, not),
    Builtin::new("nil?", 1, 1, nil_q),
    Builtin::new("bool?", 1, 1, bool_q),
    Builtin::new("number?", 1, 1, number_q),
    Builtin::new("string?", 1, 1, string_q),
    Builtin::new("list?", 1, 1, list_q),
    Builtin::new("map?", 1, 1, map_q),
    Builtin::new("empty?", 1, 1, empty_q),
];

inventory::submit! { Builtin::variadic("=",       eq) }
inventory::submit! { Builtin::new("not=",         2, 2, neq) }
inventory::submit! { Builtin::new("not",          1, 1, not) }
inventory::submit! { Builtin::new("nil?",         1, 1, nil_q) }
inventory::submit! { Builtin::new("bool?",        1, 1, bool_q) }
inventory::submit! { Builtin::new("number?",      1, 1, number_q) }
inventory::submit! { Builtin::new("string?",      1, 1, string_q) }
inventory::submit! { Builtin::new("list?",        1, 1, list_q) }
inventory::submit! { Builtin::new("map?",         1, 1, map_q) }
inventory::submit! { Builtin::new("empty?",       1, 1, empty_q) }

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    type Func = fn(&[Value]) -> BuiltinResult;

    fn call(f: Func, args: &[Value]) -> bool {
        match f(args).unwrap() {
            Value::Bool(b) => b,
            other => panic!("expected a bool, got {other:?}"),
        }
    }

    /// One value of each JSON type, plus the "empty" variants.
    fn samples() -> Vec<Value> {
        vec![
            json!(null),
            json!(false),
            json!(true),
            json!(0),
            json!(1.5),
            json!(""),
            json!("a"),
            json!([]),
            json!([1]),
            json!({}),
            json!({"a": 1}),
        ]
    }

    #[test]
    fn eq_with_no_or_one_argument_is_true() {
        assert!(call(eq, &[]));
        assert!(call(eq, &[json!(null)]));
    }

    #[test]
    fn eq_compares_every_argument_to_the_first() {
        assert!(call(eq, &[json!(1), json!(1), json!(1)]));
        assert!(!call(eq, &[json!(1), json!(1), json!(2)]));
        assert!(!call(eq, &[json!(1), json!(2), json!(1)]));
    }

    #[test]
    fn eq_is_structural_and_type_strict() {
        assert!(call(
            eq,
            &[
                json!({"a": [1, {"b": null}]}),
                json!({"a": [1, {"b": null}]})
            ]
        ));
        assert!(call(
            eq,
            &[json!({"a": 1, "b": 2}), json!({"b": 2, "a": 1})]
        ));
        assert!(!call(eq, &[json!([1, 2]), json!([2, 1])]));
        assert!(!call(eq, &[json!(1), json!("1")]));
        assert!(!call(eq, &[json!(0), json!(false)]));
        assert!(!call(eq, &[json!(null), json!(false)]));
        assert!(!call(eq, &[json!(""), json!(null)]));
    }

    #[test]
    #[ignore = "bug: = compares serde_json numbers by representation, so an integer never equals the same value written as a float"]
    fn eq_treats_1_and_1_point_0_as_equal() {
        assert!(call(eq, &[json!(1), json!(1.0)]));
    }

    #[test]
    fn neq_is_the_negation_of_eq_on_two_arguments() {
        let s = samples();
        for a in &s {
            for b in &s {
                let pair = [a.clone(), b.clone()];
                assert_eq!(call(neq, &pair), !call(eq, &pair), "{a} vs {b}");
            }
        }
    }

    #[test]
    fn not_uses_nil_and_false_as_the_only_falsy_values() {
        assert!(call(not, &[json!(null)]));
        assert!(call(not, &[json!(false)]));
        for v in [json!(true), json!(0), json!(""), json!([]), json!({})] {
            assert!(!call(not, std::slice::from_ref(&v)), "{v} should be truthy");
        }
    }

    #[test]
    fn each_type_predicate_matches_exactly_one_type() {
        let preds: [(Func, &str); 6] = [
            (nil_q, "null"),
            (bool_q, "bool"),
            (number_q, "number"),
            (string_q, "string"),
            (list_q, "list"),
            (map_q, "map"),
        ];
        for v in samples() {
            let ty = crate::type_name(&v);
            for (pred, name) in preds {
                assert_eq!(
                    call(pred, std::slice::from_ref(&v)),
                    ty == name,
                    "{name}? on {v}"
                );
            }
        }
    }

    #[test]
    fn empty_q_on_containers_strings_and_nil() {
        assert!(call(empty_q, &[json!(null)]));
        assert!(call(empty_q, &[json!("")]));
        assert!(call(empty_q, &[json!([])]));
        assert!(call(empty_q, &[json!({})]));
        assert!(!call(empty_q, &[json!(" ")]));
        assert!(!call(empty_q, &[json!([null])]));
        assert!(!call(empty_q, &[json!({"": null})]));
    }

    #[test]
    fn empty_q_on_scalars_is_false() {
        for v in [json!(0), json!(false), json!(true), json!(-1.5)] {
            assert!(!call(empty_q, std::slice::from_ref(&v)), "{v}");
        }
    }

    #[test]
    fn every_builtin_is_always_available() {
        assert_eq!(BUILTINS.len(), 10);
        assert!(BUILTINS.iter().all(|b| b.module.is_none()));
    }
}

// Copyright (c) 2026 Durable Programming, LLC.
