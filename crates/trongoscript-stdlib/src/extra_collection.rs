//! `collections` module — additional list/map operations.
//!
//! Activated by `(use collections)`. Pure data transformations.

use crate::{
    expect_array, expect_number, expect_string, inventory, num_from_f64, type_name, Builtin,
    BuiltinError, BuiltinResult, Value,
};

const MODULE: &str = "collections";

/// Total ordering for `Value`s that allows mixed homogeneous arrays.
/// Returns `None` for cross-type comparisons.
fn value_cmp(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
    use std::cmp::Ordering;
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x
            .as_f64()
            .zip(y.as_f64())
            .and_then(|(f, g)| f.partial_cmp(&g)),
        (Value::String(x), Value::String(y)) => Some(x.cmp(y)),
        (Value::Bool(x), Value::Bool(y)) => Some(x.cmp(y)),
        (Value::Null, Value::Null) => Some(Ordering::Equal),
        _ => None,
    }
}

fn sort(args: &[Value]) -> BuiltinResult {
    let a = expect_array("sort", &args[0])?;
    let mut out = a.clone();
    // Detect cross-type early.
    let mut cmp_err: Option<BuiltinError> = None;
    out.sort_by(|x, y| match value_cmp(x, y) {
        Some(ord) => ord,
        None => {
            if cmp_err.is_none() {
                cmp_err = Some(BuiltinError::Failed {
                    function: "sort".into(),
                    message: format!("cannot compare {} with {}", type_name(x), type_name(y)),
                });
            }
            std::cmp::Ordering::Equal
        }
    });
    if let Some(e) = cmp_err {
        return Err(e);
    }
    Ok(Value::Array(out))
}

/// Remove duplicates, preserving first-seen order.
///
/// The obvious implementation compares each element against everything
/// kept so far, which is O(n^2) on distinct input — and since the whole
/// pass is a single builtin call, it costs one evaluation step, so no
/// step budget can bound it. 80k distinct elements took six seconds and
/// reported five steps.
///
/// Every element therefore goes through [`crate::value_key`], including
/// composites. An earlier version hashed only scalars, on the grounds
/// that keying a list means walking it — but so does a single deep
/// comparison against one, and the scan does that once per element
/// already kept. Wrapping each element in a one-element list was enough
/// to restore the original quadratic behaviour.
fn uniq(args: &[Value]) -> BuiltinResult {
    let a = expect_array("uniq", &args[0])?;
    let (out, _) = crate::value_key::dedup_values(a);
    Ok(Value::Array(out))
}

fn sum(args: &[Value]) -> BuiltinResult {
    let a = expect_array("sum", &args[0])?;
    let mut acc = 0.0f64;
    for v in a {
        match v.as_f64() {
            Some(n) => acc += n,
            None => {
                return Err(BuiltinError::TypeError {
                    function: "sum".into(),
                    expected: "list of numbers".into(),
                    got: format!("list containing {}", type_name(v)),
                })
            }
        }
    }
    Ok(num_from_f64(acc))
}

fn avg(args: &[Value]) -> BuiltinResult {
    let a = expect_array("avg", &args[0])?;
    if a.is_empty() {
        return Ok(Value::Null);
    }
    let mut acc = 0.0f64;
    for v in a {
        match v.as_f64() {
            Some(n) => acc += n,
            None => {
                return Err(BuiltinError::TypeError {
                    function: "avg".into(),
                    expected: "list of numbers".into(),
                    got: format!("list containing {}", type_name(v)),
                })
            }
        }
    }
    Ok(num_from_f64(acc / a.len() as f64))
}

fn flatten(args: &[Value]) -> BuiltinResult {
    let a = expect_array("flatten", &args[0])?;
    let mut out: Vec<Value> = Vec::new();
    for v in a {
        match v {
            Value::Array(inner) => out.extend(inner.iter().cloned()),
            other => out.push(other.clone()),
        }
    }
    Ok(Value::Array(out))
}

fn partition(args: &[Value]) -> BuiltinResult {
    let a = expect_array("partition", &args[0])?;
    let n = expect_number("partition", &args[1])? as i64;
    if n <= 0 {
        return Err(BuiltinError::ArgError {
            function: "partition".into(),
            message: "chunk size must be positive".into(),
        });
    }
    let n = n as usize;
    let out: Vec<Value> = a.chunks(n).map(|c| Value::Array(c.to_vec())).collect();
    Ok(Value::Array(out))
}

