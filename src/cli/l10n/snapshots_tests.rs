//! `insta` snapshots of stable localized output.
//!
//! These snapshots cover the English crate messages, the required identifier
//! set, and the localized first line of each reachable `clap` error kind. A
//! deliberate change to wording or to an upstream identifier appears as a
//! reviewable snapshot diff rather than passing silently.

use ortho_config::langid;
use rstest::rstest;

use super::{Catalogues, MessageId, build_localizer, render, render_with};

/// Renders a message with every placeable supplied.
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

/// English crate messages are stable.
#[test]
fn english_crate_messages_are_stable() {
    let catalogues = Catalogues::shipped();
    let localizer = build_localizer(&langid!("en"), &catalogues);
    let rendered = MessageId::ALL
        .iter()
        .map(|message| {
            format!(
                "{} = {}",
                message.as_str(),
                render_all(localizer.as_ref(), *message)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!(rendered);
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

/// The sorted recorded required identifier set is stable.
#[test]
fn required_identifier_set_is_stable() {
    let rendered = super::tests::required_identifiers()
        .into_iter()
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!(rendered);
}

/// The `clap` error kinds that map to catalogue error identifiers.
const MAPPED_ERROR_KINDS: [clap::error::ErrorKind; 13] = [
    clap::error::ErrorKind::ArgumentConflict,
    clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand,
    clap::error::ErrorKind::InvalidSubcommand,
    clap::error::ErrorKind::InvalidUtf8,
    clap::error::ErrorKind::InvalidValue,
    clap::error::ErrorKind::MissingRequiredArgument,
    clap::error::ErrorKind::MissingSubcommand,
    clap::error::ErrorKind::NoEquals,
    clap::error::ErrorKind::TooFewValues,
    clap::error::ErrorKind::TooManyValues,
    clap::error::ErrorKind::UnknownArgument,
    clap::error::ErrorKind::ValueValidation,
    clap::error::ErrorKind::WrongNumberOfValues,
];

/// Builds a synthetic error with every placeable its catalogue entry needs.
fn mapped_clap_error(kind: clap::error::ErrorKind) -> clap::Error {
    use clap::error::{ContextKind, ContextValue};

    let mut error = clap::Error::raw(kind, "synthetic error");
    error.insert(
        ContextKind::InvalidArg,
        ContextValue::String("--document <PATH>".to_owned()),
    );
    error.insert(
        ContextKind::InvalidValue,
        ContextValue::String("value".to_owned()),
    );
    if kind == clap::error::ErrorKind::InvalidSubcommand {
        error.insert(
            ContextKind::InvalidSubcommand,
            ContextValue::String("lint".to_owned()),
        );
    }
    error
}

/// Renders one localized `clap` error and its try-help line for snapshotting.
fn render_clap_error(
    label: &str,
    clap_error: &clap::Error,
    localizer: &dyn ortho_config::Localizer,
) -> String {
    let message = crate::cli::run::diagnostic::usage_error_message(clap_error, localizer);
    let line = render_with(
        localizer,
        MessageId::Diagnostic,
        &[("message", message.as_str())],
    );
    format!(
        "{label}:\n{line}\n{}\n",
        render(localizer, MessageId::TryHelp)
    )
}

/// Every mapped `clap` error kind is localized before display.
#[test]
fn clap_error_messages_are_stable() {
    let catalogues = Catalogues::shipped();
    let localizer = build_localizer(&langid!("en"), &catalogues);
    let command = crate::cli::run::localized_command(localizer.as_ref());
    let cases: [(&str, &[&str]); 8] = [
        ("unknown argument", &["mdast-check", "validate", "--colour"]),
        ("unrecognized subcommand", &["mdast-check", "lint"]),
        ("missing subcommand", &["mdast-check"]),
        ("missing value", &["mdast-check", "validate", "--document"]),
        (
            "space-separated boolean value",
            &["mdast-check", "validate", "--quiet", "false"],
        ),
        (
            "invalid value",
            &["mdast-check", "validate", "--max-errors", "ten"],
        ),
        (
            "repeated argument",
            &[
                "mdast-check",
                "validate",
                "--document",
                "a",
                "--document",
                "b",
            ],
        ),
        (
            "comma-separated number",
            &["mdast-check", "validate", "--max-errors", "1,2"],
        ),
    ];
    let mut rendered = String::new();
    for (label, argv) in cases {
        let error = command
            .clone()
            .try_get_matches_from(argv.iter().copied())
            .expect_err("the seed arguments are rejected");
        let clap_error = ortho_config::localize_clap_error_with_command(
            error,
            localizer.as_ref(),
            Some(&command),
        );
        rendered.push_str(&render_clap_error(label, &clap_error, localizer.as_ref()));
    }
    for kind in MAPPED_ERROR_KINDS {
        let error = mapped_clap_error(kind);
        let clap_error = ortho_config::localize_clap_error_with_command(
            error,
            localizer.as_ref(),
            Some(&command),
        );
        rendered.push_str(&render_clap_error(
            &format!("mapped kind {kind:?}"),
            &clap_error,
            localizer.as_ref(),
        ));
    }
    insta::assert_snapshot!(rendered);
}
