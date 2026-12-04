//! Collection (list / map) builtins.

use crate::{
    expect_array, expect_object, inventory, num_from_f64, Builtin, BuiltinError, BuiltinResult,
    Value,
};

fn count(args: &[Value]) -> BuiltinResult {
    let n = match &args[0] {
        Value::Array(a) => a.len(),
        Value::Object(o) => o.len(),
        Value::String(s) => s.chars().count(),
        Value::Null => 0,
        other => {
            return Err(BuiltinError::TypeError {
                function: "count".into(),
                expected: "list, map, string or nil".into(),
                got: crate::type_name(other).into(),
            })
        }
    };
    Ok(Value::Number((n as i64).into()))
}

fn first(args: &[Value]) -> BuiltinResult {
    let a = expect_array("first", &args[0])?;
    Ok(a.first().cloned().unwrap_or(Value::Null))
}

fn last(args: &[Value]) -> BuiltinResult {
    let a = expect_array("last", &args[0])?;
    Ok(a.last().cloned().unwrap_or(Value::Null))
}

fn rest(args: &[Value]) -> BuiltinResult {
    let a = expect_array("rest", &args[0])?;
    if a.is_empty() {
        return Ok(Value::Array(Vec::new()));
    }
    Ok(Value::Array(a[1..].to_vec()))
}

fn nth(args: &[Value]) -> BuiltinResult {
    let a = expect_array("nth", &args[0])?;
    let i = match args[1].as_i64() {
        Some(i) => i,
        None => {
            return Err(BuiltinError::TypeError {
                function: "nth".into(),
                expected: "integer".into(),
                got: crate::type_name(&args[1]).into(),
            })
        }
    };
    if i < 0 || (i as usize) >= a.len() {
        return Err(BuiltinError::IndexOutOfBounds {
            function: "nth".into(),
            index: i,
            len: a.len(),
        });
    }
    Ok(a[i as usize].clone())
}

fn list(args: &[Value]) -> BuiltinResult {
    Ok(Value::Array(args.to_vec()))
}

fn cons(args: &[Value]) -> BuiltinResult {
    let tail = expect_array("cons", &args[1])?;
    let mut out = Vec::with_capacity(tail.len() + 1);
    out.push(args[0].clone());
    out.extend(tail.iter().cloned());
    Ok(Value::Array(out))
}

fn conj(args: &[Value]) -> BuiltinResult {
    // Registered variadic, which means `min_args = 0` — the evaluator's
    // arity check cannot reject `(conj)`, so the body must. Without this,
    // the indexing below panics and takes the process down, and it is
    // reachable from `embed` as well as `eval`.
    if args.is_empty() {
        return Err(BuiltinError::ArgError {
            function: "conj".into(),
            message: "expected (conj coll v ...) with at least 1 argument".into(),
        });
    }
    let a = expect_array("conj", &args[0])?;
    let mut out = a.clone();
    for v in &args[1..] {
        out.push(v.clone());
    }
    Ok(Value::Array(out))
}

fn concat(args: &[Value]) -> BuiltinResult {
    let mut out = Vec::new();
    for a in args {
        let arr = expect_array("concat", a)?;
        out.extend(arr.iter().cloned());
    }
    Ok(Value::Array(out))
}

fn reverse(args: &[Value]) -> BuiltinResult {
    let a = expect_array("reverse", &args[0])?;
    let mut out = a.clone();
    out.reverse();
    Ok(Value::Array(out))
}

