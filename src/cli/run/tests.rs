//! Run-boundary tests: outcomes, stream routing, early stopping, and localized
//! invocation-message rendering.
//!
//! These tests drive [`super::run`] in-process with a recording pipeline, an
//! injected `MapEnv`, and in-memory streams, so they never touch the process
//! environment, the working directory, or the terminal.

use ortho_config::{MapEnv, langid};
use rstest::rstest;
use std::cell::Cell;

use super::diagnostic::{diagnostic, diagnostic_message};
pub(super) use super::tests_io::{DiagnosticOutput, RenderedOutput};
use super::tests_localized::pseudo_catalogues;
use super::{RunContext, Streams, run};
use crate::app::pipeline::{PipelineFailure, ValidationPipeline, Verdict};
use crate::app::settings::ValidationInput;
use crate::cli::error::InvocationError;
use crate::cli::l10n::{Catalogues, MessageId, build_localizer};
use crate::outcome::RunOutcome;

/// A pipeline that records how often it was called and returns a fixed result.
pub(super) struct RecordingPipeline {
    calls: Cell<usize>,
    result: Result<Verdict, PipelineFailure>,
}

impl RecordingPipeline {
    /// Returns a pipeline that reports `result` and counts its calls.
    pub(super) fn new(result: Result<Verdict, PipelineFailure>) -> Self {
        Self {
            calls: Cell::new(0),
            result,
        }
    }

    /// Returns how many times [`ValidationPipeline::validate`] ran.
    pub(super) fn calls(&self) -> usize {
        self.calls.get()
    }
}

impl ValidationPipeline for RecordingPipeline {
    fn validate(&self, _input: &ValidationInput) -> Result<Verdict, PipelineFailure> {
        self.calls.set(self.calls.get() + 1);
        self.result
    }
}

/// Runs one argument vector and returns its outcome and captured streams.
pub(super) fn run_args(
    argv: &[&str],
    pipeline: &dyn ValidationPipeline,
    env: &MapEnv,
    catalogues: &Catalogues,
) -> (RunOutcome, String, String) {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let outcome = {
        let mut context = RunContext {
            env,
            streams: Streams {
                stdout: &mut stdout,
                stderr: &mut stderr,
            },
            pipeline,
            catalogues,
        };
        run(argv.iter().copied(), &mut context)
    };
    (
        outcome,
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    )
}

/// Runs an `OsString` argument vector and returns its outcome.
pub(super) fn run_os_args(
    argv: &[std::ffi::OsString],
    pipeline: &dyn ValidationPipeline,
    env: &MapEnv,
    catalogues: &Catalogues,
) -> RunOutcome {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut context = RunContext {
        env,
        streams: Streams {
            stdout: &mut stdout,
            stderr: &mut stderr,
        },
        pipeline,
        catalogues,
    };
    run(argv.iter().cloned(), &mut context)
}

/// Every pipeline verdict maps to its outcome and calls the pipeline once.
#[rstest]
#[case::valid(Ok(Verdict::Valid), RunOutcome::Success)]
#[case::invalid(Ok(Verdict::Invalid), RunOutcome::ValidationFailed)]
#[case::schema(Err(PipelineFailure::Schema), RunOutcome::SchemaFailure)]
#[case::markdown(Err(PipelineFailure::MarkdownParse), RunOutcome::MarkdownParseFailure)]
#[case::internal(
    Err(PipelineFailure::Internal(
        crate::app::pipeline::InternalFailureKind::ValidationUnavailable
    )),
    RunOutcome::InternalFailure
)]
fn pipeline_outcomes_map_to_exit_codes(
    #[case] result: Result<Verdict, PipelineFailure>,
    #[case] expected: RunOutcome,
) {
    let pipeline = RecordingPipeline::new(result);
    let env = MapEnv::new();
    let (outcome, _stdout, _stderr) = run_args(
        &[
            "mdast-check",
            "validate",
            "--document",
            "article.md",
            "--schema",
            "schema.json",
        ],
        &pipeline,
        &env,
        &Catalogues::shipped(),
    );
    assert_eq!(
        outcome, expected,
        "pipeline result must map to {expected:?}"
    );
    assert_eq!(
        pipeline.calls(),
        1,
        "the pipeline must be called exactly once"
    );
}

