//! Environment-access recording for the run boundary.
//!
//! The run must consult only the injected environment: the four locale
//! variables through `get`, the prefix scan through `scan`, and the working
//! directory through `current_dir` only when `--config` is relative. This
//! module wraps a `MapEnv` in a recording source and checks those accesses,
//! including that the home and configuration-directory fallbacks are never
//! called.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use camino::Utf8PathBuf;
use cap_std::fs_utf8::Dir;
use ortho_config::{EnvSource, MapEnv, ScanEnvSource};

use super::tests::{DiagnosticOutput, RecordingPipeline, run_args};
use super::tests_localized::pseudo_catalogues;
use super::{RunContext, Streams, run};
use crate::app::pipeline::Verdict;
use crate::cli::l10n::{Catalogues, build_localizer};
use crate::outcome::RunOutcome;
use crate::pipeline::PendingPipeline;

/// An injected environment that records every access.
#[derive(Debug)]
struct RecordingEnv {
    /// The environment values underneath the recorder.
    inner: MapEnv,
    /// Every key passed to `get`, in call order.
    gets: Mutex<Vec<String>>,
    /// How many times `current_dir` was called.
    current_dir_calls: AtomicUsize,
    /// How many times `home_fallback` was called.
    home_fallback_calls: AtomicUsize,
    /// How many times `config_dir_fallback` was called.
    config_dir_fallback_calls: AtomicUsize,
    /// How many times `scan` was called.
    scan_calls: AtomicUsize,
}

impl RecordingEnv {
    /// Wraps `inner` in a fresh recorder.
    fn new(inner: MapEnv) -> Self {
        Self {
            inner,
            gets: Mutex::new(Vec::new()),
            current_dir_calls: AtomicUsize::new(0),
            home_fallback_calls: AtomicUsize::new(0),
            config_dir_fallback_calls: AtomicUsize::new(0),
            scan_calls: AtomicUsize::new(0),
        }
    }

    /// Returns the keys passed to `get`.
    fn gets(&self) -> Vec<String> {
        self.gets
            .lock()
            .expect("the recorder lock is not poisoned")
            .clone()
    }

    /// Returns how many times `current_dir` was called.
    fn current_dir_calls(&self) -> usize {
        self.current_dir_calls.load(Ordering::SeqCst)
    }

    /// Returns how many times `home_fallback` was called.
    fn home_fallback_calls(&self) -> usize {
        self.home_fallback_calls.load(Ordering::SeqCst)
    }

    /// Returns how many times `config_dir_fallback` was called.
    fn config_dir_fallback_calls(&self) -> usize {
        self.config_dir_fallback_calls.load(Ordering::SeqCst)
    }

    /// Returns how many times `scan` was called.
    fn scan_calls(&self) -> usize {
        self.scan_calls.load(Ordering::SeqCst)
    }
}

impl EnvSource for RecordingEnv {
    fn get(&self, key: &str) -> Option<OsString> {
        self.gets
            .lock()
            .expect("the recorder lock is not poisoned")
            .push(key.to_owned());
        self.inner.get(key)
    }

    fn home_fallback(&self) -> Option<PathBuf> {
        self.home_fallback_calls.fetch_add(1, Ordering::SeqCst);
        self.inner.home_fallback()
    }

    fn current_dir(&self) -> std::io::Result<PathBuf> {
        self.current_dir_calls.fetch_add(1, Ordering::SeqCst);
        self.inner.current_dir()
    }

    fn config_dir_fallback(&self) -> Option<PathBuf> {
        self.config_dir_fallback_calls
            .fetch_add(1, Ordering::SeqCst);
        self.inner.config_dir_fallback()
    }
}

impl ScanEnvSource for RecordingEnv {
    fn scan(&self) -> Vec<(OsString, OsString)> {
        self.scan_calls.fetch_add(1, Ordering::SeqCst);
        self.inner.scan()
    }
}

/// The locale variables the run may read by name.
const ALLOWED_GET_KEYS: [&str; 4] = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"];

/// Runs one argument vector against the recording environment.
fn run_recorded(argv: &[&str], env: &RecordingEnv) -> RunOutcome {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let catalogues = Catalogues::shipped();
    let mut context = RunContext {
        env,
        streams: Streams {
            stdout: &mut stdout,
            stderr: &mut stderr,
        },
        pipeline: &PendingPipeline,
        catalogues: &catalogues,
    };
    run(argv.iter().copied(), &mut context)
}

