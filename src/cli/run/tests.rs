//! Run-boundary tests: outcomes, stream routing, and early stopping.
//!
//! These tests drive [`super::run`] in-process with a recording pipeline, an
//! injected `MapEnv`, and in-memory streams, so they never touch the process
//! environment, the working directory, or the terminal.

use ortho_config::MapEnv;
use rstest::rstest;
use std::cell::Cell;

use super::{RunContext, Streams, run};
use crate::app::pipeline::{PipelineFailure, ValidationPipeline, Verdict};
use crate::app::settings::ValidationInput;
use crate::cli::l10n::Catalogues;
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
    "-"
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
    /// Whether the placeholder pipeline should be used.
    uses_placeholder: bool,
    /// The outcome the run must produce.
    expected: RunOutcome,
    /// A label for assertion messages.
    label: &'static str,
}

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

/// English fragments that must never reach pseudo-localized output.
const ENGLISH_LEAK_TOKENS: [&str; 7] = [
    "No schema given",
    "must be",
    "For more information",
    "not implemented yet",
    "Unexpected argument",
    "a value is required",
    "requires a value",
];

/// The cases exercised under the pseudo-locale.
const LOCALIZED_CASES: [LocalizedCase; 6] = [
    LocalizedCase {
        argv: &["mdast-check", "validate", "--colour"],
        uses_placeholder: false,
        expected: RunOutcome::InvalidInvocation,
        label: "unknown flag",
    },
    LocalizedCase {
        argv: &["mdast-check", "validate", "--document"],
        uses_placeholder: false,
        expected: RunOutcome::InvalidInvocation,
        label: "missing value",
    },
    LocalizedCase {
        argv: &["mdast-check", "validate", "--document", "a.md"],
        uses_placeholder: false,
        expected: RunOutcome::InvalidInvocation,
        label: "missing schema",
    },
    LocalizedCase {
        argv: &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "-",
        ],
        uses_placeholder: false,
        expected: RunOutcome::InvalidInvocation,
        label: "schema dash",
    },
    LocalizedCase {
        argv: &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "s.json",
            "--max-errors",
            "0",
        ],
        uses_placeholder: false,
        expected: RunOutcome::InvalidInvocation,
        label: "zero cap",
    },
    LocalizedCase {
        argv: &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "s.json",
        ],
        uses_placeholder: true,
        expected: RunOutcome::InternalFailure,
        label: "placeholder",
    },
];

/// Checks one pseudo-locale case for outcome, stream, and English leaks.
fn assert_localized_case(case: &LocalizedCase, context: &LocalizedContext<'_>) {
    let pipeline = if case.uses_placeholder {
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
    assert!(
        stderr.contains('⟦'),
        "{} must render catalogue text, got {stderr:?}",
        case.label
    );
    for token in ENGLISH_LEAK_TOKENS {
        assert!(
            !stderr.contains(token),
            "{} must not leak English {token:?}, got {stderr:?}",
            case.label
        );
    }
}

/// Under the pseudo-locale every invocation error and the placeholder are
/// catalogue-rendered, never left in English.
#[test]
fn pseudo_locale_errors_are_localized() {
    let catalogues = pseudo_catalogues();
    let env = MapEnv::new().with_var("LANG", "qaa");
    let valid = RecordingPipeline::new(Ok(Verdict::Valid));
    let placeholder = RecordingPipeline::new(Err(PipelineFailure::Internal(
        crate::app::pipeline::InternalFailureKind::ValidationUnavailable,
    )));
    let context = LocalizedContext {
        valid: &valid,
        placeholder: &placeholder,
        env: &env,
        catalogues: &catalogues,
    };
    for case in &LOCALIZED_CASES {
        assert_localized_case(case, &context);
    }
}
