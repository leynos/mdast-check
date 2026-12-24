//! Stream output and write-failure tests for the run boundary.
//!
//! Decision D9 fixes how write failures affect the outcome: a failed write to
//! standard output while printing help or version is an internal failure, and
//! a failed write to standard error leaves the already-decided status alone.
//! These tests inject writers that fail on the write, on the flush, or both,
//! and check that the outcome follows those rules.

use std::io::{self, Write};

use ortho_config::MapEnv;
use rstest::rstest;

use super::tests::{RecordingPipeline, run_args};
use super::tests_localized::{ENGLISH_LEAK_TOKENS, pseudo_catalogues};
use super::{RunContext, Streams, run};
use crate::app::pipeline::Verdict;
use crate::cli::l10n::{Catalogues, MessageId, build_localizer, render_with};
use crate::outcome::RunOutcome;
use crate::pipeline::PendingPipeline;

/// A writer that fails on every write and flush.
struct FailingWriter;

impl Write for FailingWriter {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "write refused"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "flush refused"))
    }
}

/// A writer that accepts bytes but fails to flush them.
struct FlushFailingWriter {
    /// Bytes accepted before the flush.
    written: Vec<u8>,
}

impl FlushFailingWriter {
    /// Returns a fresh writer.
    const fn new() -> Self {
        Self {
            written: Vec::new(),
        }
    }
}

impl Write for FlushFailingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.written.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "flush refused"))
    }
}

/// Runs one invocation with the supplied streams.
fn run_with_streams(argv: &[&str], stdout: &mut dyn Write, stderr: &mut dyn Write) -> RunOutcome {
    let env = MapEnv::new();
    let catalogues = Catalogues::shipped();
    let mut context = RunContext {
        env: &env,
        streams: Streams { stdout, stderr },
        pipeline: &PendingPipeline,
        catalogues: &catalogues,
    };
    run(argv.iter().copied(), &mut context)
}

/// A failed write while printing help or version is an internal failure.
#[rstest]
#[case::help(&["mdast-check", "--help"], "help")]
#[case::version(&["mdast-check", "--version"], "version")]
fn failed_display_write_yields_internal_failure(#[case] argv: &[&str], #[case] label: &str) {
    let mut stderr = Vec::new();
    let outcome = run_with_streams(argv, &mut FailingWriter, &mut stderr);
    assert_eq!(
        outcome,
        RunOutcome::InternalFailure,
        "a failed {label} write must yield exit 5"
    );
    assert!(stderr.is_empty(), "{label} must not report on stderr");
}

/// A failed flush while printing help is an internal failure.
#[test]
fn failed_help_flush_yields_internal_failure() {
    let mut writer = FlushFailingWriter::new();
    let mut stderr = Vec::new();
    let outcome = run_with_streams(&["mdast-check", "--help"], &mut writer, &mut stderr);
    assert_eq!(
        outcome,
        RunOutcome::InternalFailure,
        "a failed help flush must yield exit 5"
    );
    assert!(
        !writer.written.is_empty(),
        "the help text must have been handed to the writer before flushing"
    );
    assert!(stderr.is_empty(), "help must not report on stderr");
}

/// A failed stderr write leaves an invocation error's status at exit 2.
#[test]
fn failed_stderr_write_keeps_invocation_status() {
    let mut stdout = Vec::new();
    let outcome = run_with_streams(
        &["mdast-check", "validate", "--colour"],
        &mut stdout,
        &mut FailingWriter,
    );
    assert_eq!(
        outcome,
        RunOutcome::InvalidInvocation,
        "a failed stderr write must not change an invocation error's status"
    );
    assert!(
        stdout.is_empty(),
        "an invocation error writes nothing to stdout"
    );
}

/// A failed stderr write leaves the placeholder's internal failure at exit 5.
#[test]
fn failed_stderr_write_keeps_placeholder_status() {
    let mut stdout = Vec::new();
    let outcome = run_with_streams(
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "s.json",
        ],
        &mut stdout,
        &mut FailingWriter,
    );
    assert_eq!(
        outcome,
        RunOutcome::InternalFailure,
        "a failed stderr write must not change the placeholder's status"
    );
    assert!(
        stdout.is_empty(),
        "the placeholder writes nothing to stdout"
    );
}

