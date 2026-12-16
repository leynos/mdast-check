//! Catalogue, localizer, and pseudo-locale tests.

use std::collections::BTreeSet;

use ortho_config::langid;
use rstest::rstest;

use super::pseudo::{LANGUAGE as PSEUDO_LANGUAGE, pseudo_locale_source};
use super::{CatalogueError, Catalogues, MessageId, build_localizer, render, render_with};
use super::catalogue::{ENGLISH, JAPANESE};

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
        let text = render(localizer.as_ref(), message);
        assert!(
            !text.is_empty(),
            "{message:?} must render in {language}"
        );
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
        let en = render(english.as_ref(), message);
        let ja = render(japanese.as_ref(), message);
        assert_ne!(en, ja, "{message:?} must differ between languages");
    }
}

/// Every English message renders to its expected literal.
#[rstest]
#[case::missing_schema(MessageId::MissingSchema, "No schema given")]
#[case::validation_unavailable(MessageId::ValidationUnavailable, "not implemented yet")]
#[case::try_help(MessageId::TryHelp, "For more information")]
fn english_messages_have_expected_text(
    #[case] message: MessageId,
    #[case] expected: &str,
) {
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
        (langid!(PSEUDO_LANGUAGE), pseudo),
    ])
    .expect("the pseudo catalogue is valid");
    let english = catalogues
        .defined_message_ids(&langid!("en"))
        .expect("English is shipped");
    let pseudo_ids = catalogues
        .defined_message_ids(&langid!(PSEUDO_LANGUAGE))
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
        (
            langid!(PSEUDO_LANGUAGE),
            pseudo_locale_source(ENGLISH),
        ),
    ])
    .expect("the pseudo catalogue is valid");
    let localizer = build_localizer(&langid!(PSEUDO_LANGUAGE), &catalogues);
    for message in MessageId::ALL {
        let text = render(localizer.as_ref(), message);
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
        (
            langid!(PSEUDO_LANGUAGE),
            pseudo_locale_source(ENGLISH),
        ),
    ])
    .expect("the pseudo catalogue is valid");
    let localizer = build_localizer(&langid!(PSEUDO_LANGUAGE), &catalogues);
    let command = crate::cli::args::Cli::command()
        .disable_help_subcommand(true)
        .hide_possible_values(true);
    let localized = ortho_config::LocalizeCmd::with_base(command, "mdast-check")
        .localize(localizer.as_ref());
    let help = localized.render_help().to_string();
    for token in ["Usage:", "Options:", "Commands:", "Print help"] {
        assert!(
            !help.contains(token),
            "the pseudo-locale help must not contain {token:?}:\n{help}"
        );
    }
}

/// The catalogue defines no identifier that the required set forbids.
#[test]
fn catalogues_define_no_forbidden_identifiers() {
    for source in [ENGLISH, JAPANESE] {
        for forbidden in ["-usage =", "-version =", "-long_version ="] {
            assert!(
                !source.contains(forbidden),
                "a catalogue must not define {forbidden}"
            );
        }
    }
}
