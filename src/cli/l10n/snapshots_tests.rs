//! `insta` snapshots of stable localized output.
//!
//! These snapshots cover the English crate messages, the required identifier
//! set, and the localized first line of each reachable `clap` error kind. A
//! deliberate change to wording or to an upstream identifier appears as a
//! reviewable snapshot diff rather than passing silently.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use ortho_config::langid;

use super::tests::CLAP_ERROR_IDENTIFIERS;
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

/// The sorted required identifier set is stable.
#[test]
fn required_identifier_set_is_stable() {
    let identifiers: BTreeSet<String> = super::catalogue::ENGLISH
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
        .collect();
    let rendered = identifiers.into_iter().collect::<Vec<_>>().join("\n");
    insta::assert_snapshot!(rendered);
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
        let message = crate::cli::run::usage_error_message(&clap_error, localizer.as_ref());
        let line = render_with(
            localizer.as_ref(),
            MessageId::Diagnostic,
            &[("message", message.as_str())],
        );
        write!(
            rendered,
            "{label}:\n{line}\n{}\n",
            render(localizer.as_ref(), MessageId::TryHelp)
        )
        .expect("writing to a String cannot fail");
    }
    insta::assert_snapshot!(rendered);
}

/// The mapped clap error identifiers are exactly the catalogue's set.
#[test]
fn clap_error_catalogue_covers_every_mapped_identifier() {
    let defined: BTreeSet<String> = super::catalogue::ENGLISH
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            let identifier = trimmed.split_once('=')?.0.trim();
            identifier
                .starts_with("clap-error-")
                .then(|| identifier.to_owned())
        })
        .collect();
    let expected: BTreeSet<String> = CLAP_ERROR_IDENTIFIERS
        .iter()
        .map(|identifier| (*identifier).to_owned())
        .collect();
    assert_eq!(
        defined, expected,
        "the catalogue must define exactly the mapped clap error identifiers"
    );
}
