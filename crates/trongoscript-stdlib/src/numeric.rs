//! Numeric / arithmetic builtins.
//!
//! Arithmetic functions are variadic. Comparisons are binary.

use crate::{expect_number, inventory, num_from_f64, Builtin, BuiltinError, BuiltinResult, Value};

fn add(args: &[Value]) -> BuiltinResult {
    if args.is_empty() {
        return Ok(num_from_f64(0.0));
    }
    let mut acc = 0f64;
    for a in args {
        acc += expect_number("+", a)?;
    }
    Ok(num_from_f64(acc))
}

fn sub(args: &[Value]) -> BuiltinResult {
    if args.is_empty() {
        return Err(BuiltinError::ArgError {
            function: "-".into(),
            message: "expected at least 1 arg".into(),
        });
    }
    let first = expect_number("-", &args[0])?;
    if args.len() == 1 {
        return Ok(num_from_f64(-first));
    }
    let mut acc = first;
    for a in &args[1..] {
        acc -= expect_number("-", a)?;
    }
    Ok(num_from_f64(acc))
}

fn mul(args: &[Value]) -> BuiltinResult {
    let mut acc = 1f64;
    for a in args {
        acc *= expect_number("*", a)?;
    }
    Ok(num_from_f64(acc))
}

fn div(args: &[Value]) -> BuiltinResult {
    if args.is_empty() {
        return Err(BuiltinError::ArgError {
            function: "/".into(),
            message: "expected at least 1 arg".into(),
        });
    }
    let first = expect_number("/", &args[0])?;
    if args.len() == 1 {
        if first == 0.0 {
            return Err(BuiltinError::Failed {
                function: "/".into(),
                message: "division by zero".into(),
            });
        }
        return Ok(num_from_f64(1.0 / first));
    }
    let mut acc = first;
    for a in &args[1..] {
        let v = expect_number("/", a)?;
        if v == 0.0 {
            return Err(BuiltinError::Failed {
                function: "/".into(),
                message: "division by zero".into(),
            });
        }
        acc /= v;
    }
    Ok(num_from_f64(acc))
}

fn rem(args: &[Value]) -> BuiltinResult {
    let a = expect_number("mod", &args[0])?;
    let b = expect_number("mod", &args[1])?;
    if b == 0.0 {
        return Err(BuiltinError::Failed {
            function: "mod".into(),
            message: "modulo by zero".into(),
        });
    }
    Ok(num_from_f64(a % b))
}

/// Absolute value.
///
/// Integers are handled without a round trip through `f64`, so magnitudes
/// beyond 2^53 keep full precision. `abs` of `i64::MIN` does not fit in an
/// `i64`, so it is returned as an unsigned number rather than saturating.
fn abs(args: &[Value]) -> BuiltinResult {
    if let Value::Number(n) = &args[0] {
        if let Some(i) = n.as_i64() {
            return Ok(match i.checked_abs() {
                Some(a) => Value::Number(a.into()),
                None => Value::Number((i.unsigned_abs()).into()),
            });
        }
        if n.as_u64().is_some() {
            return Ok(args[0].clone());
        }
    }
    Ok(num_from_f64(expect_number("abs", &args[0])?.abs()))
}

fn floor(args: &[Value]) -> BuiltinResult {
    Ok(num_from_f64(expect_number("floor", &args[0])?.floor()))
}

fn ceil(args: &[Value]) -> BuiltinResult {
    Ok(num_from_f64(expect_number("ceil", &args[0])?.ceil()))
}

fn round(args: &[Value]) -> BuiltinResult {
    let n = expect_number("round", &args[0])?;
    let digits = if args.len() == 2 {
        expect_number("round", &args[1])? as i32
    } else {
        0
    };
    let factor = 10f64.powi(digits);
    Ok(num_from_f64((n * factor).round() / factor))
}

fn min(args: &[Value]) -> BuiltinResult {
    if args.is_empty() {
        return Err(BuiltinError::ArgError {
            function: "min".into(),
            message: "expected at least 1 arg".into(),
        });
    }
    let mut best = expect_number("min", &args[0])?;
    for a in &args[1..] {
        let v = expect_number("min", a)?;
        if v < best {
            best = v;
        }
    }
    Ok(num_from_f64(best))
}

fn max(args: &[Value]) -> BuiltinResult {
    if args.is_empty() {
        return Err(BuiltinError::ArgError {
            function: "max".into(),
            message: "expected at least 1 arg".into(),
        });
    }
    let mut best = expect_number("max", &args[0])?;
    for a in &args[1..] {
        let v = expect_number("max", a)?;
        if v > best {
            best = v;
        }
    }
    Ok(num_from_f64(best))
}

