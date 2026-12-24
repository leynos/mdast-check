//! Localized configuration-file errors and injected-source resolution at the
//! run boundary.
//!
//! These cases supply a valid schema alongside a failing configuration file, so
//! an incorrectly accepted configuration would reach the pipeline instead of
//! exiting `2`. Both array forms that `serde` would otherwise treat as empty
//! tables are checked in the pseudo and Japanese catalogues. A separate case
//! resolves through an injected file source and confirms the pipeline runs only
//! after resolution.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use camino::Utf8Path;
use ortho_config::MapEnv;
use rstest::rstest;

use super::tests::{DiagnosticOutput, RecordingPipeline, RenderedOutput, run_args};
use super::tests_localized::pseudo_catalogues;
use super::{RunContext, Streams, run_with_config_files};
use crate::app::pipeline::{PipelineFailure, ValidationPipeline, Verdict};
use crate::app::settings::ValidationInput;
use crate::cli::config::{ConfigFileSource, ConfigFileSourceError, LoadedChain};
use crate::cli::l10n::{Catalogues, build_localizer};
use crate::outcome::RunOutcome;

/// One configuration-error case under a selected locale.
struct ConfigErrorCase {
    /// The locale variable used for the run.
    language: &'static str,
    /// The configuration file name.
    filename: &'static str,
    /// The configuration file contents.
    contents: &'static str,
    /// Fragments the diagnostic must contain.
    expected: &'static [&'static str],
    /// Whether the output must carry the pseudo-locale marker.
    has_pseudo_marker: bool,
}

/// The pseudo-locale language and whether its marker is expected.
const PSEUDO: (&str, bool) = ("qaa", true);
/// The Japanese language and whether a pseudo-locale marker is expected.
const JAPANESE: (&str, bool) = ("ja", false);

/// Builds a localized configuration case for `locale`.
const fn localized(
    locale: (&'static str, bool),
    filename: &'static str,
    contents: &'static str,
    expected: &'static [&'static str],
) -> ConfigErrorCase {
    ConfigErrorCase {
        language: locale.0,
        filename,
        contents,
        expected,
        has_pseudo_marker: locale.1,
    }
}

/// Writes a configuration file and runs validation against it.
fn run_config_error(
    case: &ConfigErrorCase,
    catalogues: &Catalogues,
) -> (RunOutcome, String, String, usize) {
    let dir = tempfile::tempdir().expect("a temporary directory is created");
    let root = Utf8Path::from_path(dir.path()).expect("the temporary path is UTF-8");
    let fs = cap_std::fs_utf8::Dir::open_ambient_dir(root, cap_std::ambient_authority())
        .expect("the temporary directory opens");
    fs.write(case.filename, case.contents)
        .expect("the configuration file writes");
    let env = MapEnv::new()
        .with_current_dir(dir.path())
        .with_var("LANG", case.language);
    let pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
    let (outcome, stdout, stderr) = run_args(
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "s.json",
            "--config",
            case.filename,
        ],
        &pipeline,
        &env,
        catalogues,
    );
    (outcome, stdout, stderr, pipeline.calls())
}