/// Help and version never leak unlocalized heading or argument text.
#[test]
fn pseudo_locale_help_and_version_are_localized() {
    let catalogues = pseudo_catalogues();
    let env = MapEnv::new().with_var("LANG", "qaa");
    let pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
    let help_cases: [(&[&str], &str); 2] = [
        (&["mdast-check", "--help"], "root help"),
        (&["mdast-check", "validate", "--help"], "validate help"),
    ];
    for (argv, label) in help_cases {
        let (outcome, stdout, stderr) = run_args(argv, &pipeline, &env, &catalogues);
        assert_eq!(outcome, RunOutcome::Success, "{label} must exit 0");
        assert!(stderr.is_empty(), "{label} must write nothing to stderr");
        RenderedOutput {
            text: &stdout,
            label,
        }
        .assert_localized();
    }
    let version = format!("mdast-check {}\n", env!("CARGO_PKG_VERSION"));
    let (outcome, stdout, stderr) =
        run_args(&["mdast-check", "--version"], &pipeline, &env, &catalogues);
    assert_eq!(outcome, RunOutcome::Success, "version must exit 0");
    assert!(stderr.is_empty(), "version must write nothing to stderr");
    assert_eq!(stdout, version, "version output is the package literal");
    let version_output = RenderedOutput {
        text: &stdout,
        label: "version",
    };
    version_output.assert_lines_localized();
    version_output.assert_no_english_leak();
    assert_eq!(
        pipeline.calls(),
        0,
        "display requests must not call the pipeline"
    );
}

/// The scan sees English help lines when they are not localised.
#[test]
fn english_help_exposes_unlocalized_lines_to_the_scanner() {
    let pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
    let (outcome, stdout, stderr) = run_args(
        &["mdast-check", "--help"],
        &pipeline,
        &MapEnv::new(),
        &Catalogues::shipped(),
    );
    assert_eq!(outcome, RunOutcome::Success, "help exits 0");
    assert!(stderr.is_empty(), "help writes nothing to stderr");
    let help = RenderedOutput {
        text: &stdout,
        label: "English help",
    };
    let offending = help.unlocalized_lines();
    assert!(
        offending.iter().any(|line| line.contains("Usage:")),
        "the scan must see the English usage heading, got {offending:?}"
    );
    assert!(
        offending.iter().any(|line| line.contains("Options:")),
        "the scan must see the English options heading, got {offending:?}"
    );
}

/// A non-UTF-8 argument is rendered from the catalogue.
#[cfg(unix)]
#[test]
fn pseudo_locale_non_utf8_argument_is_localized() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let catalogues = pseudo_catalogues();
    let localizer = build_localizer(&ortho_config::langid!("qaa"), &catalogues);
    let env = MapEnv::new().with_var("LANG", "qaa");
    let pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
    let argv = [
        OsString::from("mdast-check"),
        OsString::from("validate"),
        OsString::from_vec(vec![
            b'-', b'-', b'd', b'o', b'c', b'u', b'm', b'e', b'n', b't', 0xff,
        ]),
    ];
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let outcome = {
        let mut context = RunContext {
            env: &env,
            streams: Streams {
                stdout: &mut stdout,
                stderr: &mut stderr,
            },
            pipeline: &pipeline,
            catalogues: &catalogues,
        };
        run(argv.iter().cloned(), &mut context)
    };
    assert_eq!(
        outcome,
        RunOutcome::InvalidInvocation,
        "a non-UTF-8 argument must exit 2"
    );
    assert_eq!(
        pipeline.calls(),
        0,
        "a non-UTF-8 argument must not call the pipeline"
    );
    assert!(
        stdout.is_empty(),
        "a non-UTF-8 argument must not use stdout"
    );
    let stderr_text = String::from_utf8_lossy(&stderr);
    DiagnosticOutput::wrapped(&stderr_text, localizer.as_ref(), "non-UTF-8 argument")
        .expect("the run boundary writes one localized diagnostic")
        .assert_localized();
}