fn lt(args: &[Value]) -> BuiltinResult {
    Ok(Value::Bool(
        expect_number("<", &args[0])? < expect_number("<", &args[1])?,
    ))
}
fn gt(args: &[Value]) -> BuiltinResult {
    Ok(Value::Bool(
        expect_number(">", &args[0])? > expect_number(">", &args[1])?,
    ))
}
fn le(args: &[Value]) -> BuiltinResult {
    Ok(Value::Bool(
        expect_number("<=", &args[0])? <= expect_number("<=", &args[1])?,
    ))
}
fn ge(args: &[Value]) -> BuiltinResult {
    Ok(Value::Bool(
        expect_number(">=", &args[0])? >= expect_number(">=", &args[1])?,
    ))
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
    Builtin::variadic("+", add),
    Builtin::variadic("-", sub),
    Builtin::variadic("*", mul),
    Builtin::variadic("/", div),
    Builtin::new("mod", 2, 2, rem),
    Builtin::new("abs", 1, 1, abs),
    Builtin::new("floor", 1, 1, floor),
    Builtin::new("ceil", 1, 1, ceil),
    Builtin::new("round", 1, 2, round),
    Builtin::variadic("min", min),
    Builtin::variadic("max", max),
    Builtin::new("<", 2, 2, lt),
    Builtin::new(">", 2, 2, gt),
    Builtin::new("<=", 2, 2, le),
    Builtin::new(">=", 2, 2, ge),
];

inventory::submit! { Builtin::variadic("+",   add) }
inventory::submit! { Builtin::variadic("-",   sub) }
inventory::submit! { Builtin::variadic("*",   mul) }
inventory::submit! { Builtin::variadic("/",   div) }
inventory::submit! { Builtin::new("mod",      2, 2, rem) }
inventory::submit! { Builtin::new("abs",      1, 1, abs) }
inventory::submit! { Builtin::new("floor",    1, 1, floor) }
inventory::submit! { Builtin::new("ceil",     1, 1, ceil) }
inventory::submit! { Builtin::new("round",    1, 2, round) }
inventory::submit! { Builtin::variadic("min", min) }
inventory::submit! { Builtin::variadic("max", max) }
inventory::submit! { Builtin::new("<",        2, 2, lt) }
inventory::submit! { Builtin::new(">",        2, 2, gt) }
inventory::submit! { Builtin::new("<=",       2, 2, le) }
inventory::submit! { Builtin::new(">=",       2, 2, ge) }

#[cfg(test)]
mod tests {
    use super::*;

    fn call_abs(v: Value) -> Value {
        abs(&[v]).unwrap()
    }

    #[test]
    fn abs_basic() {
        assert_eq!(call_abs(Value::from(-5i64)), Value::from(5i64));
        assert_eq!(call_abs(Value::from(5i64)), Value::from(5i64));
        assert_eq!(call_abs(Value::from(0i64)), Value::from(0i64));
        assert_eq!(call_abs(Value::from(-2.5f64)), Value::from(2.5f64));
        assert_eq!(call_abs(Value::from(2.5f64)), Value::from(2.5f64));
    }

    #[test]
    fn abs_preserves_large_integers() {
        // Beyond 2^53: an f64 round trip would lose the low bits.
        let big = 9_007_199_254_740_993i64; // 2^53 + 1
        assert_eq!(call_abs(Value::from(-big)), Value::from(big));
        assert_eq!(call_abs(Value::from(i64::MAX)), Value::from(i64::MAX));
    }

    #[test]
    fn abs_of_i64_min_does_not_saturate() {
        let got = call_abs(Value::from(i64::MIN));
        assert_eq!(got, Value::from(9_223_372_036_854_775_808u64));
    }

    #[test]
    fn abs_rejects_non_numbers() {
        assert!(abs(&[Value::String("nope".into())]).is_err());
        assert!(abs(&[Value::Null]).is_err());
    }

    use serde_json::json;

    type Func = fn(&[Value]) -> BuiltinResult;

    fn ok(f: Func, args: &[Value]) -> Value {
        f(args).unwrap()
    }

    fn assert_type_error(r: BuiltinResult, fname: &str) {
        match r {
            Err(BuiltinError::TypeError { function, .. }) => assert_eq!(function, fname),
            other => panic!("expected TypeError from {fname}, got {other:?}"),
        }
    }