/// Configuration-file errors render from the selected catalogue and stop before
/// the pipeline.
#[rstest]
#[case::pseudo_malformed(localized(PSEUDO, "c.toml", "not toml at all\n", &["c.toml"]))]
#[case::pseudo_wrong_type(localized(PSEUDO,
    "c.toml",
    "[cmds.validate]\nfail_fast = \"yes\"\n",
    &["fail_fast"],
))]
#[case::pseudo_unknown_key(localized(PSEUDO,
    "c.toml",
    "[cmds.validate]\nunknown = true\n",
    &["unknown"],
))]
#[case::pseudo_cmds_array(localized(PSEUDO, "c.toml", "cmds = []\n", &["cmds", "ţáƀļé"]))]
#[case::pseudo_validate_array(localized(PSEUDO,
    "c.toml",
    "[cmds]\nvalidate = []\n",
    &["validate", "ţáƀļé"],
))]
#[case::pseudo_unsupported(localized(PSEUDO, "c.json", "[cmds.validate]\n", &["c.json"]))]
#[case::japanese_malformed(localized(JAPANESE, "c.toml", "not toml at all\n", &["構成ファイル"]))]
#[case::japanese_wrong_type(localized(JAPANESE,
    "c.toml",
    "[cmds.validate]\nfail_fast = \"yes\"\n",
    &["構成ファイル"],
))]
#[case::japanese_unknown_key(localized(JAPANESE,
    "c.toml",
    "[cmds.validate]\nunknown = true\n",
    &["不明な構成キー"],
))]
#[case::japanese_cmds_array(localized(JAPANESE, "c.toml", "cmds = []\n", &["cmds", "テーブル"]))]
#[case::japanese_validate_array(localized(JAPANESE,
    "c.toml",
    "[cmds]\nvalidate = []\n",
    &["validate", "テーブル"],
))]
#[case::japanese_unsupported(localized(JAPANESE,
    "c.json",
    "[cmds.validate]\n",
    &["対応していない"],
))]
fn config_errors_are_localized(#[case] case: ConfigErrorCase) {
    let catalogues = if case.has_pseudo_marker {
        pseudo_catalogues()
    } else {
        Catalogues::shipped()
    };
    let (outcome, stdout, stderr, calls) = run_config_error(&case, &catalogues);
    assert_eq!(
        outcome,
        RunOutcome::InvalidInvocation,
        "{} must exit 2",
        case.filename
    );
    assert_eq!(
        calls, 0,
        "{} must not call the pipeline when configuration is rejected",
        case.filename
    );
    assert!(
        stdout.is_empty(),
        "{} error must write nothing to stdout",
        case.filename
    );
    if case.has_pseudo_marker {
        let localizer = build_localizer(&ortho_config::langid!("qaa"), &catalogues);
        DiagnosticOutput::wrapped(&stderr, localizer.as_ref(), case.filename)
            .expect("the run boundary writes one localized diagnostic")
            .assert_localized();
    } else {
        assert!(
            stderr.starts_with("エラー: "),
            "{} error must start with the Japanese diagnostic prefix, got {stderr:?}",
            case.filename
        );
    }
    for expected in case.expected {
        assert!(
            stderr.contains(expected),
            "{} error must contain {expected:?}, got {stderr:?}",
            case.filename
        );
    }
    RenderedOutput {
        text: &stderr,
        label: case.filename,
    }
    .assert_no_english_leak();
}

/// A file source that records whether the pipeline ran while loading.
struct ProbeSource<'a> {
    /// The pipeline whose call count is observed.
    pipeline: &'a RecordingPipeline,
    /// The pipeline count seen during resolution.
    calls_at_load: Cell<usize>,
}

impl ConfigFileSource for ProbeSource<'_> {
    fn load_chain(&self, path: &Utf8Path) -> Result<Option<LoadedChain>, ConfigFileSourceError> {
        self.calls_at_load.set(self.pipeline.calls());
        Ok(Some(LoadedChain {
            values: vec![(
                ortho_config::serde_json::json!({
                    "cmds": { "validate": { "schema": "/abs/s.json" } }
                }),
                path.to_owned(),
            )],
        }))
    }
}

/// Resolution through an injected source writes no files and runs before the
/// pipeline.
#[test]
fn injected_source_resolves_before_the_pipeline() {
    let dir = tempfile::tempdir().expect("a temporary directory is created");
    let root = Utf8Path::from_path(dir.path()).expect("the temporary path is UTF-8");
    let config_path = root.join("virtual.toml");
    let pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
    let source = ProbeSource {
        pipeline: &pipeline,
        calls_at_load: Cell::new(usize::MAX),
    };
    let env = MapEnv::new();
    let catalogues = Catalogues::shipped();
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
        run_with_config_files(
            [
                "mdast-check",
                "validate",
                "--document",
                "a.md",
                "--config",
                config_path.as_str(),
            ],
            &mut context,
            &source,
        )
    };
    assert_eq!(
        outcome,
        RunOutcome::Success,
        "a valid injected configuration must reach the pipeline"
    );
    assert_eq!(
        source.calls_at_load.get(),
        0,
        "the pipeline must not run during configuration resolution"
    );
    assert_eq!(
        pipeline.calls(),
        1,
        "the pipeline must run once after resolution"
    );
    let fs = cap_std::fs_utf8::Dir::open_ambient_dir(root, cap_std::ambient_authority())
        .expect("the temporary directory opens");
    let entries = fs.entries().expect("the temporary directory reads").count();
    assert_eq!(
        entries, 0,
        "resolution must not write any files, found {entries} entries"
    );
    assert!(
        stdout.is_empty() && stderr.is_empty(),
        "a successful run must write no output, got stdout={stdout:?} stderr={stderr:?}"
    );
}

