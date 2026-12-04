//! String builtins.

use crate::{expect_number, expect_string, inventory, Builtin, BuiltinError, BuiltinResult, Value};

fn upcase(args: &[Value]) -> BuiltinResult {
    let s = expect_string("upcase", &args[0])?;
    Ok(Value::String(s.to_uppercase()))
}

fn downcase(args: &[Value]) -> BuiltinResult {
    let s = expect_string("downcase", &args[0])?;
    Ok(Value::String(s.to_lowercase()))
}

fn capitalize(args: &[Value]) -> BuiltinResult {
    let s = expect_string("capitalize", &args[0])?;
    let mut chars = s.chars();
    let out = match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
    };
    Ok(Value::String(out))
}

fn trim(args: &[Value]) -> BuiltinResult {
    Ok(Value::String(
        expect_string("trim", &args[0])?.trim().to_string(),
    ))
}

fn split(args: &[Value]) -> BuiltinResult {
    let s = expect_string("split", &args[0])?;
    let sep = expect_string("split", &args[1])?;
    let parts: Vec<Value> = s.split(sep).map(|p| Value::String(p.to_string())).collect();
    Ok(Value::Array(parts))
}

fn join(args: &[Value]) -> BuiltinResult {
    let arr = match &args[0] {
        Value::Array(a) => a,
        _ => {
            return Err(BuiltinError::TypeError {
                function: "join".into(),
                expected: "list".into(),
                got: crate::type_name(&args[0]).into(),
            })
        }
    };
    let sep = expect_string("join", &args[1])?;
    let mut parts = Vec::with_capacity(arr.len());
    for v in arr {
        match v {
            Value::String(s) => parts.push(s.clone()),
            Value::Number(n) => parts.push(n.to_string()),
            Value::Bool(b) => parts.push(b.to_string()),
            Value::Null => parts.push(String::new()),
            other => parts.push(serde_json::to_string(other).unwrap_or_default()),
        }
    }
    Ok(Value::String(parts.join(sep)))
}

fn replace(args: &[Value]) -> BuiltinResult {
    let s = expect_string("replace", &args[0])?;
    let from = expect_string("replace", &args[1])?;
    let to = expect_string("replace", &args[2])?;
    Ok(Value::String(s.replace(from, to)))
}

fn str_len(args: &[Value]) -> BuiltinResult {
    let s = expect_string("str-len", &args[0])?;
    Ok(Value::Number((s.chars().count() as i64).into()))
}

fn str_concat(args: &[Value]) -> BuiltinResult {
    let mut out = String::new();
    for (i, a) in args.iter().enumerate() {
        match a {
            Value::String(s) => out.push_str(s),
            Value::Number(n) => out.push_str(&n.to_string()),
            Value::Bool(b) => out.push_str(&b.to_string()),
            Value::Null => {}
            other => {
                return Err(BuiltinError::TypeError {
                    function: "str".into(),
                    expected: "string/number/bool/nil".into(),
                    got: format!("{} at position {}", crate::type_name(other), i),
                })
            }
        }
    }
    Ok(Value::String(out))
}

fn starts_with(args: &[Value]) -> BuiltinResult {
    let s = expect_string("starts-with?", &args[0])?;
    let p = expect_string("starts-with?", &args[1])?;
    Ok(Value::Bool(s.starts_with(p)))
}

fn ends_with(args: &[Value]) -> BuiltinResult {
    let s = expect_string("ends-with?", &args[0])?;
    let p = expect_string("ends-with?", &args[1])?;
    Ok(Value::Bool(s.ends_with(p)))
}

fn contains_str(args: &[Value]) -> BuiltinResult {
    let s = expect_string("contains-str?", &args[0])?;
    let p = expect_string("contains-str?", &args[1])?;
    Ok(Value::Bool(s.contains(p)))
}

