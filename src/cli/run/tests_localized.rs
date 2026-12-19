//! Pseudo-locale and Japanese run-boundary tests for localized diagnostics.
//!
//! These tests drive [`super::run`] with the generated `qaa` catalogue and the
//! shipped Japanese catalogue. They cover argument errors, configuration-file
//! failures, and the placeholder diagnostic, and reject parser English that
//! leaks through interpolation.

use camino::Utf8Path;
use ortho_config::MapEnv;
use rstest::rstest;

use super::tests::{RecordingPipeline, run_args};
use crate::app::pipeline::{PipelineFailure, Verdict};
use crate::cli::l10n::Catalogues;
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

/// One configuration-error case under a selected locale.
struct ConfigErrorCase {
    /// The locale variable used for the run.
    language: &'static str,
    /// The configuration file name.
    filename: &'static str,
    /// The configuration file contents.
    contents: &'static str,
    /// A fragment the diagnostic must contain.
    expected: &'static str,
    /// Whether the output must carry the pseudo-locale marker.
    has_pseudo_marker: bool,
}

/// English fragments that must never reach localized output.
const ENGLISH_LEAK_TOKENS: [&str; 14] = [
    "No schema given",
    "must be",
    "For more information",
    "not implemented yet",
    "Unexpected argument",
    "a value is required",
    "requires a value",
    "invalid type",
    "expected",
    "unknown field",
    "TOML parse error",
    "json5 feature disabled",
    "line 1",
    "error: ",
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

/// Checks that localized output contains no raw parser English.
fn assert_no_english_leak(stderr: &str, label: &str) {
    for token in ENGLISH_LEAK_TOKENS {
        assert!(
            !stderr.contains(token),
            "{label} must not leak English {token:?}, got {stderr:?}"
        );
    }
}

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
    assert!(
        stderr.starts_with('⟦'),
        "{} must start with the localized diagnostic prefix, got {stderr:?}",
        case.label
    );
    assert_no_english_leak(&stderr, case.label);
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

/// Writes a configuration file into a fresh directory and runs validation
/// against it in the selected language.
fn run_config_error(
    case: &ConfigErrorCase,
    catalogues: &Catalogues,
) -> (RunOutcome, String, String) {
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
    run_args(
        &[
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--config",
            case.filename,
        ],
        &pipeline,
        &env,
        catalogues,
    )
}

/// Configuration-file errors render from the selected catalogue without parser
/// English in any category.
#[rstest]
#[case::pseudo_malformed(ConfigErrorCase {
    language: "qaa",
    filename: "c.toml",
    contents: "not toml at all\n",
    expected: "c.toml",
    has_pseudo_marker: true,
})]
#[case::pseudo_wrong_type(ConfigErrorCase {
    language: "qaa",
    filename: "c.toml",
    contents: "[cmds.validate]\nfail_fast = \"yes\"\n",
    expected: "fail_fast",
    has_pseudo_marker: true,
})]
#[case::pseudo_unknown_key(ConfigErrorCase {
    language: "qaa",
    filename: "c.toml",
    contents: "[cmds.validate]\nunknown = true\n",
    expected: "unknown",
    has_pseudo_marker: true,
})]
#[case::pseudo_cmds_array(ConfigErrorCase {
    language: "qaa",
    filename: "c.toml",
    contents: "cmds = []\n",
    expected: "cmds",
    has_pseudo_marker: true,
})]
#[case::pseudo_validate_array(ConfigErrorCase {
    language: "qaa",
    filename: "c.toml",
    contents: "[cmds]\nvalidate = []\n",
    expected: "validate",
    has_pseudo_marker: true,
})]
#[case::pseudo_unsupported(ConfigErrorCase {
    language: "qaa",
    filename: "c.json",
    contents: "[cmds.validate]\n",
    expected: "c.json",
    has_pseudo_marker: true,
})]
#[case::japanese_malformed(ConfigErrorCase {
    language: "ja",
    filename: "c.toml",
    contents: "not toml at all\n",
    expected: "構成ファイル",
    has_pseudo_marker: false,
})]
#[case::japanese_wrong_type(ConfigErrorCase {
    language: "ja",
    filename: "c.toml",
    contents: "[cmds.validate]\nfail_fast = \"yes\"\n",
    expected: "構成ファイル",
    has_pseudo_marker: false,
})]
#[case::japanese_unknown_key(ConfigErrorCase {
    language: "ja",
    filename: "c.toml",
    contents: "[cmds.validate]\nunknown = true\n",
    expected: "不明な構成キー",
    has_pseudo_marker: false,
})]
#[case::japanese_validate_array(ConfigErrorCase {
    language: "ja",
    filename: "c.toml",
    contents: "[cmds]\nvalidate = []\n",
    expected: "テーブル",
    has_pseudo_marker: false,
})]
#[case::japanese_unsupported(ConfigErrorCase {
    language: "ja",
    filename: "c.json",
    contents: "[cmds.validate]\n",
    expected: "対応していない",
    has_pseudo_marker: false,
})]
fn config_errors_are_localized(#[case] case: ConfigErrorCase) {
    let catalogues = if case.has_pseudo_marker {
        pseudo_catalogues()
    } else {
        Catalogues::shipped()
    };
    let (outcome, stdout, stderr) = run_config_error(&case, &catalogues);
    assert_eq!(
        outcome,
        RunOutcome::InvalidInvocation,
        "{} must exit 2",
        case.filename
    );
    assert!(
        stdout.is_empty(),
        "{} error must write nothing to stdout",
        case.filename
    );
    if case.has_pseudo_marker {
        assert!(
            stderr.contains('⟦'),
            "{} error must render catalogue text, got {stderr:?}",
            case.filename
        );
        assert!(
            stderr.starts_with('⟦'),
            "{} error must start with the localized diagnostic prefix, got {stderr:?}",
            case.filename
        );
    } else {
        assert!(
            stderr.starts_with("エラー: "),
            "{} error must start with the Japanese diagnostic prefix, got {stderr:?}",
            case.filename
        );
    }
    assert!(
        stderr.contains(case.expected),
        "{} error must contain {}, got {stderr:?}",
        case.filename,
        case.expected
    );
    assert_no_english_leak(&stderr, case.filename);
}
