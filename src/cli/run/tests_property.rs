//! Argument-robustness property tests for the run boundary.
//!
//! The run must yield exactly one defined outcome, must never call the pipeline
//! more than once, and must not change its outcome when the locale changes.
//! The property also records every observed `clap` error kind so a new kind
//! cannot reach users without a catalogue entry.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

use clap::Parser as _;
use ortho_config::MapEnv;
use proptest::prelude::*;
use proptest::test_runner::TestRunner;

use super::tests::{RecordingPipeline, run_args, run_os_args};
use super::tests_localized::pseudo_catalogues;
use crate::app::pipeline::Verdict;
use crate::cli::args::Cli;
use crate::cli::l10n::Catalogues;
use crate::outcome::RunOutcome;

#[cfg(unix)]
use std::ffi::OsString;

/// The two locales compared by the property.
struct LocaleComparison<'a> {
    /// Catalogue set for the English run.
    shipped: &'a Catalogues,
    /// Environment selecting English.
    english_env: &'a MapEnv,
    /// Catalogue set including the pseudo-locale.
    pseudo: &'a Catalogues,
    /// Environment selecting the pseudo-locale.
    pseudo_env: &'a MapEnv,
}

/// Counts how often the property reached or rejected the pipeline and which
/// `clap` error kinds it observed.
#[derive(Default)]
struct Counters {
    /// Runs that called the pipeline once.
    pipeline_called: Cell<usize>,
    /// Runs that rejected the arguments before the pipeline.
    pipeline_not_called: Cell<usize>,
    /// `clap` error kind names observed during argument parsing.
    observed_kinds: RefCell<BTreeSet<String>>,
}

impl Counters {
    /// Records one sampled token vector's pipeline call count and `clap` kind.
    fn record(&self, tokens: &[&str], calls: usize) {
        if calls == 1 {
            self.pipeline_called.set(self.pipeline_called.get() + 1);
        } else {
            self.pipeline_not_called
                .set(self.pipeline_not_called.get() + 1);
        }
        if let Err(error) = Cli::try_parse_from(tokens.iter().copied()) {
            let kind = error.kind();
            if !matches!(
                kind,
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) {
                self.observed_kinds.borrow_mut().insert(format!("{kind:?}"));
            }
        }
    }
}

/// Runs one token vector under both locales and checks they agree.
fn compare_locales(
    tokens: &[&str],
    locales: &LocaleComparison<'_>,
    counters: &Counters,
) -> Result<(), TestCaseError> {
    let english_pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
    let (outcome_en, _out_en, _err_en) = run_args(
        tokens,
        &english_pipeline,
        locales.english_env,
        locales.shipped,
    );
    let calls_en = english_pipeline.calls();
    let pseudo_pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
    let (outcome_qaa, _out_qaa, _err_qaa) =
        run_args(tokens, &pseudo_pipeline, locales.pseudo_env, locales.pseudo);
    let calls_qaa = pseudo_pipeline.calls();
    prop_assert!(
        RunOutcome::ALL.contains(&outcome_en),
        "the run yielded an undefined outcome: {outcome_en:?}",
    );
    prop_assert_eq!(
        outcome_en,
        outcome_qaa,
        "locale must not change the outcome for {:?}",
        tokens
    );
    prop_assert_eq!(
        calls_en,
        calls_qaa,
        "locale must not change the pipeline call count for {:?}",
        tokens
    );
    prop_assert!(calls_en <= 1, "the pipeline ran {calls_en} times");
    counters.record(tokens, calls_en);
    Ok(())
}

/// The same arguments yield the same outcome under English and pseudo-locale.
#[test]
fn run_outcome_is_locale_independent() {
    let pseudo = pseudo_catalogues();
    let english_env = MapEnv::new();
    let pseudo_env = MapEnv::new().with_var("LANG", "qaa");
    let shipped = Catalogues::shipped();
    let locales = LocaleComparison {
        shipped: &shipped,
        english_env: &english_env,
        pseudo: &pseudo,
        pseudo_env: &pseudo_env,
    };
    let counters = Counters::default();
    let mut runner = TestRunner::new(ProptestConfig {
        cases: 1024,
        ..ProptestConfig::with_source_file("src/cli/run/tests_property.rs")
    });
    let strategy = argument_tokens(1..8);
    runner
        .run(&strategy, |tokens| {
            compare_locales(&tokens, &locales, &counters)
        })
        .expect("every argument vector yields a defined, locale-independent outcome");
    assert!(
        counters.pipeline_called.get() > 0,
        "the property must reach the pipeline at least once"
    );
    assert!(
        counters.pipeline_not_called.get() > 0,
        "the property must reject arguments at least once"
    );
    let observed = counters.observed_kinds.borrow().clone();
    assert!(
        !observed.is_empty(),
        "the property must observe at least one clap error kind"
    );
    let catalogues = Catalogues::shipped();
    let english = catalogues
        .source_for(&ortho_config::langid!("en"))
        .expect("English is shipped");
    for kind in &observed {
        let identifier = clap_identifier(kind);
        assert!(
            english.contains(&format!("{identifier} =")),
            "observed clap error kind {kind:?} needs catalogue entry {identifier}"
        );
    }
}

/// Builds a complete valid invocation with optional extra flags.
#[cfg(unix)]
fn utf8_invocation(document: OsString, schema: OsString, flag: Option<&str>) -> Vec<OsString> {
    let mut argv = vec![
        OsString::from("mdast-check"),
        OsString::from("validate"),
        OsString::from("--document"),
        document,
        OsString::from("--schema"),
        schema,
    ];
    if let Some(extra_flag) = flag {
        argv.push(OsString::from(extra_flag));
    }
    argv
}

