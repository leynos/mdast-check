//! Invocation errors: anything wrong with the command line or configuration.
//!
//! Every variant renders from the message catalogue. An invocation error never
//! carries handwritten English, because the text a user sees must match the
//! language their locale selected. The variant only records which message to
//! render and the values to interpolate.
//!
//! A localized `clap` error is kept whole, because `ortho_config` has already
//! translated its first line; [`crate::cli::run`] appends the catalogue's
//! "try help" line in place of `clap`'s English tail.
//!
//! Configuration loader failures retain the original error as the standard
//! error source, while localized rendering continues to use only crate-owned
//! catalogue messages; dependency text never reaches a user diagnostic.
//!
//! # Examples
//!
//! ```ignore
//! use mdast_check::cli::error::InvocationError;
//! use mdast_check::cli::l10n::MessageId;
//!
//! let error = InvocationError::missing_schema();
//! assert_eq!(
//!     error.message(),
//!     Some(MessageId::MissingSchema),
//!     "a missing schema must render the missing-schema message",
//! );
//! assert!(error.arguments().is_empty(), "a missing schema takes no arguments");
//! ```

use std::sync::Arc;

use crate::cli::l10n::MessageId;

/// A retained underlying error that explains an invocation failure.
pub(crate) type ErrorSource = Arc<dyn std::error::Error + Send + Sync + 'static>;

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
    },
    /// No document was given on the command line.
    MissingDocument,
    /// No source supplied a schema.
    MissingSchema,
    /// A configuration operation failed with a message that needs at most the
    /// file path and an `extends` cycle chain.
    Config {
        /// The file's path, as the user named it or as the loader resolved it.
        path: String,
        /// The catalogue message explaining the failure.
        message: MessageId,
        /// The cycle chain when `message` is [`MessageId::ConfigExtendsCycle`].
        chain: Option<String>,
        /// The original configuration loader error, when there was one.
        source: Option<ErrorSource>,
    },
    /// A configuration file supplied a value of the wrong TOML type.
    ConfigValue {
        /// The file's path.
        path: String,
        /// The key whose value has the wrong type.
        key: String,
        /// The catalogue message naming the expected type.
        message: MessageId,
        /// The original configuration loader error, when there was one.
        source: Option<ErrorSource>,
    },
    /// A configuration file defined a key the schema does not accept.
    ConfigUnknownKey {
        /// The file's path.
        path: String,
        /// The offending key.
        key: String,
    },
    /// Configuration layers could not be combined.
    ConfigMergeFailed,
    /// An environment variable carries the configuration prefix but an
    /// unrecognized suffix.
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
    #[must_use]
    pub(crate) fn usage(error: clap::Error) -> Self {
        Self::Usage(Box::new(error))
    }

    /// Reports that no document was given on the command line.
    #[must_use]
    pub(crate) const fn missing_document() -> Self {
        Self::MissingDocument
    }

    /// Reports that no source supplied a schema.
    #[must_use]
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
    /// ```ignore
    /// use mdast_check::cli::error::InvocationError;
    /// use mdast_check::cli::l10n::MessageId;
    ///
    /// assert_eq!(
    ///     InvocationError::missing_schema().message(),
    ///     Some(MessageId::MissingSchema),
    ///     "a missing schema must render the missing-schema message",
    /// );
    /// ```
    #[must_use]
    pub(crate) const fn message(&self) -> Option<MessageId> {
        match self {
            Self::Usage(_) => None,
            Self::Value { message, .. }
            | Self::Config { message, .. }
            | Self::ConfigValue { message, .. } => Some(*message),
            Self::MissingDocument => Some(MessageId::MissingDocument),
            Self::MissingSchema => Some(MessageId::MissingSchema),
            Self::ConfigUnknownKey { .. } => Some(MessageId::ConfigFileUnknownKey),
            Self::ConfigMergeFailed => Some(MessageId::ConfigMergeFailed),
            Self::EnvUnknownVariable { .. } => Some(MessageId::EnvUnknownVariable),
            Self::EnvNonUtf8 { .. } => Some(MessageId::EnvNonUtf8),
        }
    }

    /// Returns the values the message interpolates, in a stable order.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// use mdast_check::cli::error::InvocationError;
    ///
    /// let error = InvocationError::EnvNonUtf8 {
    ///     variable: "MDAST_CHECK_CMDS_VALIDATE_SCHEMA".to_owned(),
    /// };
    /// assert_eq!(
    ///     error.arguments(),
    ///     vec![("variable", "MDAST_CHECK_CMDS_VALIDATE_SCHEMA".to_owned())],
    ///     "a non-UTF-8 environment error must interpolate its variable name",
    /// );
    /// ```
    #[must_use]
    pub(crate) fn arguments(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::Usage(_)
            | Self::MissingDocument
            | Self::MissingSchema
            | Self::ConfigMergeFailed => Vec::new(),
            Self::Value { key, value, .. } => {
                vec![("key", key.clone()), ("value", value.clone())]
            }
            Self::Config { path, chain, .. } => chain.as_ref().map_or_else(
                || vec![("path", path.clone())],
                |cycle| vec![("path", path.clone()), ("chain", cycle.clone())],
            ),
            Self::ConfigValue { path, key, .. } | Self::ConfigUnknownKey { path, key } => {
                vec![("path", path.clone()), ("key", key.clone())]
            }
            Self::EnvUnknownVariable { variable } | Self::EnvNonUtf8 { variable } => {
                vec![("variable", variable.clone())]
            }
        }
    }

    /// Returns the wrapped `clap` error, when this is a usage error.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// use mdast_check::cli::error::InvocationError;
    ///
    /// assert!(
    ///     InvocationError::missing_schema().usage_error().is_none(),
    ///     "a missing schema is not a usage error",
    /// );
    /// ```
    #[must_use]
    pub(crate) fn usage_error(&self) -> Option<&clap::Error> {
        match self {
            Self::Usage(error) => Some(error),
            _ => None,
        }
    }

    /// Retains an underlying error as this error's source.
    ///
    /// The source is available through [`std::error::Error::source`] but is
    /// never included in localized output.
    pub(crate) fn with_source(mut self, source: ErrorSource) -> Self {
        match &mut self {
            Self::Config { source: slot, .. } | Self::ConfigValue { source: slot, .. } => {
                *slot = Some(source);
            }
            _ => {}
        }
        self
    }
}