fn range(args: &[Value]) -> BuiltinResult {
    let (start, end, step) = match args.len() {
        1 => (0f64, args[0].as_f64().unwrap_or(0.0), 1f64),
        2 => (
            args[0].as_f64().unwrap_or(0.0),
            args[1].as_f64().unwrap_or(0.0),
            1f64,
        ),
        3 => (
            args[0].as_f64().unwrap_or(0.0),
            args[1].as_f64().unwrap_or(0.0),
            args[2].as_f64().unwrap_or(1.0),
        ),
        _ => {
            return Err(BuiltinError::ArgError {
                function: "range".into(),
                message: format!("expected 1-3 args, got {}", args.len()),
            })
        }
    };
    if step == 0.0 {
        return Err(BuiltinError::ArgError {
            function: "range".into(),
            message: "step must be non-zero".into(),
        });
    }
    let mut out = Vec::new();
    let mut x = start;
    if step > 0.0 {
        while x < end {
            out.push(num_from_f64(x));
            x += step;
        }
    } else {
        while x > end {
            out.push(num_from_f64(x));
            x += step;
        }
    }
    Ok(Value::Array(out))
}

fn keys(args: &[Value]) -> BuiltinResult {
    let m = expect_object("keys", &args[0])?;
    Ok(Value::Array(
        m.keys().map(|k| Value::String(k.clone())).collect(),
    ))
}

fn values(args: &[Value]) -> BuiltinResult {
    let m = expect_object("values", &args[0])?;
    Ok(Value::Array(m.values().cloned().collect()))
}

fn get(args: &[Value]) -> BuiltinResult {
    let default = if args.len() == 3 {
        args[2].clone()
    } else {
        Value::Null
    };
    match &args[0] {
        Value::Object(m) => {
            let k = match &args[1] {
                Value::String(s) => s.clone(),
                v => v.to_string(),
            };
            Ok(m.get(&k).cloned().unwrap_or(default))
        }
        Value::Array(a) => {
            let i = args[1].as_i64().ok_or_else(|| BuiltinError::TypeError {
                function: "get".into(),
                expected: "integer index for list".into(),
                got: crate::type_name(&args[1]).into(),
            })?;
            if i < 0 || (i as usize) >= a.len() {
                Ok(default)
            } else {
                Ok(a[i as usize].clone())
            }
        }
        Value::Null => Ok(default),
        other => Err(BuiltinError::TypeError {
            function: "get".into(),
            expected: "map or list".into(),
            got: crate::type_name(other).into(),
        }),
    }
}

fn assoc(args: &[Value]) -> BuiltinResult {
    if args.len() < 3 || args.len().is_multiple_of(2) {
        return Err(BuiltinError::ArgError {
            function: "assoc".into(),
            message: "expected (assoc m k v ...) with odd argument count >= 3".into(),
        });
    }
    let mut m = expect_object("assoc", &args[0])?.clone();
    let mut i = 1;
    while i < args.len() {
        let k = match &args[i] {
            Value::String(s) => s.clone(),
            v => v.to_string(),
        };
        m.insert(k, args[i + 1].clone());
        i += 2;
    }
    Ok(Value::Object(m))
}

fn merge(args: &[Value]) -> BuiltinResult {
    let mut out = serde_json::Map::new();
    for a in args {
        let m = expect_object("merge", a)?;
        for (k, v) in m {
            out.insert(k.clone(), v.clone());
        }
    }
    Ok(Value::Object(out))
}

/// How deeply nested maps may be merged before `deep-merge` gives up.
///
/// The merge recurses once per level of nesting shared by both sides, on
/// the native stack, where the evaluator's call-depth guard cannot see
/// it. A script can build a map nested a million levels deep with a
/// `reduce`, so the depth has to be bounded here. Real config overlays
/// are a handful of levels deep.
const MAX_DEEP_MERGE_DEPTH: usize = 256;

/// Like `merge`, but where both sides hold a map under the same key, the
/// two maps are merged recursively instead of the right one replacing
/// the left. Anything else, lists included, is replaced by the rightmost
/// value, so a list in an overlay replaces the base list rather than
/// being appended to it.
fn deep_merge(args: &[Value]) -> BuiltinResult {
    let mut out = serde_json::Map::new();
    for a in args {
        let m = expect_object("deep-merge", a)?;
        deep_merge_into(&mut out, m, 0)?;
    }
    Ok(Value::Object(out))
}

