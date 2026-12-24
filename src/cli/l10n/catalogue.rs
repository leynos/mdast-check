//! Embedded and injected Fluent catalogues, keyed by language.
//!
//! The shipped binary carries English and Japanese catalogues compiled into it
//! with `include_str!`. Tests inject a pseudo-locale through the same public
//! seam, [`Catalogues::from_sources`], so no test-only branch exists in the
//! production path.
//!
//! A catalogue is never addressed by a file path derived from a locale value;
//! locale strings select an already-parsed language, which keeps an untrusted
//! `LANG` value from reaching the filesystem.
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::cli::l10n::Catalogues;
//!
//! let shipped = Catalogues::shipped();
//! assert!(
//!     shipped.source_for(&ortho_config::langid!("en")).is_some(),
//!     "English must ship",
//! );
//! assert!(
//!     shipped.source_for(&ortho_config::langid!("ja")).is_some(),
//!     "Japanese must ship",
//! );
//! ```

use std::collections::BTreeMap;

use fluent_bundle::FluentResource;
use ortho_config::LanguageIdentifier;

use super::MessageId;

/// The English catalogue, embedded at build time.
pub(crate) const ENGLISH: &str = include_str!("../../../locales/en/messages.ftl");
/// The Japanese catalogue, embedded at build time.
pub(crate) const JAPANESE: &str = include_str!("../../../locales/ja/messages.ftl");

/// Why a set of catalogue sources was rejected.
#[derive(Debug, thiserror::Error)]
pub enum CatalogueError {
    /// No English catalogue was supplied; English is the guaranteed fallback.
    #[error("the catalogues must include English")]
    MissingEnglish,
    /// A source did not parse as Fluent, or defined a duplicate identifier.
    #[error("the catalogue for language {language} is not valid Fluent")]
    Parse {
        /// The language whose catalogue was rejected.
        language: LanguageIdentifier,
    },
}

/// Fluent catalogues keyed by language, with English always present.
///
/// Languages are compared by their bare language subtag (`en`, `ja`), because
/// a catalogue covers every regional variant: `en-GB` and `en-US` both resolve
/// to the English catalogue, and `ja-JP` resolves to Japanese.
#[derive(Clone, Debug)]
pub struct Catalogues {
    /// Source text per bare language subtag.
    sources: BTreeMap<String, String>,
}

impl Catalogues {
    /// The catalogues compiled into the binary.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::cli::l10n::Catalogues;
    ///
    /// let shipped = Catalogues::shipped();
    /// assert!(
    ///     shipped.source_for(&ortho_config::langid!("ja-JP")).is_some(),
    ///     "a regional Japanese locale must select the Japanese catalogue",
    /// );
    /// ```
    #[must_use]
    pub fn shipped() -> Self {
        Self {
            sources: BTreeMap::from([
                ("en".to_owned(), ENGLISH.to_owned()),
                ("ja".to_owned(), JAPANESE.to_owned()),
            ]),
        }
    }

    /// Builds catalogues from supplied Fluent sources.
    ///
    /// Each source is parsed before acceptance, so a malformed catalogue is
    /// reported at construction rather than as a silent fallback at lookup
    /// time.
    ///
    /// # Errors
    ///
    /// Returns [`CatalogueError::MissingEnglish`] when no source names English,
    /// or [`CatalogueError::Parse`] when a source is not valid Fluent.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::cli::l10n::{CatalogueError, Catalogues};
    ///
    /// let english = "mdast-check-msg-missing-schema = No schema.".to_owned();
    /// let catalogues = Catalogues::from_sources(vec![
    ///     (ortho_config::langid!("en"), english),
    /// ]);
    /// assert!(catalogues.is_ok(), "an English source must be accepted");
    ///
    /// let empty = Catalogues::from_sources(Vec::new());
    /// assert!(
    ///     matches!(empty, Err(CatalogueError::MissingEnglish)),
    ///     "an empty catalogue set must report missing English",
    /// );
    /// ```
    pub fn from_sources(
        sources: Vec<(LanguageIdentifier, String)>,
    ) -> Result<Self, CatalogueError> {
        let mut merged = BTreeMap::new();
        for (language, source) in sources {
            validate_source(&language, &source)?;
            merged.insert(language.language.as_str().to_owned(), source);
        }
        if !merged.contains_key("en") {
            return Err(CatalogueError::MissingEnglish);
        }
        Ok(Self { sources: merged })
    }