fn zip(args: &[Value]) -> BuiltinResult {
    let a = expect_array("zip", &args[0])?;
    let b = expect_array("zip", &args[1])?;
    let n = a.len().min(b.len());
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        out.push(Value::Array(vec![a[i].clone(), b[i].clone()]));
    }
    Ok(Value::Array(out))
}

fn take(args: &[Value]) -> BuiltinResult {
    let n = expect_number("take", &args[0])? as i64;
    let a = expect_array("take", &args[1])?;
    let n = n.max(0) as usize;
    Ok(Value::Array(a.iter().take(n).cloned().collect()))
}

fn drop_n(args: &[Value]) -> BuiltinResult {
    let n = expect_number("drop", &args[0])? as i64;
    let a = expect_array("drop", &args[1])?;
    let n = n.max(0) as usize;
    Ok(Value::Array(a.iter().skip(n).cloned().collect()))
}

fn frequencies(args: &[Value]) -> BuiltinResult {
    let a = expect_array("frequencies", &args[0])?;
    let mut out = serde_json::Map::new();
    for v in a {
        let key = match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Null => "nil".to_string(),
            other => {
                return Err(BuiltinError::TypeError {
                    function: "frequencies".into(),
                    expected: "list of scalars".into(),
                    got: format!("list containing {}", type_name(other)),
                })
            }
        };
        let entry = out.entry(key).or_insert_with(|| Value::Number(0i64.into()));
        let cur = entry.as_i64().unwrap_or(0);
        *entry = Value::Number((cur + 1).into());
    }
    Ok(Value::Object(out))
}

fn pluck(args: &[Value]) -> BuiltinResult {
    // (pluck key list-of-maps) → [m1[key], m2[key], ...]; missing → nil.
    let key = expect_string("pluck", &args[0])?;
    let a = expect_array("pluck", &args[1])?;
    let mut out = Vec::with_capacity(a.len());
    for v in a {
        match v {
            Value::Object(m) => out.push(m.get(key).cloned().unwrap_or(Value::Null)),
            Value::Null => out.push(Value::Null),
            other => {
                return Err(BuiltinError::TypeError {
                    function: "pluck".into(),
                    expected: "list of maps".into(),
                    got: format!("list containing {}", type_name(other)),
                })
            }
        }
    }
    Ok(Value::Array(out))
}

fn group_by(args: &[Value]) -> BuiltinResult {
    // (group-by key list-of-maps) → {key-value -> [matching maps]}
    let key = expect_string("group-by", &args[0])?;
    let a = expect_array("group-by", &args[1])?;
    let mut out: serde_json::Map<String, Value> = serde_json::Map::new();
    for v in a {
        let m = match v {
            Value::Object(m) => m,
            other => {
                return Err(BuiltinError::TypeError {
                    function: "group-by".into(),
                    expected: "list of maps".into(),
                    got: format!("list containing {}", type_name(other)),
                })
            }
        };
        let group_key = match m.get(key) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::Bool(b)) => b.to_string(),
            Some(Value::Null) | None => "nil".to_string(),
            Some(other) => {
                return Err(BuiltinError::TypeError {
                    function: "group-by".into(),
                    expected: "scalar group key".into(),
                    got: type_name(other).into(),
                })
            }
        };
        out.entry(group_key)
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .unwrap()
            .push(v.clone());
    }
    Ok(Value::Object(out))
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
    Builtin::in_module(MODULE, "sort", 1, 1, sort),
    Builtin::in_module(MODULE, "uniq", 1, 1, uniq),
    Builtin::in_module(MODULE, "sum", 1, 1, sum),
    Builtin::in_module(MODULE, "avg", 1, 1, avg),
    Builtin::in_module(MODULE, "flatten", 1, 1, flatten),
    Builtin::in_module(MODULE, "partition", 2, 2, partition),
    Builtin::in_module(MODULE, "zip", 2, 2, zip),
    Builtin::in_module(MODULE, "take", 2, 2, take),
    Builtin::in_module(MODULE, "drop", 2, 2, drop_n),
    Builtin::in_module(MODULE, "frequencies", 1, 1, frequencies),
    Builtin::in_module(MODULE, "pluck", 2, 2, pluck),
    Builtin::in_module(MODULE, "group-by", 2, 2, group_by),
];