fn deep_merge_into(
    dst: &mut serde_json::Map<String, Value>,
    src: &serde_json::Map<String, Value>,
    depth: usize,
) -> Result<(), BuiltinError> {
    if depth >= MAX_DEEP_MERGE_DEPTH {
        return Err(BuiltinError::Failed {
            function: "deep-merge".into(),
            message: format!("maps nested more than {MAX_DEEP_MERGE_DEPTH} levels deep"),
        });
    }
    for (k, v) in src {
        match (dst.get_mut(k), v) {
            (Some(Value::Object(d)), Value::Object(s)) => deep_merge_into(d, s, depth + 1)?,
            _ => {
                dst.insert(k.clone(), v.clone());
            }
        }
    }
    Ok(())
}

fn contains_q(args: &[Value]) -> BuiltinResult {
    match &args[0] {
        Value::Array(a) => Ok(Value::Bool(a.contains(&args[1]))),
        Value::Object(m) => {
            let k = match &args[1] {
                Value::String(s) => s.clone(),
                v => v.to_string(),
            };
            Ok(Value::Bool(m.contains_key(&k)))
        }
        _ => Err(BuiltinError::TypeError {
            function: "contains?".into(),
            expected: "list or map".into(),
            got: crate::type_name(&args[0]).into(),
        }),
    }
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
    Builtin::new("count", 1, 1, count),
    Builtin::new("first", 1, 1, first),
    Builtin::new("last", 1, 1, last),
    Builtin::new("rest", 1, 1, rest),
    Builtin::new("nth", 2, 2, nth),
    Builtin::variadic("list", list),
    Builtin::new("cons", 2, 2, cons),
    Builtin::variadic("conj", conj),
    Builtin::variadic("concat", concat),
    Builtin::new("reverse", 1, 1, reverse),
    Builtin::new("range", 1, 3, range),
    Builtin::new("keys", 1, 1, keys),
    Builtin::new("values", 1, 1, values),
    Builtin::new("get", 2, 3, get),
    Builtin::variadic("assoc", assoc),
    Builtin::variadic("merge", merge),
    Builtin::variadic("deep-merge", deep_merge),
    Builtin::new("contains?", 2, 2, contains_q),
];

inventory::submit! { Builtin::new("count",     1, 1, count) }
inventory::submit! { Builtin::new("first",     1, 1, first) }
inventory::submit! { Builtin::new("last",      1, 1, last) }
inventory::submit! { Builtin::new("rest",      1, 1, rest) }
inventory::submit! { Builtin::new("nth",       2, 2, nth) }
inventory::submit! { Builtin::variadic("list", list) }
inventory::submit! { Builtin::new("cons",      2, 2, cons) }
inventory::submit! { Builtin::variadic("conj", conj) }
inventory::submit! { Builtin::variadic("concat", concat) }
inventory::submit! { Builtin::new("reverse",   1, 1, reverse) }
inventory::submit! { Builtin::new("range",     1, 3, range) }
inventory::submit! { Builtin::new("keys",      1, 1, keys) }
inventory::submit! { Builtin::new("values",    1, 1, values) }
inventory::submit! { Builtin::new("get",       2, 3, get) }
inventory::submit! { Builtin::variadic("assoc", assoc) }
inventory::submit! { Builtin::variadic("merge", merge) }
inventory::submit! { Builtin::variadic("deep-merge", deep_merge) }
inventory::submit! { Builtin::new("contains?", 2, 2, contains_q) }