/// Returns a token with an invalid byte appended.
#[cfg(unix)]
fn corrupt(value: &str, byte: u8) -> OsString {
    use std::os::unix::ffi::OsStringExt;

    let mut bytes = value.as_bytes().to_vec();
    bytes.push(byte);
    OsString::from_vec(bytes)
}

/// Builds invalid and valid invocations for one generated case.
#[cfg(unix)]
fn invalid_utf8_strategy() -> impl Strategy<Value = (Vec<OsString>, Vec<OsString>)> {
    let optional_flag = prop::sample::select(vec![
        None,
        Some("--quiet=false"),
        Some("--format=json"),
        Some("--schema-format=markdoc"),
    ]);
    (
        0..2_usize,
        prop::sample::select(vec![0xff_u8, 0xfe]),
        optional_flag,
    )
        .prop_map(|(slot, byte, flag)| {
            let (document, schema) = if slot == 0 {
                (corrupt("a.md", byte), OsString::from("s.json"))
            } else {
                (OsString::from("a.md"), corrupt("s.json", byte))
            };
            (
                utf8_invocation(document, schema, flag),
                utf8_invocation(OsString::from("a.md"), OsString::from("s.json"), flag),
            )
        })
}

/// Non-UTF-8 arguments are rejected and a valid UTF-8 argument reaches the pipeline.
#[cfg(unix)]
#[test]
fn non_utf8_arguments_always_exit_2() {
    let shipped = Catalogues::shipped();
    let env = MapEnv::new();
    let mut runner = TestRunner::new(ProptestConfig {
        cases: 1024,
        ..ProptestConfig::with_source_file("src/cli/run/tests_property.rs")
    });
    runner
        .run(&invalid_utf8_strategy(), |(invalid, valid)| {
            let invalid_pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
            prop_assert_eq!(
                run_os_args(&invalid, &invalid_pipeline, &env, &shipped),
                RunOutcome::InvalidInvocation,
                "a non-UTF-8 argument must be an invalid invocation"
            );
            prop_assert_eq!(
                invalid_pipeline.calls(),
                0,
                "a non-UTF-8 argument must not reach the pipeline"
            );
            let valid_pipeline = RecordingPipeline::new(Ok(Verdict::Valid));
            prop_assert_eq!(
                run_os_args(&valid, &valid_pipeline, &env, &shipped),
                RunOutcome::Success,
                "the valid UTF-8 counterpart must succeed"
            );
            prop_assert_eq!(
                valid_pipeline.calls(),
                1,
                "the valid UTF-8 counterpart must call the pipeline once"
            );
            Ok(())
        })
        .expect("every non-UTF-8 vector exits 2 and its UTF-8 counterpart succeeds");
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
        if let Err(error) = Cli::try_parse_from(argv) {
            observed.insert(format!("{:?}", error.kind()));
        }
    }
    assert!(
        !observed.is_empty(),
        "the seed vectors must produce at least one error kind"
    );
    let translated: BTreeSet<String> = english
        .lines()
        .filter_map(|line| {
            let (raw_identifier, _) = line.split_once('=')?;
            let identifier = raw_identifier.trim();
            identifier
                .starts_with("clap-error-")
                .then(|| identifier.to_owned())
        })
        .collect();
    assert!(
        !translated.is_empty(),
        "the English catalogue must define clap error texts"
    );
    for kind in &observed {
        let identifier = clap_identifier(kind);
        assert!(
            translated.contains(&identifier),
            "observed clap error kind {kind:?} needs catalogue entry {identifier}"
        );
    }
}

/// Converts a `clap` error kind's debug name into its catalogue identifier.
fn clap_identifier(kind: &str) -> String {
    match kind {
        "MissingRequiredArgument" => return String::from("clap-error-missing-argument"),
        "DisplayHelpOnMissingArgumentOrSubcommand" | "MissingSubcommand" => {
            return String::from("clap-error-missing-subcommand");
        }
        "UnknownArgument" => return String::from("clap-error-unknown-argument"),
        _ => {}
    }
    let mut identifier = String::from("clap-error-");
    for (index, character) in kind.chars().enumerate() {
        if character.is_uppercase() {
            if index > 0 {
                identifier.push('-');
            }
            identifier.push(character.to_ascii_lowercase());
        } else {
            identifier.push(character);
        }
    }
    identifier
}

/// Argument tokens for the robustness property.
///
/// Most samples are complete invocations, which keeps the pipeline path well
/// exercised; the remainder are arbitrary token runs that probe rejections.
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
    prop_oneof![
        3 => valid_arguments(),
        1 => prop::collection::vec(prop::sample::select(POOL), lengths),
    ]
}

/// Generates a complete, valid `validate` invocation with varied options.
fn valid_arguments() -> impl Strategy<Value = Vec<&'static str>> {
    (
        prop::sample::select(vec!["json", "markdoc"]),
        prop::sample::select(vec!["human", "json"]),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(schema_format, format, fail_fast, quiet, max_errors)| {
            vec![
                "mdast-check",
                "validate",
                "--document",
                "a.md",
                "--schema",
                "s.json",
                "--schema-format",
                schema_format,
                "--format",
                format,
                if fail_fast {
                    "--fail-fast=true"
                } else {
                    "--fail-fast=false"
                },
                if quiet {
                    "--quiet=true"
                } else {
                    "--quiet=false"
                },
                "--max-errors",
                if max_errors { "3" } else { "1" },
            ]
        })
}
