//! Evaluator error paths and the less-travelled branches of special forms.
//!
//! Each malformed form should fail with a specific error variant rather
//! than panicking or quietly producing nil.

use std::collections::HashSet;
use std::sync::Arc;

use super::super::*;
use crate::sandbox::{SandboxError, SandboxLimits};
use crate::vfs::{MemoryFs, MEMORY_FS_ROOT};
use pretty_assertions::assert_eq;
use serde_json::json;

fn ok(src: &str) -> Value {
    let mut ctx = Context::new(EvalConfig::default());
    eval_source(src, &mut ctx).unwrap_or_else(|e| panic!("{src}: {e}"))
}

fn err(src: &str) -> EvalError {
    let mut ctx = Context::new(EvalConfig::default());
    match eval_source(src, &mut ctx) {
        Ok(v) => panic!("{src}: expected an error, got {v:?}"),
        Err(e) => e,
    }
}

fn invalid_form(src: &str) -> String {
    match err(src) {
        EvalError::InvalidForm(m) => m,
        other => panic!("{src}: expected InvalidForm, got {other:?}"),
    }
}

fn arity(src: &str) -> (String, String, usize) {
    match err(src) {
        EvalError::Arity {
            function,
            expected,
            actual,
        } => (function, expected, actual),
        other => panic!("{src}: expected Arity, got {other:?}"),
    }
}