fn substr(args: &[Value]) -> BuiltinResult {
    let s = expect_string("substr", &args[0])?;
    let start = expect_number("substr", &args[1])? as i64;
    let len = if args.len() == 3 {
        Some(expect_number("substr", &args[2])? as i64)
    } else {
        None
    };
    let chars: Vec<char> = s.chars().collect();
    let total = chars.len() as i64;
    let start = if start < 0 {
        (total + start).max(0)
    } else {
        start.min(total)
    } as usize;
    let end = match len {
        None => chars.len(),
        Some(l) if l < 0 => start,
        Some(l) => (start + l as usize).min(chars.len()),
    };
    let out: String = chars[start..end].iter().collect();
    Ok(Value::String(out))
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
    Builtin::new("upcase", 1, 1, upcase),
    Builtin::new("downcase", 1, 1, downcase),
    Builtin::new("capitalize", 1, 1, capitalize),
    Builtin::new("trim", 1, 1, trim),
    Builtin::new("split", 2, 2, split),
    Builtin::new("join", 2, 2, join),
    Builtin::new("replace", 3, 3, replace),
    Builtin::new("str-len", 1, 1, str_len),
    Builtin::variadic("str", str_concat),
    Builtin::new("starts-with?", 2, 2, starts_with),
    Builtin::new("ends-with?", 2, 2, ends_with),
    Builtin::new("contains-str?", 2, 2, contains_str),
    Builtin::new("substr", 2, 3, substr),
];