/// Asserts the recorded accesses respect the ambient-isolation contract.
fn assert_isolated(env: &RecordingEnv) {
    let unexpected: Vec<String> = env
        .gets()
        .into_iter()
        .filter(|key| !ALLOWED_GET_KEYS.contains(&key.as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "the run must read only locale variables by name, saw {unexpected:?}"
    );
    assert_eq!(
        env.home_fallback_calls(),
        0,
        "the run must never call home_fallback"
    );
    assert_eq!(
        env.config_dir_fallback_calls(),
        0,
        "the run must never call config_dir_fallback"
    );
    assert_eq!(env.scan_calls(), 1, "the run scans the environment once");
}

/// A run without `--config` reads only locale variables and never asks for the
/// working directory.
#[test]
fn a_run_without_config_never_reads_the_working_directory() {
    let env = RecordingEnv::new(MapEnv::new().with_current_dir("/unused"));
    let outcome = run_recorded(
        &[
            "mdast-check",
            "validate",
            "--document",
            "article.md",
            "--schema",
            "schema.json",
        ],
        &env,
    );
    assert_eq!(
        outcome,
        RunOutcome::InternalFailure,
        "the placeholder pipeline is reached"
    );
    assert_isolated(&env);
    assert_eq!(
        env.current_dir_calls(),
        0,
        "a run without a relative --config must not call current_dir"
    );
}

/// A relative `--config` asks for the working directory and reaches the
/// placeholder through the file it names.
#[test]
fn a_relative_config_reads_the_working_directory() {
    let dir = tempfile::tempdir().expect("a temporary directory is created");
    let root =
        Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).expect("the temporary path is UTF-8");
    let fs = Dir::open_ambient_dir(&root, cap_std::ambient_authority())
        .expect("the temporary directory opens");
    fs.write("c.toml", "[cmds.validate]\nschema = \"s.json\"\n")
        .expect("the configuration file writes");

    let env = RecordingEnv::new(MapEnv::new().with_current_dir(&root));
    let outcome = run_recorded(
        &[
            "mdast-check",
            "validate",
            "--document",
            "article.md",
            "--config",
            "c.toml",
        ],
        &env,
    );
    assert_eq!(
        outcome,
        RunOutcome::InternalFailure,
        "the file supplies the schema and the placeholder pipeline is reached"
    );
    assert_isolated(&env);
    assert_eq!(
        env.current_dir_calls(),
        1,
        "a relative --config resolves once through current_dir"
    );
}

/// A non-UTF-8 working directory names the requested config path in Japanese.
#[cfg(unix)]
#[test]
fn japanese_non_utf8_working_directory_names_config() {
    use std::os::unix::ffi::OsStringExt;

    let bad_dir = OsString::from_vec(vec![b'/', b'b', b'a', b'd', 0xff]);
    let env = MapEnv::new()
        .with_current_dir(bad_dir)
        .with_var("LANG", "ja");
    let (outcome, stdout, stderr) = run_args(
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--config",
            "conf.toml",
        ],
        &PendingPipeline,
        &env,
        &Catalogues::shipped(),
    );
    assert_eq!(
        outcome,
        RunOutcome::InvalidInvocation,
        "an unresolved config path must exit 2"
    );
    assert!(
        stdout.is_empty(),
        "the error must write nothing to stdout, got {stdout:?}"
    );
    assert!(
        stderr.starts_with("エラー: "),
        "the Japanese diagnostic must open with its prefix, got {stderr:?}"
    );
    assert!(
        stderr.contains("conf.toml"),
        "the diagnostic must name the requested config, got {stderr:?}"
    );
}

/// Environment-variable errors are rendered from the pseudo catalogue.
#[test]
fn pseudo_locale_environment_errors_are_localized() {
    let catalogues = pseudo_catalogues();
    let localizer = build_localizer(&ortho_config::langid!("qaa"), &catalogues);
    let pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
    let cases = [
        (
            MapEnv::new()
                .with_var("LANG", "qaa")
                .with_var("MDAST_CHECK_CMDS_VALIDATE_BOGUS", "1"),
            "unknown environment variable",
        ),
        (
            MapEnv::new()
                .with_var("LANG", "qaa")
                .with_var("MDAST_CHECK_CMDS_VALIDATE_QUIET", "maybe"),
            "wrongly typed environment value",
        ),
    ];
    for (env, label) in cases {
        let (outcome, stdout, stderr) = run_args(
            &[
                "mdast-check",
                "validate",
                "--document",
                "a.md",
                "--schema",
                "s.json",
            ],
            &pipeline,
            &env,
            &catalogues,
        );
        assert_eq!(
            outcome,
            RunOutcome::InvalidInvocation,
            "{label} must exit 2"
        );
        assert!(stdout.is_empty(), "{label} must write nothing to stdout");
        DiagnosticOutput::wrapped(&stderr, localizer.as_ref(), label)
            .expect("the run boundary writes one localized diagnostic")
            .assert_localized();
    }
    assert_eq!(
        pipeline.calls(),
        0,
        "environment errors must not call the pipeline"
    );
}

/// A non-UTF-8 environment value is rendered from the pseudo catalogue.
#[cfg(unix)]
#[test]
fn pseudo_locale_non_utf8_environment_is_localized() {
    use std::os::unix::ffi::OsStringExt;

    let catalogues = pseudo_catalogues();
    let localizer = build_localizer(&ortho_config::langid!("qaa"), &catalogues);
    let mut env = MapEnv::new().with_var("LANG", "qaa");
    env.insert(
        "MDAST_CHECK_CMDS_VALIDATE_SCHEMA",
        OsString::from_vec(vec![b'/', 0xff]),
    );
    let pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
    let (outcome, stdout, stderr) = run_args(
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "s.json",
        ],
        &pipeline,
        &env,
        &catalogues,
    );
    assert_eq!(
        outcome,
        RunOutcome::InvalidInvocation,
        "a non-UTF-8 environment value must exit 2"
    );
    assert_eq!(
        pipeline.calls(),
        0,
        "a non-UTF-8 environment value must not call the pipeline"
    );
    assert!(
        stdout.is_empty(),
        "a non-UTF-8 environment value must write nothing to stdout"
    );
    DiagnosticOutput::wrapped(&stderr, localizer.as_ref(), "non-UTF-8 environment value")
        .expect("the run boundary writes one localized diagnostic")
        .assert_localized();
}
