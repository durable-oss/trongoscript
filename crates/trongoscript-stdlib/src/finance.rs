//! `finance` module — common financial functions (Excel-flavored).
//!
//! Activated by `(use finance)`. All functions are pure arithmetic and
//! convergence routines — no I/O, no clock.
//!
//! Conventions follow standard spreadsheet semantics: `rate` is the
//! per-period interest rate, `nper` the number of periods, cash *outflows*
//! (e.g. loan payments) are negative, inflows positive. `type` (last arg,
//! optional, default 0) selects end-of-period (0) vs. beginning-of-period
//! (1) payments.

use crate::{expect_number, inventory, num_from_f64, Builtin, BuiltinError, BuiltinResult, Value};

const MODULE: &str = "finance";

fn opt_arg(args: &[Value], i: usize, default: f64, fname: &str) -> Result<f64, BuiltinError> {
    if i < args.len() {
        expect_number(fname, &args[i])
    } else {
        Ok(default)
    }
}

/// PMT(rate, nper, pv [, fv [, type]]) — periodic payment.
///
/// Formula: pmt = -(pv*(1+r)^n + fv) * r / ((1+r*type)*((1+r)^n - 1))
/// Degenerate r=0: pmt = -(pv + fv) / n
fn pmt(args: &[Value]) -> BuiltinResult {
    let r = expect_number("pmt", &args[0])?;
    let n = expect_number("pmt", &args[1])?;
    let pv = expect_number("pmt", &args[2])?;
    let fv = opt_arg(args, 3, 0.0, "pmt")?;
    let typ = opt_arg(args, 4, 0.0, "pmt")?;
    if n == 0.0 {
        return Err(BuiltinError::ArgError {
            function: "pmt".into(),
            message: "nper must be non-zero".into(),
        });
    }
    let result = if r == 0.0 {
        -(pv + fv) / n
    } else {
        let factor = (1.0 + r).powf(n);
        -(pv * factor + fv) * r / ((1.0 + r * typ) * (factor - 1.0))
    };
    Ok(num_from_f64(result))
}

/// FV(rate, nper, pmt [, pv [, type]]) — future value.
fn fv(args: &[Value]) -> BuiltinResult {
    let r = expect_number("fv", &args[0])?;
    let n = expect_number("fv", &args[1])?;
    let pmt = expect_number("fv", &args[2])?;
    let pv = opt_arg(args, 3, 0.0, "fv")?;
    let typ = opt_arg(args, 4, 0.0, "fv")?;
    let result = if r == 0.0 {
        -(pv + pmt * n)
    } else {
        let factor = (1.0 + r).powf(n);
        -pv * factor - pmt * (1.0 + r * typ) * (factor - 1.0) / r
    };
    Ok(num_from_f64(result))
}

/// PV(rate, nper, pmt [, fv [, type]]) — present value.
fn pv(args: &[Value]) -> BuiltinResult {
    let r = expect_number("pv", &args[0])?;
    let n = expect_number("pv", &args[1])?;
    let pmt = expect_number("pv", &args[2])?;
    let fv = opt_arg(args, 3, 0.0, "pv")?;
    let typ = opt_arg(args, 4, 0.0, "pv")?;
    let result = if r == 0.0 {
        -(fv + pmt * n)
    } else {
        let factor = (1.0 + r).powf(n);
        -(fv + pmt * (1.0 + r * typ) * (factor - 1.0) / r) / factor
    };
    Ok(num_from_f64(result))
}

/// NPV(rate, c1, c2, ...) — net present value of a stream of cashflows
/// starting at period 1.
fn npv(args: &[Value]) -> BuiltinResult {
    if args.len() < 2 {
        return Err(BuiltinError::ArgError {
            function: "npv".into(),
            message: "expected (npv rate cashflow...) with at least one cashflow".into(),
        });
    }
    let r = expect_number("npv", &args[0])?;
    let mut acc = 0.0;
    for (i, v) in args[1..].iter().enumerate() {
        let c = expect_number("npv", v)?;
        acc += c / (1.0 + r).powi(i as i32 + 1);
    }
    Ok(num_from_f64(acc))
}

