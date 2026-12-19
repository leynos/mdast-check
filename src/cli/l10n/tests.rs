//! Catalogue, localizer, and pseudo-locale tests.

use std::collections::BTreeSet;

use ortho_config::langid;
use rstest::rstest;

use super::catalogue::{ENGLISH, JAPANESE};

/// Renders a message with every placeable supplied, so parameterised messages
/// resolve rather than falling back to their identifier.
fn render_all(localizer: &dyn ortho_config::Localizer, message: MessageId) -> String {
    render_with(
        localizer,
        message,
        &[
            ("key", "schema"),
            ("value", "x"),
            ("path", "c.toml"),
            ("variable", "VAR"),
            ("chain", "a -> b"),
            ("argument", "--document <PATH>"),
            ("message", "example error"),
        ],
    )
}
use super::pseudo::pseudo_locale_source;
use super::{CatalogueError, Catalogues, MessageId, build_localizer, render, render_with};

/// Every shipped catalogue is valid Fluent.
#[rstest]
#[case::english(ENGLISH)]
#[case::japanese(JAPANESE)]
fn shipped_catalogues_parse(#[case] source: &str) {
    let parsed = fluent_bundle::FluentResource::try_new(source.to_owned());
    assert!(
        parsed.is_ok(),
        "the catalogue must parse: {:?}",
        parsed.err()
    );
}

/// Every crate message is defined in English and Japanese.
#[rstest]
#[case::english(langid!("en"))]
#[case::japanese(langid!("ja"))]
fn every_message_is_defined(#[case] language: ortho_config::LanguageIdentifier) {
    let catalogues = Catalogues::shipped();
    let defined = catalogues
        .defined_message_ids(&language)
        .expect("the language is shipped");
    let missing: Vec<MessageId> = MessageId::ALL
        .into_iter()
        .filter(|id| !defined.contains(id))
        .collect();
    assert!(
        missing.is_empty(),
        "the {language} catalogue is missing {missing:?}"
    );
}

/// Every crate message renders to non-empty text in both languages.
#[rstest]
#[case::english(langid!("en"))]
#[case::japanese(langid!("ja"))]
fn every_message_renders(#[case] language: ortho_config::LanguageIdentifier) {
    let catalogues = Catalogues::shipped();
    let localizer = build_localizer(&language, &catalogues);
    for message in MessageId::ALL {
        let text = render_all(localizer.as_ref(), message);
        assert!(!text.is_empty(), "{message:?} must render in {language}");
        assert_ne!(
            text,
            message.as_str(),
            "{message:?} must resolve rather than fall back to its identifier in {language}"
        );
    }
}

/// Japanese messages are Japanese, not copies of the English values.
#[test]
fn japanese_messages_are_not_english() {
    let catalogues = Catalogues::shipped();
    let english = build_localizer(&langid!("en"), &catalogues);
    let japanese = build_localizer(&langid!("ja"), &catalogues);
    for message in MessageId::ALL {
        let en = render_all(english.as_ref(), message);
        let ja = render_all(japanese.as_ref(), message);
        assert_ne!(en, ja, "{message:?} must differ between languages");
    }
}

/// Every English message renders to its expected literal.
#[rstest]
#[case::missing_schema(MessageId::MissingSchema, "No schema given")]
#[case::validation_unavailable(MessageId::ValidationUnavailable, "not implemented yet")]
#[case::try_help(MessageId::TryHelp, "For more information")]
fn english_messages_have_expected_text(#[case] message: MessageId, #[case] expected: &str) {
    let catalogues = Catalogues::shipped();
    let localizer = build_localizer(&langid!("en"), &catalogues);
    let text = render(localizer.as_ref(), message);
    assert!(
        text.contains(expected),
        "{message:?} should contain {expected:?}, got {text:?}"
    );
}

