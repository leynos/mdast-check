//! Catalogue, localizer, and pseudo-locale tests.

use std::collections::BTreeSet;
use std::sync::Mutex;

use clap::error::ErrorKind;
use ortho_config::{FluentValue, LocalizationArgs, Localizer, langid};
use rstest::rstest;

use super::catalogue::{ENGLISH, JAPANESE};
use super::pseudo::pseudo_locale_source;
use super::{CatalogueError, Catalogues, MessageId, build_localizer, render, render_with};

/// Builds catalogues containing the generated pseudo-locale.
fn pseudo_catalogues() -> Catalogues {
    Catalogues::from_sources(vec![
        (langid!("en"), ENGLISH.to_owned()),
        (langid!("qaa"), pseudo_locale_source(ENGLISH)),
    ])
    .expect("the pseudo catalogue is valid")
}

/// Renders a message with every placeable supplied, so parameterised messages
/// resolve rather than falling back to their identifier.
fn render_all(localizer: &dyn Localizer, message: MessageId) -> String {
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
            "{message:?} must resolve in {language}"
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

/// Source sets without English and malformed sources are rejected.
#[test]
fn invalid_catalogue_sources_are_rejected() {
    let missing_english = Catalogues::from_sources(vec![(langid!("ja"), JAPANESE.to_owned())]);
    assert!(
        matches!(missing_english, Err(CatalogueError::MissingEnglish)),
        "a source set without English must be rejected"
    );
    let malformed = Catalogues::from_sources(vec![
        (langid!("en"), ENGLISH.to_owned()),
        (langid!("de"), "this is not Fluent =\n".to_owned()),
    ]);
    assert!(
        matches!(malformed, Err(CatalogueError::Parse { .. })),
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
    let catalogues = pseudo_catalogues();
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
    let catalogues = pseudo_catalogues();
    let localizer = build_localizer(&langid!("qaa"), &catalogues);
    for message in MessageId::ALL {
        let text = render_all(localizer.as_ref(), message);
        assert!(
            text.contains('⟦'),
            "{message:?} must render from the pseudo catalogue, got {text:?}"
        );
    }
}

/// The catalogue defines no identifier that the required set forbids.
#[test]
fn catalogues_define_no_forbidden_identifiers() {
    for (label, source) in [
        ("English", ENGLISH),
        ("Japanese", JAPANESE),
        ("pseudo", &pseudo_locale_source(ENGLISH)),
    ] {
        for identifier in identifiers(source) {
            assert!(
                !identifier.ends_with("-usage")
                    && !identifier.ends_with("-version")
                    && !identifier.ends_with("-long_version"),
                "the {label} catalogue must not define the reserved identifier {identifier}"
            );
        }
    }
}

/// A localizer that wraps a real one and records every requested identifier.
struct RecordingLocalizer {
    /// The localizer whose lookups are recorded.
    inner: Box<dyn Localizer>,
    /// Every identifier requested since construction.
    requested: Mutex<BTreeSet<String>>,
}

impl RecordingLocalizer {
    /// Wraps `inner` in a fresh recorder.
    fn new(inner: Box<dyn Localizer>) -> Self {
        Self {
            inner,
            requested: Mutex::new(BTreeSet::new()),
        }
    }

    /// Returns the identifiers requested so far.
    fn requested(&self) -> BTreeSet<String> {
        self.requested
            .lock()
            .expect("the recording localizer lock is not poisoned")
            .clone()
    }
}

impl Localizer for RecordingLocalizer {
    fn lookup(&self, id: &str, args: Option<&LocalizationArgs<'_>>) -> Option<String> {
        self.requested
            .lock()
            .expect("the recording localizer lock is not poisoned")
            .insert(id.to_owned());
        self.inner.lookup(id, args)
    }

    fn locale(&self) -> Option<&ortho_config::LanguageIdentifier> {
        self.inner.locale()
    }
}

/// The `clap` error kinds that map to catalogue error identifiers.
const MAPPED_ERROR_KINDS: [ErrorKind; 13] = [
    ErrorKind::ArgumentConflict,
    ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand,
    ErrorKind::InvalidSubcommand,
    ErrorKind::InvalidUtf8,
    ErrorKind::InvalidValue,
    ErrorKind::MissingRequiredArgument,
    ErrorKind::MissingSubcommand,
    ErrorKind::NoEquals,
    ErrorKind::TooFewValues,
    ErrorKind::TooManyValues,
    ErrorKind::UnknownArgument,
    ErrorKind::ValueValidation,
    ErrorKind::WrongNumberOfValues,
];

/// Returns whether a requested identifier is part of the required set.
fn is_required_identifier(id: &str) -> bool {
    id.starts_with("mdast-check-msg-")
        || id.starts_with("clap-error-")
        || matches!(id, "mdast-check-about" | "mdast-check-validate-about")
        || (id.contains("-args-")
            && (id.ends_with("-help") || id.ends_with("-value_name"))
            && !id.ends_with("-long-help"))
}

/// Records actual localization lookups from help, messages, and mapped errors.
pub(super) fn required_identifiers() -> BTreeSet<String> {
    let localizer =
        RecordingLocalizer::new(build_localizer(&langid!("en"), &Catalogues::shipped()));
    let mut command = crate::cli::run::localized_command(&localizer);
    let _ = command.render_help();
    let _ = command
        .find_subcommand_mut("validate")
        .expect("validate is a subcommand")
        .render_help();
    let error_command = crate::cli::run::localized_command(&localizer);
    for kind in MAPPED_ERROR_KINDS {
        let error = clap::Error::raw(kind, "synthetic error");
        let _localized =
            ortho_config::localize_clap_error_with_command(error, &localizer, Some(&error_command));
    }
    for message in MessageId::ALL {
        let _ = render_all(&localizer, message);
    }
    localizer
        .requested()
        .into_iter()
        .filter(|id| is_required_identifier(id))
        .collect()
}

/// Supplies every placeable used by the required catalogue identifiers.
fn resolution_args() -> LocalizationArgs<'static> {
    [
        ("key", "schema"),
        ("value", "x"),
        ("path", "c.toml"),
        ("variable", "VAR"),
        ("chain", "a -> b"),
        ("argument", "--document <PATH>"),
        ("message", "example error"),
        ("valid_subcommands", "validate"),
        ("subcommand", "lint"),
        ("binary", "mdast-check"),
    ]
    .into_iter()
    .map(|(name, value)| (name, FluentValue::from(value.to_owned())))
    .collect()
}

/// Collects each argument's help identifier from the command tree.
fn collect_arg_help_ids(command: &clap::Command, path: &[String], out: &mut BTreeSet<String>) {
    out.extend(
        command
            .get_arguments()
            .map(|arg| ortho_config::message_id_for(path, &format!("args.{}.help", arg.get_id()))),
    );
    for child in command.get_subcommands() {
        let mut child_path = path.to_vec();
        child_path.push(child.get_name().to_owned());
        collect_arg_help_ids(child, &child_path, out);
    }
}

/// Every recorded required identifier resolves in every shipped and pseudo catalogue.
#[test]
fn required_identifiers_resolve() {
    let required = required_identifiers();
    let shipped = Catalogues::shipped();
    let pseudo = pseudo_catalogues();
    let en = langid!("en");
    let ja = langid!("ja");
    let qaa = langid!("qaa");
    let args = resolution_args();
    for (label, language, catalogues) in [
        ("English", &en, &shipped),
        ("Japanese", &ja, &shipped),
        ("pseudo", &qaa, &pseudo),
    ] {
        let localizer = build_localizer(language, catalogues);
        for id in &required {
            assert!(
                localizer.lookup(id, Some(&args)).is_some(),
                "the {label} catalogue must resolve required identifier {id}"
            );
        }
    }
    let command = <crate::cli::args::Cli as clap::CommandFactory>::command();
    let mut help_ids = BTreeSet::new();
    collect_arg_help_ids(&command, &[String::from("mdast-check")], &mut help_ids);
    let missing: Vec<&String> = help_ids.difference(&required).collect();
    assert!(
        missing.is_empty(),
        "every argument help identifier must be recorded; missing {missing:?}"
    );
}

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

/// Every catalogue defines exactly the recorded required identifier set.
#[test]
fn catalogues_match_recorded_required_identifiers() {
    let expected = required_identifiers();
    let pseudo = pseudo_locale_source(ENGLISH);
    for (label, source) in [
        ("English", ENGLISH),
        ("Japanese", JAPANESE),
        ("pseudo", pseudo.as_str()),
    ] {
        assert_eq!(
            identifiers(source),
            expected,
            "the {label} catalogue must define exactly the recorded required identifiers"
        );
    }
}