fn type_err(src: &str) -> (String, String) {
    match err(src) {
        EvalError::Type { expected, got } => (expected, got),
        other => panic!("{src}: expected Type, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Config
// ---------------------------------------------------------------------------

#[test]
fn with_max_steps_caps_evaluation() {
    let mut ctx = Context::new(EvalConfig::default().with_max_steps(20));
    let e = eval_source("(defn f [n] (f n)) (f 1)", &mut ctx).unwrap_err();
    assert!(matches!(e, EvalError::FuelExhausted { limit: 20 }), "{e:?}");
}

// ---------------------------------------------------------------------------
// Map keys
// ---------------------------------------------------------------------------

#[test]
fn computed_map_keys_are_stringified() {
    assert_eq!(ok(r#"{(str "a" "b") 1}"#), json!({"ab": 1}));
    assert_eq!(ok("{(+ 1 1) :two}"), json!({"2": "two"}));
    assert_eq!(ok("{(= 1 1) :yes}"), json!({"true": "yes"}));
    assert_eq!(ok("{(get {} :missing) :empty}"), json!({"": "empty"}));
}

#[test]
fn collection_map_keys_are_rejected() {
    assert!(matches!(err("{[1 2] :v}"), EvalError::BadMapKey(_)));
    assert!(matches!(err("{{:a 1} :v}"), EvalError::BadMapKey(_)));
}

// ---------------------------------------------------------------------------
// Calls
// ---------------------------------------------------------------------------

#[test]
fn unquote_outside_quasiquote_is_rejected() {
    assert!(invalid_form("(unquote x)").contains("only valid inside a quasiquote"));
    assert!(invalid_form("(unquote-splicing x)").contains("`unquote-splicing`"));
}

#[test]
fn workflow_only_forms_are_rejected() {
    for name in ["run-activity", "run-subprocess", "sleep-until"] {
        let m = invalid_form(&format!("({name} :x)"));
        assert!(m.contains("Gearwork"), "{m}");
    }
}

#[test]
fn calling_a_non_function_value_head() {
    assert!(matches!(err("((+ 1 1) 3)"), EvalError::NotCallable(_)));
    assert!(matches!(err(r#"("str" 3)"#), EvalError::NotCallable(_)));
}

#[test]
fn calling_a_bound_non_function_names_it() {
    match err("(def x 5) (x 1)") {
        EvalError::NotCallable(name) => assert_eq!(name, "x"),
        other => panic!("expected NotCallable, got {other:?}"),
    }
}

#[test]
fn unknown_function() {
    match err("(no-such-fn 1)") {
        EvalError::UndefinedFunction(name) => assert_eq!(name, "no-such-fn"),
        other => panic!("expected UndefinedFunction, got {other:?}"),
    }
}

#[test]
fn builtin_arity_messages() {
    assert_eq!(arity("(upcase)"), ("upcase".into(), "1".into(), 0));
    assert_eq!(
        arity(r#"(upcase "a" "b")"#),
        ("upcase".into(), "1".into(), 2)
    );
    assert_eq!(arity("(range 1 2 3 4)"), ("range".into(), "1-3".into(), 4));
}

#[test]
fn immediately_invoked_fn() {
    assert_eq!(ok("((fn [x] (* x 2)) 5)"), json!(10));
}

// ---------------------------------------------------------------------------
// quote
// ---------------------------------------------------------------------------

#[test]
fn quote_requires_one_argument() {
    assert_eq!(arity("(quote a b)"), ("quote".into(), "1".into(), 2));
    assert_eq!(arity("(quote)").2, 0);
}

#[test]
fn quote_preserves_every_atom_kind() {
    assert_eq!(
        ok("'[nil true false 1 2.5 \"s\" :k sym]"),
        json!([null, true, false, 1, 2.5, "s", "k", "sym"])
    );
}

#[test]
fn quote_of_a_map_stringifies_keys() {
    assert_eq!(
        ok(r#"'{:a 1 "b" (x y) c [1]}"#),
        json!({"a": 1, "b": ["x", "y"], "c": [1]})
    );
}

#[test]
fn quote_of_a_map_with_a_number_key() {
    assert_eq!(ok("'{1 :one}"), json!({"1": "one"}));
}

// ---------------------------------------------------------------------------
// Conditionals and logic
// ---------------------------------------------------------------------------

#[test]
fn cond_with_odd_forms() {
    assert!(invalid_form("(cond true 1 false)").contains("even number"));
}

#[test]
fn if_arity() {
    assert_eq!(arity("(if true)"), ("if".into(), "2 or 3".into(), 1));
    assert_eq!(arity("(if true 1 2 3)").2, 4);
}

#[test]
fn when_runs_its_body_in_order() {
    assert_eq!(ok("(when true 1 2 3)"), json!(3));
    assert_eq!(ok("(when false (no-such-fn))"), Value::Null);
    assert_eq!(ok("(when nil 1)"), Value::Null);
    assert_eq!(ok("(when 1)"), Value::Null);
    assert_eq!(ok("(def x 0) (when true (def x 9)) x"), json!(9));
}

#[test]
fn when_needs_a_condition() {
    assert_eq!(arity("(when)"), ("when".into(), ">=1".into(), 0));
}

#[test]
fn and_short_circuits_on_the_first_falsy_value() {
    assert_eq!(ok("(and)"), json!(true));
    assert_eq!(ok("(and 1 2 3)"), json!(3));
    assert_eq!(ok("(and 1 false (no-such-fn))"), json!(false));
    assert_eq!(ok("(and 1 nil 2)"), Value::Null);
}

#[test]
fn or_returns_the_first_truthy_value() {
    assert_eq!(ok("(or)"), Value::Null);
    assert_eq!(ok("(or nil false 7 (no-such-fn))"), json!(7));
    assert_eq!(ok("(or nil false)"), json!(false));
    assert_eq!(ok("(or false nil)"), Value::Null);
    assert_eq!(ok("(or 0)"), json!(0));
}

// ---------------------------------------------------------------------------
// Threading
// ---------------------------------------------------------------------------

#[test]
fn thread_needs_an_initial_value() {
    assert_eq!(arity("(->)"), ("->".into(), ">=1".into(), 0));
    assert_eq!(arity("(->>)"), ("->>".into(), ">=1".into(), 0));
}

#[test]
fn thread_rejects_non_call_steps() {
    assert!(invalid_form("(-> 1 5)").contains("thread step"));
    assert!(invalid_form("(->> [1] ())").contains("thread step"));
}

#[test]
fn thread_with_only_an_initial_value() {
    assert_eq!(ok("(-> 4)"), json!(4));
}

// ---------------------------------------------------------------------------
// let / def / fn / defn
// ---------------------------------------------------------------------------

#[test]
fn let_shape_errors() {
    assert!(invalid_form("(let)").contains("bindings vector and a body"));
    assert!(invalid_form("(let (x 1) x)").contains("must be a vector"));
    assert!(invalid_form("(let [x] x)").contains("even number"));
}

#[test]
fn def_shape_errors() {
    assert_eq!(arity("(def x)"), ("def".into(), "2".into(), 1));
    assert!(invalid_form("(def 1 2)").contains("def name must be a symbol"));
}

#[test]
fn fn_shape_errors() {
    assert!(invalid_form("(fn)").contains("parameter vector and a body"));
    assert!(invalid_form("(fn x x)").contains("parameters must be a vector"));
    assert!(invalid_form("(fn [&] 1)").contains("expected name after `&`"));
    assert!(invalid_form("(fn [& 1] 1)").contains("must be a symbol"));
    assert!(invalid_form("(fn [& a b] 1)").contains("no parameters allowed"));
}

#[test]
fn fn_with_an_empty_body_returns_nil() {
    // Unlike `defn`, `fn` accepts a missing body despite its error message
    // naming one; pinning that here so a change to either is deliberate.
    assert_eq!(ok("((fn [x]) 1)"), Value::Null);
}

#[test]
fn defn_shape_errors() {
    assert!(invalid_form("(defn f [x])").contains("defn requires"));
    assert!(invalid_form("(defn 1 [x] x)").contains("defn name must be a symbol"));
}

#[test]
fn variadic_fn_requires_its_fixed_params() {
    assert_eq!(
        arity("((fn [a b & r] a) 1)"),
        ("fn".into(), ">=2".into(), 1)
    );
    assert_eq!(ok("((fn [a & r] r) 1)"), json!([]));
    assert_eq!(ok("((fn [a & r] r) 1 2 3)"), json!([2, 3]));
}

#[test]
fn higher_order_rejects_a_non_list_collection() {
    let (expected, got) = type_err("(map (fn [x] x) 5)");
    assert!(expected.contains("list"), "{expected}");
    assert_eq!(got, "number");
}

// ---------------------------------------------------------------------------
// use
// ---------------------------------------------------------------------------

#[test]
fn use_needs_a_module() {
    assert_eq!(arity("(use)"), ("use".into(), ">=1".into(), 0));
}

#[test]
fn use_accepts_every_name_spelling() {
    ok("(use math)");
    ok("(use :math)");
    ok(r#"(use "math")"#);
    ok("(use 'math)");
}

#[test]
fn use_rejects_unknown_modules() {
    let m = invalid_form("(use no-such-module)");
    assert!(m.contains("unknown module `no-such-module`"), "{m}");
    assert!(m.contains("known:"), "{m}");
}

#[test]
fn use_rejects_non_name_arguments() {
    assert!(invalid_form("(use 5)").contains("expects a module name"));
    assert!(invalid_form("(use '5)").contains("expects a module name"));
    assert!(invalid_form("(use [math])").contains("expects a module name"));
}

#[test]
fn use_is_idempotent() {
    assert_eq!(ok("(use predicates) (use predicates) 1"), json!(1));
}

// ---------------------------------------------------------------------------
// Macros
// ---------------------------------------------------------------------------

#[test]
fn defmacro_shape_errors() {
    assert!(invalid_form("(defmacro m [x])").contains("defmacro requires"));
    assert!(invalid_form("(defmacro 1 [x] x)").contains("defmacro name must be a symbol"));
    assert!(invalid_form("(defmacro m x x)").contains("parameters must be a vector"));
    assert!(invalid_form("(defmacro m [&] 1)").contains("expected name after `&`"));
    assert!(invalid_form("(defmacro m [& 1] 1)").contains("must be a symbol"));
    assert!(invalid_form("(defmacro m [& a b] 1)").contains("no parameters allowed"));
}

#[test]
fn macro_arity_is_checked() {
    assert_eq!(
        arity("(defmacro two [a b] a) (two 1)"),
        ("two".into(), "2".into(), 1)
    );
    assert_eq!(
        arity("(defmacro some [a & r] a) (some)"),
        ("some".into(), ">=1".into(), 0)
    );
}

#[test]
fn macro_rest_param_collects_forms() {
    assert_eq!(
        ok("(defmacro my-list [& xs] `[~@xs]) (my-list 1 (+ 1 1))"),
        json!([1, 2])
    );
}

#[test]
fn macroexpand_arity_and_unquoted_targets() {
    assert_eq!(
        arity("(macroexpand)"),
        ("macroexpand".into(), "1".into(), 0)
    );
    // A non-macro, non-quoted form is returned unchanged as data.
    assert_eq!(ok("(macroexpand 5)"), json!(5));
    assert_eq!(ok("(macroexpand '(+ 1 2))"), json!(["+", 1, 2]));
}

#[test]
fn self_expanding_macro_hits_the_depth_limit() {
    let m = invalid_form("(defmacro forever [x] `(forever ~x)) (forever 1)");
    assert!(m.contains("macro expansion depth exceeded"), "{m}");
}

#[test]
fn macro_with_several_body_forms_expands_to_do() {
    assert_eq!(
        ok("(defmacro twice [x] (def hit 1) x) (macroexpand '(twice 5))"),
        json!(["do", ["def", "hit", 1], 5])
    );
    assert_eq!(ok("(defmacro twice [x] (def hit 1) x) (twice 5)"), json!(5));
}

#[test]
fn macro_body_substitutes_inside_vectors_and_maps() {
    assert_eq!(
        ok("(defmacro pair [x] [x x]) (pair (+ 1 2))"),
        json!([3, 3])
    );
    assert_eq!(
        ok("(defmacro wrap [x] {:v x}) (wrap (* 2 4))"),
        json!({"v": 8})
    );
}

// ---------------------------------------------------------------------------
// quasiquote
// ---------------------------------------------------------------------------

#[test]
fn quasiquote_arity() {
    assert_eq!(
        arity("(quasiquote a b)"),
        ("quasiquote".into(), "1".into(), 2)
    );
}

#[test]
fn splicing_into_a_list() {
    assert_eq!(ok("(def xs [2 3]) `(a ~@xs b)"), json!(["a", 2, 3, "b"]));
}

#[test]
fn splicing_into_a_vector_and_map() {
    assert_eq!(ok("(def xs [2 3]) `[1 ~@xs]"), json!([1, 2, 3]));
    assert_eq!(ok("(def v 7) `{:k ~v}"), json!({"k": 7}));
}

#[test]
fn splicing_a_non_list_is_a_type_error() {
    let (expected, got) = type_err("`(a ~@5)");
    assert_eq!(expected, "list (for ~@ splicing)");
    assert_eq!(got, "number");
}

#[test]
fn nested_quasiquote_only_evaluates_the_outermost_level() {
    assert_eq!(
        ok("(def x 5) `(a `(b ~(c ~x)))"),
        json!(["a", ["quasiquote", ["b", ["unquote", ["c", 5]]]]])
    );
}

#[test]
fn quasiquote_round_trips_maps_from_values() {
    assert_eq!(
        ok("(def m {:a [1 nil]}) `(x ~m)"),
        json!(["x", {"a": [1, null]}])
    );
}

// ---------------------------------------------------------------------------
// Sandboxed I/O argument handling
// ---------------------------------------------------------------------------

#[test]
fn io_forms_check_their_argument_before_the_sandbox() {
    assert_eq!(arity("(read-file)"), ("read-file".into(), "1".into(), 0));
    assert_eq!(arity(r#"(include "a" "b")"#).2, 2);
    for (src, got) in [
        ("(read-file nil)", "nil"),
        ("(read-file true)", "bool"),
        ("(read-file 1)", "number"),
        ("(read-file [])", "list"),
        ("(read-file {})", "map"),
    ] {
        assert_eq!(type_err(src), ("string".into(), got.into()), "{src}");
    }
}

#[test]
fn io_without_a_sandbox() {
    assert!(matches!(err(r#"(read-file "a")"#), EvalError::NoSandbox));
    assert!(matches!(err(r#"(include "a")"#), EvalError::NoSandbox));
}

fn memory_ctx(files: &[(&str, &str)], max_include_depth: usize) -> Context {
    let mut fs = MemoryFs::new();
    for (path, contents) in files {
        fs.insert(format!("{MEMORY_FS_ROOT}/{path}"), *contents);
    }
    let sb = Sandbox::with_store(MEMORY_FS_ROOT, Arc::new(fs))
        .unwrap()
        .with_limits(SandboxLimits {
            max_include_depth,
            ..SandboxLimits::default()
        });
    Context::new(EvalConfig::default().with_sandbox(sb))
}

#[test]
fn include_depth_is_limited() {
    let mut ctx = memory_ctx(
        &[
            ("a.trongo", r#"(include "b.trongo")"#),
            ("b.trongo", r#"(include "c.trongo")"#),
            ("c.trongo", "42"),
        ],
        2,
    );
    let e = eval_source(r#"(include "a.trongo")"#, &mut ctx).unwrap_err();
    assert!(
        matches!(
            e,
            EvalError::Sandbox(SandboxError::IncludeTooDeep { max: 2 })
        ),
        "{e:?}"
    );

    let mut ctx = memory_ctx(
        &[("a.trongo", r#"(include "b.trongo")"#), ("b.trongo", "42")],
        2,
    );
    assert_eq!(
        eval_source(r#"(include "a.trongo")"#, &mut ctx).unwrap(),
        json!(42)
    );
}

// ---------------------------------------------------------------------------
// value_to_expr
// ---------------------------------------------------------------------------

#[test]
fn value_to_expr_converts_each_shape() {
    use trongoscript_parser::Expr;
    assert_eq!(value_to_expr(&json!(null)), Expr::Nil);
    assert_eq!(value_to_expr(&json!(true)), Expr::Bool(true));
    assert_eq!(value_to_expr(&json!(-3)), Expr::Int(-3));
    assert_eq!(value_to_expr(&json!(1.5)), Expr::Float(1.5));
    assert_eq!(value_to_expr(&json!("s")), Expr::String("s".into()));
    assert_eq!(
        value_to_expr(&json!([1, {"k": 2}])),
        Expr::Vector(vec![
            Expr::Int(1),
            Expr::Map(vec![(Expr::String("k".into()), Expr::Int(2))]),
        ])
    );
    // A u64 beyond i64 still converts, via f64.
    assert!(matches!(value_to_expr(&json!(u64::MAX)), Expr::Float(_)));
}

// ---------------------------------------------------------------------------
// Partial evaluation edge cases
// ---------------------------------------------------------------------------

fn opaque(names: &[&str]) -> HashSet<String> {
    names.iter().map(|s| s.to_string()).collect()
}

fn pe(src: &str, ctx: &mut Context) -> EvalResult<Partial> {
    let expr = trongoscript_parser::parse_expr(src).unwrap();
    partial_eval(&expr, ctx, &opaque(&["act"]))
}

fn suspended(p: Partial) -> trongoscript_parser::Expr {
    match p {
        Partial::Suspended(e) => e,
        Partial::Done(v) => panic!("expected Suspended, got Done({v:?})"),
    }
}

fn done(p: Partial) -> Value {
    match p {
        Partial::Done(v) => v,
        Partial::Suspended(e) => panic!("expected Done, got Suspended({e})"),
    }
}

#[test]
fn partial_when_with_known_condition() {
    let mut ctx = Context::new(EvalConfig::default());
    assert_eq!(done(pe("(when true 1 2)", &mut ctx).unwrap()), json!(2));
    assert_eq!(
        done(pe("(when false (act))", &mut ctx).unwrap()),
        Value::Null
    );
}

#[test]
fn partial_when_with_suspended_condition_keeps_body() {
    let mut ctx = Context::new(EvalConfig::default());
    let e = suspended(pe("(when (act) (+ 1 2))", &mut ctx).unwrap());
    assert_eq!(e.to_string(), "(if (act) 3)");
}

#[test]
fn partial_when_requires_a_condition() {
    let mut ctx = Context::new(EvalConfig::default());
    assert!(matches!(
        pe("(when)", &mut ctx),
        Err(EvalError::InvalidForm(_))
    ));
}

#[test]
fn partial_do_of_nothing_is_nil() {
    let mut ctx = Context::new(EvalConfig::default());
    assert_eq!(done(pe("(do)", &mut ctx).unwrap()), Value::Null);
}

#[test]
fn partial_let_shape_errors() {
    let mut ctx = Context::new(EvalConfig::default());
    for src in ["(let)", "(let (x 1) x)", "(let [x] x)"] {
        assert!(
            matches!(pe(src, &mut ctx), Err(EvalError::InvalidForm(_))),
            "{src}"
        );
    }
}

#[test]
fn partial_let_keeps_bindings_after_a_suspension_verbatim() {
    let mut ctx = Context::new(EvalConfig::default());
    let e = suspended(pe("(let [a (+ 1 1) b (act) c (+ a 1)] c)", &mut ctx).unwrap());
    assert_eq!(e.to_string(), "(let [a 2 b (act) c (+ a 1)] c)");
}

#[test]
fn partial_let_keeps_body_forms_after_a_suspension() {
    let mut ctx = Context::new(EvalConfig::default());
    let e = suspended(pe("(let [a 1] (act) (+ a 1))", &mut ctx).unwrap());
    let s = e.to_string();
    assert!(s.contains("(act)"), "{s}");
    assert!(s.contains("(+ a 1)"), "{s}");
}
