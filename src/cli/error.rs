//! Invocation errors: anything wrong with the command line or configuration.
//!
//! Every variant renders from the message catalogue. An invocation error never
//! carries hand-written English, because the text a user sees must match the
//! language their locale selected. The variant only records which message to
//! render and the values to interpolate.
//!
//! A localized `clap` error is kept whole, because `ortho_config` has already
//! translated its first line; [`crate::cli::run`] appends the catalogue's
//! "try help" line in place of `clap`'s English tail.
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::cli::error::InvocationError;
//! use mdast_check::cli::l10n::MessageId;
//!
//! let error = InvocationError::missing_schema();
//! assert_eq!(error.message(), Some(MessageId::MissingSchema));
//! assert!(error.arguments().is_empty());
//! ```

use crate::cli::l10n::MessageId;

/// Where an invalid value came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueSource {
    /// A command-line flag.
    CommandLine,
    /// An environment variable.
    Environment,
    /// A configuration file.
    File,
}

/// A command-line or configuration error.
#[derive(Debug)]
pub(crate) enum InvocationError {
    /// `clap` rejected the arguments; the error is already localized.
    Usage(Box<clap::Error>),
    /// A value failed the shared check for its key.
    Value {
        /// The flag, environment variable, or configuration key that held it.
        key: String,
        /// The offending text.
        value: String,
        /// The catalogue message explaining the rejection.
        message: MessageId,
        /// Where the value came from.
        source: ValueSource,
    },
    /// No source supplied a schema.
    MissingSchema,
    /// A configuration file could not be read or parsed.
    Config {
        /// The file's path, as the user named it.
        path: String,
        /// The catalogue message explaining the failure.
        message: MessageId,
        /// Extra detail for messages that interpolate one, such as the parse
        /// error text.
        detail: Option<String>,
    },
    /// A configuration file defined a key the schema does not accept.
    ConfigUnknownKey {
        /// The file's path.
        path: String,
        /// The offending key.
        key: String,
    },
    /// An environment variable carries the configuration prefix but an
    /// unrecognised suffix.
    EnvUnknownVariable {
        /// The variable's name.
        variable: String,
    },
    /// An environment variable in the configuration namespace is not UTF-8.
    EnvNonUtf8 {
        /// The variable's name.
        variable: String,
    },
}

impl InvocationError {
    /// Wraps a localized `clap` error.
    pub(crate) fn usage(error: clap::Error) -> Self {
        Self::Usage(Box::new(error))
    }

    /// Reports that no source supplied a schema.
    pub(crate) const fn missing_schema() -> Self {
        Self::MissingSchema
    }

    /// Returns the catalogue message this error renders.
    ///
    /// A usage error returns `None`, because `clap` has already produced its
    /// localized text; rendering that text is the caller's job, not a second
    /// catalogue lookup.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::cli::error::InvocationError;
    /// use mdast_check::cli::l10n::MessageId;
    ///
    /// assert_eq!(
    ///     InvocationError::missing_schema().message(),
    ///     Some(MessageId::MissingSchema),
    /// );
    /// ```
    pub(crate) const fn message(&self) -> Option<MessageId> {
        match self {
            Self::Usage(_) => None,
            Self::Value { message, .. } | Self::Config { message, .. } => Some(*message),
            Self::MissingSchema => Some(MessageId::MissingSchema),
            Self::ConfigUnknownKey { .. } => Some(MessageId::ConfigFileUnknownKey),
            Self::EnvUnknownVariable { .. } => Some(MessageId::EnvUnknownVariable),
            Self::EnvNonUtf8 { .. } => Some(MessageId::EnvNonUtf8),
        }
    }

    /// Returns the values the message interpolates, in a stable order.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::cli::error::InvocationError;
    ///
    /// let error = InvocationError::EnvNonUtf8 {
    ///     variable: "MDAST_CHECK_CMDS_VALIDATE_SCHEMA".to_owned(),
    /// };
    /// assert_eq!(
    ///     error.arguments(),
    ///     vec![("variable".to_owned(), "MDAST_CHECK_CMDS_VALIDATE_SCHEMA".to_owned())],
    /// );
    /// ```
    pub(crate) fn arguments(&self) -> Vec<(String, String)> {
        match self {
            Self::Usage(_) | Self::MissingSchema => Vec::new(),
            Self::Value { key, value, .. } => {
                vec![
                    ("key".to_owned(), key.clone()),
                    ("value".to_owned(), value.clone()),
                ]
            }
            Self::Config { path, detail, .. } => detail.as_ref().map_or_else(
                || vec![("path".to_owned(), path.clone())],
                |detail| {
                    vec![
                        ("path".to_owned(), path.clone()),
                        ("detail".to_owned(), detail.clone()),
                    ]
                },
            ),
            Self::ConfigUnknownKey { path, key } => vec![
                ("path".to_owned(), path.clone()),
                ("key".to_owned(), key.clone()),
            ],
            Self::EnvUnknownVariable { variable } | Self::EnvNonUtf8 { variable } => {
                vec![("variable".to_owned(), variable.clone())]
            }
        }
    }

    /// Returns the wrapped `clap` error, when this is a usage error.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::cli::error::InvocationError;
    ///
    /// assert!(InvocationError::missing_schema().usage_error().is_none());
    /// ```
    pub(crate) fn usage_error(&self) -> Option<&clap::Error> {
        match self {
            Self::Usage(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    //! Rendering-metadata tests for invocation errors.

    use super::{InvocationError, ValueSource};
    use crate::cli::l10n::MessageId;

    /// A value error names its key, value, and message.
    #[test]
    fn value_error_carries_key_value_and_message() {
        let error = InvocationError::Value {
            key: "--format".to_owned(),
            value: "xml".to_owned(),
            message: MessageId::ValueInvalidFormat,
            source: ValueSource::CommandLine,
        };
        assert_eq!(error.message(), Some(MessageId::ValueInvalidFormat));
        assert_eq!(
            error.arguments(),
            vec![
                ("key".to_owned(), "--format".to_owned()),
                ("value".to_owned(), "xml".to_owned()),
            ],
            "a value error interpolates its key and value"
        );
    }

    /// A configuration error omits the detail when it has none.
    #[test]
    fn config_error_arguments_depend_on_detail() {
        let without = InvocationError::Config {
            path: "c.toml".to_owned(),
            message: MessageId::ConfigFileMissing,
            detail: None,
        };
        assert_eq!(
            without.arguments(),
            vec![("path".to_owned(), "c.toml".to_owned())],
            "a detail-free message interpolates only the path"
        );

        let with = InvocationError::Config {
            path: "c.toml".to_owned(),
            message: MessageId::ConfigFileMalformed,
            detail: Some("expected `=`".to_owned()),
        };
        assert_eq!(
            with.arguments(),
            vec![
                ("path".to_owned(), "c.toml".to_owned()),
                ("detail".to_owned(), "expected `=`".to_owned()),
            ],
            "a detailed message interpolates the detail"
        );
    }
}
