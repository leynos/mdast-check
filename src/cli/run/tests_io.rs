//! Stream write-failure tests for the run boundary.
//!
//! Decision D9 fixes how write failures affect the outcome: a failed write to
//! standard output while printing help or version is an internal failure, and
//! a failed write to standard error leaves the already-decided status alone.
//! These tests inject writers that fail on the write, on the flush, or both,
//! and check that the outcome follows those rules.

use std::io::{self, Write};

use ortho_config::MapEnv;

use super::{RunContext, Streams, run};
use crate::cli::l10n::Catalogues;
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

/// A failed write while printing help is an internal failure.
#[test]
fn failed_help_write_yields_internal_failure() {
    let mut stderr = Vec::new();
    let outcome = run_with_streams(&["mdast-check", "--help"], &mut FailingWriter, &mut stderr);
    assert_eq!(
        outcome,
        RunOutcome::InternalFailure,
        "a failed help write must yield exit 5"
    );
    assert!(stderr.is_empty(), "help must not report on stderr");
}

/// A failed write while printing version is an internal failure.
#[test]
fn failed_version_write_yields_internal_failure() {
    let mut stderr = Vec::new();
    let outcome = run_with_streams(
        &["mdast-check", "--version"],
        &mut FailingWriter,
        &mut stderr,
    );
    assert_eq!(
        outcome,
        RunOutcome::InternalFailure,
        "a failed version write must yield exit 5"
    );
    assert!(stderr.is_empty(), "version must not report on stderr");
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