/// Help is printed on standard output and the pipeline is not called.
#[rstest]
#[case::root(&["mdast-check", "--help"], "validate")]
#[case::validate(&["mdast-check", "validate", "--help"], "--max-errors")]
fn help_goes_to_stdout(#[case] argv: &[&str], #[case] expected: &str) {
    let pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
    let (outcome, stdout, stderr) =
        run_args(argv, &pipeline, &MapEnv::new(), &Catalogues::shipped());
    assert_eq!(outcome, RunOutcome::Success, "help exits 0");
    assert!(
        stdout.contains(expected),
        "help must mention {expected}, got {stdout}"
    );
    assert!(stderr.is_empty(), "help must not write to stderr");
    assert_eq!(pipeline.calls(), 0, "help must not call the pipeline");
}

/// Version is printed on standard output and exits 0.
#[test]
fn version_goes_to_stdout() {
    let pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
    let (outcome, stdout, _stderr) = run_args(
        &["mdast-check", "--version"],
        &pipeline,
        &MapEnv::new(),
        &Catalogues::shipped(),
    );
    assert_eq!(outcome, RunOutcome::Success, "version exits 0");
    assert!(
        stdout.contains(env!("CARGO_PKG_VERSION")),
        "version prints the package version, got {stdout}"
    );
    assert_eq!(pipeline.calls(), 0, "version must not call the pipeline");
}

/// Every invocation error exits 2, writes to standard error, and never calls
/// the pipeline.
#[rstest]
#[case::unknown_flag(&["mdast-check", "validate", "--colour"], "--colour")]
#[case::missing_document(&["mdast-check", "validate"], "--document")]
#[case::empty_document(&["mdast-check", "validate", "--document", ""], "--document")]
#[case::missing_schema(&["mdast-check", "validate", "--document", "a.md"], "schema")]
#[case::schema_dash(
    &["mdast-check", "validate", "--document", "a.md", "--schema", "-"],
    "--schema must not be `-`, which means standard input for the document; write `./-` for a file named `-`."
)]
#[case::empty_schema(
    &["mdast-check", "validate", "--document", "a.md", "--schema", ""],
    "schema"
)]
#[case::invalid_format(
    &[
        "mdast-check",
        "validate",
        "--document",
        "a.md",
        "--schema",
        "s.json",
        "--format",
        "xml"
    ],
    "human"
)]
#[case::zero_cap(
    &[
        "mdast-check",
        "validate",
        "--document",
        "a.md",
        "--schema",
        "s.json",
        "--max-errors",
        "0"
    ],
    "positive"
)]
fn invocation_errors_exit_2_without_calling_the_pipeline(
    #[case] argv: &[&str],
    #[case] expected: &str,
) {
    let pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
    let (outcome, stdout, stderr) =
        run_args(argv, &pipeline, &MapEnv::new(), &Catalogues::shipped());
    assert_eq!(
        outcome,
        RunOutcome::InvalidInvocation,
        "an invocation error exits 2"
    );
    assert!(
        stdout.is_empty(),
        "an invocation error writes nothing to stdout"
    );
    assert!(
        stderr.contains(expected),
        "standard error must mention {expected}, got {stderr}"
    );
    assert_eq!(pipeline.calls(), 0, "the pipeline must not run");
}

/// A missing subcommand is an invocation error, not help.
#[test]
fn missing_subcommand_exits_2() {
    let pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
    let (outcome, stdout, stderr) = run_args(
        &["mdast-check"],
        &pipeline,
        &MapEnv::new(),
        &Catalogues::shipped(),
    );
    assert_eq!(outcome, RunOutcome::InvalidInvocation, "a bare run exits 2");
    assert!(stdout.is_empty(), "a bare run writes nothing to stdout");
    assert!(!stderr.is_empty(), "a bare run explains itself on stderr");
    assert_eq!(pipeline.calls(), 0, "the pipeline must not run");
}

/// Every crate-owned invocation-error message renders in the pseudo-locale.
const INVOCATION_ERROR_MESSAGES: [MessageId; 25] = [
    MessageId::ValueEmpty,
    MessageId::ValueSchemaDashReserved,
    MessageId::ValueInvalidFormat,
    MessageId::ValueInvalidSchemaFormat,
    MessageId::ValueInvalidBoolean,
    MessageId::ValueNotPositive,
    MessageId::MissingDocument,
    MessageId::MissingSchema,
    MessageId::ConfigFileMissing,
    MessageId::ConfigFileNotRegular,
    MessageId::ConfigFileMalformed,
    MessageId::ConfigFileUnsupportedFormat,
    MessageId::ConfigFileUnreadable,
    MessageId::ConfigExpectedString,
    MessageId::ConfigExpectedBoolean,
    MessageId::ConfigExpectedInteger,
    MessageId::ConfigExpectedTable,
    MessageId::ConfigPathUnresolved,
    MessageId::ConfigWorkingDirectoryNonUtf8,
    MessageId::ConfigMergeFailed,
    MessageId::ConfigFileUnknownKey,
    MessageId::ConfigExtendsCycle,
    MessageId::ConfigExtendsNonEmpty,
    MessageId::EnvUnknownVariable,
    MessageId::EnvNonUtf8,
];

