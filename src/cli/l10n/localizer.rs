//! Building a Fluent localizer from a catalogue and rendering messages.
//!
//! [`build_localizer`] disables `ortho_config`'s bundled catalogues and installs
//! a non-isolating consumer bundle for the chosen language. [`render`] is the
//! single place a crate message becomes text, so a message cannot reach the
//! terminal without coming from a catalogue.
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::cli::l10n::{Catalogues, MessageId, build_localizer, render};
//!
//! let catalogues = Catalogues::shipped();
//! let localizer = build_localizer(&ortho_config::langid!("en"), &catalogues);
//! let text = render(localizer.as_ref(), MessageId::MissingSchema);
//! assert!(
//!     text.contains("schema"),
//!     "the rendered message must mention the schema",
//! );
//! ```

use std::collections::HashMap;
use std::sync::Arc;

use fluent_bundle::FluentResource;
use fluent_bundle::concurrent::FluentBundle;
use ortho_config::{FluentLocalizer, LanguageIdentifier, LocalizationArgs, Localizer};

use super::MessageId;
use super::catalogue::Catalogues;

/// Builds a localizer for `language` from the injected catalogues.
///
/// The chosen catalogue is installed as a consumer bundle with Unicode
/// isolation disabled, and `ortho_config`'s bundled defaults are disabled so
/// this crate owns every message. If the chosen language has no catalogue, or
/// its bundle cannot be built, English is used instead, which the catalogue
/// contract guarantees is present. If even English cannot be built, a
/// [`NoOpLocalizer`](ortho_config::NoOpLocalizer) is returned and messages
/// render as their identifiers: a visible failure rather than silent English.
///
/// # Examples
///
/// ```rust
/// use mdast_check::cli::l10n::{Catalogues, MessageId, build_localizer};
/// use ortho_config::Localizer;
///
/// let catalogues = Catalogues::shipped();
/// let localizer = build_localizer(&ortho_config::langid!("ja"), &catalogues);
/// let text = localizer
///     .lookup(MessageId::MissingSchema.as_str(), None)
///     .expect("Japanese defines the missing-schema message");
/// assert!(!text.is_empty(), "the Japanese message must not be empty");
/// ```
#[must_use]
pub fn build_localizer(
    language: &LanguageIdentifier,
    catalogues: &Catalogues,
) -> Box<dyn Localizer> {
    if let Some(localizer) = try_build(language, catalogues) {
        return Box::new(localizer);
    }
    if language.language.as_str() != "en"
        && let Some(english) = try_build(&ortho_config::langid!("en"), catalogues)
    {
        return Box::new(english);
    }
    Box::new(ortho_config::NoOpLocalizer::new())
}

/// Attempts to build a Fluent localizer for one language.
fn try_build(language: &LanguageIdentifier, catalogues: &Catalogues) -> Option<FluentLocalizer> {
    let source = catalogues.source_for(language)?;
    let bundle = consumer_bundle(language, source)?;
    FluentLocalizer::builder(language.clone())
        .disable_defaults()
        .with_consumer_bundle(bundle)
        .try_build()
        .ok()
}

/// Parses `source` into a non-isolating concurrent bundle for `language`.
fn consumer_bundle(
    language: &LanguageIdentifier,
    source: &str,
) -> Option<FluentBundle<Arc<FluentResource>>> {
    let resource = FluentResource::try_new(source.to_owned()).ok()?;
    let mut bundle = FluentBundle::new_concurrent(vec![language.clone()]);
    bundle.set_use_isolating(false);
    bundle.add_resource(Arc::new(resource)).ok()?;
    Some(bundle)
}

/// Renders a crate message with no interpolation arguments.
///
/// If the catalogue lacks the identifier, the identifier itself is returned, so
/// a gap is visible rather than replaced by invented English.
///
/// # Examples
///
/// ```rust
/// use mdast_check::cli::l10n::{Catalogues, MessageId, build_localizer, render};
///
/// let catalogues = Catalogues::shipped();
/// let localizer = build_localizer(&ortho_config::langid!("en"), &catalogues);
/// assert_eq!(
///     render(localizer.as_ref(), MessageId::ValidationUnavailable),
///     "Document validation is not implemented yet.",
///     "the English catalogue must render the validation-unavailable text",
/// );
/// ```
#[must_use]
pub fn render(localizer: &dyn Localizer, message: MessageId) -> String {
    render_with(localizer, message, &[])
}

/// Renders a crate message with interpolation arguments.
///
/// Arguments are supplied as `(name, value)` pairs so callers do not build a
/// `LocalizationArgs` map themselves.
///
/// # Examples
///
/// ```rust
/// use mdast_check::cli::l10n::{Catalogues, MessageId, build_localizer, render_with};
///
/// let catalogues = Catalogues::shipped();
/// let localizer = build_localizer(&ortho_config::langid!("en"), &catalogues);
/// let text = render_with(
///     localizer.as_ref(),
///     MessageId::EnvUnknownVariable,
///     &[("variable", "MDAST_CHECK_CMDS_VALIDATE_FAILFAST")],
/// );
/// assert!(
///     text.contains("MDAST_CHECK_CMDS_VALIDATE_FAILFAST"),
///     "the unknown variable name must be interpolated",
/// );
/// ```
#[must_use]
pub fn render_with(
    localizer: &dyn Localizer,
    message: MessageId,
    arguments: &[(&'static str, &str)],
) -> String {
    let id = message.as_str();
    if arguments.is_empty() {
        return localizer.message(id, None, id);
    }
    // `LocalizationArgs<'static>` keys are `&'static str`, so the names must be
    // static literals; the values own their text, so a borrowed value is copied.
    let args: LocalizationArgs<'static> = arguments
        .iter()
        .map(|(name, value)| (*name, ortho_config::FluentValue::from((*value).to_owned())))
        .collect::<HashMap<_, _>>();
    localizer.message(id, Some(&args), id)
}
