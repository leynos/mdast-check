//! Localized diagnostic rendering and `clap` error rewriting.
//!
//! Every diagnostic wraps a rendered catalogue message in the catalogue's
//! prefix. `clap` needs two repairs that `ortho_config` does not supply: its
//! English error tail is replaced with the catalogue's "try help" line, and
//! missing values are rendered with `MessageId::MissingValue` because
//! `ortho_config` drops the empty context `clap` carries for those errors.
//!
//! This module owns only text composition; orchestration lives in `super`.

use std::io::Write;

use ortho_config::Localizer;

use crate::cli::error::InvocationError;
use crate::cli::l10n::{MessageId, render, render_with};

/// Writes one invocation error to standard error.
pub(crate) fn write_diagnostic(
    stderr: &mut dyn Write,
    error: &InvocationError,
    localizer: &dyn Localizer,
) -> std::io::Result<()> {
    let text = diagnostic(error, localizer);
    stderr.write_all(text.as_bytes())?;
    stderr.flush()
}

/// Renders an invocation error as either `clap`'s localized text or a
/// catalogue message, inside the catalogue's diagnostic prefix.
pub(crate) fn diagnostic(error: &InvocationError, localizer: &dyn Localizer) -> String {
    let message = diagnostic_message(error, localizer);
    format!("{}\n", diagnostic_line(localizer, &message))
}

/// Renders the inner message of an invocation error without its diagnostic
/// prefix, so the localized text can be checked separately from the wrapper.
pub(crate) fn diagnostic_message(error: &InvocationError, localizer: &dyn Localizer) -> String {
    error.usage_error().map_or_else(
        || {
            error.message().map_or_else(String::new, |message| {
                render_with_arguments(localizer, message, &error.arguments())
            })
        },
        |usage| render_error_tail(usage, localizer),
    )
}

/// Wraps one localized message in the catalogue's diagnostic prefix.
pub(super) fn diagnostic_line(localizer: &dyn Localizer, message: &str) -> String {
    render_with(localizer, MessageId::Diagnostic, &[("message", message)])
}

/// Replaces `clap`'s English error tail with the catalogue's "try help" line.
///
/// Only the first line is localized by `ortho_config`; the tail is `clap`'s
/// usage block followed by "For more information, try '--help'.". The raw
/// localized error already carries `clap`'s English `error: ` prefix, which is
/// stripped here so the caller can add the catalogue's own diagnostic prefix
/// once.
fn render_error_tail(error: &clap::Error, localizer: &dyn Localizer) -> String {
    let message = usage_error_message(error, localizer);
    format!("{message}\n{}", render(localizer, MessageId::TryHelp))
}

/// Returns the localized first line of a `clap` usage error.
///
/// `clap` reports an option that was given without a value as `InvalidValue`
/// with an empty value, and a numeric value parser reports an empty attached
/// value as `ValueValidation`; `ortho_config` drops empty contexts, so its
/// catalogue lookup fails and leaves the English `clap` sentence in place. This
/// function recognizes both shapes and renders the catalogue's missing-value
/// message instead.
#[must_use]
pub(crate) fn usage_error_message(error: &clap::Error, localizer: &dyn Localizer) -> String {
    if let Some(argument) = missing_value_argument(error) {
        return render_with(
            localizer,
            MessageId::MissingValue,
            &[("argument", argument)],
        );
    }
    let rendered = error.to_string();
    let first = rendered.lines().next().unwrap_or_default();
    first.strip_prefix("error: ").unwrap_or(first).to_owned()
}

/// Returns the argument named by an empty value error, if this is one.
fn missing_value_argument(error: &clap::Error) -> Option<&str> {
    if !matches!(
        error.kind(),
        clap::error::ErrorKind::InvalidValue | clap::error::ErrorKind::ValueValidation
    ) {
        return None;
    }
    let is_empty = matches!(
        error.get(clap::error::ContextKind::InvalidValue),
        Some(clap::error::ContextValue::String(value)) if value.is_empty()
    );
    if !is_empty {
        return None;
    }
    match error.get(clap::error::ContextKind::InvalidArg) {
        Some(clap::error::ContextValue::String(argument)) => Some(argument.as_str()),
        _ => None,
    }
}

/// Renders a catalogue message with owned interpolation values.
///
/// The argument names are static literals, as `LocalizationArgs` requires, and
/// the values stay borrowed here because `render_with` copies them.
fn render_with_arguments(
    localizer: &dyn Localizer,
    message: MessageId,
    arguments: &[(&'static str, String)],
) -> String {
    let borrowed: Vec<(&'static str, &str)> = arguments
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    render_with(localizer, message, &borrowed)
}