    fn assert_division_by_zero(r: BuiltinResult) {
        match r {
            Err(BuiltinError::Failed { function, message }) => {
                assert_eq!(function, "/");
                assert_eq!(message, "division by zero");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn abs_passes_large_unsigned_through() {
        assert_eq!(call_abs(json!(u64::MAX)), json!(u64::MAX));
    }

    #[test]
    fn add_is_variadic_with_zero_identity() {
        assert_eq!(ok(add, &[]), json!(0));
        assert_eq!(ok(add, &[json!(5)]), json!(5));
        assert_eq!(ok(add, &[json!(1), json!(2), json!(3)]), json!(6));
        assert_eq!(ok(add, &[json!(0.5), json!(0.25)]), json!(0.75));
        assert_eq!(ok(add, &[json!(1.5), json!(1.5)]), json!(3));
        assert_eq!(ok(add, &[json!(-1), json!(1)]), json!(0));
    }

    #[test]
    fn add_rejects_non_numbers_anywhere() {
        assert_type_error(add(&[json!(1), json!("2")]), "+");
        assert_type_error(add(&[json!(null)]), "+");
    }

    #[test]
    fn sub_negates_a_single_argument() {
        assert_eq!(ok(sub, &[json!(5)]), json!(-5));
        assert_eq!(ok(sub, &[json!(-2.5)]), json!(2.5));
    }

    #[test]
    fn sub_folds_left() {
        assert_eq!(ok(sub, &[json!(10), json!(3), json!(2)]), json!(5));
        assert_eq!(ok(sub, &[json!(1), json!(1.5)]), json!(-0.5));
    }

    #[test]
    fn sub_needs_an_argument_and_numbers() {
        assert!(matches!(sub(&[]), Err(BuiltinError::ArgError { .. })));
        assert_type_error(sub(&[json!("x")]), "-");
        assert_type_error(sub(&[json!(1), json!([])]), "-");
    }

    #[test]
    fn mul_is_variadic_with_one_identity() {
        assert_eq!(ok(mul, &[]), json!(1));
        assert_eq!(ok(mul, &[json!(7)]), json!(7));
        assert_eq!(ok(mul, &[json!(2), json!(3), json!(4)]), json!(24));
        assert_eq!(ok(mul, &[json!(2), json!(0.25)]), json!(0.5));
        assert_eq!(ok(mul, &[json!(-3), json!(0)]), json!(0));
        assert_type_error(mul(&[json!(2), json!(true)]), "*");
    }

    #[test]
    #[ignore = "bug: arithmetic that overflows f64 returns null via num_from_f64 instead of an error, unlike math/pow and math/exp"]
    fn arithmetic_overflow_is_an_error_not_null() {
        assert!(mul(&[json!(1e308), json!(10)]).is_err());
        assert!(add(&[json!(1e308), json!(1e308)]).is_err());
        assert!(sub(&[json!(-1e308), json!(1e308)]).is_err());
    }

    #[test]
    fn div_reciprocates_a_single_argument() {
        assert_eq!(ok(div, &[json!(4)]), json!(0.25));
        assert_eq!(ok(div, &[json!(-0.5)]), json!(-2));
    }

    #[test]
    fn div_folds_left() {
        assert_eq!(ok(div, &[json!(6), json!(3)]), json!(2));
        assert_eq!(ok(div, &[json!(1), json!(4)]), json!(0.25));
        assert_eq!(ok(div, &[json!(100), json!(2), json!(5)]), json!(10));
        assert_eq!(ok(div, &[json!(0), json!(5)]), json!(0));
    }

    #[test]
    fn div_by_zero_is_an_error_in_every_position() {
        assert_division_by_zero(div(&[json!(0)]));
        assert_division_by_zero(div(&[json!(1), json!(0)]));
        assert_division_by_zero(div(&[json!(1), json!(-0.0)]));
        assert_division_by_zero(div(&[json!(1), json!(2), json!(0)]));
    }

    #[test]
    fn div_needs_an_argument_and_numbers() {
        assert!(matches!(div(&[]), Err(BuiltinError::ArgError { .. })));
        assert_type_error(div(&[json!("1")]), "/");
        assert_type_error(div(&[json!(1), json!({})]), "/");
    }

    #[test]
    fn mod_basics() {
        assert_eq!(ok(rem, &[json!(7), json!(3)]), json!(1));
        assert_eq!(ok(rem, &[json!(6), json!(3)]), json!(0));
        assert_eq!(ok(rem, &[json!(5.5), json!(2)]), json!(1.5));
    }

    #[test]
    fn mod_takes_the_sign_of_the_dividend() {
        // Truncating remainder, like Rust's `%`, not a floored modulo.
        assert_eq!(ok(rem, &[json!(-7), json!(3)]), json!(-1));
        assert_eq!(ok(rem, &[json!(7), json!(-3)]), json!(1));
    }

    #[test]
    fn mod_by_zero_and_non_numbers() {
        match rem(&[json!(1), json!(0)]) {
            Err(BuiltinError::Failed { function, message }) => {
                assert_eq!(function, "mod");
                assert_eq!(message, "modulo by zero");
            }
            other => panic!("{other:?}"),
        }
        assert_type_error(rem(&[json!("7"), json!(3)]), "mod");
        assert_type_error(rem(&[json!(7), json!(null)]), "mod");
    }

    #[test]
    fn floor_and_ceil() {
        assert_eq!(ok(floor, &[json!(1.7)]), json!(1));
        assert_eq!(ok(floor, &[json!(-1.2)]), json!(-2));
        assert_eq!(ok(floor, &[json!(3)]), json!(3));
        assert_eq!(ok(ceil, &[json!(1.2)]), json!(2));
        assert_eq!(ok(ceil, &[json!(-1.7)]), json!(-1));
        assert_eq!(ok(ceil, &[json!(3)]), json!(3));
        assert_type_error(floor(&[json!("1")]), "floor");
        assert_type_error(ceil(&[json!("1")]), "ceil");
    }

    #[test]
    fn round_to_an_integer_goes_half_away_from_zero() {
        assert_eq!(ok(round, &[json!(2.5)]), json!(3));
        assert_eq!(ok(round, &[json!(-2.5)]), json!(-3));
        assert_eq!(ok(round, &[json!(2.4)]), json!(2));
        assert_eq!(ok(round, &[json!(7)]), json!(7));
    }

    #[test]
    fn round_to_decimal_places() {
        assert_eq!(ok(round, &[json!(1234.5678), json!(2)]), json!(1234.57));
        assert_eq!(ok(round, &[json!(1234.5678), json!(0)]), json!(1235));
        assert_eq!(ok(round, &[json!(1234.5678), json!(-2)]), json!(1200));
    }

    #[test]
    fn round_truncates_fractional_digit_counts() {
        assert_eq!(ok(round, &[json!(1.2345), json!(2.9)]), json!(1.23));
    }

    #[test]
    fn round_rejects_non_numbers() {
        assert_type_error(round(&[json!("1.5")]), "round");
        assert_type_error(round(&[json!(1.5), json!("2")]), "round");
    }

    #[test]
    #[ignore = "bug: round with 309+ digits overflows the 10^digits factor to infinity and returns null instead of the input"]
    fn round_to_more_digits_than_f64_holds_is_the_identity() {
        assert_eq!(ok(round, &[json!(1.5), json!(400)]), json!(1.5));
    }

    #[test]
    fn min_and_max() {
        assert_eq!(ok(min, &[json!(3), json!(1), json!(2)]), json!(1));
        assert_eq!(ok(max, &[json!(3), json!(1), json!(2)]), json!(3));
        assert_eq!(ok(min, &[json!(-0.5), json!(0)]), json!(-0.5));
        assert_eq!(ok(max, &[json!(-0.5), json!(0)]), json!(0));
        assert_eq!(ok(min, &[json!(4)]), json!(4));
        assert_eq!(ok(max, &[json!(4)]), json!(4));
    }

    #[test]
    fn min_and_max_need_numbers() {
        assert!(matches!(min(&[]), Err(BuiltinError::ArgError { .. })));
        assert!(matches!(max(&[]), Err(BuiltinError::ArgError { .. })));
        assert_type_error(min(&[json!(1), json!("0")]), "min");
        assert_type_error(max(&[json!("9"), json!(1)]), "max");
    }

    #[test]
    fn comparisons() {
        let cases: [(Func, [bool; 3]); 4] = [
            // (1, 2), (2, 2), (2, 1)
            (lt, [true, false, false]),
            (le, [true, true, false]),
            (gt, [false, false, true]),
            (ge, [false, true, true]),
        ];
        for (f, want) in cases {
            assert_eq!(ok(f, &[json!(1), json!(2)]), json!(want[0]));
            assert_eq!(ok(f, &[json!(2), json!(2.0)]), json!(want[1]));
            assert_eq!(ok(f, &[json!(2), json!(1)]), json!(want[2]));
        }
    }

    #[test]
    fn comparisons_reject_non_numbers_under_their_own_name() {
        assert_type_error(lt(&[json!("a"), json!("b")]), "<");
        assert_type_error(gt(&[json!(1), json!(null)]), ">");
        assert_type_error(le(&[json!([]), json!(1)]), "<=");
        assert_type_error(ge(&[json!(1), json!(false)]), ">=");
    }

    #[test]
    fn every_builtin_is_always_available() {
        assert_eq!(BUILTINS.len(), 15);
        assert!(BUILTINS.iter().all(|b| b.module.is_none()));
    }
}

// Copyright (c) 2026 Durable Programming, LLC.
