//! User-facing text: message identifiers, catalogues, and localizer building.
//!
//! Every message the command prints comes from a Fluent catalogue held here.
//! `clap` is confined to this layer too, because help text and argument-parsing
//! errors are messages like any other.
//!
//! Two decisions shape the module:
//!
//! - `ortho_config`'s bundled default catalogues are disabled, so this crate
//!   owns every `clap-error-*` text and every language's spelling. That keeps
//!   one source of truth per language, and it is what lets a Japanese run print
//!   Japanese error text rather than `ortho_config`'s bundled English.
//! - Catalogues are keyed by language and injected through [`Catalogues`], so
//!   tests can supply a generated pseudo-locale through the same path
//!   production uses, instead of a test-only branch.
//!
//! Isolation marks are switched off on the consumer bundle: Fluent would
//! otherwise wrap interpolated values in Unicode bidi isolates, which are noise
//! in a terminal diagnostic.
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::cli::l10n::{Catalogues, MessageId};
//!
//! assert_eq!(
//!     MessageId::ValidationUnavailable.as_str(),
//!     "mdast-check-msg-validation-unavailable",
//!     "the validation-unavailable identifier must match the catalogue",
//! );
//! let catalogues = Catalogues::shipped();
//! assert!(
//!     catalogues.languages().any(|language| language == "en"),
//!     "English must be in the shipped catalogue set",
//! );
//! ```

pub(crate) mod catalogue;
pub(crate) mod locale;
pub(crate) mod localizer;
#[cfg(test)]
pub(crate) mod pseudo;
#[cfg(test)]
mod snapshots_tests;
#[cfg(test)]
mod tests;

pub use catalogue::{CatalogueError, Catalogues};
pub use locale::resolve_locale;
pub use localizer::{build_localizer, render, render_with};

/// The catalogue identifiers this crate renders itself.
///
/// Identifiers follow `ortho_config`'s scheme: `mdast-check-msg-*` for crate
/// messages, `clap-error-*` for `clap` errors. The derived command-tree
/// identifiers (`mdast-check-about`, `mdast-check-validate-args-<arg>-help`,
/// and so on) are recorded by the localization tests rather than enumerated
/// here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MessageId {
    /// `schema` was empty.
    ValueEmpty,
    /// `schema` was `-`, which is reserved for the document.
    ValueSchemaDashReserved,
    /// `--format` was not `human` or `json`.
    ValueInvalidFormat,
    /// `--schema-format` was not `json` or `markdoc`.
    ValueInvalidSchemaFormat,
    /// A boolean was not `true` or `false`.
    ValueInvalidBoolean,
    /// `--max-errors` was not a positive integer.
    ValueNotPositive,
    /// A command-line option that takes a value was given without one.
    MissingValue,
    /// No document was given on the command line.
    MissingDocument,
    /// No schema was resolved from any source.
    MissingSchema,
    /// A configuration file could not be read.
    ConfigFileMissing,
    /// A configuration file is not a regular file.
    ConfigFileNotRegular,
    /// A configuration file could not be parsed.
    ConfigFileMalformed,
    /// A configuration file uses a format this build does not support.
    ConfigFileUnsupportedFormat,
    /// A configuration file could not be read.
    ConfigFileUnreadable,
    /// A configuration value has the wrong type.
    ConfigExpectedString,
    /// A configuration value has the wrong type.
    ConfigExpectedBoolean,
    /// A configuration value has the wrong type.
    ConfigExpectedInteger,
    /// A configuration value has the wrong type.
    ConfigExpectedTable,
    /// A relative configuration path could not be resolved.
    ConfigPathUnresolved,
    /// The working directory is not valid UTF-8.
    ConfigWorkingDirectoryNonUtf8,
    /// Configuration layers could not be combined.
    ConfigMergeFailed,
    /// A configuration file defines an unknown key.
    ConfigFileUnknownKey,
    /// A configuration file's `extends` chain forms a cycle.
    ConfigExtendsCycle,
    /// A configuration file's `extends` value is an empty string.
    ConfigExtendsNonEmpty,
    /// A configuration environment variable has an unrecognized suffix.
    EnvUnknownVariable,
    /// An environment variable's value is not valid UTF-8.
    EnvNonUtf8,
    /// The pipeline is not implemented in this release.
    ValidationUnavailable,
    /// The complete diagnostic line, wrapping one rendered message.
    Diagnostic,
    /// The line that replaces `clap`'s English "For more information" tail.
    TryHelp,
    /// The `Usage:` help heading.
    HelpHeadingUsage,
    /// The `Options:` help heading.
    HelpHeadingOptions,
    /// The `Commands:` help heading.
    HelpHeadingCommands,
    /// The root command's about text.
    AboutRoot,
    /// The `validate` subcommand's about text.
    AboutValidate,
}

