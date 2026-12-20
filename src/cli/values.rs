//! Value checks shared by every configuration source.
//!
//! A configuration value can arrive from a file, an environment variable, or
//! the command line. If each source parsed values its own way, the same text
//! would be accepted in one place and rejected in another, and a rejection
//! could not be attributed to a catalogue message. Instead, every source hands
//! its raw value to this module, which either returns the typed value or the
//! [`MessageId`] of the catalogue entry explaining the rejection.
//!
//! Booleans accept only `true` and `false`. `1` and `0` are rejected even
//! though the environment commonly uses them, and the rejection message lists
//! the accepted spellings, so a user is never left guessing.
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::app::settings::OutputFormat;
//! use mdast_check::cli::l10n::MessageId;
//! use mdast_check::cli::values::{ParsedValue, check_format, check_positive};
//!
//! assert_eq!(
//!     check_format("json"),
//!     ParsedValue::Ok(OutputFormat::Json),
//!     "json is an accepted output format",
//! );
//! assert!(
//!     matches!(check_format("yaml"), ParsedValue::Invalid(..)),
//!     "yaml is not an accepted output format",
//! );
//! assert!(
//!     matches!(
//!         check_positive("0"),
//!         ParsedValue::Invalid(MessageId::ValueNotPositive),
//!     ),
//!     "zero must be rejected as not positive",
//! );
//! ```

use std::num::NonZeroUsize;

use crate::app::settings::{OutputFormat, SchemaFormat};
use crate::cli::l10n::MessageId;

/// The result of checking one raw value.
///
/// The check never fails the process; it reports either the typed value or the
/// catalogue message that explains why the value is unacceptable. The caller
/// supplies the offending key or variable name, because only the source knows
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParsedValue<T> {
    /// The value is acceptable.
    Ok(T),
    /// The value is unacceptable; the message identifies why.
    Invalid(MessageId),
}

impl<T> ParsedValue<T> {
    /// Returns the typed value, or `None` when the value was rejected.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::cli::values::{ParsedValue, check_boolean};
    ///
    /// assert_eq!(check_boolean("true").ok(), Some(true), "true is accepted");
    /// assert_eq!(check_boolean("1").ok(), None, "1 is not an accepted boolean");
    /// ```
    #[must_use]
    pub fn ok(self) -> Option<T> {
        match self {
            Self::Ok(value) => Some(value),
            Self::Invalid(_) => None,
        }
    }
}

/// Rejects a `schema` value.
///
/// A schema must be a non-empty path other than `-`, which is reserved for the
/// document. A file literally named `-` remains reachable as `./-`.
///
/// # Examples
///
/// ```rust
/// use mdast_check::cli::l10n::MessageId;
/// use mdast_check::cli::values::{ParsedValue, check_schema};
///
/// assert_eq!(
///     check_schema("schema.json"),
///     ParsedValue::Ok("schema.json"),
///     "a regular schema path is accepted",
/// );
/// assert_eq!(
///     check_schema(""),
///     ParsedValue::Invalid(MessageId::ValueEmpty),
///     "an empty schema is rejected as empty",
/// );
/// assert_eq!(
///     check_schema("-"),
///     ParsedValue::Invalid(MessageId::ValueSchemaDashReserved),
///     "a dash schema is reserved for the document",
/// );
/// ```
#[must_use]
pub fn check_schema(value: &str) -> ParsedValue<&str> {
    if value.is_empty() {
        ParsedValue::Invalid(MessageId::ValueEmpty)
    } else if value == "-" {
        ParsedValue::Invalid(MessageId::ValueSchemaDashReserved)
    } else {
        ParsedValue::Ok(value)
    }
}

/// Rejects an empty `--document` value.
///
/// `-` is accepted here; turning it into standard input is the caller's job.
///
/// # Examples
///
/// ```rust
/// use mdast_check::cli::l10n::MessageId;
/// use mdast_check::cli::values::{ParsedValue, check_non_empty};
///
/// assert_eq!(
///     check_non_empty("article.md"),
///     ParsedValue::Ok("article.md"),
///     "a non-empty document path is accepted",
/// );
/// assert_eq!(
///     check_non_empty(""),
///     ParsedValue::Invalid(MessageId::ValueEmpty),
///     "an empty document is rejected",
/// );
/// ```
#[must_use]
pub const fn check_non_empty(value: &str) -> ParsedValue<&str> {
    if value.is_empty() {
        ParsedValue::Invalid(MessageId::ValueEmpty)
    } else {
        ParsedValue::Ok(value)
    }
}