/// An unknown language falls back to English rather than a missing message.
#[test]
fn unknown_language_builds_the_english_localizer() {
    let catalogues = Catalogues::from_sources(vec![(
        langid!("en"),
        "mdast-check-msg-missing-schema = English only.\n".to_owned(),
    )])
    .expect("the catalogue is valid");
    let localizer = build_localizer(&langid!("fr"), &catalogues);
    assert_eq!(
        render(localizer.as_ref(), MessageId::MissingSchema),
        "English only.",
        "an unshipped language must fall back to English"
    );
}

/// A source set without English is rejected.
#[test]
fn english_is_required() {
    let result = Catalogues::from_sources(vec![(langid!("ja"), JAPANESE.to_owned())]);
    assert!(
        matches!(result, Err(CatalogueError::MissingEnglish)),
        "a source set without English must be rejected"
    );
}

/// A malformed source is rejected rather than silently skipped.
#[test]
fn malformed_sources_are_rejected() {
    let result = Catalogues::from_sources(vec![
        (langid!("en"), ENGLISH.to_owned()),
        (langid!("de"), "this is not Fluent =\n".to_owned()),
    ]);
    assert!(
        matches!(result, Err(CatalogueError::Parse { .. })),
        "a malformed catalogue must be rejected"
    );
}

/// A message with interpolation renders its argument.
#[test]
fn interpolation_substitutes_arguments() {
    let catalogues = Catalogues::shipped();
    let localizer = build_localizer(&langid!("en"), &catalogues);
    let text = render_with(
        localizer.as_ref(),
        MessageId::EnvUnknownVariable,
        &[("variable", "MDAST_CHECK_CMDS_VALIDATE_FAILFAST")],
    );
    assert!(
        text.contains("MDAST_CHECK_CMDS_VALIDATE_FAILFAST"),
        "the variable name must be interpolated, got {text}"
    );
}

/// The pseudo-locale covers exactly the English identifier set.
#[test]
fn pseudo_locale_covers_every_english_identifier() {
    let pseudo = pseudo_locale_source(ENGLISH);
    let catalogues = Catalogues::from_sources(vec![
        (langid!("en"), ENGLISH.to_owned()),
        (langid!("qaa"), pseudo),
    ])
    .expect("the pseudo catalogue is valid");
    let english = catalogues
        .defined_message_ids(&langid!("en"))
        .expect("English is shipped");
    let pseudo_ids = catalogues
        .defined_message_ids(&langid!("qaa"))
        .expect("the pseudo catalogue is registered");
    let english_set: BTreeSet<MessageId> = english.into_iter().collect();
    let pseudo_set: BTreeSet<MessageId> = pseudo_ids.into_iter().collect();
    assert_eq!(
        english_set, pseudo_set,
        "the pseudo catalogue must cover exactly the English identifiers"
    );
}

/// Under the pseudo-locale every crate message is marked, proving it resolved.
#[test]
fn pseudo_locale_renders_marked_messages() {
    let catalogues = Catalogues::from_sources(vec![
        (langid!("en"), ENGLISH.to_owned()),
        (langid!("qaa"), pseudo_locale_source(ENGLISH)),
    ])
    .expect("the pseudo catalogue is valid");
    let localizer = build_localizer(&langid!("qaa"), &catalogues);
    for message in MessageId::ALL {
        let text = render_all(localizer.as_ref(), message);
        assert!(
            text.contains('⟦'),
            "{message:?} must render from the pseudo catalogue, got {text:?}"
        );
    }
}

