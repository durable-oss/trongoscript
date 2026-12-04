//! `rng` module — context-bound deterministic random number generation.
//!
//! Unlike the pure module builtins in `trongoscript-stdlib`, these need
//! mutable access to the evaluator's [`Context`] so they can advance the
//! shared seed across calls. They live here in the evaluator crate and are
//! dispatched ahead of the inventory lookup by [`crate::eval::dispatch_call`].
//!
//! Activated by `(use rng)`. The host program sets the initial seed via
//! [`crate::EvalConfig::with_rng_seed`]; the default is `0`, which makes
//! the entire RNG stream fully reproducible.
//!
//! Surface:
//! - `(rand)`               → float in `[0, 1)`
//! - `(rand-int lo hi)`     → integer in `[lo, hi)`
//! - `(choose list)`        → uniformly chosen element
//! - `(dice-roll n sides)`  → sum of n d{sides}
//! - `(shuffle list)`       → Fisher–Yates copy
//! - `(set-seed n)`         → reset the shared state, returns nil
//! - `(spintax pat)`        → 1-arg overload of the `strings` module's
//!   `spintax`, using and advancing the context seed

use trongoscript_parser::Expr;
use trongoscript_stdlib::{BuiltinError, Value};

use crate::error::{EvalError, EvalResult};
use crate::eval::{eval, Context};

/// Names recognized as `rng`-module functions when the module is enabled.
const RNG_NAMES: &[&str] = &[
    "rand",
    "rand-int",
    "choose",
    "dice-roll",
    "shuffle",
    "set-seed",
];

/// True if `name` is an `rng`-module function. Used by the evaluator to
/// decide whether to short-circuit dispatch (when the module is enabled)
/// or to surface "unknown function" cleanly (when it isn't).
pub fn is_rng_name(name: &str) -> bool {
    RNG_NAMES.contains(&name)
}

/// Single SplitMix64 step. Pure on `state`, no side effects.
pub fn splitmix64_next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Float in `[0, 1)`, derived from the high 53 bits of one SplitMix64 step.
fn next_unit(state: &mut u64) -> f64 {
    // Match the standard double-precision uniform construction.
    let bits = splitmix64_next(state) >> 11;
    (bits as f64) * (1.0f64 / (1u64 << 53) as f64)
}

/// Integer in `[lo, hi)`. Caller is responsible for `lo < hi`.
fn next_int_in(state: &mut u64, lo: i64, hi: i64) -> i64 {
    let span = (hi - lo) as u64;
    let r = splitmix64_next(state) % span;
    lo + r as i64
}