/// Captures span names and declared field counts without recording values.
#[derive(Default)]
struct SpanRecorder {
    /// Each created span's name and declared field count.
    spans: Mutex<Vec<(&'static str, usize)>>,
    /// Next span identifier.
    next_id: AtomicU64,
    /// Current entered span depth.
    depth: AtomicUsize,
}

impl SpanRecorder {
    /// Returns the span names and field counts recorded so far.
    fn spans(&self) -> Vec<(&'static str, usize)> {
        self.spans
            .lock()
            .expect("the span recorder mutex is not poisoned")
            .clone()
    }
}

impl tracing::Subscriber for SpanRecorder {
    fn enabled(&self, _metadata: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, attributes: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        self.spans
            .lock()
            .expect("the span recorder mutex is not poisoned")
            .push((
                attributes.metadata().name(),
                attributes.metadata().fields().len(),
            ));
        tracing::span::Id::from_u64(self.next_id.fetch_add(1, Ordering::Relaxed) + 1)
    }

    fn record(&self, _span: &tracing::span::Id, _values: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _span: &tracing::span::Id, _follows: &tracing::span::Id) {}
    fn event(&self, _event: &tracing::Event<'_>) {}

    fn enter(&self, _span: &tracing::span::Id) {
        self.depth.fetch_add(1, Ordering::Relaxed);
    }

    fn exit(&self, _span: &tracing::span::Id) {
        self.depth.fetch_sub(1, Ordering::Relaxed);
    }
}

/// A pipeline that records the active span depth when it is called.
struct SpanDepthPipeline {
    /// Recorder whose depth is observed.
    recorder: Arc<SpanRecorder>,
    /// Depth observed during validation.
    depth_at_validate: Cell<usize>,
}

impl ValidationPipeline for SpanDepthPipeline {
    fn validate(&self, _input: &ValidationInput) -> Result<Verdict, PipelineFailure> {
        self.depth_at_validate
            .set(self.recorder.depth.load(Ordering::Relaxed));
        Ok(Verdict::Valid)
    }
}

/// The invocation span encloses a run and captures no arguments or values.
#[test]
fn invocation_span_captures_no_fields() {
    let recorder = Arc::new(SpanRecorder::default());
    let pipeline = SpanDepthPipeline {
        recorder: Arc::clone(&recorder),
        depth_at_validate: Cell::new(0),
    };
    let outcome = tracing::subscriber::with_default(Arc::clone(&recorder), || {
        let env = MapEnv::new();
        let catalogues = Catalogues::shipped();
        let args = [
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--schema",
            "s.json",
        ];
        let (outcome, _stdout, _stderr) = run_args(&args, &pipeline, &env, &catalogues);
        outcome
    });
    assert_eq!(
        outcome,
        RunOutcome::Success,
        "the instrumented invocation must still succeed"
    );
    assert_eq!(
        pipeline.depth_at_validate.get(),
        1,
        "pipeline validation must run inside the invocation span"
    );
    let invocation: Vec<_> = recorder
        .spans()
        .into_iter()
        .filter(|(name, _)| *name == "mdast_check_invocation")
        .collect();
    assert_eq!(
        invocation,
        vec![("mdast_check_invocation", 0)],
        "one invocation span must be created with no fields"
    );
    assert_eq!(
        recorder.depth.load(Ordering::Relaxed),
        0,
        "the invocation span must be exited before the run returns"
    );
}