/// Output text paired with a label for assertion messages.
pub(super) struct RenderedOutput<'a> {
    /// The rendered output to inspect.
    pub(super) text: &'a str,
    /// A label naming the output in assertion failures.
    pub(super) label: &'a str,
}

impl<'a> RenderedOutput<'a> {
    /// Returns the non-empty lines that are neither marked nor permitted literals.
    pub(super) fn unlocalized_lines(&self) -> Vec<&'a str> {
        let version = env!("CARGO_PKG_VERSION");
        let root_version = format!("mdast-check {version}");
        let validate_version = format!("mdast-check-validate {version}");
        self.text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .filter(|line| {
                let trimmed = line.trim();
                !line.contains('⟦')
                    && trimmed != root_version.as_str()
                    && trimmed != validate_version.as_str()
                    && !line.chars().all(|character| {
                        character.is_whitespace() || "-<>[]=,`'.:".contains(character)
                    })
            })
            .collect()
    }

    /// Checks that every non-empty output line is localized or literal.
    pub(super) fn assert_lines_localized(&self) {
        let offending = self.unlocalized_lines();
        assert!(
            offending.is_empty(),
            "{} must be localized line by line; left English: {offending:?}",
            self.label
        );
    }

    /// Checks that localized output contains no raw parser English.
    pub(super) fn assert_no_english_leak(&self) {
        for token in ENGLISH_LEAK_TOKENS {
            assert!(
                !self.text.contains(token),
                "{} must not leak English {token:?}, got {:?}",
                self.label,
                self.text
            );
        }
    }

    /// Checks the marker, line localization, and English leak tokens together.
    pub(super) fn assert_localized(&self) {
        assert!(
            self.text.contains('⟦'),
            "{} must render catalogue text, got {:?}",
            self.label,
            self.text
        );
        self.assert_lines_localized();
        self.assert_no_english_leak();
    }
}

/// Full diagnostic output with its inner message checked separately.
pub(super) struct DiagnosticOutput<'a> {
    /// The complete output, including the localized diagnostic prefix.
    pub(super) full: &'a str,
    /// The inner message before the diagnostic prefix is applied.
    pub(super) inner: &'a str,
    /// A label naming the output in assertion failures.
    pub(super) label: &'a str,
}

impl<'a> DiagnosticOutput<'a> {
    /// Splits a localized diagnostic wrapper from its inner message.
    pub(super) fn wrapped(
        full: &'a str,
        localizer: &dyn ortho_config::Localizer,
        label: &'a str,
    ) -> Option<Self> {
        const SENTINEL: &str = "__MDAST_CHECK_INNER__";
        let rendered = render_with(localizer, MessageId::Diagnostic, &[("message", SENTINEL)]);
        let (prefix, suffix) = rendered.split_once(SENTINEL)?;
        let inner = full
            .strip_suffix('\n')?
            .strip_prefix(prefix)?
            .strip_suffix(suffix)?;
        Some(Self { full, inner, label })
    }

    /// Returns the inner message lines that are neither marked nor permitted
    /// literals.
    fn inner_unlocalized_lines(&self) -> Vec<&str> {
        RenderedOutput {
            text: self.inner,
            label: self.label,
        }
        .unlocalized_lines()
    }

    /// Checks the full output and its inner message independently.
    pub(super) fn assert_localized(&self) {
        RenderedOutput {
            text: self.full,
            label: self.label,
        }
        .assert_localized();
        assert!(
            self.inner.contains('⟦'),
            "{} inner message must render catalogue text, got {:?}",
            self.label,
            self.inner
        );
        let offending = self.inner_unlocalized_lines();
        assert!(
            offending.is_empty(),
            "{} inner message must be localized; left English: {offending:?}",
            self.label
        );
        RenderedOutput {
            text: self.inner,
            label: self.label,
        }
        .assert_no_english_leak();
    }
}