impl MessageId {
    /// Every identifier, so tests can check callers against it.
    pub const ALL: [Self; 34] = [
        Self::ValueEmpty,
        Self::ValueSchemaDashReserved,
        Self::ValueInvalidFormat,
        Self::ValueInvalidSchemaFormat,
        Self::ValueInvalidBoolean,
        Self::ValueNotPositive,
        Self::MissingValue,
        Self::MissingDocument,
        Self::MissingSchema,
        Self::ConfigFileMissing,
        Self::ConfigFileNotRegular,
        Self::ConfigFileMalformed,
        Self::ConfigFileUnsupportedFormat,
        Self::ConfigFileUnreadable,
        Self::ConfigExpectedString,
        Self::ConfigExpectedBoolean,
        Self::ConfigExpectedInteger,
        Self::ConfigExpectedTable,
        Self::ConfigPathUnresolved,
        Self::ConfigWorkingDirectoryNonUtf8,
        Self::ConfigMergeFailed,
        Self::ConfigFileUnknownKey,
        Self::ConfigExtendsCycle,
        Self::ConfigExtendsNonEmpty,
        Self::EnvUnknownVariable,
        Self::EnvNonUtf8,
        Self::ValidationUnavailable,
        Self::Diagnostic,
        Self::TryHelp,
        Self::HelpHeadingUsage,
        Self::HelpHeadingOptions,
        Self::HelpHeadingCommands,
        Self::AboutRoot,
        Self::AboutValidate,
    ];

    /// The Fluent identifier for this message.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::cli::l10n::MessageId;
    ///
    /// assert_eq!(
    ///     MessageId::MissingSchema.as_str(),
    ///     "mdast-check-msg-missing-schema",
    ///     "the missing-schema identifier must match the catalogue",
    /// );
    /// assert_eq!(
    ///     MessageId::TryHelp.as_str(),
    ///     "mdast-check-msg-try-help",
    ///     "the try-help identifier must match the catalogue",
    /// );
    /// ```
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ValueEmpty => "mdast-check-msg-value-empty",
            Self::ValueSchemaDashReserved => "mdast-check-msg-value-schema-dash-reserved",
            Self::ValueInvalidFormat => "mdast-check-msg-value-invalid-format",
            Self::ValueInvalidSchemaFormat => "mdast-check-msg-value-invalid-schema-format",
            Self::ValueInvalidBoolean => "mdast-check-msg-value-invalid-boolean",
            Self::ValueNotPositive => "mdast-check-msg-value-not-positive",
            Self::MissingValue => "mdast-check-msg-missing-value",
            Self::MissingDocument => "mdast-check-msg-missing-document",
            Self::MissingSchema => "mdast-check-msg-missing-schema",
            Self::ConfigFileMissing => "mdast-check-msg-config-file-missing",
            Self::ConfigFileNotRegular => "mdast-check-msg-config-not-regular",
            Self::ConfigFileMalformed => "mdast-check-msg-config-malformed",
            Self::ConfigFileUnsupportedFormat => "mdast-check-msg-config-unsupported-format",
            Self::ConfigFileUnreadable => "mdast-check-msg-config-unreadable",
            Self::ConfigExpectedString => "mdast-check-msg-config-expected-string",
            Self::ConfigExpectedBoolean => "mdast-check-msg-config-expected-boolean",
            Self::ConfigExpectedInteger => "mdast-check-msg-config-expected-integer",
            Self::ConfigExpectedTable => "mdast-check-msg-config-expected-table",
            Self::ConfigPathUnresolved => "mdast-check-msg-config-path-unresolved",
            Self::ConfigWorkingDirectoryNonUtf8 => {
                "mdast-check-msg-config-working-directory-non-utf8"
            }
            Self::ConfigMergeFailed => "mdast-check-msg-config-merge-failed",
            Self::ConfigFileUnknownKey => "mdast-check-msg-config-unknown-key",
            Self::ConfigExtendsCycle => "mdast-check-msg-config-extends-cycle",
            Self::ConfigExtendsNonEmpty => "mdast-check-msg-config-extends-non-empty",
            Self::EnvUnknownVariable => "mdast-check-msg-env-unknown-variable",
            Self::EnvNonUtf8 => "mdast-check-msg-env-non-utf8",
            Self::ValidationUnavailable => "mdast-check-msg-validation-unavailable",
            Self::Diagnostic => "mdast-check-msg-diagnostic",
            Self::TryHelp => "mdast-check-msg-try-help",
            Self::HelpHeadingUsage => "mdast-check-msg-usage-heading",
            Self::HelpHeadingOptions => "mdast-check-msg-options-heading",
            Self::HelpHeadingCommands => "mdast-check-msg-commands-heading",
            Self::AboutRoot => "mdast-check-about",
            Self::AboutValidate => "mdast-check-validate-about",
        }
    }
}