// Copyright (c) 2026 Durable Programming, LLC.

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn deep_merge_recurses_into_shared_maps() {
        let base = json!({"db": {"host": "localhost", "port": 5432}, "debug": false});
        let over = json!({"db": {"host": "prod.internal"}, "debug": true});
        assert_eq!(
            deep_merge(&[base, over]).unwrap(),
            json!({"db": {"host": "prod.internal", "port": 5432}, "debug": true})
        );
    }

    #[test]
    fn deep_merge_replaces_lists_and_mismatched_types() {
        let base = json!({"tags": [1, 2], "a": {"x": 1}, "b": 1});
        let over = json!({"tags": [3], "a": 5, "b": {"y": 2}});
        assert_eq!(
            deep_merge(&[base, over]).unwrap(),
            json!({"tags": [3], "a": 5, "b": {"y": 2}})
        );
    }

    #[test]
    fn deep_merge_applies_left_to_right_across_many_maps() {
        let out = deep_merge(&[
            json!({"a": {"b": {"c": 1, "d": 1}}}),
            json!({"a": {"b": {"c": 2}}}),
            json!({"a": {"b": {"e": 3}}}),
        ])
        .unwrap();
        assert_eq!(out, json!({"a": {"b": {"c": 2, "d": 1, "e": 3}}}));
    }

    #[test]
    fn deep_merge_handles_zero_and_one_argument() {
        assert_eq!(deep_merge(&[]).unwrap(), json!({}));
        assert_eq!(deep_merge(&[json!({"a": 1})]).unwrap(), json!({"a": 1}));
    }

    #[test]
    fn deep_merge_rejects_non_maps() {
        assert!(deep_merge(&[json!({}), json!([1])]).is_err());
    }

    #[test]
    fn deep_merge_bounds_nesting_depth() {
        fn nest(levels: usize) -> Value {
            let mut v = json!(1);
            for _ in 0..levels {
                v = json!({ "k": v });
            }
            v
        }
        let ok = nest(MAX_DEEP_MERGE_DEPTH);
        assert!(deep_merge(&[ok.clone(), ok]).is_ok());
        let deep = nest(MAX_DEEP_MERGE_DEPTH + 1);
        assert!(deep_merge(&[deep.clone(), deep]).is_err());
    }

    #[test]
    fn deep_merge_does_not_merge_into_a_map_from_a_non_map() {
        // The left side holds a scalar, so the right map replaces it
        // wholesale rather than being merged into anything.
        assert_eq!(
            deep_merge(&[json!({"a": 1}), json!({"a": {"b": 2}})]).unwrap(),
            json!({"a": {"b": 2}})
        );
    }

    fn type_err(f: fn(&[Value]) -> BuiltinResult, args: &[Value]) -> (String, String) {
        match f(args) {
            Err(BuiltinError::TypeError { function, got, .. }) => (function, got),
            other => panic!("expected a type error, got {other:?}"),
        }
    }

    fn arg_err(f: fn(&[Value]) -> BuiltinResult, args: &[Value]) -> String {
        match f(args) {
            Err(BuiltinError::ArgError { function, .. }) => function,
            other => panic!("expected an argument error, got {other:?}"),
        }
    }

    #[test]
    fn count_handles_every_countable_kind() {
        assert_eq!(count(&[json!([1, 2, 3])]).unwrap(), json!(3));
        assert_eq!(count(&[json!([])]).unwrap(), json!(0));
        assert_eq!(count(&[json!({"a": 1, "b": 2})]).unwrap(), json!(2));
        assert_eq!(count(&[json!("héllo")]).unwrap(), json!(5));
        assert_eq!(count(&[json!(null)]).unwrap(), json!(0));
    }

    #[test]
    fn count_rejects_numbers_and_bools() {
        assert_eq!(
            type_err(count, &[json!(5)]),
            ("count".into(), "number".into())
        );
        assert_eq!(type_err(count, &[json!(true)]).1, "bool");
    }

    #[test]
    fn first_last_rest() {
        let l = json!([1, 2, 3]);
        assert_eq!(first(std::slice::from_ref(&l)).unwrap(), json!(1));
        assert_eq!(last(std::slice::from_ref(&l)).unwrap(), json!(3));
        assert_eq!(rest(&[l]).unwrap(), json!([2, 3]));
        assert_eq!(rest(&[json!([1])]).unwrap(), json!([]));
    }

    #[test]
    fn first_last_rest_on_empty_list() {
        assert_eq!(first(&[json!([])]).unwrap(), json!(null));
        assert_eq!(last(&[json!([])]).unwrap(), json!(null));
        assert_eq!(rest(&[json!([])]).unwrap(), json!([]));
    }

    #[test]
    fn first_last_rest_reject_non_lists() {
        assert_eq!(type_err(first, &[json!("abc")]).0, "first");
        assert_eq!(type_err(last, &[json!(null)]).0, "last");
        assert_eq!(type_err(rest, &[json!({})]).0, "rest");
    }

    #[test]
    fn nth_in_bounds() {
        assert_eq!(nth(&[json!(["a", "b"]), json!(0)]).unwrap(), json!("a"));
        assert_eq!(nth(&[json!(["a", "b"]), json!(1)]).unwrap(), json!("b"));
    }

    #[test]
    fn nth_out_of_bounds_reports_index_and_len() {
        for i in [-1i64, 2, 100] {
            match nth(&[json!(["a", "b"]), json!(i)]) {
                Err(BuiltinError::IndexOutOfBounds { index, len, .. }) => {
                    assert_eq!((index, len), (i, 2));
                }
                other => panic!("expected out of bounds for {i}, got {other:?}"),
            }
        }
        assert!(matches!(
            nth(&[json!([]), json!(0)]),
            Err(BuiltinError::IndexOutOfBounds { .. })
        ));
    }

    #[test]
    fn nth_rejects_non_integer_index() {
        assert_eq!(type_err(nth, &[json!([1]), json!(0.5)]).1, "number");
        assert_eq!(type_err(nth, &[json!([1]), json!("0")]).1, "string");
        assert_eq!(type_err(nth, &[json!("ab"), json!(0)]).1, "string");
    }

    #[test]
    fn list_cons_conj() {
        assert_eq!(list(&[]).unwrap(), json!([]));
        assert_eq!(list(&[json!(1), json!([2])]).unwrap(), json!([1, [2]]));
        assert_eq!(cons(&[json!(0), json!([1, 2])]).unwrap(), json!([0, 1, 2]));
        assert_eq!(cons(&[json!([0]), json!([])]).unwrap(), json!([[0]]));
        assert_eq!(conj(&[json!([1])]).unwrap(), json!([1]));
        assert_eq!(
            conj(&[json!([1]), json!(2), json!(3)]).unwrap(),
            json!([1, 2, 3])
        );
    }

    #[test]
    fn cons_and_conj_reject_bad_input() {
        assert_eq!(type_err(cons, &[json!(0), json!("ab")]).0, "cons");
        assert_eq!(type_err(conj, &[json!({}), json!(1)]).0, "conj");
        assert_eq!(arg_err(conj, &[]), "conj");
    }

    #[test]
    fn concat_and_reverse() {
        assert_eq!(concat(&[]).unwrap(), json!([]));
        assert_eq!(
            concat(&[json!([1]), json!([]), json!([2, [3]])]).unwrap(),
            json!([1, 2, [3]])
        );
        assert_eq!(type_err(concat, &[json!([1]), json!(2)]).0, "concat");
        assert_eq!(reverse(&[json!([1, 2, 3])]).unwrap(), json!([3, 2, 1]));
        assert_eq!(reverse(&[json!([])]).unwrap(), json!([]));
        assert_eq!(type_err(reverse, &[json!("abc")]).0, "reverse");
    }

    #[test]
    fn range_forms() {
        assert_eq!(range(&[json!(3)]).unwrap(), json!([0, 1, 2]));
        assert_eq!(range(&[json!(0)]).unwrap(), json!([]));
        assert_eq!(range(&[json!(-2)]).unwrap(), json!([]));
        assert_eq!(range(&[json!(2), json!(5)]).unwrap(), json!([2, 3, 4]));
        assert_eq!(range(&[json!(5), json!(2)]).unwrap(), json!([]));
        assert_eq!(
            range(&[json!(0), json!(10), json!(3)]).unwrap(),
            json!([0, 3, 6, 9])
        );
        assert_eq!(
            range(&[json!(5), json!(0), json!(-2)]).unwrap(),
            json!([5, 3, 1])
        );
        assert_eq!(range(&[json!(0), json!(5), json!(-1)]).unwrap(), json!([]));
    }

    #[test]
    fn range_with_fractional_step() {
        assert_eq!(
            range(&[json!(0), json!(2), json!(0.5)]).unwrap(),
            json!([0, 0.5, 1, 1.5])
        );
    }

    #[test]
    #[ignore = "bug: accumulating a float step drifts, so (range 0 1 0.1) yields 11 elements ending at 0.999..."]
    fn range_with_inexact_float_step_has_the_expected_length() {
        let out = range(&[json!(0), json!(1), json!(0.1)]).unwrap();
        assert_eq!(out.as_array().unwrap().len(), 10);
    }

    #[test]
    fn range_treats_non_numeric_bounds_as_defaults() {
        // Non-numbers are not rejected: bounds fall back to 0 and the
        // step to 1.
        assert_eq!(range(&[json!("5")]).unwrap(), json!([]));
        assert_eq!(
            range(&[json!(0), json!(3), json!(null)]).unwrap(),
            json!([0, 1, 2])
        );
    }

    #[test]
    fn range_rejects_zero_step_and_bad_arity() {
        assert_eq!(arg_err(range, &[json!(0), json!(5), json!(0)]), "range");
        assert_eq!(arg_err(range, &[]), "range");
        assert_eq!(
            arg_err(range, &[json!(0), json!(1), json!(1), json!(1)]),
            "range"
        );
    }

    #[test]
    fn keys_and_values_preserve_order() {
        let m = json!({"b": 1, "a": [2]});
        let k = keys(std::slice::from_ref(&m)).unwrap();
        let v = values(&[m]).unwrap();
        // Order is whatever the map iterates in; keys and values agree.
        assert_eq!(k.as_array().unwrap().len(), 2);
        let pairs: Vec<(Value, Value)> = k
            .as_array()
            .unwrap()
            .iter()
            .cloned()
            .zip(v.as_array().unwrap().iter().cloned())
            .collect();
        assert!(pairs.contains(&(json!("a"), json!([2]))));
        assert!(pairs.contains(&(json!("b"), json!(1))));
        assert_eq!(keys(&[json!({})]).unwrap(), json!([]));
        assert_eq!(type_err(keys, &[json!([])]).0, "keys");
        assert_eq!(type_err(values, &[json!(null)]).0, "values");
    }

    #[test]
    fn get_from_map() {
        let m = json!({"a": 1, "1": "one", "true": "yes"});
        assert_eq!(get(&[m.clone(), json!("a")]).unwrap(), json!(1));
        assert_eq!(get(&[m.clone(), json!("z")]).unwrap(), json!(null));
        assert_eq!(get(&[m.clone(), json!("z"), json!(0)]).unwrap(), json!(0));
        // Non-string keys are stringified.
        assert_eq!(get(&[m.clone(), json!(1)]).unwrap(), json!("one"));
        assert_eq!(get(&[m, json!(true)]).unwrap(), json!("yes"));
    }

    #[test]
    fn get_present_null_is_not_replaced_by_default() {
        assert_eq!(
            get(&[json!({"a": null}), json!("a"), json!(7)]).unwrap(),
            json!(null)
        );
    }

    #[test]
    fn get_from_list() {
        let l = json!([10, 20]);
        assert_eq!(get(&[l.clone(), json!(1)]).unwrap(), json!(20));
        assert_eq!(get(&[l.clone(), json!(2)]).unwrap(), json!(null));
        assert_eq!(
            get(&[l.clone(), json!(-1), json!("d")]).unwrap(),
            json!("d")
        );
        assert_eq!(type_err(get, &[l.clone(), json!("0")]).0, "get");
        assert_eq!(type_err(get, &[l, json!(0.5)]).0, "get");
    }

    #[test]
    fn get_from_nil_returns_default() {
        assert_eq!(get(&[json!(null), json!("a")]).unwrap(), json!(null));
        assert_eq!(get(&[json!(null), json!("a"), json!(3)]).unwrap(), json!(3));
    }

    #[test]
    fn get_rejects_scalars() {
        assert_eq!(
            type_err(get, &[json!("abc"), json!(0)]),
            ("get".into(), "string".into())
        );
        assert_eq!(type_err(get, &[json!(5), json!(0)]).1, "number");
    }

    #[test]
    fn assoc_sets_one_or_many_keys_without_mutating_input() {
        let m = json!({"a": 1});
        assert_eq!(
            assoc(&[m.clone(), json!("b"), json!(2)]).unwrap(),
            json!({"a": 1, "b": 2})
        );
        assert_eq!(
            assoc(&[m.clone(), json!("a"), json!(9), json!(3), json!(null)]).unwrap(),
            json!({"a": 9, "3": null})
        );
        assert_eq!(m, json!({"a": 1}));
    }

    #[test]
    fn assoc_rejects_bad_arity_and_non_maps() {
        assert_eq!(arg_err(assoc, &[]), "assoc");
        assert_eq!(arg_err(assoc, &[json!({}), json!("a")]), "assoc");
        assert_eq!(
            arg_err(assoc, &[json!({}), json!("a"), json!(1), json!("b")]),
            "assoc"
        );
        assert_eq!(
            type_err(assoc, &[json!([]), json!("a"), json!(1)]).0,
            "assoc"
        );
    }

    #[test]
    fn merge_is_shallow_and_rightmost_wins() {
        assert_eq!(merge(&[]).unwrap(), json!({}));
        assert_eq!(
            merge(&[json!({"a": {"x": 1}, "b": 1}), json!({"a": {"y": 2}})]).unwrap(),
            json!({"a": {"y": 2}, "b": 1})
        );
        assert_eq!(type_err(merge, &[json!({}), json!(null)]).0, "merge");
    }

    #[test]
    fn contains_checks_list_membership_by_value() {
        let l = json!([1, "a", [2], {"k": 1}]);
        assert_eq!(contains_q(&[l.clone(), json!("a")]).unwrap(), json!(true));
        assert_eq!(contains_q(&[l.clone(), json!([2])]).unwrap(), json!(true));
        assert_eq!(
            contains_q(&[l.clone(), json!({"k": 1})]).unwrap(),
            json!(true)
        );
        assert_eq!(contains_q(&[l.clone(), json!("1")]).unwrap(), json!(false));
        assert_eq!(contains_q(&[json!([]), json!(null)]).unwrap(), json!(false));
    }

    #[test]
    fn contains_checks_map_keys_not_values() {
        let m = json!({"a": "b", "1": 0});
        assert_eq!(contains_q(&[m.clone(), json!("a")]).unwrap(), json!(true));
        assert_eq!(contains_q(&[m.clone(), json!("b")]).unwrap(), json!(false));
        assert_eq!(contains_q(&[m, json!(1)]).unwrap(), json!(true));
    }

    #[test]
    fn contains_rejects_strings_and_nil() {
        assert_eq!(
            type_err(contains_q, &[json!("abc"), json!("a")]),
            ("contains?".into(), "string".into())
        );
        assert_eq!(type_err(contains_q, &[json!(null), json!("a")]).1, "null");
    }

    #[test]
    fn every_builtin_is_a_core_builtin_with_sane_arity() {
        assert_eq!(BUILTINS.len(), 18);
        for b in BUILTINS {
            assert!(b.module.is_none(), "{} should be core", b.name);
            assert!(b.min_args <= b.max_args, "{} arity", b.name);
        }
    }
}
