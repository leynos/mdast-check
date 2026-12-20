//! Pseudo-locale run-boundary localization helpers and mapped `clap` errors.
//!
//! The pseudo-locale output tests cover help, version, invocation errors, and
//! environment errors in sibling modules. This module owns their shared
//! catalogue fixture and line scan, and exercises every mapped `clap` error kind
//! through the same diagnostic renderer the run boundary uses.

use ortho_config::{MapEnv, langid};

use super::diagnostic::{diagnostic, diagnostic_message};
use super::localized_command;
use super::tests::{DiagnosticOutput, RecordingPipeline, run_args};
use crate::app::pipeline::{InternalFailureKind, PipelineFailure, Verdict};
use crate::cli::error::InvocationError;
use crate::cli::l10n::{Catalogues, build_localizer};
use crate::outcome::RunOutcome;

/// The pseudo-locale catalogues: English plus the generated `qaa` catalogue.
pub(super) fn pseudo_catalogues() -> Catalogues {
    let english = include_str!("../../../locales/en/messages.ftl");
    Catalogues::from_sources(vec![
        (ortho_config::langid!("en"), english.to_owned()),
        (
            ortho_config::langid!("qaa"),
            crate::cli::l10n::pseudo::pseudo_locale_source(english),
        ),
    ])
    .expect("the pseudo catalogue is valid")
}

/// One invocation and outcome checked under the pseudo-locale.
#[derive(Clone, Copy)]
struct LocalizedCase {
    /// The argument vector to run.
    argv: &'static [&'static str],
    /// The outcome the run must produce.
    expected: RunOutcome,
    /// A label for assertion messages.
    label: &'static str,
}

/// The expected outcome for an invocation error case.
const ERROR: RunOutcome = RunOutcome::InvalidInvocation;
/// The expected outcome for the placeholder pipeline case.
const PLACEHOLDER: RunOutcome = RunOutcome::InternalFailure;

/// The fixtures shared by every localized-error case.
struct LocalizedContext<'a> {
    /// Pipeline returning `Valid`.
    valid: &'a RecordingPipeline,
    /// Pipeline reporting the placeholder failure.
    placeholder: &'a RecordingPipeline,
    /// The pseudo-locale environment.
    env: &'a MapEnv,
    /// The catalogues including `qaa`.
    catalogues: &'a Catalogues,
}

/// English fragments that must never reach localized output.
pub(super) const ENGLISH_LEAK_TOKENS: [&str; 28] = [
    "No schema given",
    "must be",
    "For more information",
    "not implemented yet",
    "Unexpected argument",
    "unexpected argument",
    "Unknown argument",
    "unknown argument",
    "a value is required",
    "requires a value",
    "invalid type",
    "expected",
    "invalid value",
    "cannot be used",
    "unrecognized subcommand",
    "Usage:",
    "Options:",
    "Commands:",
    "possible values",
    "Print help",
    "Print version",
    "unknown field",
    "TOML parse error",
    "json5 feature disabled",
    "line 1",
    "error: ",
    "too many values",
    "needs more values",
];

/// The cases exercised under the pseudo-locale.
const LOCALIZED_CASES: [(&[&str], RunOutcome, &str); 19] = [
    (
        &["mdast-check", "validate", "--colour"],
        ERROR,
        "unknown flag",
    ),
    (&["mdast-check", "lint"], ERROR, "invalid subcommand"),
    (&["mdast-check"], ERROR, "missing subcommand"),
    (&["mdast-check", "validate"], ERROR, "missing document"),
    (
        &["mdast-check", "validate", "--document"],
        ERROR,
        "missing value",
    ),
    (&["mdast-check", "--help=1"], ERROR, "too many values"),
    (
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "s.json",
            "--max-errors=",
        ],
        ERROR,
        "empty number",
    ),
    (
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "s.json",
            "--max-errors",
            "1,2",
        ],
        ERROR,
        "invalid number",
    ),
    (
        &[
            "mdast-check",
            "validate",
            "--document",
            "a",
            "--document",
            "b",
        ],
        ERROR,
        "repeated argument",
    ),
    (
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--quiet",
            "false",
        ],
        ERROR,
        "space-separated boolean",
    ),
    (
        &["mdast-check", "validate", "--document", "a.md"],
        ERROR,
        "missing schema",
    ),
    (
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "-",
        ],
        ERROR,
        "schema dash",
    ),
    (
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "",
        ],
        ERROR,
        "empty schema",
    ),
    (
        &["mdast-check", "validate", "--document", ""],
        ERROR,
        "empty document",
    ),
    (
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "s.json",
            "--format",
            "xml",
        ],
        ERROR,
        "invalid format",
    ),
    (
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "s.json",
            "--schema-format",
            "xml",
        ],
        ERROR,
        "invalid schema format",
    ),
    (
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "s.json",
            "--quiet=maybe",
        ],
        ERROR,
        "invalid boolean",
    ),
    (
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "s.json",
            "--max-errors",
            "0",
        ],
        ERROR,
        "zero cap",
    ),
    (
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "s.json",
        ],
        PLACEHOLDER,
        "placeholder",
    ),
];

