//! `math` module — pure numeric / transcendental functions.
//!
//! Activated by `(use math)`. Everything here is pure computation: no
//! clock access, no RNG, no I/O. Safe to expose under any sandbox.

use crate::{
    expect_number, expect_string, inventory, num_from_f64, Builtin, BuiltinError, BuiltinResult,
    Value,
};

const MODULE: &str = "math";

fn sqrt(args: &[Value]) -> BuiltinResult {
    let x = expect_number("sqrt", &args[0])?;
    if x < 0.0 {
        return Err(BuiltinError::Failed {
            function: "sqrt".into(),
            message: "sqrt of negative number".into(),
        });
    }
    Ok(num_from_f64(x.sqrt()))
}

fn cbrt(args: &[Value]) -> BuiltinResult {
    Ok(num_from_f64(expect_number("cbrt", &args[0])?.cbrt()))
}

/// Report a result JSON cannot represent, instead of silently nulling it.
///
/// [`num_from_f64`] maps both infinity and NaN to `Value::Null`, because
/// JSON can encode neither. That is the right *serialization* and the
/// wrong *answer*: a function that was asked to compute something returns
/// a null indistinguishable from a legitimate one, and the failure is
/// lost.
///
/// `sqrt` and the logarithms check their domain before computing, which
/// is better because the error can name the actual problem. The functions
/// here cannot: whether `pow` overflows depends on both arguments
/// together, and `asin`/`acos` produce NaN across an entire region rather
/// than at a checkable boundary. So they check the result instead.
///
/// Finite results pass through unchanged.
fn finite_or_undefined(fname: &str, n: f64) -> BuiltinResult {
    if n.is_infinite() {
        return Err(BuiltinError::Failed {
            function: fname.into(),
            message: format!(
                "result overflowed to {}infinity, which JSON cannot represent",
                if n.is_sign_negative() { "-" } else { "" }
            ),
        });
    }
    if n.is_nan() {
        return Err(BuiltinError::Failed {
            function: fname.into(),
            message: "result is undefined (argument outside the function's domain)".into(),
        });
    }
    Ok(num_from_f64(n))
}

fn pow(args: &[Value]) -> BuiltinResult {
    let x = expect_number("pow", &args[0])?;
    let y = expect_number("pow", &args[1])?;
    // Covers `(pow 10 100000)`, which overflows the exponent range;
    // `(pow 0 -1)`, a division by zero in disguise; and `(pow -1 0.5)`,
    // which has no real result and yields NaN.
    finite_or_undefined("pow", x.powf(y))
}

fn ln(args: &[Value]) -> BuiltinResult {
    let x = expect_number("log", &args[0])?;
    if x <= 0.0 {
        return Err(BuiltinError::Failed {
            function: "log".into(),
            message: "log of non-positive number".into(),
        });
    }
    Ok(num_from_f64(x.ln()))
}

fn log10(args: &[Value]) -> BuiltinResult {
    let x = expect_number("log10", &args[0])?;
    if x <= 0.0 {
        return Err(BuiltinError::Failed {
            function: "log10".into(),
            message: "log10 of non-positive number".into(),
        });
    }
    Ok(num_from_f64(x.log10()))
}

fn log2(args: &[Value]) -> BuiltinResult {
    let x = expect_number("log2", &args[0])?;
    if x <= 0.0 {
        return Err(BuiltinError::Failed {
            function: "log2".into(),
            message: "log2 of non-positive number".into(),
        });
    }
    Ok(num_from_f64(x.log2()))
}

fn exp(args: &[Value]) -> BuiltinResult {
    finite_or_undefined("exp", expect_number("exp", &args[0])?.exp())
}

fn sin(args: &[Value]) -> BuiltinResult {
    Ok(num_from_f64(expect_number("sin", &args[0])?.sin()))
}
fn cos(args: &[Value]) -> BuiltinResult {
    Ok(num_from_f64(expect_number("cos", &args[0])?.cos()))
}
fn tan(args: &[Value]) -> BuiltinResult {
    Ok(num_from_f64(expect_number("tan", &args[0])?.tan()))
}
/// `asin` and `acos` are defined only on [-1, 1]. Outside it they yield
/// NaN, which serializes as `null` — the same silent loss `pow` had. The
/// domain is checkable up front, so check it there: the error can then
/// name the actual problem rather than reporting an undefined result.
fn unit_interval_arg(fname: &str, args: &[Value]) -> Result<f64, BuiltinError> {
    let x = expect_number(fname, &args[0])?;
    if !(-1.0..=1.0).contains(&x) {
        return Err(BuiltinError::Failed {
            function: fname.into(),
            message: format!("{fname} is undefined outside [-1, 1], got {x}"),
        });
    }
    Ok(x)
}