inventory::submit! { Builtin::in_module(MODULE, "sort",        1, 1, sort) }
inventory::submit! { Builtin::in_module(MODULE, "uniq",        1, 1, uniq) }
inventory::submit! { Builtin::in_module(MODULE, "sum",         1, 1, sum) }
inventory::submit! { Builtin::in_module(MODULE, "avg",         1, 1, avg) }
inventory::submit! { Builtin::in_module(MODULE, "flatten",     1, 1, flatten) }
inventory::submit! { Builtin::in_module(MODULE, "partition",   2, 2, partition) }
inventory::submit! { Builtin::in_module(MODULE, "zip",         2, 2, zip) }
inventory::submit! { Builtin::in_module(MODULE, "take",        2, 2, take) }
inventory::submit! { Builtin::in_module(MODULE, "drop",        2, 2, drop_n) }
inventory::submit! { Builtin::in_module(MODULE, "frequencies", 1, 1, frequencies) }
inventory::submit! { Builtin::in_module(MODULE, "pluck",       2, 2, pluck) }
inventory::submit! { Builtin::in_module(MODULE, "group-by",    2, 2, group_by) }

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn uniq_of(v: Value) -> Value {
        uniq(&[v]).unwrap()
    }

    #[test]
    fn uniq_dedupes_scalars_preserving_first_seen_order() {
        assert_eq!(
            uniq_of(json!([3, 1, 3, 2, 1, "a", "a", true, true, null, null])),
            json!([3, 1, 2, "a", true, null])
        );
    }

    #[test]
    fn uniq_keeps_types_distinct() {
        // The hash key carries a type tag, so these must not collapse
        // into each other the way a bare string key would.
        assert_eq!(uniq_of(json!([1, "1", true])), json!([1, "1", true]));
    }

    #[test]
    fn uniq_keys_numbers_by_their_serialized_form() {
        // `serde_json` keeps integer and float reprs distinct even when
        // the values compare equal, so `1` and `1.0` are separate keys
        // here. That matches the previous `==` comparison, which used
        // the same `PartialEq`. In practice the parser produces one repr
        // or the other, so a script sees `(uniq [1 1.0])` → `[1]`.
        assert_eq!(uniq_of(json!([1, 1.0])), json!([1, 1.0]));
        assert_eq!(uniq_of(json!([1, 1])), json!([1]));
        assert_eq!(uniq_of(json!([1.5, 1.5])), json!([1.5]));
    }

    #[test]
    fn uniq_still_dedupes_composites() {
        // Arrays and objects have no cheap hash key, so they keep the
        // linear scan. They must still dedupe.
        assert_eq!(
            uniq_of(json!([[1, 2], [1, 2], [3], {"a": 1}, {"a": 1}, [3]])),
            json!([[1, 2], [3], {"a": 1}])
        );
    }

    #[test]
    fn uniq_preserves_order_across_mixed_kinds() {
        // Scalars go through the set and composites through the scan, so
        // interleaving them is where an ordering bug would show up.
        assert_eq!(
            uniq_of(json!([1, [1], 1, "1", [1], true])),
            json!([1, [1], "1", true])
        );
    }

    #[test]
    fn uniq_is_linear_on_distinct_scalars() {
        // The scan this replaced took six seconds on 80k distinct
        // elements and reported five evaluation steps, so no step budget
        // could bound it. 200k is instant now and would not finish then.
        let input: Vec<Value> = (0..200_000).map(|i| json!(i)).collect();
        let out = uniq_of(Value::Array(input));
        assert_eq!(out.as_array().unwrap().len(), 200_000);
    }

    #[test]
    fn uniq_of_empty_is_empty() {
        assert_eq!(uniq_of(json!([])), json!([]));
    }

    #[test]
    fn uniq_rejects_non_lists() {
        assert_eq!(type_err(uniq, &[json!("aab")]).0, "uniq");
    }

    fn type_err(f: fn(&[Value]) -> BuiltinResult, args: &[Value]) -> (String, String) {
        match f(args) {
            Err(BuiltinError::TypeError { function, got, .. }) => (function, got),
            other => panic!("expected a type error, got {other:?}"),
        }
    }

    #[test]
    fn sort_orders_homogeneous_lists() {
        assert_eq!(
            sort(&[json!([3, 1.5, -2, 0])]).unwrap(),
            json!([-2, 0, 1.5, 3])
        );
        assert_eq!(
            sort(&[json!(["b", "B", "a"])]).unwrap(),
            json!(["B", "a", "b"])
        );
        assert_eq!(
            sort(&[json!([true, false, true])]).unwrap(),
            json!([false, true, true])
        );
        assert_eq!(sort(&[json!([null, null])]).unwrap(), json!([null, null]));
        assert_eq!(sort(&[json!([])]).unwrap(), json!([]));
    }

    #[test]
    fn sort_is_stable_and_does_not_mutate_input() {
        let input = json!([2, 1.0, 1, 2.0]);
        // 1.0 and 1 compare equal, so their relative order is kept.
        assert_eq!(
            sort(std::slice::from_ref(&input)).unwrap(),
            json!([1.0, 1, 2, 2.0])
        );
        assert_eq!(input, json!([2, 1.0, 1, 2.0]));
    }

    #[test]
    fn sort_rejects_mixed_types_and_composites() {
        match sort(&[json!([1, "a"])]) {
            Err(BuiltinError::Failed { function, message }) => {
                assert_eq!(function, "sort");
                assert!(message.contains("cannot compare"), "{message}");
            }
            other => panic!("expected failure, got {other:?}"),
        }
        assert!(sort(&[json!([[2], [1]])]).is_err());
        assert!(sort(&[json!([{"a": 1}, {"a": 0}])]).is_err());
        assert!(sort(&[json!([null, 0])]).is_err());
        // A single element is never compared, so even a composite passes.
        assert_eq!(sort(&[json!([[1]])]).unwrap(), json!([[1]]));
        assert_eq!(type_err(sort, &[json!({})]).0, "sort");
    }

    #[test]
    fn sum_and_avg() {
        assert_eq!(sum(&[json!([])]).unwrap(), json!(0));
        assert_eq!(sum(&[json!([1, 2, 3])]).unwrap(), json!(6));
        assert_eq!(sum(&[json!([0.5, 0.25])]).unwrap(), json!(0.75));
        assert_eq!(sum(&[json!([1.5, 1.5])]).unwrap(), json!(3));
        assert_eq!(avg(&[json!([])]).unwrap(), json!(null));
        assert_eq!(avg(&[json!([1, 2, 3, 4])]).unwrap(), json!(2.5));
        assert_eq!(avg(&[json!([-2, 2])]).unwrap(), json!(0));
    }

    #[test]
    fn sum_and_avg_reject_non_numbers() {
        assert_eq!(
            type_err(sum, &[json!([1, "2"])]),
            ("sum".into(), "list containing string".into())
        );
        assert_eq!(
            type_err(avg, &[json!([1, null])]),
            ("avg".into(), "list containing null".into())
        );
        assert_eq!(type_err(sum, &[json!(5)]).0, "sum");
        assert_eq!(type_err(avg, &[json!("12")]).0, "avg");
    }

    #[test]
    #[ignore = "bug: sum accumulates in f64, so integers above 2^53 lose precision"]
    fn sum_keeps_large_integers_exact() {
        assert_eq!(
            sum(&[json!([9_007_199_254_740_993i64, 0])]).unwrap(),
            json!(9_007_199_254_740_993i64)
        );
    }

    #[test]
    fn flatten_is_one_level_deep() {
        assert_eq!(
            flatten(&[json!([1, [2, [3]], [], "a", {"k": [4]}])]).unwrap(),
            json!([1, 2, [3], "a", {"k": [4]}])
        );
        assert_eq!(flatten(&[json!([])]).unwrap(), json!([]));
        assert_eq!(type_err(flatten, &[json!(null)]).0, "flatten");
    }

    #[test]
    fn partition_chunks_with_short_tail() {
        assert_eq!(
            partition(&[json!([1, 2, 3, 4, 5]), json!(2)]).unwrap(),
            json!([[1, 2], [3, 4], [5]])
        );
        assert_eq!(
            partition(&[json!([1, 2]), json!(5)]).unwrap(),
            json!([[1, 2]])
        );
        assert_eq!(partition(&[json!([]), json!(3)]).unwrap(), json!([]));
        // Fractional sizes truncate.
        assert_eq!(
            partition(&[json!([1, 2, 3]), json!(2.9)]).unwrap(),
            json!([[1, 2], [3]])
        );
    }

    #[test]
    fn partition_rejects_non_positive_sizes() {
        for n in [json!(0), json!(-1), json!(0.5)] {
            assert!(
                matches!(
                    partition(&[json!([1]), n.clone()]),
                    Err(BuiltinError::ArgError { .. })
                ),
                "size {n}"
            );
        }
        assert_eq!(
            type_err(partition, &[json!([1]), json!("2")]).0,
            "partition"
        );
    }

    #[test]
    fn zip_truncates_to_shorter_list() {
        assert_eq!(
            zip(&[json!([1, 2, 3]), json!(["a", "b"])]).unwrap(),
            json!([[1, "a"], [2, "b"]])
        );
        assert_eq!(zip(&[json!([]), json!([1])]).unwrap(), json!([]));
        assert_eq!(type_err(zip, &[json!([1]), json!("ab")]).0, "zip");
    }

    #[test]
    fn take_and_drop() {
        let l = json!([1, 2, 3]);
        assert_eq!(take(&[json!(2), l.clone()]).unwrap(), json!([1, 2]));
        assert_eq!(take(&[json!(0), l.clone()]).unwrap(), json!([]));
        assert_eq!(take(&[json!(10), l.clone()]).unwrap(), json!([1, 2, 3]));
        assert_eq!(take(&[json!(-1), l.clone()]).unwrap(), json!([]));
        assert_eq!(drop_n(&[json!(2), l.clone()]).unwrap(), json!([3]));
        assert_eq!(drop_n(&[json!(0), l.clone()]).unwrap(), json!([1, 2, 3]));
        assert_eq!(drop_n(&[json!(10), l.clone()]).unwrap(), json!([]));
        assert_eq!(drop_n(&[json!(-5), l]).unwrap(), json!([1, 2, 3]));
    }

    #[test]
    fn take_and_drop_take_count_first() {
        assert_eq!(type_err(take, &[json!([1]), json!(1)]).0, "take");
        assert_eq!(type_err(drop_n, &[json!([1]), json!(1)]).0, "drop");
        assert_eq!(type_err(take, &[json!(1), json!("ab")]).0, "take");
    }

    #[test]
    fn frequencies_counts_scalars() {
        assert_eq!(
            frequencies(&[json!(["a", "b", "a", 1, true, null, null])]).unwrap(),
            json!({"a": 2, "b": 1, "1": 1, "true": 1, "nil": 2})
        );
        assert_eq!(frequencies(&[json!([])]).unwrap(), json!({}));
    }

    #[test]
    fn frequencies_merges_values_with_the_same_string_form() {
        // Map keys are strings, so 1 and "1" land in the same bucket.
        assert_eq!(
            frequencies(&[json!([1, "1", true, "true"])]).unwrap(),
            json!({"1": 2, "true": 2})
        );
    }

    #[test]
    fn frequencies_rejects_composites() {
        assert_eq!(
            type_err(frequencies, &[json!([1, [2]])]),
            ("frequencies".into(), "list containing list".into())
        );
        assert_eq!(type_err(frequencies, &[json!({})]).0, "frequencies");
    }

    #[test]
    fn pluck_reads_a_key_from_each_map() {
        assert_eq!(
            pluck(&[json!("n"), json!([{"n": 1}, {"m": 2}, null, {"n": [3]}])]).unwrap(),
            json!([1, null, null, [3]])
        );
        assert_eq!(pluck(&[json!("n"), json!([])]).unwrap(), json!([]));
    }

    #[test]
    fn pluck_rejects_bad_input() {
        assert_eq!(
            type_err(pluck, &[json!("n"), json!([{"n": 1}, 2])]).1,
            "list containing number"
        );
        assert_eq!(type_err(pluck, &[json!(1), json!([])]).0, "pluck");
        assert_eq!(type_err(pluck, &[json!("n"), json!({"n": 1})]).0, "pluck");
    }

    #[test]
    fn group_by_buckets_maps_by_key_in_order() {
        let rows = json!([
            {"t": "a", "i": 0},
            {"t": "b", "i": 1},
            {"t": "a", "i": 2},
            {"i": 3},
            {"t": null, "i": 4},
            {"t": 7, "i": 5},
            {"t": false, "i": 6}
        ]);
        let out = group_by(&[json!("t"), rows]).unwrap();
        assert_eq!(
            out,
            json!({
                "a": [{"t": "a", "i": 0}, {"t": "a", "i": 2}],
                "b": [{"t": "b", "i": 1}],
                "nil": [{"i": 3}, {"t": null, "i": 4}],
                "7": [{"t": 7, "i": 5}],
                "false": [{"t": false, "i": 6}]
            })
        );
        assert_eq!(group_by(&[json!("t"), json!([])]).unwrap(), json!({}));
    }

    #[test]
    fn group_by_rejects_non_maps_and_composite_keys() {
        assert_eq!(
            type_err(group_by, &[json!("t"), json!([{"t": 1}, "x"])]).1,
            "list containing string"
        );
        assert_eq!(
            type_err(group_by, &[json!("t"), json!([{"t": [1]}])]),
            ("group-by".into(), "list".into())
        );
        assert_eq!(type_err(group_by, &[json!(null), json!([])]).0, "group-by");
    }

    #[test]
    fn every_builtin_belongs_to_the_collections_module() {
        assert_eq!(BUILTINS.len(), 12);
        for b in BUILTINS {
            assert_eq!(b.module, Some(MODULE), "{}", b.name);
            assert!(b.min_args <= b.max_args, "{} arity", b.name);
        }
    }
}

// Copyright (c) 2026 Durable Programming, LLC.