/// Under the pseudo-locale no English `clap` text leaks into help.
#[test]
fn pseudo_locale_help_contains_no_english_clap_text() {
    let catalogues = Catalogues::from_sources(vec![
        (langid!("en"), ENGLISH.to_owned()),
        (langid!("qaa"), pseudo_locale_source(ENGLISH)),
    ])
    .expect("the pseudo catalogue is valid");
    let localizer = build_localizer(&langid!("qaa"), &catalogues);
    let mut command = crate::cli::run::localized_command(localizer.as_ref());
    let root_help = command.render_help().to_string();
    let validate_help = command
        .find_subcommand_mut("validate")
        .expect("validate is a subcommand")
        .render_help()
        .to_string();
    for (label, help) in [("root", root_help), ("validate", validate_help)] {
        assert!(
            help.contains('⟦'),
            "the pseudo-locale {label} help must contain catalogue text:\n{help}"
        );
        for token in [
            "Usage:",
            "Options:",
            "Commands:",
            "Print help",
            "Print this message",
            "help of the given subcommand",
            "Print version",
        ] {
            assert!(
                !help.contains(token),
                "the pseudo-locale {label} help must not contain {token:?}:\n{help}"
            );
        }
    }
}

/// The catalogue defines no identifier that the required set forbids.
#[test]
fn catalogues_define_no_forbidden_identifiers() {
    for source in [ENGLISH, JAPANESE] {
        for identifier in identifiers(source) {
            assert!(
                !identifier.ends_with("-usage")
                    && !identifier.ends_with("-version")
                    && !identifier.ends_with("-long_version"),
                "a catalogue must not define the reserved identifier {identifier}"
            );
        }
    }
}

/// The clap error identifiers the crate maps.
pub(super) const CLAP_ERROR_IDENTIFIERS: [&str; 13] = [
    "clap-error-argument-conflict",
    "clap-error-invalid-subcommand",
    "clap-error-invalid-utf8",
    "clap-error-invalid-utf8-argument",
    "clap-error-invalid-value",
    "clap-error-missing-argument",
    "clap-error-missing-subcommand",
    "clap-error-no-equals",
    "clap-error-too-few-values",
    "clap-error-too-many-values",
    "clap-error-unexpected-argument",
    "clap-error-unknown-argument",
    "clap-error-value-validation",
];

/// Extracts the identifiers defined by a Fluent source.
fn identifiers(source: &str) -> BTreeSet<String> {
    source
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return None;
            }
            trimmed
                .split_once('=')
                .map(|(identifier, _)| identifier.trim().to_owned())
        })
        .collect()
}

/// Computes the identifiers the command tree, crate messages, and mapped clap
/// errors require.
fn required_identifiers() -> BTreeSet<String> {
    let mut required: BTreeSet<String> = MessageId::ALL
        .iter()
        .map(|message| message.as_str().to_owned())
        .collect();
    for identifier in CLAP_ERROR_IDENTIFIERS {
        required.insert(identifier.to_owned());
    }
    let command = <crate::cli::args::Cli as clap::CommandFactory>::command();
    collect_command_identifiers(&command, &[String::from("mdast-check")], &mut required);
    required
}

/// Adds one command's `about` and argument identifiers, then recurses.
fn collect_command_identifiers(
    command: &clap::Command,
    path: &[String],
    required: &mut BTreeSet<String>,
) {
    required.insert(ortho_config::message_id_for(path, "about"));
    for arg in command.get_arguments() {
        let id = arg.get_id().as_str();
        required.insert(ortho_config::message_id_for(
            path,
            &format!("args.{id}.help"),
        ));
        if matches!(
            arg.get_action(),
            clap::ArgAction::Set | clap::ArgAction::Append
        ) {
            required.insert(ortho_config::message_id_for(
                path,
                &format!("args.{id}.value_name"),
            ));
        }
    }
    for child in command.get_subcommands() {
        let mut child_path = path.to_vec();
        child_path.push(child.get_name().to_owned());
        collect_command_identifiers(child, &child_path, required);
    }
}

/// Every shipped catalogue defines exactly the required identifier set.
#[test]
fn shipped_catalogues_match_the_required_identifier_set() {
    let expected = required_identifiers();
    for (label, source) in [("English", ENGLISH), ("Japanese", JAPANESE)] {
        assert_eq!(
            identifiers(source),
            expected,
            "the {label} catalogue must define exactly the required identifiers"
        );
    }
}