/// Checks one pseudo-locale case for outcome, stream, and full-output leaks.
fn assert_localized_case(case: &LocalizedCase, context: &LocalizedContext<'_>) {
    let pipeline = if case.expected == RunOutcome::InternalFailure {
        context.placeholder
    } else {
        context.valid
    };
    let (outcome, stdout, stderr) = run_args(case.argv, pipeline, context.env, context.catalogues);
    assert_eq!(
        outcome, case.expected,
        "{} must map to {:?}",
        case.label, case.expected
    );
    assert!(
        stdout.is_empty(),
        "{} must write nothing to stdout",
        case.label
    );
    let localizer = build_localizer(&langid!("qaa"), context.catalogues);
    DiagnosticOutput::wrapped(&stderr, localizer.as_ref(), case.label)
        .expect("the run boundary writes one localized diagnostic")
        .assert_localized();
}

/// Under the pseudo-locale every invocation error and the placeholder are
/// catalogue-rendered, never left in English.
#[test]
fn pseudo_locale_errors_are_localized() {
    let catalogues = pseudo_catalogues();
    let env = MapEnv::new().with_var("LANG", "qaa");
    let valid = RecordingPipeline::new(Ok(Verdict::Valid));
    let placeholder = RecordingPipeline::new(Err(PipelineFailure::Internal(
        InternalFailureKind::ValidationUnavailable,
    )));
    let context = LocalizedContext {
        valid: &valid,
        placeholder: &placeholder,
        env: &env,
        catalogues: &catalogues,
    };
    for &(argv, expected, label) in &LOCALIZED_CASES {
        let case = LocalizedCase {
            argv,
            expected,
            label,
        };
        assert_localized_case(&case, &context);
    }
}

/// The `clap` error kinds that map to catalogue error identifiers.
const MAPPED_ERROR_KINDS: [clap::error::ErrorKind; 13] = [
    clap::error::ErrorKind::ArgumentConflict,
    clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand,
    clap::error::ErrorKind::InvalidSubcommand,
    clap::error::ErrorKind::InvalidUtf8,
    clap::error::ErrorKind::InvalidValue,
    clap::error::ErrorKind::MissingRequiredArgument,
    clap::error::ErrorKind::MissingSubcommand,
    clap::error::ErrorKind::NoEquals,
    clap::error::ErrorKind::TooFewValues,
    clap::error::ErrorKind::TooManyValues,
    clap::error::ErrorKind::UnknownArgument,
    clap::error::ErrorKind::ValueValidation,
    clap::error::ErrorKind::WrongNumberOfValues,
];

/// Builds a synthetic error with every placeable its catalogue entry needs.
fn mapped_clap_error(kind: clap::error::ErrorKind) -> clap::Error {
    use clap::error::{ContextKind, ContextValue};

    let mut error = clap::Error::raw(kind, "synthetic error");
    error.insert(
        ContextKind::InvalidArg,
        ContextValue::String("--document <PATH>".to_owned()),
    );
    error.insert(
        ContextKind::InvalidValue,
        ContextValue::String("value".to_owned()),
    );
    if kind == clap::error::ErrorKind::InvalidSubcommand {
        error.insert(
            ContextKind::InvalidSubcommand,
            ContextValue::String("lint".to_owned()),
        );
    }
    error
}

/// Every mapped `clap` error kind renders localized diagnostics.
#[test]
fn pseudo_locale_every_mapped_clap_error_kind_is_localized() {
    let catalogues = pseudo_catalogues();
    let localizer = build_localizer(&langid!("qaa"), &catalogues);
    let command = localized_command(localizer.as_ref());
    for kind in MAPPED_ERROR_KINDS {
        let error = ortho_config::localize_clap_error_with_command(
            mapped_clap_error(kind),
            localizer.as_ref(),
            Some(&command),
        );
        let invocation = InvocationError::usage(error);
        let inner = diagnostic_message(&invocation, localizer.as_ref());
        let text = diagnostic(&invocation, localizer.as_ref());
        let label = format!("clap error {kind:?}");
        DiagnosticOutput {
            full: &text,
            inner: &inner,
            label: &label,
        }
        .assert_localized();
    }
}
