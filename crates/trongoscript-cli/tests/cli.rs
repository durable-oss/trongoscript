//! End-to-end tests for the `trongo` binary.
//!
//! Each test runs the compiled binary as a subprocess and checks stdout,
//! stderr and the exit code. Fixtures come from the repository's
//! `examples/` directory, or are written to a per-test directory under
//! `CARGO_TARGET_TMPDIR`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// Exit code clap uses for usage errors.
const EXIT_USAGE: i32 = 2;
/// Exit code the CLI uses when a resource ceiling stopped evaluation.
const EXIT_RESOURCE_LIMIT: i32 = 3;

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

fn example(name: &str) -> String {
    examples().join(name).to_string_lossy().into_owned()
}

/// A fresh, empty directory for one test's fixture files.
fn scratch(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{test}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, body: &str) -> String {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p.to_string_lossy().into_owned()
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Run {
    fn ok(&self) -> &str {
        assert_eq!(
            self.code, 0,
            "expected success\nstdout: {}\nstderr: {}",
            self.stdout, self.stderr
        );
        &self.stdout
    }

    fn fails_with(&self, code: i32, needle: &str) {
        assert_eq!(
            self.code, code,
            "exit code\nstdout: {}\nstderr: {}",
            self.stdout, self.stderr
        );
        assert!(
            self.stderr.contains(needle),
            "stderr {:?} does not contain {:?}",
            self.stderr,
            needle
        );
        assert!(
            self.stdout.is_empty(),
            "stdout not empty: {:?}",
            self.stdout
        );
    }
}

impl From<Output> for Run {
    fn from(o: Output) -> Self {
        Run {
            code: o.status.code().expect("exited normally"),
            stdout: String::from_utf8(o.stdout).unwrap(),
            stderr: String::from_utf8(o.stderr).unwrap(),
        }
    }
}

/// Run `trongo args...` with `stdin` piped in.
fn trongo(args: &[&str], stdin: &str) -> Run {
    let mut child = Command::new(env!("CARGO_BIN_EXE_trongo"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn trongo");
    // A process that exits before reading stdin closes the pipe; that is
    // fine for the tests that expect an early failure.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    child.wait_with_output().unwrap().into()
}

fn json(s: &str) -> serde_json::Value {
    serde_json::from_str(s).unwrap_or_else(|e| panic!("not JSON ({e}): {s}"))
}

// ---------------------------------------------------------------------------
// Top level
// ---------------------------------------------------------------------------

#[test]
fn no_subcommand_prints_usage_and_fails() {
    let r = trongo(&[], "");
    assert_eq!(r.code, EXIT_USAGE);
    assert!(r.stderr.contains("Usage: trongo <COMMAND>"), "{}", r.stderr);
}

#[test]
fn unknown_subcommand_is_a_usage_error() {
    let r = trongo(&["frobnicate"], "");
    assert_eq!(r.code, EXIT_USAGE);
    assert!(r.stderr.contains("unrecognized subcommand"), "{}", r.stderr);
}

#[test]
fn version_flag_prints_the_crate_version() {
    let r = trongo(&["--version"], "");
    assert_eq!(r.ok(), format!("trongo {}\n", env!("CARGO_PKG_VERSION")));
}

#[test]
fn help_lists_every_subcommand() {
    let out = trongo(&["--help"], "").ok().to_owned();
    for sub in ["eval", "render", "embed", "convert", "reference"] {
        assert!(out.contains(sub), "missing {sub}: {out}");
    }
}

#[test]
fn subcommand_help_documents_the_fuel_flags() {
    let out = trongo(&["help", "eval"], "").ok().to_owned();
    for flag in [
        "--untrusted",
        "--no-limits",
        "--max-steps",
        "--max-call-depth",
        "--max-eval-depth",
        "--max-value-len",
        "--max-alloc",
        "--report-fuel",
    ] {
        assert!(out.contains(flag), "missing {flag}");
    }
}

#[test]
fn reference_prints_the_language_reference() {
    let r = trongo(&["reference"], "");
    let out = r.ok();
    assert!(out.starts_with("Trongoscript — a Lisp-flavored DSL"));
    assert!(out.contains("Special forms:"));
    assert!(out.contains("trongo convert -i x.toml --to yaml"));
    assert!(r.stderr.is_empty());
}

// ---------------------------------------------------------------------------
// eval
// ---------------------------------------------------------------------------

#[test]
fn eval_reads_stdin_by_default_and_prints_pretty_json() {
    let r = trongo(&["eval"], "{:a 1 :b [1 2]}");
    assert_eq!(
        r.ok(),
        "{\n  \"a\": 1,\n  \"b\": [\n    1,\n    2\n  ]\n}\n"
    );
}

#[test]
fn eval_dash_means_stdin() {
    assert_eq!(trongo(&["eval", "-i", "-"], "(+ 1 2)").ok(), "3\n");
}

#[test]
fn eval_reads_a_file() {
    let out = trongo(&["eval", "--in", &example("config.trongo")], "")
        .ok()
        .to_owned();
    let v = json(&out);
    assert_eq!(v["port"], 443);
    assert_eq!(v["env"], "production");
    assert_eq!(v["tags"], serde_json::json!(["server", "edge", "live"]));
    assert_eq!(v["auth"]["scopes"], serde_json::json!(["read", "write"]));
}

#[test]
fn eval_runs_optional_modules() {
    let out = trongo(&["eval", "-i", &example("modules.trongo")], "")
        .ok()
        .to_owned();
    let v = json(&out);
    assert_eq!(v["sorted"], serde_json::json!([1, 2, 3, 4, 5, 6, 7, 8, 9]));
    assert_eq!(v["sum-raw"], 45);
    assert_eq!(v["within"], true);
}

#[test]
fn eval_format_yaml() {
    let r = trongo(&["eval", "--format", "yaml"], "{:a 1 :b [1 2] :c nil}");
    assert_eq!(r.ok(), "a: 1\nb:\n- 1\n- 2\nc: null\n");
}

#[test]
fn eval_format_toml() {
    let out = trongo(
        &["eval", "-i", &example("config.trongo"), "--format", "toml"],
        "",
    )
    .ok()
    .to_owned();
    assert!(out.starts_with("app = \"trongoscript-demo\"\n"), "{out}");
    assert!(out.contains("port = 443\n"));
    assert!(out.contains("\n[auth]\nenabled = true\n"));
    let parsed: toml::Value = toml::from_str(&out).unwrap();
    assert_eq!(parsed["auth"]["scheme"].as_str(), Some("oauth2"));
}

#[test]
fn eval_format_toml_writes_nil_as_empty_string() {
    let r = trongo(&["eval", "--format", "toml"], "{:a 1 :c nil}");
    assert_eq!(r.ok(), "a = 1\nc = \"\"\n");
}

#[test]
fn eval_format_toml_rejects_a_non_table_root() {
    let r = trongo(&["eval", "--format", "toml"], "[1 2]");
    assert_eq!(r.code, 1);
    assert!(r.stderr.starts_with("error: "), "{}", r.stderr);
}

#[test]
#[ignore = "bug: a non-table root reaches toml::to_string_pretty and reports \
            `serializing TOML: unsupported rust type` instead of the intended \
            `TOML root must be a table`"]
fn eval_format_toml_non_table_root_names_the_problem() {
    trongo(&["eval", "--format", "toml"], "[1 2]").fails_with(1, "TOML root must be a table");
}

#[test]
fn eval_format_trongo() {
    let r = trongo(&["eval", "--format", "trongo"], "{:a 1 :b {:c [1 2]}}");
    assert_eq!(r.ok(), "{:a 1 :b {:c [1 2]}}\n");
}

#[test]
fn eval_rejects_an_unknown_format() {
    let r = trongo(&["eval", "--format", "xml"], "1");
    assert_eq!(r.code, EXIT_USAGE);
    assert!(r.stderr.contains("invalid value 'xml'"), "{}", r.stderr);
}

#[test]
fn eval_rejects_an_unknown_flag() {
    let r = trongo(&["eval", "--bogus"], "1");
    assert_eq!(r.code, EXIT_USAGE);
    assert!(r.stderr.contains("unexpected argument '--bogus'"));
}

#[test]
fn eval_parse_error_exits_1() {
    trongo(&["eval"], "(+ 1").fails_with(1, "error: parse error:");
}

#[test]
fn eval_runtime_error_exits_1() {
    trongo(&["eval"], "(nope 1)").fails_with(1, "error: undefined function `nope`");
}

#[test]
fn eval_missing_file_names_the_path() {
    trongo(&["eval", "-i", "definitely-missing.trongo"], "")
        .fails_with(1, "error: reading definitely-missing.trongo:");
}

#[test]
fn eval_include_without_root_is_refused() {
    trongo(&["eval", "-i", &example("with_includes/main.trongo")], "")
        .fails_with(1, "filesystem access not configured");
}

#[test]
fn eval_root_enables_include() {
    let dir = example("with_includes");
    let out = trongo(
        &[
            "eval",
            "--root",
            &dir,
            "-i",
            &example("with_includes/main.trongo"),
        ],
        "",
    )
    .ok()
    .to_owned();
    let v = json(&out);
    assert_eq!(v["db"]["port"], 5432);
    assert_eq!(v["cache"]["backend"], "redis");
    assert_eq!(v["name"], "PRODUCTION");
}

#[test]
fn eval_mount_grafts_a_directory() {
    let r = trongo(
        &[
            "eval",
            "--root",
            &examples().to_string_lossy(),
            "--mount",
            &format!("/w={}", example("with_includes")),
        ],
        r#"(read-file "/w/db.trongo")"#,
    );
    let v = json(r.ok());
    assert!(v.as_str().unwrap().contains(":host \"db.internal\""));
}

#[test]
fn eval_mount_requires_root() {
    trongo(&["eval", "--mount", "/w=."], "1").fails_with(1, "error: --mount requires --root");
}

#[test]
fn eval_mount_rejects_malformed_specs() {
    let root = examples().to_string_lossy().into_owned();
    trongo(&["eval", "--root", &root, "--mount", "w=."], "1")
        .fails_with(1, "must be an absolute virtual path");
    trongo(&["eval", "--root", &root, "--mount", "/w"], "1")
        .fails_with(1, "--mount expects VIRTUAL=HOST, got \"/w\"");
}

#[test]
fn eval_mount_of_a_missing_directory_fails() {
    let root = examples().to_string_lossy().into_owned();
    trongo(
        &[
            "eval",
            "--root",
            &root,
            "--mount",
            "/w=definitely-missing-dir",
        ],
        "1",
    )
    .fails_with(1, "error: mounting definitely-missing-dir at /w:");
}

#[test]
fn eval_missing_root_fails() {
    trongo(&["eval", "--root", "definitely-missing-dir"], "1")
        .fails_with(1, "error: opening sandbox root definitely-missing-dir:");
}

#[test]
fn eval_seed_makes_rng_reproducible() {
    let src = "(use rng) [(rand-int 0 1000000) (rand-int 0 1000000)]";
    let a = trongo(&["eval", "--seed", "5"], src).ok().to_owned();
    let b = trongo(&["eval", "--seed", "5"], src).ok().to_owned();
    let c = trongo(&["eval", "--seed", "6"], src).ok().to_owned();
    assert_eq!(a, b);
    assert_ne!(a, c);
}

#[test]
fn eval_rejects_a_non_numeric_seed() {
    let r = trongo(&["eval", "--seed", "abc"], "1");
    assert_eq!(r.code, EXIT_USAGE);
}

// ---------------------------------------------------------------------------
// eval: fuel
// ---------------------------------------------------------------------------

#[test]
fn step_limit_exits_with_the_resource_code() {
    trongo(&["eval", "--max-steps", "1000"], "(defn f [n] (f n)) (f 1)").fails_with(
        EXIT_RESOURCE_LIMIT,
        "error: resource limit exceeded: evaluation step limit exceeded (1000 steps)",
    );
}

#[test]
fn call_depth_limit_exits_with_the_resource_code() {
    trongo(
        &["eval", "--max-call-depth", "5"],
        "(defn f [n] (f n)) (f 1)",
    )
    .fails_with(EXIT_RESOURCE_LIMIT, "call depth limit exceeded (max 5)");
}

#[test]
fn eval_depth_limit_exits_with_the_resource_code() {
    trongo(&["eval", "--max-eval-depth", "3"], "[[[[[[1]]]]]]").fails_with(
        EXIT_RESOURCE_LIMIT,
        "expression nesting limit exceeded (max 3)",
    );
}

#[test]
fn value_len_limit_exits_with_the_resource_code() {
    trongo(&["eval", "--max-value-len", "10"], "(range 0 100000)").fails_with(
        EXIT_RESOURCE_LIMIT,
        "list of length 100000 exceeds the maximum value size (10)",
    );
}

#[test]
fn alloc_limit_exits_with_the_resource_code() {
    trongo(&["eval", "--max-alloc", "10"], "(range 0 1000)")
        .fails_with(EXIT_RESOURCE_LIMIT, "allocation limit exceeded (10 bytes)");
}

#[test]
fn untrusted_preset_stops_runaway_recursion() {
    trongo(&["eval", "--untrusted"], "(defn f [n] (f n)) (f 1)")
        .fails_with(EXIT_RESOURCE_LIMIT, "call depth limit exceeded (max 64)");
}

#[test]
fn untrusted_preset_can_be_loosened_per_flag() {
    let src = "(defn f [n] (if (= n 0) 0 (f (- n 1)))) (f 100)";
    trongo(&["eval", "--untrusted"], src).fails_with(EXIT_RESOURCE_LIMIT, "call depth");
    assert_eq!(
        trongo(
            &[
                "eval",
                "--untrusted",
                "--max-call-depth",
                "500",
                "--max-eval-depth",
                "5000"
            ],
            src
        )
        .ok(),
        "0\n"
    );
}

#[test]
fn no_limits_still_evaluates() {
    assert_eq!(trongo(&["eval", "--no-limits"], "(+ 1 2)").ok(), "3\n");
}

#[test]
fn untrusted_conflicts_with_no_limits() {
    let r = trongo(&["eval", "--untrusted", "--no-limits"], "1");
    assert_eq!(r.code, EXIT_USAGE);
    assert!(r.stderr.contains("cannot be used with"), "{}", r.stderr);
}

#[test]
fn report_fuel_goes_to_stderr_only() {
    let r = trongo(&["eval", "--report-fuel"], "(+ 1 2)");
    assert_eq!(r.ok(), "3\n");
    assert!(
        r.stderr.starts_with("fuel: steps=3 allocated="),
        "{}",
        r.stderr
    );
    assert!(r.stderr.contains("peak_call_depth=0"));
    assert!(r.stderr.contains("peak_eval_depth="));
}

#[test]
fn report_fuel_is_silent_without_the_flag() {
    let r = trongo(&["eval"], "(+ 1 2)");
    r.ok();
    assert!(r.stderr.is_empty());
}

#[test]
fn deep_recursion_within_the_default_limits_does_not_crash() {
    // The interpreter thread's large stack must survive the default call
    // depth; a stack overflow would kill the process with a signal.
    let src = "(defn f [n] (if (= n 0) 0 (f (- n 1)))) (f 2000)";
    assert_eq!(trongo(&["eval"], src).ok(), "0\n");
}

#[test]
fn recursion_past_the_default_depth_errors_instead_of_crashing() {
    let src = "(defn f [n] (f n)) (f 1)";
    trongo(&["eval", "--max-steps", "100000000"], src)
        .fails_with(EXIT_RESOURCE_LIMIT, "call depth limit exceeded (max 2048)");
}

// ---------------------------------------------------------------------------
// render
// ---------------------------------------------------------------------------

#[test]
fn render_a_template_file() {
    let r = trongo(&["render", "-i", &example("template.erb")], "");
    assert_eq!(
        r.ok(),
        "Hello, Alice!\nYou have 3 items in your cart:\napples, oranges, pears\n\nTotal fruits: 3\n"
    );
}

#[test]
fn render_reads_stdin_and_adds_no_trailing_newline() {
    assert_eq!(trongo(&["render"], "x=<%= (+ 1 2) %>!").ok(), "x=3!");
}

#[test]
fn render_parse_error_exits_1() {
    trongo(&["render"], "<%= (+ 1 %>").fails_with(1, "error: parse error:");
}

#[test]
fn render_missing_file_exits_1() {
    trongo(&["render", "-i", "definitely-missing.erb"], "")
        .fails_with(1, "error: reading definitely-missing.erb:");
}

#[test]
fn render_with_root_can_read_files() {
    let r = trongo(
        &["render", "--root", &example("with_includes")],
        r#"<%= (read-file "db.trongo") %>"#,
    );
    assert!(r.ok().starts_with("{:host \"db.internal\""));
}

#[test]
fn render_honors_fuel_limits() {
    trongo(&["render", "--max-value-len", "5"], "<%= (range 0 1000) %>")
        .fails_with(EXIT_RESOURCE_LIMIT, "exceeds the maximum value size (5)");
}

#[test]
fn render_report_fuel() {
    let r = trongo(&["render", "--report-fuel"], "<%= 1 %>");
    assert_eq!(r.ok(), "1");
    assert!(r.stderr.starts_with("fuel: steps="));
}

#[test]
fn render_seed_is_reproducible() {
    let src = "<% (use rng) %><%= (rand-int 0 1000000) %>";
    let a = trongo(&["render", "--seed", "9"], src).ok().to_owned();
    let b = trongo(&["render", "--seed", "9"], src).ok().to_owned();
    assert_eq!(a, b);
}

// ---------------------------------------------------------------------------
// embed
// ---------------------------------------------------------------------------

#[test]
fn embed_yaml_honors_trongo_tags() {
    let r = trongo(&["embed", "-i", &example("embedded.yaml")], "");
    assert_eq!(
        r.ok(),
        "app: trongoscript-demo\n\
         constants:\n  list:\n  - - 1\n    - 2\n    - 3\n    - 4\n  pi: 3.14159\n\
         counts:\n  servers: 12\n  shards: 16\n\
         title: PRODUCTION ENVIRONMENT\n"
    );
}

#[test]
fn embed_json_substitutes_prefixed_strings() {
    let dir = scratch("embed_json");
    let f = write(
        &dir,
        "x.json",
        r#"{"a": "!trongo (+ 1 2)", "b": [1, null]}"#,
    );
    let v = json(trongo(&["embed", "-i", &f], "").ok());
    assert_eq!(v, serde_json::json!({"a": 3, "b": [1, null]}));
}

#[test]
fn embed_toml_substitutes_and_writes_toml() {
    let dir = scratch("embed_toml");
    let f = write(
        &dir,
        "x.toml",
        "a = \"!trongo (+ 1 2)\"\nb = [1, 2]\n[t]\nk = \"v\"\n",
    );
    let out = trongo(&["embed", "-i", &f], "").ok().to_owned();
    assert!(out.starts_with("a = 3\n"), "{out}");
    assert!(out.contains("[t]\nk = \"v\"\n"));
}

#[test]
fn embed_format_flag_overrides_the_extension() {
    let dir = scratch("embed_format");
    let f = write(&dir, "x.txt", r#"{"a": "!trongo (+ 1 2)"}"#);
    let v = json(trongo(&["embed", "-i", &f, "--format", "json"], "").ok());
    assert_eq!(v, serde_json::json!({"a": 3}));
    // JSON is valid YAML, so the YAML reader accepts it and writes YAML.
    let r = trongo(&["embed", "-i", &f, "--format", "yaml"], "");
    assert_eq!(r.ok(), "a: 3\n");
}

#[test]
fn embed_unknown_extension_needs_format() {
    trongo(&["embed", "-i", &example("config.trongo")], "")
        .fails_with(1, "could not infer format from extension");
}

#[test]
fn embed_requires_an_input() {
    let r = trongo(&["embed"], "");
    assert_eq!(r.code, EXIT_USAGE);
    assert!(r.stderr.contains("--in <INPUT>"), "{}", r.stderr);
}

#[test]
fn embed_missing_file_exits_1() {
    trongo(&["embed", "-i", "definitely-missing.json"], "")
        .fails_with(1, "error: reading definitely-missing.json:");
}

#[test]
fn embed_malformed_documents_name_their_format() {
    let dir = scratch("embed_malformed");
    let j = write(&dir, "bad.json", "{\"a\":");
    let y = write(&dir, "bad.yaml", ": : :");
    let t = write(&dir, "bad.toml", "a = ");
    trongo(&["embed", "-i", &j], "").fails_with(1, "error: parsing JSON:");
    trongo(&["embed", "-i", &y], "").fails_with(1, "error: parsing YAML:");
    trongo(&["embed", "-i", &t], "").fails_with(1, "error: parsing TOML:");
}

#[test]
fn embed_snippet_errors_exit_1() {
    let dir = scratch("embed_err");
    let f = write(&dir, "err.json", r#"{"a": "!trongo (nope)"}"#);
    trongo(&["embed", "-i", &f], "").fails_with(1, "error: undefined function `nope`");
}

#[test]
fn embed_honors_fuel_limits() {
    let dir = scratch("embed_fuel");
    let f = write(&dir, "big.json", r#"{"a": "!trongo (range 0 100000)"}"#);
    trongo(&["embed", "-i", &f, "--max-value-len", "10"], "")
        .fails_with(EXIT_RESOURCE_LIMIT, "resource limit exceeded");
}

#[test]
fn embed_report_fuel() {
    let dir = scratch("embed_report");
    let f = write(&dir, "x.json", r#"{"a": "!trongo (+ 1 2)"}"#);
    let r = trongo(&["embed", "-i", &f, "--report-fuel"], "");
    assert_eq!(json(r.ok()), serde_json::json!({"a": 3}));
    assert!(r.stderr.starts_with("fuel: steps="));
}

#[test]
fn embed_with_root_can_include() {
    let dir = scratch("embed_root");
    write(&dir, "db.trongo", "{:port 5432}");
    let f = write(&dir, "x.yaml", "db: !trongo (include \"db.trongo\")\n");
    let root = dir.to_string_lossy().into_owned();
    assert_eq!(
        trongo(&["embed", "-i", &f, "--root", &root], "").ok(),
        "db:\n  port: 5432\n"
    );
}

// ---------------------------------------------------------------------------
// convert
// ---------------------------------------------------------------------------

#[test]
fn convert_defaults_to_trongo_and_keeps_snippets_verbatim() {
    let dir = scratch("convert_default");
    let f = write(
        &dir,
        "x.json",
        r#"{"a": "!trongo (+ 1 2)", "b": [1, null]}"#,
    );
    assert_eq!(
        trongo(&["convert", "-i", &f], "").ok(),
        "{:a \"!trongo (+ 1 2)\" :b [1 nil]}\n"
    );
}

#[test]
fn convert_pretty_indents_trongo_output() {
    let dir = scratch("convert_pretty");
    let f = write(&dir, "x.json", r#"{"a": 1, "b": [1, null]}"#);
    assert_eq!(
        trongo(&["convert", "-i", &f, "--pretty"], "").ok(),
        "{\n  :a 1\n  :b [1 nil]\n}\n"
    );
}

#[test]
fn convert_pretty_does_not_change_other_formats() {
    let a = trongo(
        &["convert", "--from", "json", "--to", "json"],
        r#"{"a":[1]}"#,
    )
    .ok()
    .to_owned();
    let b = trongo(
        &["convert", "--from", "json", "--to", "json", "--pretty"],
        r#"{"a":[1]}"#,
    )
    .ok()
    .to_owned();
    assert_eq!(a, b);
}

#[test]
fn convert_between_every_format_pair_round_trips() {
    let doc = serde_json::json!({"name": "x", "n": 3, "on": true, "list": [1, 2], "t": {"k": "v"}});
    let src = doc.to_string();
    for to in ["json", "yaml", "toml"] {
        let mid = trongo(&["convert", "--from", "json", "--to", to], &src)
            .ok()
            .to_owned();
        let back = trongo(&["convert", "--from", to, "--to", "json"], &mid)
            .ok()
            .to_owned();
        assert_eq!(json(&back), doc, "via {to}");
    }
}

#[test]
fn convert_trongo_output_evaluates_back_to_the_same_value() {
    let doc = r#"{"a": [1, 2.5, "s", null, true], "b": {"c": {}}}"#;
    let src = trongo(&["convert", "--from", "json"], doc).ok().to_owned();
    let out = trongo(&["eval"], &src).ok().to_owned();
    assert_eq!(json(&out), json(doc));
}

#[test]
fn convert_infers_the_input_format_from_the_extension() {
    let dir = scratch("convert_infer");
    let t = write(&dir, "x.toml", "a = 1\n");
    let y = write(&dir, "x.yml", "a: 1\n");
    assert_eq!(trongo(&["convert", "-i", &t], "").ok(), "{:a 1}\n");
    assert_eq!(trongo(&["convert", "-i", &y], "").ok(), "{:a 1}\n");
}

#[test]
fn convert_from_overrides_the_extension() {
    let dir = scratch("convert_from");
    let f = write(&dir, "x.json", "a: 1\n");
    assert_eq!(
        trongo(&["convert", "-i", &f, "--from", "yaml"], "").ok(),
        "{:a 1}\n"
    );
}

#[test]
fn convert_stdin_requires_from() {
    trongo(&["convert"], r#"{"a":1}"#).fails_with(1, "could not infer input format");
    trongo(&["convert", "-i", "-"], r#"{"a":1}"#).fails_with(1, "could not infer input format");
}

#[test]
fn convert_unknown_extension_requires_from() {
    let dir = scratch("convert_ext");
    let f = write(&dir, "x.txt", "{}");
    trongo(&["convert", "-i", &f], "").fails_with(1, "pass --from json|yaml|toml");
}

#[test]
fn convert_missing_file_exits_1() {
    trongo(&["convert", "-i", "definitely-missing.json"], "")
        .fails_with(1, "error: reading definitely-missing.json:");
}

#[test]
fn convert_malformed_input_names_the_format() {
    trongo(&["convert", "--from", "json"], "{\"a\":").fails_with(1, "error: parsing JSON:");
    trongo(&["convert", "--from", "yaml"], ": : :").fails_with(1, "error: parsing YAML:");
    trongo(&["convert", "--from", "toml"], "a = ").fails_with(1, "error: parsing TOML:");
}

#[test]
fn convert_rejects_trongo_as_an_input_format() {
    let r = trongo(&["convert", "--from", "trongo"], "{:a 1}");
    assert_eq!(r.code, EXIT_USAGE);
    assert!(r.stderr.contains("invalid value 'trongo'"), "{}", r.stderr);
}

#[test]
#[ignore = "bug: convert parses YAML with serde_yaml into serde_json::Value, so a \
            `!trongo` tag fails with `invalid type: enum` instead of being kept \
            as the snippet string convert promises not to evaluate"]
fn convert_keeps_yaml_trongo_tags() {
    let r = trongo(
        &["convert", "-i", &example("embedded.yaml"), "--to", "json"],
        "",
    );
    let v = json(r.ok());
    assert_eq!(v["app"], "trongoscript-demo");
}