/// Builds a representative invocation error for each catalogue message.
fn synthetic_invocation_error(message: MessageId) -> InvocationError {
    match message {
        MessageId::ValueEmpty
        | MessageId::ValueSchemaDashReserved
        | MessageId::ValueInvalidFormat
        | MessageId::ValueInvalidSchemaFormat
        | MessageId::ValueInvalidBoolean
        | MessageId::ValueNotPositive => InvocationError::Value {
            key: "--schema".to_owned(),
            value: "x".to_owned(),
            message,
        },
        MessageId::MissingDocument => InvocationError::MissingDocument,
        MessageId::MissingSchema => InvocationError::MissingSchema,
        MessageId::ConfigFileUnknownKey => InvocationError::ConfigUnknownKey {
            path: "c.toml".to_owned(),
            key: "unknown".to_owned(),
        },
        MessageId::ConfigMergeFailed => InvocationError::ConfigMergeFailed,
        MessageId::EnvUnknownVariable => InvocationError::EnvUnknownVariable {
            variable: "VAR".to_owned(),
        },
        MessageId::EnvNonUtf8 => InvocationError::EnvNonUtf8 {
            variable: "MDAST_CHECK_CMDS_VALIDATE_SCHEMA".to_owned(),
        },
        MessageId::ConfigExpectedString
        | MessageId::ConfigExpectedBoolean
        | MessageId::ConfigExpectedInteger
        | MessageId::ConfigExpectedTable => InvocationError::ConfigValue {
            path: "c.toml".to_owned(),
            key: "schema".to_owned(),
            message,
            source: None,
        },
        MessageId::ConfigFileMissing
        | MessageId::ConfigFileNotRegular
        | MessageId::ConfigFileMalformed
        | MessageId::ConfigFileUnsupportedFormat
        | MessageId::ConfigFileUnreadable
        | MessageId::ConfigPathUnresolved
        | MessageId::ConfigWorkingDirectoryNonUtf8
        | MessageId::ConfigExtendsCycle
        | MessageId::ConfigExtendsNonEmpty => InvocationError::Config {
            path: "c.toml".to_owned(),
            message,
            chain: (message == MessageId::ConfigExtendsCycle)
                .then(|| "a.toml -> b.toml -> a.toml".to_owned()),
            source: None,
        },
        other => panic!("{other:?} is not an invocation-error message"),
    }
}

/// Every invocation-error message renders localized inner and wrapped text.
#[test]
fn pseudo_locale_every_invocation_error_message_is_localized() {
    let catalogues = pseudo_catalogues();
    let localizer = build_localizer(&langid!("qaa"), &catalogues);
    for message in INVOCATION_ERROR_MESSAGES {
        let error = synthetic_invocation_error(message);
        let inner = diagnostic_message(&error, localizer.as_ref());
        let full = diagnostic(&error, localizer.as_ref());
        let label = format!("{message:?}");
        DiagnosticOutput {
            full: &full,
            inner: &inner,
            label: &label,
        }
        .assert_localized();
    }
}

/// A localized wrapper must not hide an untranslated inner diagnostic.
#[test]
#[should_panic(expected = "inner message")]
fn localized_wrapper_does_not_hide_untranslated_inner_message() {
    let catalogues = pseudo_catalogues();
    let localizer = build_localizer(&langid!("qaa"), &catalogues);
    let error = InvocationError::usage(clap::Error::raw(
        clap::error::ErrorKind::InvalidValue,
        "synthetic error",
    ));
    let inner = diagnostic_message(&error, localizer.as_ref());
    let full = diagnostic(&error, localizer.as_ref());
    let wrapper_only = RenderedOutput {
        text: &full,
        label: "localized wrapper",
    };
    assert!(
        wrapper_only.unlocalized_lines().is_empty(),
        "the localized wrapper alone leaves no unmarked lines"
    );
    DiagnosticOutput {
        full: &full,
        inner: &inner,
        label: "untranslated inner message",
    }
    .assert_localized();
}
