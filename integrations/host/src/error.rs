//! Errors as the bindings report them.
//!
//! Ruby and PHP each map [`ErrorKind`] onto their own exception classes, so
//! the classification lives here once instead of being re-derived from
//! [`EvalError`] variants in two languages.

use std::fmt;

use trongoscript::{EvalError, SandboxError};

/// What went wrong, at the granularity a host language exposes as distinct
/// exception classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The source text (or a YAML document handed to `embed_yaml`) does not
    /// parse.
    Parse,
    /// The script ran out of a fuel budget: steps, depth, value size, or
    /// total allocation. Retrying with larger limits may succeed.
    ResourceLimit,
    /// A sandboxed filesystem operation was refused or failed, including
    /// using `include` / `read-file` with no sandbox configured.
    Sandbox,
    /// The script is wrong: an undefined symbol, a type error, a failing
    /// builtin, and so on.
    Eval,
    /// A host-defined function failed. The binding normally re-raises the
    /// host's own exception instead of this one.
    Callback,
    /// The host passed an invalid option or value.
    Argument,
    /// The interpreter itself failed: a panic, or no thread could be started.
    Internal,
}

/// An error crossing the binding boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostError {
    pub kind: ErrorKind,
    pub message: String,
}

impl HostError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn argument(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Argument, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Internal, message)
    }
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for HostError {}

impl From<EvalError> for HostError {
    fn from(e: EvalError) -> Self {
        // Resource limits are checked first: a parse that nests too deeply
        // is a resource problem, and `is_resource_limit` already says so.
        let kind = if e.is_resource_limit() {
            ErrorKind::ResourceLimit
        } else {
            match e {
                EvalError::Parse(_) => ErrorKind::Parse,
                EvalError::Sandbox(_) | EvalError::NoSandbox => ErrorKind::Sandbox,
                _ => ErrorKind::Eval,
            }
        };
        Self::new(kind, e.to_string())
    }
}

impl From<SandboxError> for HostError {
    fn from(e: SandboxError) -> Self {
        Self::new(ErrorKind::Sandbox, e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trongoscript::{eval_source, BuiltinError, Context, EvalConfig, FuelLimits};

    fn eval_err(src: &str) -> EvalError {
        let mut ctx = Context::new(EvalConfig::default());
        eval_source(src, &mut ctx).unwrap_err()
    }

    #[test]
    fn constructors_set_kind_and_message() {
        let a = HostError::argument("bad option");
        assert_eq!(a.kind, ErrorKind::Argument);
        assert_eq!(a.message, "bad option");
        let i = HostError::internal("thread died");
        assert_eq!(i.kind, ErrorKind::Internal);
        assert_eq!(i.message, "thread died");
    }

    #[test]
    fn display_is_the_bare_message() {
        let e = HostError::new(ErrorKind::Callback, "host fn failed");
        assert_eq!(e.to_string(), "host fn failed");
        // Usable as a boxed std error.
        let boxed: Box<dyn std::error::Error> = Box::new(e);
        assert_eq!(boxed.to_string(), "host fn failed");
    }

    #[test]
    fn parse_errors_map_to_parse() {
        let e = HostError::from(eval_err("(+ 1"));
        assert_eq!(e.kind, ErrorKind::Parse);
        assert!(e.message.starts_with("parse error"), "{}", e.message);
    }

    #[test]
    fn too_deep_parse_is_a_resource_limit() {
        let src = "[".repeat(100_000) + &"]".repeat(100_000);
        let e = HostError::from(eval_err(&src));
        assert_eq!(e.kind, ErrorKind::ResourceLimit);
    }

    #[test]
    fn fuel_exhaustion_is_a_resource_limit() {
        let limits = FuelLimits {
            max_steps: 50,
            ..FuelLimits::default()
        };
        let mut ctx = Context::new(EvalConfig::default().with_fuel_limits(limits));
        let err = eval_source("(defn f [n] (f n)) (f 1)", &mut ctx).unwrap_err();
        let e = HostError::from(err);
        assert_eq!(e.kind, ErrorKind::ResourceLimit);
    }

    #[test]
    fn missing_sandbox_maps_to_sandbox() {
        let e = HostError::from(eval_err(r#"(read-file "x.txt")"#));
        assert_eq!(e.kind, ErrorKind::Sandbox);
    }

    #[test]
    fn sandbox_eval_error_maps_to_sandbox() {
        let e = HostError::from(EvalError::Sandbox(SandboxError::Escape("../x".into())));
        assert_eq!(e.kind, ErrorKind::Sandbox);
        assert_eq!(e.message, "sandbox: path escapes sandbox root: ../x");
    }

    #[test]
    fn raw_sandbox_error_maps_to_sandbox() {
        let e = HostError::from(SandboxError::NotFound("a.trongo".into()));
        assert_eq!(e.kind, ErrorKind::Sandbox);
        assert_eq!(e.message, "path not found: a.trongo");
    }

    #[test]
    fn script_errors_map_to_eval() {
        for src in ["undefined-thing", "(nope 1)", "(1 2)", r#"(upcase 1)"#] {
            let e = HostError::from(eval_err(src));
            assert_eq!(e.kind, ErrorKind::Eval, "{}: {}", src, e.message);
        }
        let e = HostError::from(EvalError::Builtin(BuiltinError::Failed {
            function: "f".into(),
            message: "boom".into(),
        }));
        assert_eq!(e.kind, ErrorKind::Eval);
    }
}

// Copyright (c) 2026 Durable Programming, LLC.