inventory::submit! { Builtin::new("upcase",        1, 1, upcase) }
inventory::submit! { Builtin::new("downcase",      1, 1, downcase) }
inventory::submit! { Builtin::new("capitalize",    1, 1, capitalize) }
inventory::submit! { Builtin::new("trim",          1, 1, trim) }
inventory::submit! { Builtin::new("split",         2, 2, split) }
inventory::submit! { Builtin::new("join",          2, 2, join) }
inventory::submit! { Builtin::new("replace",       3, 3, replace) }
inventory::submit! { Builtin::new("str-len",       1, 1, str_len) }
inventory::submit! { Builtin::variadic("str",      str_concat) }
inventory::submit! { Builtin::new("starts-with?",  2, 2, starts_with) }
inventory::submit! { Builtin::new("ends-with?",    2, 2, ends_with) }
inventory::submit! { Builtin::new("contains-str?", 2, 2, contains_str) }
inventory::submit! { Builtin::new("substr",        2, 3, substr) }

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ok(f: fn(&[Value]) -> BuiltinResult, args: &[Value]) -> Value {
        f(args).unwrap()
    }

    /// Calls `f`, expects a type error, and returns `(function, got)`.
    fn type_err(f: fn(&[Value]) -> BuiltinResult, args: &[Value]) -> (String, String) {
        match f(args) {
            Err(BuiltinError::TypeError { function, got, .. }) => (function, got),
            other => panic!("expected a type error, got {other:?}"),
        }
    }

    #[test]
    fn upcase_and_downcase_handle_unicode() {
        assert_eq!(ok(upcase, &[json!("héllo")]), json!("HÉLLO"));
        assert_eq!(ok(downcase, &[json!("ÀBC")]), json!("àbc"));
        // German sharp s has no single-char uppercase form.
        assert_eq!(ok(upcase, &[json!("straße")]), json!("STRASSE"));
        assert_eq!(ok(upcase, &[json!("")]), json!(""));
        assert_eq!(ok(downcase, &[json!("")]), json!(""));
    }

    #[test]
    fn case_functions_reject_non_strings() {
        assert_eq!(
            type_err(upcase, &[json!(1)]),
            ("upcase".into(), "number".into())
        );
        assert_eq!(
            type_err(downcase, &[json!(null)]),
            ("downcase".into(), "null".into())
        );
        assert_eq!(
            type_err(capitalize, &[json!([])]),
            ("capitalize".into(), "list".into())
        );
        assert_eq!(type_err(trim, &[json!({})]), ("trim".into(), "map".into()));
    }

    #[test]
    fn capitalize_uppercases_first_and_lowercases_rest() {
        assert_eq!(
            ok(capitalize, &[json!("hELLO wORLD")]),
            json!("Hello world")
        );
        assert_eq!(ok(capitalize, &[json!("")]), json!(""));
        assert_eq!(ok(capitalize, &[json!("é")]), json!("É"));
        assert_eq!(ok(capitalize, &[json!("1ABC")]), json!("1abc"));
        // A first char whose uppercase form is two chars expands.
        assert_eq!(ok(capitalize, &[json!("ßA")]), json!("SSa"));
    }

    #[test]
    fn trim_strips_unicode_whitespace_at_both_ends() {
        assert_eq!(ok(trim, &[json!("  a b \t\n")]), json!("a b"));
        assert_eq!(ok(trim, &[json!("\u{3000}x\u{00a0}")]), json!("x"));
        assert_eq!(ok(trim, &[json!("   ")]), json!(""));
    }

    #[test]
    fn split_on_separator() {
        assert_eq!(
            ok(split, &[json!("a,b,,c"), json!(",")]),
            json!(["a", "b", "", "c"])
        );
        assert_eq!(ok(split, &[json!("abc"), json!("::")]), json!(["abc"]));
        assert_eq!(ok(split, &[json!(""), json!(",")]), json!([""]));
        assert_eq!(
            ok(split, &[json!("a→b→c"), json!("→")]),
            json!(["a", "b", "c"])
        );
    }

    #[test]
    fn split_on_empty_separator_yields_chars_with_empty_ends() {
        // `str::split("")` matches at every char boundary, both ends included.
        assert_eq!(
            ok(split, &[json!("ab"), json!("")]),
            json!(["", "a", "b", ""])
        );
    }

    #[test]
    fn split_rejects_non_strings() {
        assert_eq!(type_err(split, &[json!("a"), json!(1)]).0, "split");
        assert_eq!(type_err(split, &[json!(1), json!(",")]).0, "split");
    }

    #[test]
    fn join_stringifies_scalars() {
        assert_eq!(
            ok(join, &[json!(["a", 1, 2.5, true, null]), json!("-")]),
            json!("a-1-2.5-true-")
        );
        assert_eq!(ok(join, &[json!([]), json!(",")]), json!(""));
        assert_eq!(ok(join, &[json!(["x"]), json!(",")]), json!("x"));
    }

    #[test]
    fn join_serializes_composites_as_json() {
        assert_eq!(
            ok(join, &[json!([[1, 2], {"a": 1}]), json!(" ")]),
            json!(r#"[1,2] {"a":1}"#)
        );
    }

    #[test]
    fn join_rejects_non_list_and_non_string_separator() {
        assert_eq!(
            type_err(join, &[json!("abc"), json!(",")]),
            ("join".into(), "string".into())
        );
        assert_eq!(type_err(join, &[json!(["a"]), json!(null)]).0, "join");
    }

    #[test]
    fn replace_replaces_every_occurrence() {
        assert_eq!(
            ok(replace, &[json!("a.b.c"), json!("."), json!("/")]),
            json!("a/b/c")
        );
        assert_eq!(
            ok(replace, &[json!("abc"), json!("x"), json!("y")]),
            json!("abc")
        );
        assert_eq!(
            ok(replace, &[json!("aaa"), json!("a"), json!("")]),
            json!("")
        );
        // An empty pattern matches at every boundary.
        assert_eq!(
            ok(replace, &[json!("ab"), json!(""), json!("-")]),
            json!("-a-b-")
        );
        assert_eq!(
            type_err(replace, &[json!("a"), json!("a"), json!(1)]).0,
            "replace"
        );
    }

    #[test]
    fn str_len_counts_chars_not_bytes() {
        assert_eq!(ok(str_len, &[json!("")]), json!(0));
        assert_eq!(ok(str_len, &[json!("abc")]), json!(3));
        assert_eq!(ok(str_len, &[json!("héllo")]), json!(5));
        assert_eq!(ok(str_len, &[json!("日本語")]), json!(3));
        assert_eq!(type_err(str_len, &[json!([1])]).0, "str-len");
    }

    #[test]
    fn str_concatenates_scalars_and_skips_nil() {
        assert_eq!(ok(str_concat, &[]), json!(""));
        assert_eq!(
            ok(
                str_concat,
                &[json!("a"), json!(1), json!(null), json!(false), json!(0.5)]
            ),
            json!("a1false0.5")
        );
    }

    #[test]
    fn str_reports_the_position_of_a_composite() {
        assert_eq!(
            type_err(str_concat, &[json!("a"), json!("b"), json!([1])]),
            ("str".into(), "list at position 2".into())
        );
        assert_eq!(type_err(str_concat, &[json!({})]).1, "map at position 0");
    }

    #[test]
    fn prefix_suffix_and_contains() {
        assert_eq!(ok(starts_with, &[json!("hello"), json!("he")]), json!(true));
        assert_eq!(
            ok(starts_with, &[json!("hello"), json!("lo")]),
            json!(false)
        );
        assert_eq!(ok(starts_with, &[json!("hello"), json!("")]), json!(true));
        assert_eq!(ok(ends_with, &[json!("hello"), json!("lo")]), json!(true));
        assert_eq!(ok(ends_with, &[json!("hello"), json!("he")]), json!(false));
        assert_eq!(ok(ends_with, &[json!(""), json!("")]), json!(true));
        assert_eq!(
            ok(contains_str, &[json!("hello"), json!("ell")]),
            json!(true)
        );
        assert_eq!(
            ok(contains_str, &[json!("hello"), json!("xyz")]),
            json!(false)
        );
        assert_eq!(
            ok(contains_str, &[json!("日本語"), json!("本")]),
            json!(true)
        );
        assert_eq!(
            ok(contains_str, &[json!("Hello"), json!("hello")]),
            json!(false),
            "matching is case-sensitive"
        );
    }

    #[test]
    fn prefix_suffix_and_contains_reject_non_strings() {
        assert_eq!(
            type_err(starts_with, &[json!(1), json!("1")]).0,
            "starts-with?"
        );
        assert_eq!(type_err(ends_with, &[json!("1"), json!(1)]).0, "ends-with?");
        assert_eq!(
            type_err(contains_str, &[json!(["a"]), json!("a")]).0,
            "contains-str?"
        );
    }

    #[test]
    fn substr_with_start_only() {
        assert_eq!(ok(substr, &[json!("hello"), json!(1)]), json!("ello"));
        assert_eq!(ok(substr, &[json!("hello"), json!(0)]), json!("hello"));
        assert_eq!(ok(substr, &[json!("hello"), json!(5)]), json!(""));
        assert_eq!(ok(substr, &[json!("hello"), json!(99)]), json!(""));
    }

    #[test]
    fn substr_with_length() {
        assert_eq!(
            ok(substr, &[json!("hello"), json!(1), json!(3)]),
            json!("ell")
        );
        assert_eq!(ok(substr, &[json!("hello"), json!(1), json!(0)]), json!(""));
        assert_eq!(
            ok(substr, &[json!("hello"), json!(3), json!(99)]),
            json!("lo")
        );
        assert_eq!(
            ok(substr, &[json!("hello"), json!(1), json!(-2)]),
            json!("")
        );
    }

    #[test]
    fn substr_negative_start_counts_from_the_end_and_clamps() {
        assert_eq!(ok(substr, &[json!("hello"), json!(-3)]), json!("llo"));
        assert_eq!(
            ok(substr, &[json!("hello"), json!(-3), json!(2)]),
            json!("ll")
        );
        assert_eq!(ok(substr, &[json!("hello"), json!(-99)]), json!("hello"));
    }

    #[test]
    fn substr_indexes_by_char() {
        assert_eq!(
            ok(substr, &[json!("日本語です"), json!(1), json!(2)]),
            json!("本語")
        );
        assert_eq!(ok(substr, &[json!(""), json!(0), json!(5)]), json!(""));
    }

    #[test]
    fn substr_truncates_fractional_indices() {
        assert_eq!(
            ok(substr, &[json!("hello"), json!(1.9), json!(2.9)]),
            json!("el")
        );
    }

    #[test]
    fn substr_huge_length_does_not_overflow() {
        assert_eq!(
            ok(substr, &[json!("hello"), json!(2), json!(1e300)]),
            json!("llo")
        );
    }

    #[test]
    fn substr_rejects_non_numbers() {
        assert_eq!(type_err(substr, &[json!("a"), json!("0")]).0, "substr");
        assert_eq!(
            type_err(substr, &[json!("a"), json!(0), json!(null)]).0,
            "substr"
        );
        assert_eq!(type_err(substr, &[json!(1), json!(0)]).0, "substr");
    }

    #[test]
    fn every_builtin_is_a_core_builtin_with_sane_arity() {
        assert_eq!(BUILTINS.len(), 13);
        for b in BUILTINS {
            assert!(b.module.is_none(), "{} should be core", b.name);
            assert!(b.min_args <= b.max_args, "{} arity", b.name);
        }
    }
}

// Copyright (c) 2026 Durable Programming, LLC.