/// NPER(rate, pmt, pv [, fv [, type]]) — number of periods.
fn nper(args: &[Value]) -> BuiltinResult {
    let r = expect_number("nper", &args[0])?;
    let pmt = expect_number("nper", &args[1])?;
    let pv = expect_number("nper", &args[2])?;
    let fv = opt_arg(args, 3, 0.0, "nper")?;
    let typ = opt_arg(args, 4, 0.0, "nper")?;
    let result = if r == 0.0 {
        if pmt == 0.0 {
            return Err(BuiltinError::ArgError {
                function: "nper".into(),
                message: "with zero rate and zero pmt, nper is undefined".into(),
            });
        }
        -(pv + fv) / pmt
    } else {
        if r <= -1.0 {
            return Err(BuiltinError::ArgError {
                function: "nper".into(),
                message: "rate must be greater than -1".into(),
            });
        }
        // Solving pv*(1+r)^n + adj*((1+r)^n - 1) + fv = 0 for n gives
        // (1+r)^n = (adj - fv) / (pv + adj). As in spreadsheets, a ratio
        // below 1 yields a negative period count.
        let adj = pmt * (1.0 + r * typ) / r;
        let num = adj - fv;
        let den = pv + adj;
        let ratio = num / den;
        if den == 0.0 || ratio.is_nan() || ratio <= 0.0 {
            return Err(BuiltinError::Failed {
                function: "nper".into(),
                message: "no solution: payment never reaches the target balance".into(),
            });
        }
        ratio.ln() / r.ln_1p()
    };
    Ok(num_from_f64(result))
}

/// The cashflows `rate` solves for. A rate `r` balances them when
/// `pv*(1+r)^n + pmt*(1+r*typ)*((1+r)^n - 1)/r + fv = 0`.
struct Cashflows {
    n: f64,
    pmt: f64,
    pv: f64,
    fv: f64,
    typ: f64,
}

impl Cashflows {
    /// The three terms of the balance equation divided through by
    /// `(1+r)^n`, i.e. measured at the start: `pv`, the payments'
    /// annuity value, and the discounted `fv`. `exp_m1` keeps the annuity
    /// factor accurate as `r` approaches 0. `None` outside `r > -1`.
    fn present_terms(&self, r: f64) -> Option<[f64; 3]> {
        if r.is_nan() || r <= -1.0 {
            return None;
        }
        if r == 0.0 {
            return Some([self.pv, self.pmt * self.n, self.fv]);
        }
        let log_growth = r.ln_1p() * self.n;
        let annuity = -(-log_growth).exp_m1() / r;
        Some([
            self.pv,
            self.pmt * (1.0 + r * self.typ) * annuity,
            self.fv * (-log_growth).exp(),
        ])
    }

    /// The balance measured at the start. Monotone in `r` for an ordinary
    /// loan, where `pv` has the opposite sign to `pmt` and `fv`.
    fn present(&self, r: f64) -> f64 {
        self.present_terms(r).map_or(f64::NAN, |t| t.iter().sum())
    }

    /// The balance measured at the end. Monotone in `r` for a savings
    /// plan, where `fv` has the opposite sign to `pv` and `pmt`.
    fn future(&self, r: f64) -> f64 {
        if r.is_nan() || r <= -1.0 {
            return f64::NAN;
        }
        if r == 0.0 {
            return self.pv + self.pmt * self.n + self.fv;
        }
        let growth_m1 = (r.ln_1p() * self.n).exp_m1();
        self.pv * (growth_m1 + 1.0) + self.pmt * (1.0 + r * self.typ) * growth_m1 / r + self.fv
    }