/// Checks an output-format spelling.
///
/// # Examples
///
/// ```rust
/// use mdast_check::app::settings::OutputFormat;
/// use mdast_check::cli::l10n::MessageId;
/// use mdast_check::cli::values::{ParsedValue, check_format};
///
/// assert_eq!(
///     check_format("human"),
///     ParsedValue::Ok(OutputFormat::Human),
///     "human is an accepted format",
/// );
/// assert_eq!(
///     check_format("xml"),
///     ParsedValue::Invalid(MessageId::ValueInvalidFormat),
///     "xml is not an accepted format",
/// );
/// ```
#[must_use]
pub fn check_format(value: &str) -> ParsedValue<OutputFormat> {
    OutputFormat::parse(value).map_or(
        ParsedValue::Invalid(MessageId::ValueInvalidFormat),
        ParsedValue::Ok,
    )
}

/// Checks a schema-format spelling.
///
/// # Examples
///
/// ```rust
/// use mdast_check::app::settings::SchemaFormat;
/// use mdast_check::cli::l10n::MessageId;
/// use mdast_check::cli::values::{ParsedValue, check_schema_format};
///
/// assert_eq!(
///     check_schema_format("json"),
///     ParsedValue::Ok(SchemaFormat::Json),
///     "json is an accepted schema format",
/// );
/// assert_eq!(
///     check_schema_format("markdoc"),
///     ParsedValue::Ok(SchemaFormat::Markdoc),
///     "markdoc is an accepted schema format",
/// );
/// assert_eq!(
///     check_schema_format("yaml"),
///     ParsedValue::Invalid(MessageId::ValueInvalidSchemaFormat),
///     "yaml is not an accepted schema format",
/// );
/// ```
#[must_use]
pub fn check_schema_format(value: &str) -> ParsedValue<SchemaFormat> {
    SchemaFormat::parse(value).map_or(
        ParsedValue::Invalid(MessageId::ValueInvalidSchemaFormat),
        ParsedValue::Ok,
    )
}

/// Checks a boolean spelling.
///
/// Only `true` and `false` are accepted.
///
/// # Examples
///
/// ```rust
/// use mdast_check::cli::l10n::MessageId;
/// use mdast_check::cli::values::{ParsedValue, check_boolean};
///
/// assert_eq!(
///     check_boolean("false"),
///     ParsedValue::Ok(false),
///     "false is an accepted boolean",
/// );
/// assert_eq!(
///     check_boolean("0"),
///     ParsedValue::Invalid(MessageId::ValueInvalidBoolean),
///     "0 is not an accepted boolean",
/// );
/// ```
#[must_use]
pub fn check_boolean(value: &str) -> ParsedValue<bool> {
    match value {
        "true" => ParsedValue::Ok(true),
        "false" => ParsedValue::Ok(false),
        _ => ParsedValue::Invalid(MessageId::ValueInvalidBoolean),
    }
}

/// Checks that a `max_errors` value is a positive integer.
///
/// `0` is rejected, because capping at zero errors would contradict the exit
/// status: the run would fail while reporting nothing.
///
/// # Examples
///
/// ```rust
/// use std::num::NonZeroUsize;
///
/// use mdast_check::cli::l10n::MessageId;
/// use mdast_check::cli::values::{ParsedValue, check_positive};
///
/// assert_eq!(
///     check_positive("3"),
///     ParsedValue::Ok(NonZeroUsize::new(3).expect("3 is non-zero")),
///     "3 is a positive count",
/// );
/// assert_eq!(
///     check_positive("0"),
///     ParsedValue::Invalid(MessageId::ValueNotPositive),
///     "zero is not positive",
/// );
/// assert_eq!(
///     check_positive("ten"),
///     ParsedValue::Invalid(MessageId::ValueNotPositive),
///     "non-numeric text is not positive",
/// );
/// ```
#[must_use]
pub fn check_positive(value: &str) -> ParsedValue<NonZeroUsize> {
    value
        .parse::<usize>()
        .ok()
        .and_then(NonZeroUsize::new)
        .map_or(
            ParsedValue::Invalid(MessageId::ValueNotPositive),
            ParsedValue::Ok,
        )
}