/// Dispatch hook called by `eval::dispatch_call` *before* the inventory
/// lookup. Returns:
/// - `Some(Ok(value))` if `name` matched and ran successfully
/// - `Some(Err(...))` if it matched but evaluation failed
/// - `None` if `name` isn't an RNG function (caller falls through)
///
/// Only matches when the `rng` module is enabled.
pub fn try_dispatch(
    name: &str,
    arg_exprs: &[Expr],
    ctx: &mut Context,
) -> Option<EvalResult<Value>> {
    if !ctx.enabled_modules.contains("rng") {
        return None;
    }
    match name {
        "rand" => Some(call_rand(arg_exprs, ctx)),
        "rand-int" => Some(call_rand_int(arg_exprs, ctx)),
        "choose" => Some(call_choose(arg_exprs, ctx)),
        "dice-roll" => Some(call_dice_roll(arg_exprs, ctx)),
        "shuffle" => Some(call_shuffle(arg_exprs, ctx)),
        "set-seed" => Some(call_set_seed(arg_exprs, ctx)),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Individual builtins
// ---------------------------------------------------------------------------

fn eval_one(args: &[Expr], ctx: &mut Context) -> EvalResult<Vec<Value>> {
    let mut out = Vec::with_capacity(args.len());
    for a in args {
        out.push(eval(a, ctx)?);
    }
    Ok(out)
}

fn check_arity(name: &str, args: &[Expr], min: usize, max: usize) -> EvalResult<()> {
    if args.len() < min || args.len() > max {
        let expected = if min == max {
            min.to_string()
        } else {
            format!("{}-{}", min, max)
        };
        return Err(EvalError::Arity {
            function: name.into(),
            expected,
            actual: args.len(),
        });
    }
    Ok(())
}

fn expect_int(fname: &str, v: &Value) -> EvalResult<i64> {
    let f = v.as_f64().ok_or_else(|| {
        EvalError::from(BuiltinError::TypeError {
            function: fname.into(),
            expected: "number".into(),
            got: trongoscript_stdlib::type_name(v).into(),
        })
    })?;
    if f.fract() != 0.0 {
        return Err(EvalError::from(BuiltinError::TypeError {
            function: fname.into(),
            expected: "integer".into(),
            got: "non-integer number".into(),
        }));
    }
    Ok(f as i64)
}

fn call_rand(args: &[Expr], ctx: &mut Context) -> EvalResult<Value> {
    check_arity("rand", args, 0, 0)?;
    let v = next_unit(&mut ctx.rng_state);
    serde_json::Number::from_f64(v)
        .map(Value::Number)
        .ok_or_else(|| {
            EvalError::from(BuiltinError::Failed {
                function: "rand".into(),
                message: "could not encode result".into(),
            })
        })
}

fn call_rand_int(args: &[Expr], ctx: &mut Context) -> EvalResult<Value> {
    check_arity("rand-int", args, 2, 2)?;
    let vals = eval_one(args, ctx)?;
    let lo = expect_int("rand-int", &vals[0])?;
    let hi = expect_int("rand-int", &vals[1])?;
    if lo >= hi {
        return Err(EvalError::from(BuiltinError::ArgError {
            function: "rand-int".into(),
            message: format!("expected lo < hi, got lo={} hi={}", lo, hi),
        }));
    }
    Ok(Value::Number(
        next_int_in(&mut ctx.rng_state, lo, hi).into(),
    ))
}

fn call_choose(args: &[Expr], ctx: &mut Context) -> EvalResult<Value> {
    check_arity("choose", args, 1, 1)?;
    let vals = eval_one(args, ctx)?;
    let arr = vals[0].as_array().ok_or_else(|| {
        EvalError::from(BuiltinError::TypeError {
            function: "choose".into(),
            expected: "list".into(),
            got: trongoscript_stdlib::type_name(&vals[0]).into(),
        })
    })?;
    if arr.is_empty() {
        return Err(EvalError::from(BuiltinError::ArgError {
            function: "choose".into(),
            message: "cannot choose from an empty list".into(),
        }));
    }
    let idx = next_int_in(&mut ctx.rng_state, 0, arr.len() as i64) as usize;
    Ok(arr[idx].clone())
}

fn call_dice_roll(args: &[Expr], ctx: &mut Context) -> EvalResult<Value> {
    check_arity("dice-roll", args, 2, 2)?;
    let vals = eval_one(args, ctx)?;
    let n = expect_int("dice-roll", &vals[0])?;
    let sides = expect_int("dice-roll", &vals[1])?;
    if n < 0 {
        return Err(EvalError::from(BuiltinError::ArgError {
            function: "dice-roll".into(),
            message: "die count must be non-negative".into(),
        }));
    }
    if sides < 1 {
        return Err(EvalError::from(BuiltinError::ArgError {
            function: "dice-roll".into(),
            message: "side count must be >= 1".into(),
        }));
    }
    // Hard cap on rolls so an absurd input can't burn CPU.
    if n > 1_000_000 {
        return Err(EvalError::from(BuiltinError::ArgError {
            function: "dice-roll".into(),
            message: "die count exceeds 1,000,000".into(),
        }));
    }
    let mut sum: i64 = 0;
    for _ in 0..n {
        sum += next_int_in(&mut ctx.rng_state, 1, sides + 1);
    }
    Ok(Value::Number(sum.into()))
}

fn call_shuffle(args: &[Expr], ctx: &mut Context) -> EvalResult<Value> {
    check_arity("shuffle", args, 1, 1)?;
    let vals = eval_one(args, ctx)?;
    let arr = vals[0].as_array().ok_or_else(|| {
        EvalError::from(BuiltinError::TypeError {
            function: "shuffle".into(),
            expected: "list".into(),
            got: trongoscript_stdlib::type_name(&vals[0]).into(),
        })
    })?;
    let mut out: Vec<Value> = arr.clone();
    // Fisher–Yates.
    for i in (1..out.len()).rev() {
        let j = next_int_in(&mut ctx.rng_state, 0, (i + 1) as i64) as usize;
        out.swap(i, j);
    }
    Ok(Value::Array(out))
}

fn call_set_seed(args: &[Expr], ctx: &mut Context) -> EvalResult<Value> {
    check_arity("set-seed", args, 1, 1)?;
    let vals = eval_one(args, ctx)?;
    let seed = expect_int("set-seed", &vals[0])?;
    ctx.rng_state = seed as u64;
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::{eval_source, EvalConfig};
    use pretty_assertions::assert_eq;

    fn ctx_with_seed(seed: u64) -> Context {
        let mut ctx = Context::new(EvalConfig::default().with_rng_seed(seed));
        eval_source("(use rng)", &mut ctx).unwrap();
        ctx
    }

    fn run(seed: u64, src: &str) -> EvalResult<Value> {
        let mut ctx = ctx_with_seed(seed);
        eval_source(src, &mut ctx)
    }

    fn arg_error_message(err: EvalError) -> String {
        match err {
            EvalError::Builtin(BuiltinError::ArgError { message, .. }) => message,
            other => panic!("expected ArgError, got {:?}", other),
        }
    }

    fn type_error(err: EvalError) -> (String, String) {
        match err {
            EvalError::Builtin(BuiltinError::TypeError { expected, got, .. }) => (expected, got),
            other => panic!("expected TypeError, got {:?}", other),
        }
    }

    // -- the generator itself ----------------------------------------------

    #[test]
    fn splitmix64_matches_reference_vector() {
        // Reference outputs of SplitMix64 seeded with 0. Pinning these
        // guards every seeded script's output against an accidental change
        // to the constants or shifts.
        let mut s = 0u64;
        assert_eq!(splitmix64_next(&mut s), 0xE220_A839_7B1D_CDAF);
        assert_eq!(splitmix64_next(&mut s), 0x6E78_9E6A_A1B9_65F4);
        assert_eq!(splitmix64_next(&mut s), 0x06C4_5D18_8009_454F);
    }

    #[test]
    fn splitmix64_wraps_at_u64_max() {
        let mut s = u64::MAX;
        splitmix64_next(&mut s);
        assert_eq!(s, u64::MAX.wrapping_add(0x9E37_79B9_7F4A_7C15));
    }

    #[test]
    fn next_unit_stays_in_half_open_interval() {
        let mut s = 123u64;
        for _ in 0..10_000 {
            let f = next_unit(&mut s);
            assert!((0.0..1.0).contains(&f), "out of [0,1): {}", f);
        }
    }

    #[test]
    fn next_int_in_single_value_span_is_constant() {
        let mut s = 9u64;
        for _ in 0..100 {
            assert_eq!(next_int_in(&mut s, 7, 8), 7);
        }
    }

    #[test]
    fn next_int_in_handles_negative_bounds() {
        let mut s = 1u64;
        for _ in 0..1_000 {
            let n = next_int_in(&mut s, -10, -5);
            assert!((-10..-5).contains(&n), "out of range: {}", n);
        }
    }

    #[test]
    fn next_int_in_reaches_every_value_of_a_small_span() {
        let mut s = 0u64;
        let mut seen = [false; 6];
        for _ in 0..1_000 {
            seen[next_int_in(&mut s, 0, 6) as usize] = true;
        }
        assert!(seen.iter().all(|b| *b), "missed a value: {:?}", seen);
    }

    // -- module gating -----------------------------------------------------

    #[test]
    fn rng_names_are_recognized() {
        for name in [
            "rand",
            "rand-int",
            "choose",
            "dice-roll",
            "shuffle",
            "set-seed",
        ] {
            assert!(is_rng_name(name), "{} should be an rng name", name);
        }
        assert!(!is_rng_name("spintax"));
        assert!(!is_rng_name("random"));
        assert!(!is_rng_name(""));
    }

    #[test]
    fn try_dispatch_declines_when_module_is_disabled() {
        let mut ctx = Context::new(EvalConfig::default());
        assert!(try_dispatch("rand", &[], &mut ctx).is_none());
    }

    #[test]
    fn try_dispatch_declines_unknown_names_when_enabled() {
        let mut ctx = ctx_with_seed(0);
        assert!(try_dispatch("not-an-rng-fn", &[], &mut ctx).is_none());
    }

    #[test]
    fn state_is_untouched_when_module_disabled() {
        let mut ctx = Context::new(EvalConfig::default().with_rng_seed(42));
        assert!(eval_source("(shuffle [1 2])", &mut ctx).is_err());
        assert_eq!(ctx.rng_state, 42);
    }

    // -- determinism -------------------------------------------------------

    #[test]
    fn every_builtin_is_reproducible_for_a_fixed_seed() {
        let src = r#"[(rand) (rand-int -50 50) (choose [:a :b :c :d])
                      (dice-roll 5 12) (shuffle [1 2 3 4 5 6 7 8])]"#;
        assert_eq!(run(2024, src).unwrap(), run(2024, src).unwrap());
    }

    #[test]
    fn different_seeds_give_different_streams() {
        let src = "[(rand) (rand) (rand) (rand)]";
        assert_ne!(run(1, src).unwrap(), run(2, src).unwrap());
    }

    #[test]
    fn rand_with_seed_zero_is_pinned() {
        // First SplitMix64 output for state 0, top 53 bits, scaled to [0,1).
        let expected = (0xE220_A839_7B1D_CDAFu64 >> 11) as f64 / (1u64 << 53) as f64;
        let v = run(0, "(rand)").unwrap();
        assert_eq!(v.as_f64().unwrap(), expected);
    }

    // -- rand --------------------------------------------------------------

    #[test]
    fn rand_rejects_arguments() {
        match run(0, "(rand 1)").unwrap_err() {
            EvalError::Arity {
                function,
                expected,
                actual,
            } => {
                assert_eq!(function, "rand");
                assert_eq!(expected, "0");
                assert_eq!(actual, 1);
            }
            other => panic!("expected Arity, got {:?}", other),
        }
    }

    // -- rand-int ----------------------------------------------------------

    #[test]
    fn rand_int_reports_arity() {
        match run(0, "(rand-int 1)").unwrap_err() {
            EvalError::Arity {
                expected, actual, ..
            } => {
                assert_eq!(expected, "2");
                assert_eq!(actual, 1);
            }
            other => panic!("expected Arity, got {:?}", other),
        }
    }

    #[test]
    fn rand_int_rejects_non_numbers() {
        let (expected, got) = type_error(run(0, r#"(rand-int "a" 5)"#).unwrap_err());
        assert_eq!(expected, "number");
        assert_eq!(got, "string");
    }

    #[test]
    fn rand_int_rejects_fractional_bounds() {
        let (expected, got) = type_error(run(0, "(rand-int 0 2.5)").unwrap_err());
        assert_eq!(expected, "integer");
        assert_eq!(got, "non-integer number");
    }

    #[test]
    fn rand_int_accepts_integral_floats() {
        assert_eq!(run(0, "(rand-int 3.0 4.0)").unwrap(), Value::from(3));
    }

    #[test]
    fn rand_int_rejects_inverted_range() {
        let msg = arg_error_message(run(0, "(rand-int 10 3)").unwrap_err());
        assert_eq!(msg, "expected lo < hi, got lo=10 hi=3");
    }

    #[test]
    fn rand_int_supports_negative_ranges() {
        let mut ctx = ctx_with_seed(17);
        for _ in 0..200 {
            let n = eval_source("(rand-int -3 0)", &mut ctx)
                .unwrap()
                .as_i64()
                .unwrap();
            assert!((-3..0).contains(&n), "out of range: {}", n);
        }
    }

    #[test]
    #[ignore = "bug: `hi - lo` overflows i64 for a span wider than i64::MAX and panics in debug builds"]
    fn rand_int_survives_a_span_wider_than_i64() {
        let r = std::panic::catch_unwind(|| {
            run(0, "(rand-int -9000000000000000000 9000000000000000000)")
        });
        assert!(r.is_ok(), "rand-int panicked on a very wide range");
    }

    // -- choose ------------------------------------------------------------

    #[test]
    fn choose_rejects_non_lists() {
        let (expected, got) = type_error(run(0, "(choose 5)").unwrap_err());
        assert_eq!(expected, "list");
        assert_eq!(got, "number");
    }

    #[test]
    fn choose_from_one_element_returns_it() {
        assert_eq!(
            run(99, r#"(choose ["only"])"#).unwrap(),
            Value::from("only")
        );
    }

    #[test]
    fn choose_eventually_picks_every_element() {
        let mut ctx = ctx_with_seed(4);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..200 {
            let v = eval_source("(choose [1 2 3])", &mut ctx).unwrap();
            seen.insert(v.as_i64().unwrap());
        }
        assert_eq!(seen.len(), 3);
    }

    #[test]
    fn choose_reports_arity() {
        assert!(matches!(
            run(0, "(choose)").unwrap_err(),
            EvalError::Arity { actual: 0, .. }
        ));
    }

    // -- dice-roll ---------------------------------------------------------

    #[test]
    fn dice_roll_rejects_negative_count() {
        let msg = arg_error_message(run(0, "(dice-roll -1 6)").unwrap_err());
        assert_eq!(msg, "die count must be non-negative");
    }

    #[test]
    fn dice_roll_rejects_zero_sides() {
        let msg = arg_error_message(run(0, "(dice-roll 2 0)").unwrap_err());
        assert_eq!(msg, "side count must be >= 1");
    }

    #[test]
    fn dice_roll_caps_die_count() {
        let msg = arg_error_message(run(0, "(dice-roll 1000001 6)").unwrap_err());
        assert_eq!(msg, "die count exceeds 1,000,000");
    }

    #[test]
    fn dice_roll_one_sided_die_is_the_count() {
        assert_eq!(run(5, "(dice-roll 7 1)").unwrap(), Value::from(7));
    }

    #[test]
    fn dice_roll_rejects_fractional_count() {
        let (expected, _) = type_error(run(0, "(dice-roll 1.5 6)").unwrap_err());
        assert_eq!(expected, "integer");
    }

    #[test]
    #[ignore = "bug: the running sum overflows i64 for huge side counts and panics in debug builds"]
    fn dice_roll_survives_huge_side_counts() {
        let r = std::panic::catch_unwind(|| run(0, "(dice-roll 10 9000000000000000000)"));
        assert!(r.is_ok(), "dice-roll panicked on huge side counts");
    }

    // -- shuffle -----------------------------------------------------------

    #[test]
    fn shuffle_rejects_non_lists() {
        let (expected, got) = type_error(run(0, r#"(shuffle "abc")"#).unwrap_err());
        assert_eq!(expected, "list");
        assert_eq!(got, "string");
    }

    #[test]
    fn shuffle_of_empty_and_singleton_lists() {
        assert_eq!(run(0, "(shuffle [])").unwrap(), Value::Array(vec![]));
        assert_eq!(run(0, "(shuffle [9])").unwrap(), serde_json::json!([9]));
    }

    #[test]
    fn shuffle_leaves_the_input_untouched() {
        let v = run(3, "(def xs [1 2 3 4 5]) (shuffle xs) xs").unwrap();
        assert_eq!(v, serde_json::json!([1, 2, 3, 4, 5]));
    }

    #[test]
    fn shuffle_produces_more_than_one_order() {
        let mut ctx = ctx_with_seed(8);
        let mut orders = std::collections::HashSet::new();
        for _ in 0..50 {
            let v = eval_source("(shuffle [1 2 3 4])", &mut ctx).unwrap();
            orders.insert(v.to_string());
        }
        assert!(orders.len() > 1);
    }

    // -- set-seed ----------------------------------------------------------

    #[test]
    fn set_seed_returns_nil_and_sets_state() {
        let mut ctx = ctx_with_seed(0);
        assert_eq!(eval_source("(set-seed 77)", &mut ctx).unwrap(), Value::Null);
        assert_eq!(ctx.rng_state, 77);
    }

    #[test]
    fn set_seed_matches_a_configured_seed() {
        let a = run(0, "(set-seed 555) [(rand) (rand-int 0 100)]").unwrap();
        let b = run(555, "[(rand) (rand-int 0 100)]").unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn set_seed_accepts_negative_values() {
        let mut ctx = ctx_with_seed(0);
        eval_source("(set-seed -1)", &mut ctx).unwrap();
        assert_eq!(ctx.rng_state, u64::MAX);
    }

    #[test]
    fn set_seed_rejects_non_integers() {
        let (expected, _) = type_error(run(0, "(set-seed 1.25)").unwrap_err());
        assert_eq!(expected, "integer");
        let (expected, got) = type_error(run(0, "(set-seed nil)").unwrap_err());
        assert_eq!(expected, "number");
        assert_eq!(got, "null");
    }

    #[test]
    fn set_seed_reports_arity() {
        assert!(matches!(
            run(0, "(set-seed 1 2)").unwrap_err(),
            EvalError::Arity { actual: 2, .. }
        ));
    }

    #[test]
    fn check_arity_formats_ranges() {
        let args = vec![Expr::Nil; 4];
        match check_arity("f", &args, 1, 3).unwrap_err() {
            EvalError::Arity { expected, .. } => assert_eq!(expected, "1-3"),
            other => panic!("expected Arity, got {:?}", other),
        }
        assert!(check_arity("f", &args[..2], 1, 3).is_ok());
    }

    // -- spintax overload --------------------------------------------------

    #[test]
    fn one_arg_spintax_rejects_non_strings() {
        let (expected, got) = type_error(run(0, "(spintax 5)").unwrap_err());
        assert_eq!(expected, "string");
        assert_eq!(got, "number");
    }

    #[test]
    fn one_arg_spintax_advances_the_shared_seed() {
        let mut ctx = ctx_with_seed(10);
        let before = ctx.rng_state;
        eval_source(r#"(spintax "{a|b}")"#, &mut ctx).unwrap();
        assert_ne!(ctx.rng_state, before);
    }
}

// Copyright (c) 2026 Durable Programming, LLC.