    /// Whether `r` balances the cashflows to within rounding of the
    /// largest term. Both forms are judged here, in present terms: the
    /// future form shrinks every term by `(1+r)^n` at negative rates, so
    /// an absolute test there would accept points that are not roots.
    fn balances_at(&self, r: f64) -> bool {
        self.present_terms(r).is_some_and(|t| {
            let largest = t.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
            t.iter().sum::<f64>().abs() <= 1e-10 * largest
        })
    }
}

const RATE_ITERATIONS: usize = 64;

/// Safeguarded Newton's method on one form of the balance equation.
///
/// Until a sign change has been seen, plain Newton steps are taken,
/// pulled back from `r <= -1` and from points where the form overflows.
/// Once a bracket exists, a Newton step is taken only if it stays inside
/// the bracket and is at most half the step before it; otherwise the
/// bracket is bisected. That bounds the work even where the form is steep
/// and Newton would crawl.
fn solve_rate(c: &Cashflows, form: fn(&Cashflows, f64) -> f64, guess: f64) -> Option<f64> {
    let g = |r: f64| form(c, r);
    let mut x = guess;
    let mut y = g(x);
    if !y.is_finite() {
        return None;
    }
    let (mut below, mut above) = (None::<f64>, None::<f64>);
    let mut last_step = None::<f64>;
    for _ in 0..RATE_ITERATIONS {
        if c.balances_at(x) {
            return Some(x);
        }
        if y < 0.0 {
            below = Some(x);
        } else {
            above = Some(x);
        }
        let h = 1e-6 * x.abs().max(1.0);
        let slope = (g(x + h) - g(x - h)) / (2.0 * h);
        let newton = Some(x - y / slope).filter(|r| r.is_finite());
        let mut next = match (below, above) {
            (Some(lo), Some(hi)) => {
                let (a, b) = (lo.min(hi), lo.max(hi));
                if b - a <= 1e-15 * x.abs().max(1.0) {
                    // The sign change is between adjacent floats.
                    return Some(x);
                }
                let limit = last_step.unwrap_or(b - a);
                let next = match newton {
                    Some(r) if a < r && r < b && (r - x).abs() <= 0.5 * limit => r,
                    _ => (a + b) / 2.0,
                };
                last_step = Some((next - x).abs());
                next
            }
            _ => match newton? {
                r if r <= -1.0 => (x - 1.0) / 2.0,
                r => r,
            },
        };
        let mut next_y = g(next);
        while !next_y.is_finite() {
            next = (x + next) / 2.0;
            if (next - x).abs() < 1e-15 {
                return None;
            }
            next_y = g(next);
        }
        x = next;
        y = next_y;
    }
    None
}

