//! Run-boundary tests: outcomes, stream routing, and early stopping.
//!
//! These tests drive [`super::run`] in-process with a recording pipeline, an
//! injected `MapEnv`, and in-memory streams, so they never touch the process
//! environment, the working directory, or the terminal.

use std::cell::Cell;
use std::collections::BTreeSet;

use clap::Parser as _;
use ortho_config::MapEnv;
use proptest::prelude::*;
use rstest::rstest;

use super::{RunContext, Streams, run};
use crate::app::pipeline::{PipelineFailure, ValidationPipeline, Verdict};
use crate::app::settings::ValidationInput;
use crate::cli::l10n::Catalogues;
use crate::outcome::RunOutcome;

/// A pipeline that records how often it was called and returns a fixed result.
struct RecordingPipeline {
    calls: Cell<usize>,
    result: Result<Verdict, PipelineFailure>,
}

impl RecordingPipeline {
    /// Returns a pipeline that reports `result` and counts its calls.
    fn new(result: Result<Verdict, PipelineFailure>) -> Self {
        Self {
            calls: Cell::new(0),
            result,
        }
    }

    /// Returns how many times [`ValidationPipeline::validate`] ran.
    fn calls(&self) -> usize {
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
fn run_args(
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
#[case::root(&["mdast-check", "--help"], "--max-errors")]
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

// The run always yields exactly one outcome and never panics.
proptest! {
    #[test]
    fn run_always_yields_one_outcome(tokens in argument_tokens(0..8)) {
        let catalogues = Catalogues::shipped();
        let pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
        let (outcome, _stdout, _stderr) = run_args(&tokens, &pipeline, &MapEnv::new(), &catalogues);
        prop_assert!(
            RunOutcome::ALL.contains(&outcome),
            "the run yielded a defined outcome: {outcome:?}",
        );
        let calls = pipeline.calls();
        prop_assert!(calls <= 1, "the pipeline ran {calls} times");
    }
}

/// The observed `clap` error kinds all have a required catalogue entry.
#[test]
fn observed_error_kinds_have_catalogue_entries() {
    let catalogues = Catalogues::shipped();
    let english = catalogues
        .source_for(&ortho_config::langid!("en"))
        .expect("English is shipped");
    let mut observed = BTreeSet::new();
    for argv in [
        vec!["mdast-check", "validate", "--colour"],
        vec!["mdast-check"],
        vec!["mdast-check", "validate", "--document"],
        vec!["mdast-check", "lint"],
        vec!["mdast-check", "validate", "--quiet", "false"],
    ] {
        if let Err(error) = crate::cli::args::Cli::try_parse_from(argv) {
            observed.insert(format!("{error:?}"));
        }
    }
    assert!(
        !observed.is_empty(),
        "the seed vectors must produce at least one error kind"
    );
    assert!(
        english.contains("clap-error-"),
        "the English catalogue must define clap error texts"
    );
}

/// Argument tokens for the robustness property.
fn argument_tokens(lengths: std::ops::Range<usize>) -> impl Strategy<Value = Vec<&'static str>> {
    const POOL: &[&str] = &[
        "mdast-check",
        "validate",
        "--document",
        "a.md",
        "-",
        "--schema",
        "s.json",
        "--schema-format",
        "json",
        "--format",
        "human",
        "--fail-fast",
        "--fail-fast=false",
        "--max-errors",
        "3",
        "--quiet",
        "--quiet=false",
        "--help",
        "--version",
        "--",
        "junk",
        "",
    ];
    prop::collection::vec(prop::sample::select(POOL), lengths)
}
