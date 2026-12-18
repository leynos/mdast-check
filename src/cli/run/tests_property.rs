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

use super::tests::{RecordingPipeline, run_args};
use super::{RunContext, Streams, run};
use crate::cli::args::Cli;
use crate::cli::l10n::Catalogues;
use crate::outcome::RunOutcome;

/// Builds catalogues that carry English and the generated pseudo-locale.
fn shipped_with_pseudo() -> Catalogues {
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

/// The same arguments yield the same outcome under English and pseudo-locale.
#[test]
fn run_outcome_is_locale_independent() {
    let pseudo = shipped_with_pseudo();
    let english_env = MapEnv::new();
    let pseudo_env = MapEnv::new().with_var("LANG", "qaa");
    let shipped = Catalogues::shipped();
    let pipeline_called = Cell::new(0_u32);
    let pipeline_not_called = Cell::new(0_u32);
    let observed_kinds = RefCell::new(BTreeSet::new());
    let mut runner = TestRunner::new(ProptestConfig {
        cases: 1024,
        ..ProptestConfig::with_source_file("src/cli/run/tests_property.rs")
    });
    let strategy = argument_tokens(1..8);
    runner
        .run(&strategy, |tokens| {
            let english_pipeline = RecordingPipeline::new(Ok(crate::app::pipeline::Verdict::Valid));
            let (outcome_en, _out_en, _err_en) =
                run_args(&tokens, &english_pipeline, &english_env, &shipped);
            let calls_en = english_pipeline.calls();
            let pseudo_pipeline = RecordingPipeline::new(Ok(crate::app::pipeline::Verdict::Valid));
            let (outcome_qaa, _out_qaa, _err_qaa) =
                run_args(&tokens, &pseudo_pipeline, &pseudo_env, &pseudo);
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
            if calls_en == 1 {
                pipeline_called.set(pipeline_called.get() + 1);
            } else {
                pipeline_not_called.set(pipeline_not_called.get() + 1);
            }
            if let Err(error) = Cli::try_parse_from(tokens.iter().copied()) {
                let kind = error.kind();
                if !matches!(
                    kind,
                    clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
                ) {
                    observed_kinds.borrow_mut().insert(format!("{kind:?}"));
                }
            }
            Ok(())
        })
        .expect("every argument vector yields a defined, locale-independent outcome");
    assert!(
        pipeline_called.get() > 0,
        "the property must reach the pipeline at least once"
    );
    assert!(
        pipeline_not_called.get() > 0,
        "the property must reject arguments at least once"
    );
    let observed = observed_kinds.borrow().clone();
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

/// Non-UTF-8 arguments are rejected the same way on every run.
#[cfg(unix)]
#[test]
fn non_utf8_arguments_always_exit_2() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let shipped = Catalogues::shipped();
    let pipeline = RecordingPipeline::new(Ok(crate::app::pipeline::Verdict::Valid));
    let mut runner = TestRunner::new(ProptestConfig {
        cases: 1024,
        ..ProptestConfig::with_source_file("src/cli/run/tests_property.rs")
    });
    let strategy = prop::collection::vec(
        prop::sample::select(vec![
            OsString::from_vec(vec![b'-', b'-', b'd', b'o', b'c', 0xff]),
            OsString::from_vec(vec![0xff, b'.', b'm', b'd']),
        ]),
        0..4,
    );
    runner
        .run(&strategy, |tokens| {
            let mut argv = vec![OsString::from("mdast-check")];
            argv.extend(tokens.iter().cloned());
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let env = MapEnv::new();
            let outcome = {
                let mut context = RunContext {
                    env: &env,
                    streams: Streams {
                        stdout: &mut stdout,
                        stderr: &mut stderr,
                    },
                    pipeline: &pipeline,
                    catalogues: &shipped,
                };
                run(argv, &mut context)
            };
            prop_assert_eq!(
                outcome,
                RunOutcome::InvalidInvocation,
                "a non-UTF-8 argument must be an invalid invocation"
            );
            Ok(())
        })
        .expect("every non-UTF-8 vector exits 2");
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
            let (identifier, _) = line.split_once('=')?;
            let identifier = identifier.trim();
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