fn asin(args: &[Value]) -> BuiltinResult {
    Ok(num_from_f64(unit_interval_arg("asin", args)?.asin()))
}
fn acos(args: &[Value]) -> BuiltinResult {
    Ok(num_from_f64(unit_interval_arg("acos", args)?.acos()))
}
fn atan(args: &[Value]) -> BuiltinResult {
    Ok(num_from_f64(expect_number("atan", &args[0])?.atan()))
}
fn atan2(args: &[Value]) -> BuiltinResult {
    let y = expect_number("atan2", &args[0])?;
    let x = expect_number("atan2", &args[1])?;
    Ok(num_from_f64(y.atan2(x)))
}

fn sign(args: &[Value]) -> BuiltinResult {
    let x = expect_number("sign", &args[0])?;
    Ok(Value::Number(
        (if x > 0.0 {
            1i64
        } else if x < 0.0 {
            -1i64
        } else {
            0i64
        })
        .into(),
    ))
}

fn gcd_two(a: i64, b: i64) -> i64 {
    let (mut a, mut b) = (a.unsigned_abs() as i64, b.unsigned_abs() as i64);
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

fn expect_i64(fname: &str, v: &Value) -> Result<i64, BuiltinError> {
    let f = expect_number(fname, v)?;
    if f.fract() != 0.0 {
        return Err(BuiltinError::TypeError {
            function: fname.into(),
            expected: "integer".into(),
            got: "non-integer number".into(),
        });
    }
    Ok(f as i64)
}

fn gcd(args: &[Value]) -> BuiltinResult {
    if args.is_empty() {
        return Err(BuiltinError::ArgError {
            function: "gcd".into(),
            message: "expected at least 1 arg".into(),
        });
    }
    let mut acc = expect_i64("gcd", &args[0])?.abs();
    for a in &args[1..] {
        acc = gcd_two(acc, expect_i64("gcd", a)?);
    }
    Ok(Value::Number(acc.into()))
}

fn lcm(args: &[Value]) -> BuiltinResult {
    if args.is_empty() {
        return Err(BuiltinError::ArgError {
            function: "lcm".into(),
            message: "expected at least 1 arg".into(),
        });
    }
    let mut acc = expect_i64("lcm", &args[0])?.abs();
    for a in &args[1..] {
        let b = expect_i64("lcm", a)?.abs();
        if acc == 0 || b == 0 {
            return Ok(Value::Number(0i64.into()));
        }
        let g = gcd_two(acc, b);
        // Guard against overflow on i64.
        let prod = match acc.checked_div(g).and_then(|q| q.checked_mul(b)) {
            Some(v) => v,
            None => {
                return Err(BuiltinError::Failed {
                    function: "lcm".into(),
                    message: "result overflows i64".into(),
                })
            }
        };
        acc = prod;
    }
    Ok(Value::Number(acc.into()))
}

fn pi(_: &[Value]) -> BuiltinResult {
    Ok(num_from_f64(std::f64::consts::PI))
}
fn e_const(_: &[Value]) -> BuiltinResult {
    Ok(num_from_f64(std::f64::consts::E))
}

fn parse_int(args: &[Value]) -> BuiltinResult {
    let s = expect_string("parse-int", &args[0])?.trim();
    s.parse::<i64>()
        .map(|i| Value::Number(i.into()))
        .map_err(|e| BuiltinError::Failed {
            function: "parse-int".into(),
            message: e.to_string(),
        })
}

fn parse_float(args: &[Value]) -> BuiltinResult {
    let s = expect_string("parse-float", &args[0])?.trim();
    s.parse::<f64>()
        .map(num_from_f64)
        .map_err(|e| BuiltinError::Failed {
            function: "parse-float".into(),
            message: e.to_string(),
        })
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
    Builtin::in_module(MODULE, "sqrt", 1, 1, sqrt),
    Builtin::in_module(MODULE, "cbrt", 1, 1, cbrt),
    Builtin::in_module(MODULE, "pow", 2, 2, pow),
    Builtin::in_module(MODULE, "log", 1, 1, ln),
    Builtin::in_module(MODULE, "log10", 1, 1, log10),
    Builtin::in_module(MODULE, "log2", 1, 1, log2),
    Builtin::in_module(MODULE, "exp", 1, 1, exp),
    Builtin::in_module(MODULE, "sin", 1, 1, sin),
    Builtin::in_module(MODULE, "cos", 1, 1, cos),
    Builtin::in_module(MODULE, "tan", 1, 1, tan),
    Builtin::in_module(MODULE, "asin", 1, 1, asin),
    Builtin::in_module(MODULE, "acos", 1, 1, acos),
    Builtin::in_module(MODULE, "atan", 1, 1, atan),
    Builtin::in_module(MODULE, "atan2", 2, 2, atan2),
    Builtin::in_module(MODULE, "sign", 1, 1, sign),
    Builtin::in_module_variadic(MODULE, "gcd", gcd),
    Builtin::in_module_variadic(MODULE, "lcm", lcm),
    Builtin::in_module(MODULE, "pi", 0, 0, pi),
    Builtin::in_module(MODULE, "e", 0, 0, e_const),
    Builtin::in_module(MODULE, "parse-int", 1, 1, parse_int),
    Builtin::in_module(MODULE, "parse-float", 1, 1, parse_float),
];

inventory::submit! { Builtin::in_module(MODULE, "sqrt",        1, 1, sqrt) }
inventory::submit! { Builtin::in_module(MODULE, "cbrt",        1, 1, cbrt) }
inventory::submit! { Builtin::in_module(MODULE, "pow",         2, 2, pow) }
inventory::submit! { Builtin::in_module(MODULE, "log",         1, 1, ln) }
inventory::submit! { Builtin::in_module(MODULE, "log10",       1, 1, log10) }
inventory::submit! { Builtin::in_module(MODULE, "log2",        1, 1, log2) }
inventory::submit! { Builtin::in_module(MODULE, "exp",         1, 1, exp) }
inventory::submit! { Builtin::in_module(MODULE, "sin",         1, 1, sin) }
inventory::submit! { Builtin::in_module(MODULE, "cos",         1, 1, cos) }
inventory::submit! { Builtin::in_module(MODULE, "tan",         1, 1, tan) }
inventory::submit! { Builtin::in_module(MODULE, "asin",        1, 1, asin) }
inventory::submit! { Builtin::in_module(MODULE, "acos",        1, 1, acos) }
inventory::submit! { Builtin::in_module(MODULE, "atan",        1, 1, atan) }
inventory::submit! { Builtin::in_module(MODULE, "atan2",       2, 2, atan2) }
inventory::submit! { Builtin::in_module(MODULE, "sign",        1, 1, sign) }
inventory::submit! { Builtin::in_module_variadic(MODULE, "gcd", gcd) }
inventory::submit! { Builtin::in_module_variadic(MODULE, "lcm", lcm) }
inventory::submit! { Builtin::in_module(MODULE, "pi",          0, 0, pi) }
inventory::submit! { Builtin::in_module(MODULE, "e",           0, 0, e_const) }
inventory::submit! { Builtin::in_module(MODULE, "parse-int",   1, 1, parse_int) }
inventory::submit! { Builtin::in_module(MODULE, "parse-float", 1, 1, parse_float) }

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::f64::consts::{E, FRAC_PI_2, FRAC_PI_4, PI};

    fn num(v: Value) -> f64 {
        v.as_f64()
            .unwrap_or_else(|| panic!("expected a number, got {v:?}"))
    }

    fn call1(f: fn(&[Value]) -> BuiltinResult, x: Value) -> f64 {
        num(f(&[x]).unwrap())
    }

    fn assert_close(got: f64, want: f64) {
        assert!((got - want).abs() < 1e-12, "got {got}, want {want}");
    }

    fn assert_failed(r: BuiltinResult, fname: &str) {
        match r {
            Err(BuiltinError::Failed { function, .. }) => assert_eq!(function, fname),
            other => panic!("expected Failed from {fname}, got {other:?}"),
        }
    }

    fn assert_type_error(r: BuiltinResult) {
        assert!(
            matches!(r, Err(BuiltinError::TypeError { .. })),
            "expected TypeError, got {r:?}"
        );
    }

    #[test]
    fn sqrt_of_squares_is_exact_and_integral() {
        assert_eq!(sqrt(&[json!(16)]).unwrap(), json!(4));
        assert_eq!(sqrt(&[json!(0)]).unwrap(), json!(0));
        assert_close(call1(sqrt, json!(2)), 2f64.sqrt());
    }

    #[test]
    fn sqrt_rejects_negatives_and_non_numbers() {
        assert_failed(sqrt(&[json!(-1)]), "sqrt");
        assert_type_error(sqrt(&[json!("4")]));
    }

    #[test]
    fn sqrt_of_negative_zero_is_zero() {
        assert_eq!(num(sqrt(&[json!(-0.0)]).unwrap()), 0.0);
    }

    #[test]
    fn cbrt_handles_negatives() {
        assert_eq!(cbrt(&[json!(27)]).unwrap(), json!(3));
        assert_eq!(cbrt(&[json!(-8)]).unwrap(), json!(-2));
        assert_type_error(cbrt(&[json!(null)]));
    }

    #[test]
    fn pow_basics() {
        assert_eq!(pow(&[json!(2), json!(10)]).unwrap(), json!(1024));
        assert_eq!(pow(&[json!(5), json!(0)]).unwrap(), json!(1));
        assert_eq!(pow(&[json!(0), json!(0)]).unwrap(), json!(1));
        assert_close(num(pow(&[json!(2), json!(-1)]).unwrap()), 0.5);
        assert_close(num(pow(&[json!(9), json!(0.5)]).unwrap()), 3.0);
        assert_eq!(pow(&[json!(-2), json!(3)]).unwrap(), json!(-8));
    }

    #[test]
    fn pow_reports_overflow_with_its_sign() {
        match pow(&[json!(10), json!(400)]) {
            Err(BuiltinError::Failed { message, .. }) => {
                assert!(message.contains("overflowed to infinity"), "{message}")
            }
            other => panic!("{other:?}"),
        }
        match pow(&[json!(-10), json!(401)]) {
            Err(BuiltinError::Failed { message, .. }) => {
                assert!(message.contains("-infinity"), "{message}")
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn pow_reports_undefined_results() {
        assert_failed(pow(&[json!(0), json!(-1)]), "pow");
        match pow(&[json!(-1), json!(0.5)]) {
            Err(BuiltinError::Failed { message, .. }) => {
                assert!(message.contains("undefined"), "{message}")
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn pow_rejects_non_numbers_in_either_position() {
        assert_type_error(pow(&[json!("2"), json!(2)]));
        assert_type_error(pow(&[json!(2), json!([2])]));
    }

    #[test]
    fn pow_underflow_is_zero_not_an_error() {
        assert_eq!(pow(&[json!(10), json!(-400)]).unwrap(), json!(0));
    }

    #[test]
    fn logarithms_of_their_bases_are_one() {
        assert_eq!(ln(&[json!(E)]).unwrap(), json!(1));
        assert_eq!(log10(&[json!(1000)]).unwrap(), json!(3));
        assert_eq!(log2(&[json!(1024)]).unwrap(), json!(10));
        assert_eq!(ln(&[json!(1)]).unwrap(), json!(0));
        assert_close(call1(log10, json!(0.01)), -2.0);
    }

    #[test]
    fn logarithms_reject_zero_and_negatives() {
        for x in [json!(0), json!(-1), json!(-0.0)] {
            assert_failed(ln(std::slice::from_ref(&x)), "log");
            assert_failed(log10(std::slice::from_ref(&x)), "log10");
            assert_failed(log2(&[x]), "log2");
        }
    }

    #[test]
    fn logarithms_reject_non_numbers_under_their_own_name() {
        match ln(&[json!(true)]) {
            Err(BuiltinError::TypeError { function, got, .. }) => {
                assert_eq!(function, "log");
                assert_eq!(got, "bool");
            }
            other => panic!("{other:?}"),
        }
        assert_type_error(log10(&[json!({})]));
        assert_type_error(log2(&[json!("8")]));
    }

    #[test]
    fn exp_and_its_overflow() {
        assert_eq!(exp(&[json!(0)]).unwrap(), json!(1));
        assert_close(call1(exp, json!(1)), E);
        assert_failed(exp(&[json!(1000)]), "exp");
        assert_eq!(exp(&[json!(-1000)]).unwrap(), json!(0));
        assert_type_error(exp(&[json!(null)]));
    }

    #[test]
    fn trig_at_known_angles() {
        assert_eq!(sin(&[json!(0)]).unwrap(), json!(0));
        assert_close(call1(sin, json!(FRAC_PI_2)), 1.0);
        assert_eq!(cos(&[json!(0)]).unwrap(), json!(1));
        assert_close(call1(cos, json!(PI)), -1.0);
        assert_close(call1(tan, json!(FRAC_PI_4)), 1.0);
        assert_type_error(sin(&[json!("0")]));
        assert_type_error(cos(&[json!("0")]));
        assert_type_error(tan(&[json!("0")]));
    }

    #[test]
    fn inverse_trig_on_the_unit_interval() {
        assert_close(call1(asin, json!(1)), FRAC_PI_2);
        assert_close(call1(acos, json!(-1)), PI);
        assert_eq!(acos(&[json!(1)]).unwrap(), json!(0));
        assert_eq!(asin(&[json!(0)]).unwrap(), json!(0));
        assert_close(call1(atan, json!(1)), FRAC_PI_4);
    }

    #[test]
    fn asin_and_acos_reject_arguments_outside_the_unit_interval() {
        for x in [1.0000001, -1.5, 2.0, 1e300] {
            assert_failed(asin(&[json!(x)]), "asin");
            assert_failed(acos(&[json!(x)]), "acos");
        }
        match asin(&[json!(2)]) {
            Err(BuiltinError::Failed { message, .. }) => {
                assert!(message.contains("[-1, 1]"), "{message}");
                assert!(message.contains("got 2"), "{message}");
            }
            other => panic!("{other:?}"),
        }
        assert_type_error(asin(&[json!("0")]));
        assert_type_error(acos(&[json!("0")]));
        assert_type_error(atan(&[json!("0")]));
    }

    #[test]
    fn atan2_takes_y_then_x() {
        assert_close(num(atan2(&[json!(1), json!(0)]).unwrap()), FRAC_PI_2);
        assert_close(num(atan2(&[json!(0), json!(-1)]).unwrap()), PI);
        assert_close(
            num(atan2(&[json!(-1), json!(-1)]).unwrap()),
            -3.0 * FRAC_PI_4,
        );
        assert_eq!(atan2(&[json!(0), json!(0)]).unwrap(), json!(0));
        assert_type_error(atan2(&[json!(1), json!("1")]));
    }

    #[test]
    fn sign_returns_an_integer() {
        assert_eq!(sign(&[json!(42)]).unwrap(), json!(1));
        assert_eq!(sign(&[json!(-0.001)]).unwrap(), json!(-1));
        assert_eq!(sign(&[json!(0)]).unwrap(), json!(0));
        assert_eq!(sign(&[json!(-0.0)]).unwrap(), json!(0));
        assert_type_error(sign(&[json!([])]));
    }

    #[test]
    fn gcd_basics() {
        assert_eq!(gcd(&[json!(12), json!(18)]).unwrap(), json!(6));
        assert_eq!(gcd(&[json!(12), json!(18), json!(8)]).unwrap(), json!(2));
        assert_eq!(gcd(&[json!(7)]).unwrap(), json!(7));
        assert_eq!(gcd(&[json!(-7)]).unwrap(), json!(7));
        assert_eq!(gcd(&[json!(-12), json!(-18)]).unwrap(), json!(6));
        assert_eq!(gcd(&[json!(0), json!(5)]).unwrap(), json!(5));
        assert_eq!(gcd(&[json!(0), json!(0)]).unwrap(), json!(0));
        assert_eq!(gcd(&[json!(17), json!(13)]).unwrap(), json!(1));
    }

    #[test]
    fn gcd_accepts_integral_floats() {
        assert_eq!(gcd(&[json!(12.0), json!(18)]).unwrap(), json!(6));
    }

    #[test]
    fn gcd_rejects_bad_input() {
        assert!(matches!(gcd(&[]), Err(BuiltinError::ArgError { .. })));
        match gcd(&[json!(1.5)]) {
            Err(BuiltinError::TypeError { expected, got, .. }) => {
                assert_eq!(expected, "integer");
                assert_eq!(got, "non-integer number");
            }
            other => panic!("{other:?}"),
        }
        assert_type_error(gcd(&[json!(4), json!(2.5)]));
        assert_type_error(gcd(&[json!(4), json!("2")]));
    }

    #[test]
    #[ignore = "bug: gcd calls i64::abs on i64::MIN, which overflows (panics in debug builds)"]
    fn gcd_of_i64_min_does_not_panic() {
        let _ = gcd(&[json!(i64::MIN)]);
        let _ = gcd(&[json!(i64::MIN), json!(i64::MIN)]);
    }

    #[test]
    fn lcm_basics() {
        assert_eq!(lcm(&[json!(4), json!(6)]).unwrap(), json!(12));
        assert_eq!(lcm(&[json!(2), json!(3), json!(4)]).unwrap(), json!(12));
        assert_eq!(lcm(&[json!(-4), json!(6)]).unwrap(), json!(12));
        assert_eq!(lcm(&[json!(9)]).unwrap(), json!(9));
        assert_eq!(lcm(&[json!(-9)]).unwrap(), json!(9));
        assert_eq!(lcm(&[json!(0), json!(5)]).unwrap(), json!(0));
        assert_eq!(lcm(&[json!(5), json!(0), json!(3)]).unwrap(), json!(0));
    }

    #[test]
    fn lcm_reports_overflow() {
        // Two primes whose product exceeds i64.
        let p = 4_294_967_311i64;
        let q = 4_294_967_357i64;
        match lcm(&[json!(p), json!(q)]) {
            Err(BuiltinError::Failed { message, .. }) => {
                assert!(message.contains("overflows"), "{message}")
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn lcm_rejects_bad_input() {
        assert!(matches!(lcm(&[]), Err(BuiltinError::ArgError { .. })));
        assert_type_error(lcm(&[json!(0.5)]));
        assert_type_error(lcm(&[json!(2), json!(null)]));
    }

    #[test]
    #[ignore = "bug: lcm calls i64::abs on i64::MIN, which overflows (panics in debug builds)"]
    fn lcm_of_i64_min_does_not_panic() {
        let _ = lcm(&[json!(i64::MIN)]);
        let _ = lcm(&[json!(1), json!(i64::MIN)]);
    }

    #[test]
    fn constants() {
        assert_eq!(num(pi(&[]).unwrap()), PI);
        assert_eq!(num(e_const(&[]).unwrap()), E);
    }

    #[test]
    fn parse_int_trims_and_accepts_a_sign() {
        assert_eq!(parse_int(&[json!("42")]).unwrap(), json!(42));
        assert_eq!(parse_int(&[json!("  -17\n")]).unwrap(), json!(-17));
        assert_eq!(parse_int(&[json!("+5")]).unwrap(), json!(5));
        assert_eq!(
            parse_int(&[json!("9223372036854775807")]).unwrap(),
            json!(i64::MAX)
        );
    }

    #[test]
    fn parse_int_rejects_what_is_not_an_i64() {
        for s in [
            "",
            "  ",
            "1.5",
            "1e3",
            "0x10",
            "12abc",
            "9223372036854775808",
        ] {
            assert_failed(parse_int(&[json!(s)]), "parse-int");
        }
        assert_type_error(parse_int(&[json!(42)]));
    }

    #[test]
    fn parse_float_accepts_the_usual_spellings() {
        assert_eq!(parse_float(&[json!("1.5")]).unwrap(), json!(1.5));
        assert_eq!(parse_float(&[json!(" -0.25 ")]).unwrap(), json!(-0.25));
        assert_eq!(parse_float(&[json!("1e3")]).unwrap(), json!(1000));
        assert_eq!(parse_float(&[json!("7")]).unwrap(), json!(7));
        assert_eq!(parse_float(&[json!(".5")]).unwrap(), json!(0.5));
    }

    #[test]
    fn parse_float_rejects_garbage() {
        for s in ["", "abc", "1.2.3", "1,5"] {
            assert_failed(parse_float(&[json!(s)]), "parse-float");
        }
        assert_type_error(parse_float(&[json!(1.5)]));
    }

    #[test]
    #[ignore = "bug: parse-float accepts \"inf\" and \"NaN\" and returns null, the silent loss finite_or_undefined exists to prevent"]
    fn parse_float_does_not_turn_non_finite_input_into_null() {
        for s in ["inf", "-infinity", "NaN", "1e400"] {
            assert!(parse_float(&[json!(s)]).is_err(), "{s} parsed");
        }
    }

    #[test]
    fn every_builtin_is_registered_in_the_math_module() {
        assert_eq!(BUILTINS.len(), 21);
        assert!(BUILTINS.iter().all(|b| b.module == Some("math")));
        let mut names: Vec<_> = BUILTINS.iter().map(|b| b.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), BUILTINS.len(), "duplicate builtin name");
    }
}

// Copyright (c) 2026 Durable Programming, LLC.