    /// Returns the source text for a language, if a catalogue exists.
    ///
    /// Regional and script subtags are ignored: `en-GB`, `en-Latn-US`, and `en`
    /// all select English. A modifier such as `@euro` never reaches this point,
    /// because locale resolution strips it.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::cli::l10n::Catalogues;
    ///
    /// let catalogues = Catalogues::shipped();
    /// assert!(
    ///     catalogues.source_for(&ortho_config::langid!("en-GB")).is_some(),
    ///     "en-GB must select the English catalogue",
    /// );
    /// assert!(
    ///     catalogues.source_for(&ortho_config::langid!("fr")).is_none(),
    ///     "an unsupported language must have no source",
    /// );
    /// ```
    #[must_use]
    pub fn source_for(&self, language: &LanguageIdentifier) -> Option<&str> {
        self.sources
            .get(language.language.as_str())
            .map(String::as_str)
    }

    /// Iterates over the languages that have a catalogue, with their sources.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::cli::l10n::Catalogues;
    ///
    /// let catalogues = Catalogues::shipped();
    /// let mut languages: Vec<&str> =
    ///     catalogues.sources().map(|(language, _)| language).collect();
    /// languages.sort_unstable();
    /// assert_eq!(languages, ["en", "ja"], "English and Japanese must ship");
    /// ```
    pub fn sources(&self) -> impl Iterator<Item = (&str, &str)> {
        self.sources
            .iter()
            .map(|(language, source)| (language.as_str(), source.as_str()))
    }

    /// Iterates over the languages that have a catalogue.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::cli::l10n::Catalogues;
    ///
    /// assert_eq!(
    ///     Catalogues::shipped().languages().count(),
    ///     2,
    ///     "two catalogues must ship",
    /// );
    /// ```
    pub fn languages(&self) -> impl Iterator<Item = &str> {
        self.sources.keys().map(String::as_str)
    }

    /// Returns the `MessageId` entries a catalogue defines.
    ///
    /// The identifiers are read from the parsed Fluent definitions, so a
    /// comment or message value that merely mentions an identifier is not
    /// counted, and a catalogue that omits one of the crate's messages is
    /// detectable without rendering it.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::cli::l10n::{Catalogues, MessageId};
    ///
    /// let catalogues = Catalogues::shipped();
    /// let defined = catalogues
    ///     .defined_message_ids(&ortho_config::langid!("en"))
    ///     .expect("English is shipped");
    /// assert!(
    ///     defined.contains(&MessageId::MissingSchema),
    ///     "English must define the missing-schema message",
    /// );
    /// ```
    #[must_use]
    pub fn defined_message_ids(&self, language: &LanguageIdentifier) -> Option<Vec<MessageId>> {
        let source = self.source_for(language)?;
        let resource = FluentResource::try_new(source.to_owned()).ok()?;
        let mut bundle =
            fluent_bundle::concurrent::FluentBundle::new_concurrent(vec![language.clone()]);
        bundle.add_resource(std::sync::Arc::new(resource)).ok()?;
        Some(
            MessageId::ALL
                .into_iter()
                .filter(|id| bundle.get_message(id.as_str()).is_some())
                .collect(),
        )
    }
}

/// Parses one source, rejecting invalid Fluent or a duplicate identifier.
fn validate_source(language: &LanguageIdentifier, source: &str) -> Result<(), CatalogueError> {
    let resource =
        FluentResource::try_new(source.to_owned()).map_err(|_| CatalogueError::Parse {
            language: language.clone(),
        })?;
    let mut bundle =
        fluent_bundle::concurrent::FluentBundle::new_concurrent(vec![language.clone()]);
    bundle
        .add_resource(std::sync::Arc::new(resource))
        .map_err(|_| CatalogueError::Parse {
            language: language.clone(),
        })
}

#[cfg(test)]
mod tests {
    //! Parsed-definition tests for catalogue introspection.

    use ortho_config::langid;

    use super::Catalogues;
    use crate::cli::l10n::MessageId;

    /// Comments and message values do not define an identifier.
    #[test]
    fn defined_message_ids_require_parsed_definitions() {
        let source = concat!(
            "mdast-check-msg-missing-schema = Present.\n",
            "# mdast-check-msg-missing-document = Commented out.\n",
            "mdast-check-other = \"# mdast-check-msg-missing-value =\"\n",
        );
        let catalogues = Catalogues::from_sources(vec![(langid!("en"), source.to_owned())])
            .expect("the catalogue source is valid Fluent");
        let defined = catalogues
            .defined_message_ids(&langid!("en"))
            .expect("English is present");
        assert!(
            defined.contains(&MessageId::MissingSchema),
            "the real definition must be reported"
        );
        assert!(
            !defined.contains(&MessageId::MissingDocument),
            "a comment must not count as a definition"
        );
        assert!(
            !defined.contains(&MessageId::MissingValue),
            "a message value must not count as a definition"
        );
    }
}