impl std::fmt::Display for InvocationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.message().map_or("usage error", MessageId::as_str))
    }
}

impl std::error::Error for InvocationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Config { source, .. } | Self::ConfigValue { source, .. } => source
                .as_deref()
                .map(|error| error as &(dyn std::error::Error + 'static)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    //! Rendering-metadata tests for invocation errors.

    use super::InvocationError;
    use crate::cli::l10n::MessageId;

    /// A value error names its key, value, and message.
    #[test]
    fn value_error_carries_key_value_and_message() {
        let error = InvocationError::Value {
            key: "--format".to_owned(),
            value: "xml".to_owned(),
            message: MessageId::ValueInvalidFormat,
        };
        assert_eq!(
            error.message(),
            Some(MessageId::ValueInvalidFormat),
            "the value error must carry its format message"
        );
        assert_eq!(
            error.arguments(),
            vec![("key", "--format".to_owned()), ("value", "xml".to_owned()),],
            "a value error interpolates its key and value"
        );
    }

    /// An extends-cycle error supplies the cycle as the `chain` argument.
    #[test]
    fn extends_cycle_arguments_name_the_chain() {
        let error = InvocationError::Config {
            path: "a.toml".to_owned(),
            message: MessageId::ConfigExtendsCycle,
            chain: Some("a.toml -> b.toml -> a.toml".to_owned()),
            source: None,
        };
        assert_eq!(
            error.arguments(),
            vec![
                ("path", "a.toml".to_owned()),
                ("chain", "a.toml -> b.toml -> a.toml".to_owned()),
            ],
            "an extends-cycle error must interpolate its chain"
        );
    }

    /// A configuration error interpolates only the path when it has no chain.
    #[test]
    fn config_error_without_chain_interpolates_only_path() {
        let error = InvocationError::Config {
            path: "c.toml".to_owned(),
            message: MessageId::ConfigFileMissing,
            chain: None,
            source: None,
        };
        assert_eq!(
            error.arguments(),
            vec![("path", "c.toml".to_owned())],
            "a chain-free message interpolates only the path"
        );
    }

    /// A wrong-type error names the file and the offending key.
    #[test]
    fn config_value_arguments_name_path_and_key() {
        let error = InvocationError::ConfigValue {
            path: "c.toml".to_owned(),
            key: "fail_fast".to_owned(),
            message: MessageId::ConfigExpectedBoolean,
            source: None,
        };
        assert_eq!(
            error.message(),
            Some(MessageId::ConfigExpectedBoolean),
            "the wrong-type error must carry its expected-boolean message"
        );
        assert_eq!(
            error.arguments(),
            vec![
                ("path", "c.toml".to_owned()),
                ("key", "fail_fast".to_owned()),
            ],
            "a wrong-type error must interpolate its path and key"
        );
    }
}