/// RATE(nper, pmt, pv [, fv [, type [, guess]]]) — periodic interest rate.
///
/// Solved by safeguarded Newton iteration from `guess` (default 0.1),
/// first on the balance measured at the start, then at the end if that
/// fails; each suits a different cashflow shape. Only a rate above -1
/// that balances the cashflows is returned. Cashflows that change sign
/// more than once can have several such rates; as in spreadsheets, the
/// one found depends on `guess`.
fn rate(args: &[Value]) -> BuiltinResult {
    let n = expect_number("rate", &args[0])?;
    let pmt = expect_number("rate", &args[1])?;
    let pv = expect_number("rate", &args[2])?;
    let fv = opt_arg(args, 3, 0.0, "rate")?;
    let typ = opt_arg(args, 4, 0.0, "rate")?;
    let guess = opt_arg(args, 5, 0.1, "rate")?;
    if n == 0.0 {
        return Err(BuiltinError::ArgError {
            function: "rate".into(),
            message: "nper must be non-zero".into(),
        });
    }
    if guess.is_nan() || guess <= -1.0 {
        return Err(BuiltinError::ArgError {
            function: "rate".into(),
            message: "guess must be greater than -1".into(),
        });
    }
    let c = Cashflows {
        n,
        pmt,
        pv,
        fv,
        typ,
    };
    for form in [Cashflows::present, Cashflows::future] {
        if let Some(r) = solve_rate(&c, form, guess) {
            return Ok(num_from_f64(r));
        }
    }
    Err(BuiltinError::Failed {
        function: "rate".into(),
        message: format!("no rate found from guess {guess}; try a guess nearer the answer"),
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
    Builtin::in_module(MODULE, "pmt", 3, 5, pmt),
    Builtin::in_module(MODULE, "fv", 3, 5, fv),
    Builtin::in_module(MODULE, "pv", 3, 5, pv),
    Builtin::in_module_variadic(MODULE, "npv", npv),
    Builtin::in_module(MODULE, "nper", 3, 5, nper),
    Builtin::in_module(MODULE, "rate", 3, 6, rate),
];

inventory::submit! { Builtin::in_module(MODULE, "pmt",  3, 5, pmt) }
inventory::submit! { Builtin::in_module(MODULE, "fv",   3, 5, fv) }
inventory::submit! { Builtin::in_module(MODULE, "pv",   3, 5, pv) }
inventory::submit! { Builtin::in_module_variadic(MODULE, "npv", npv) }
inventory::submit! { Builtin::in_module(MODULE, "nper", 3, 5, nper) }
inventory::submit! { Builtin::in_module(MODULE, "rate", 3, 6, rate) }

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn n(v: f64) -> Value {
        json!(v)
    }

    fn call(f: fn(&[Value]) -> BuiltinResult, args: &[f64]) -> f64 {
        let args: Vec<Value> = args.iter().copied().map(n).collect();
        match f(&args).unwrap() {
            Value::Number(x) => x.as_f64().unwrap(),
            other => panic!("expected a number, got {other:?}"),
        }
    }

    fn assert_close(got: f64, want: f64) {
        assert!(
            (got - want).abs() < 1e-6 * want.abs().max(1.0),
            "got {got}, want {want}"
        );
    }

    #[test]
    fn pmt_of_a_standard_mortgage() {
        // 200k over 30 years at 5% a year, paid monthly.
        assert_close(call(pmt, &[0.05 / 12.0, 360.0, 200_000.0]), -1073.643246);
    }

    #[test]
    fn pmt_at_zero_rate_divides_evenly() {
        assert_close(call(pmt, &[0.0, 10.0, 1000.0]), -100.0);
        assert_close(call(pmt, &[0.0, 10.0, 1000.0, 500.0]), -150.0);
    }

    #[test]
    fn pmt_in_advance_is_discounted_by_one_period() {
        let arrears = call(pmt, &[0.01, 12.0, 1000.0]);
        let advance = call(pmt, &[0.01, 12.0, 1000.0, 0.0, 1.0]);
        assert_close(advance, arrears / 1.01);
    }

    #[test]
    fn pmt_rejects_zero_periods() {
        let err = pmt(&[n(0.05), n(0.0), n(1000.0)]).unwrap_err();
        assert!(matches!(err, BuiltinError::ArgError { .. }), "{err:?}");
    }

    #[test]
    fn pmt_rejects_non_numbers_in_every_position() {
        for i in 0..5 {
            let mut args = vec![n(0.05), n(10.0), n(1000.0), n(0.0), n(0.0)];
            args[i] = json!("x");
            let err = pmt(&args).unwrap_err();
            assert!(
                matches!(err, BuiltinError::TypeError { .. }),
                "arg {i}: {err:?}"
            );
        }
    }

    #[test]
    fn fv_of_a_savings_plan() {
        assert_close(call(fv, &[0.05, 10.0, -100.0]), 1257.789254);
    }

    #[test]
    fn fv_at_zero_rate_is_a_plain_sum() {
        assert_close(call(fv, &[0.0, 10.0, -100.0]), 1000.0);
        assert_close(call(fv, &[0.0, 10.0, -100.0, -50.0]), 1050.0);
    }

    #[test]
    fn fv_in_advance_earns_one_more_period() {
        let arrears = call(fv, &[0.05, 10.0, -100.0]);
        let advance = call(fv, &[0.05, 10.0, -100.0, 0.0, 1.0]);
        assert_close(advance, arrears * 1.05);
    }

    #[test]
    fn fv_of_a_lump_sum_compounds() {
        assert_close(call(fv, &[0.1, 2.0, 0.0, -100.0]), 121.0);
    }

    #[test]
    fn pv_of_an_annuity() {
        assert_close(call(pv, &[0.05, 10.0, -100.0]), 772.173493);
    }

    #[test]
    fn pv_at_zero_rate_is_a_plain_sum() {
        assert_close(call(pv, &[0.0, 10.0, -100.0]), 1000.0);
        assert_close(call(pv, &[0.0, 10.0, 0.0, -500.0]), 500.0);
    }

    #[test]
    fn pv_inverts_pmt() {
        for &(r, nper, principal, typ) in &[
            (0.05 / 12.0, 360.0, 200_000.0, 0.0),
            (0.01, 24.0, 5_000.0, 1.0),
            (0.2, 3.0, 100.0, 0.0),
        ] {
            let p = call(pmt, &[r, nper, principal, 0.0, typ]);
            assert_close(call(pv, &[r, nper, p, 0.0, typ]), principal);
        }
    }

    #[test]
    fn fv_and_pv_agree_on_a_lump_sum() {
        let future = call(fv, &[0.07, 5.0, 0.0, -1000.0]);
        assert_close(call(pv, &[0.07, 5.0, 0.0, future]), -1000.0);
    }

    #[test]
    fn npv_discounts_from_period_one() {
        assert_close(call(npv, &[0.1, 100.0, 100.0]), 100.0 / 1.1 + 100.0 / 1.21);
    }

    #[test]
    fn npv_at_zero_rate_is_the_sum() {
        assert_close(call(npv, &[0.0, -1000.0, 300.0, 400.0, 500.0]), 200.0);
    }

    #[test]
    fn npv_needs_a_cashflow() {
        assert!(matches!(
            npv(&[]).unwrap_err(),
            BuiltinError::ArgError { .. }
        ));
        assert!(matches!(
            npv(&[n(0.1)]).unwrap_err(),
            BuiltinError::ArgError { .. }
        ));
    }

    #[test]
    fn npv_rejects_non_numbers() {
        let err = npv(&[n(0.1), n(100.0), json!(null)]).unwrap_err();
        assert!(matches!(err, BuiltinError::TypeError { .. }), "{err:?}");
        let err = npv(&[json!("r"), n(100.0)]).unwrap_err();
        assert!(matches!(err, BuiltinError::TypeError { .. }), "{err:?}");
    }

    #[test]
    fn nper_of_a_loan() {
        assert_close(call(nper, &[0.01, -100.0, 1000.0]), 10.588644);
    }

    #[test]
    fn nper_at_zero_rate() {
        assert_close(call(nper, &[0.0, -100.0, 1000.0]), 10.0);
        assert_close(call(nper, &[0.0, -100.0, 1000.0, -500.0]), 5.0);
    }

    #[test]
    fn nper_inverts_pmt() {
        let p = call(pmt, &[0.02, 18.0, 4_000.0, 0.0, 1.0]);
        assert_close(call(nper, &[0.02, p, 4_000.0, 0.0, 1.0]), 18.0);
    }

    #[test]
    fn nper_reaches_a_savings_target() {
        // Depositing 100 a period at 5% to reach 1000.
        assert_close(call(nper, &[0.05, -100.0, 0.0, 1000.0]), 8.310386);
    }

    #[test]
    fn nper_is_negative_when_payments_grow_the_balance() {
        // Matches spreadsheet NPER(0.05, 100, 1000).
        assert_close(call(nper, &[0.05, 100.0, 1000.0]), -8.310386);
    }

    #[test]
    fn nper_inverts_pmt_across_rates_and_types() {
        for &(r, periods, principal, fv, typ) in &[
            (0.005, 360.0, 250_000.0, 0.0, 0.0),
            (0.08, 7.0, 10_000.0, -2_000.0, 1.0),
            (-0.01, 24.0, 5_000.0, 0.0, 0.0),
            (1e-9, 12.0, 1_200.0, 0.0, 0.0),
        ] {
            let p = call(pmt, &[r, periods, principal, fv, typ]);
            assert_close(call(nper, &[r, p, principal, fv, typ]), periods);
        }
    }

    #[test]
    fn nper_rejects_rate_at_or_below_minus_one() {
        for r in [-1.0, -2.0] {
            let err = nper(&[n(r), n(-100.0), n(1000.0)]).unwrap_err();
            assert!(matches!(err, BuiltinError::ArgError { .. }), "{err:?}");
        }
    }

    #[test]
    fn nper_fails_when_target_is_unreachable() {
        // Paying out 100 a period while also owing 1000 can never reach zero.
        let err = nper(&[n(0.05), n(100.0), n(-1000.0), n(5000.0)]).unwrap_err();
        assert!(matches!(err, BuiltinError::Failed { .. }), "{err:?}");
    }

    #[test]
    fn nper_with_zero_rate_and_payment_is_undefined() {
        let err = nper(&[n(0.0), n(0.0), n(1000.0)]).unwrap_err();
        assert!(matches!(err, BuiltinError::ArgError { .. }), "{err:?}");
    }

    #[test]
    fn nper_fails_when_payment_only_covers_interest() {
        // Interest is 10 a period, so a payment of 10 never touches principal.
        let err = nper(&[n(0.01), n(-10.0), n(1000.0)]).unwrap_err();
        assert!(matches!(err, BuiltinError::Failed { .. }), "{err:?}");
    }

    #[test]
    fn rate_recovers_the_rate_pmt_was_built_from() {
        for &r in &[0.001, 0.01, 0.05] {
            let p = call(pmt, &[r, 48.0, 10_000.0]);
            assert_close(call(rate, &[48.0, p, 10_000.0]), r);
        }
    }

    #[test]
    fn rate_of_a_lump_sum_doubling() {
        // (1 + r)^10 = 2
        assert_close(
            call(rate, &[10.0, 0.0, -100.0, 200.0]),
            2f64.powf(0.1) - 1.0,
        );
    }

    #[test]
    fn rate_accepts_type_and_guess() {
        let p = call(pmt, &[0.03, 20.0, 1_000.0, 0.0, 1.0]);
        assert_close(call(rate, &[20.0, p, 1_000.0, 0.0, 1.0, 0.5]), 0.03);
    }

    #[test]
    fn rate_finds_a_high_rate_from_a_nearby_guess() {
        let p = call(pmt, &[0.15, 48.0, 10_000.0]);
        assert_close(call(rate, &[48.0, p, 10_000.0, 0.0, 0.0, 0.2]), 0.15);
    }

    #[test]
    fn rate_finds_a_high_rate_from_the_default_guess() {
        // Newton on the end-of-term balance used to run left from 0.1 and
        // return r = -1.95, where (1 + r) is negative.
        let p = call(pmt, &[0.15, 48.0, 10_000.0]);
        assert_close(call(rate, &[48.0, p, 10_000.0]), 0.15);
    }

    #[test]
    fn rate_converges_to_zero_when_payments_exactly_repay() {
        let got = call(rate, &[10.0, -100.0, 1000.0]);
        assert!(got.abs() < 1e-9, "got {got}");
    }

    #[test]
    fn rate_recovers_loan_rates_across_terms_and_types() {
        for &r in &[-0.02, 0.001, 0.01, 0.05, 0.15, 0.5, 1.0] {
            for &periods in &[1.0, 12.0, 48.0, 360.0] {
                for &typ in &[0.0, 1.0] {
                    for &future in &[0.0, -2_000.0] {
                        if periods == 1.0 && typ == 1.0 && future == 0.0 {
                            // pv + pmt = 0 at every rate.
                            continue;
                        }
                        let p = call(pmt, &[r, periods, 10_000.0, future, typ]);
                        let got = call(rate, &[periods, p, 10_000.0, future, typ]);
                        assert!(
                            (got - r).abs() < 1e-6,
                            "r={r} n={periods} type={typ} fv={future}: got {got}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn rate_recovers_savings_plan_rates() {
        // Deposit 1000 now and 100 a period; what rate yields the balance?
        for &r in &[0.001, 0.04, 0.2] {
            for &periods in &[5.0, 15.0, 120.0] {
                let balance = call(fv, &[r, periods, -100.0, -1_000.0]);
                let got = call(rate, &[periods, -100.0, -1_000.0, balance]);
                assert!((got - r).abs() < 1e-6, "r={r} n={periods}: got {got}");
            }
        }
    }

    #[test]
    fn rate_of_a_perpetuity() {
        // Over effectively infinite periods, 100 a period on 1000 is 10%.
        assert_close(call(rate, &[1e308, -100.0, 1000.0]), 0.1);
    }

    #[test]
    fn rate_rejects_zero_periods() {
        // nper = 0 leaves pv + fv, which no rate can change.
        let err = rate(&[n(0.0), n(-100.0), n(1000.0)]).unwrap_err();
        assert!(matches!(err, BuiltinError::ArgError { .. }), "{err:?}");
    }

    #[test]
    fn rate_rejects_a_guess_at_or_below_minus_one() {
        for guess in [-1.0, -5.0] {
            let args = [n(12.0), n(-100.0), n(1000.0), n(0.0), n(0.0), n(guess)];
            let err = rate(&args).unwrap_err();
            assert!(matches!(err, BuiltinError::ArgError { .. }), "{err:?}");
        }
    }

    #[test]
    fn rate_never_returns_a_rate_at_or_below_minus_one() {
        for args in [
            [12.0, -100.0, 1000.0, 0.0, 0.0, 1e308],
            [374.0, -7e-25, 118_055.0, 0.0, 0.0, 0.1],
            [82.0, 112_876.0, 435_159.0, -419_795.0, 0.0, 0.1],
        ] {
            let args: Vec<Value> = args.iter().map(|&x| n(x)).collect();
            if let Ok(Value::Number(x)) = rate(&args) {
                assert!(x.as_f64().unwrap() > -1.0, "{args:?} gave {x}");
            }
        }
    }

    #[test]
    fn rate_fails_when_there_is_no_solution() {
        // Every cashflow is an inflow: no rate balances them.
        let err = rate(&[n(10.0), n(100.0), n(1000.0)]).unwrap_err();
        assert!(matches!(err, BuiltinError::Failed { .. }), "{err:?}");
    }

    #[test]
    fn rate_rejects_a_non_number_guess() {
        let args = [n(10.0), n(-100.0), n(800.0), n(0.0), n(0.0), json!([])];
        let err = rate(&args).unwrap_err();
        assert!(matches!(err, BuiltinError::TypeError { .. }), "{err:?}");
    }

    #[test]
    fn integer_results_come_back_as_integers() {
        assert_eq!(
            pmt(&[json!(0), json!(10), json!(1000)]).unwrap(),
            json!(-100)
        );
    }

    #[test]
    fn every_builtin_is_registered_in_the_finance_module() {
        let names: Vec<_> = BUILTINS.iter().map(|b| b.name).collect();
        assert_eq!(names, ["pmt", "fv", "pv", "npv", "nper", "rate"]);
        assert!(BUILTINS.iter().all(|b| b.module == Some("finance")));
    }
}

// Copyright (c) 2026 Durable Programming, LLC.
