//! Layered configuration: defaults, file, environment, then command line.
//!
//! Each layer is built and checked on its own before it is pushed, because
//! `ortho_config`'s merge reports a type error only after merging and cannot
//! say which source held the bad value. Checking per layer means every
//! rejection names the file or variable it came from.
//!
//! Precedence, later winning:
//!
//! 1. built-in defaults;
//! 2. the `--config` file and each file it `extends`, root ancestor first;
//! 3. `MDAST_CHECK_CMDS_VALIDATE_*` environment variables;
//! 4. the command line.
//!
//! Implicit configuration discovery is deliberately absent: a file is read only
//! when `--config` names it. `.mdast-check.toml` is reserved for the discovery
//! that a later roadmap item adds.
//!
//! `--document` is command-line only and never a configuration key, so it is
//! read from the arguments rather than from the merged value.
//!
//! # Examples
//!
//! ```ignore
//! use mdast_check::cli::config::defaults_layer;
//!
//! let defaults = defaults_layer();
//! assert_eq!(
//!     defaults["format"],
//!     "human",
//!     "the default format must be human",
//! );
//! ```

#[cfg(test)]
macro_rules! ensure {
    ($condition:expr, $($arg:tt)+) => {
        if !$condition {
            return Err(format!($($arg)+).into());
        }
    };
}

#[cfg(test)]
macro_rules! ensure_eq {
    ($actual:expr, $expected:expr, $($arg:tt)+) => {
        match (&$actual, &$expected) {
            (__ensure_left, __ensure_right) if __ensure_left != __ensure_right => {
                return Err(format!(
                    "{}: expected {:?}, got {:?}",
                    format!($($arg)+),
                    __ensure_right,
                    __ensure_left
                )
                .into());
            }
            _ => {}
        }
    };
}

/// A test-setup or assertion failure returned through `Result`.
#[cfg(test)]
pub(crate) type TestError = Box<dyn std::error::Error>;

/// A test result carrying a [`TestError`].
#[cfg(test)]
pub(crate) type TestResult<T = ()> = Result<T, TestError>;

pub(crate) mod env;
pub(crate) mod file;
mod file_error;

#[cfg(test)]
mod tests_files;
#[cfg(test)]
mod tests_fixtures;
#[cfg(test)]
mod tests_precedence;
#[cfg(test)]
mod tests_precedence_array;
#[cfg(test)]
mod tests_source;
#[cfg(test)]
mod tests_values;

use camino::Utf8PathBuf;
use ortho_config::declarative::MergeComposer;
use ortho_config::{EnvSource, OrthoConfig, ScanEnvSource};
use serde::{Deserialize, Serialize};

use crate::app::settings::{
    DocumentSource, OutputFormat, ReportOptions, SchemaFormat, ValidationInput,
};
use crate::cli::args::ValidateArgs;
use crate::cli::error::InvocationError;
use crate::cli::values::{
    ParsedValue, check_boolean, check_format, check_non_empty, check_positive, check_schema,
    check_schema_format,
};

#[cfg(test)]
pub(crate) use self::file::LoadedChain;
pub(crate) use self::file::{ConfigFileSource, FILE_SYSTEM};
#[cfg(test)]
pub(crate) use self::file_error::ConfigFileSourceError;

/// A configuration key, with its spellings across the three sources.
///
/// Test-only: it drives the presence and precedence enumerations.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConfigKey {
    /// `schema`.
    Schema,
    /// `schema_format`.
    SchemaFormat,
    /// `format`.
    Format,
    /// `fail_fast`.
    FailFast,
    /// `max_errors`.
    MaxErrors,
    /// `quiet`.
    Quiet,
}

#[cfg(test)]
impl ConfigKey {
    /// Every key, in the order the module checks them.
    pub(crate) const ALL: [Self; 6] = [
        Self::Schema,
        Self::SchemaFormat,
        Self::Format,
        Self::FailFast,
        Self::MaxErrors,
        Self::Quiet,
    ];

    /// The configuration file and environment key name.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Schema => "schema",
            Self::SchemaFormat => "schema_format",
            Self::Format => "format",
            Self::FailFast => "fail_fast",
            Self::MaxErrors => "max_errors",
            Self::Quiet => "quiet",
        }
    }

    /// The command-line flag spelling.
    pub(crate) fn flag(self) -> String {
        format!("--{}", self.name().replace('_', "-"))
    }

    /// The environment variable name for this key.
    pub(crate) fn env_name(self) -> String {
        format!("MDAST_CHECK_CMDS_VALIDATE_{}", self.name().to_uppercase())
    }
}

/// The configuration struct `ortho_config` merges into.
///
/// Every field is typed, so deserializing the merged layer validates the
/// combined value once. The defaults layer supplies the non-optional fields;
/// a missing one is a merge error rather than a silent fallback. Fields skip
/// the derive's generated CLI parser because `cli::args::ValidateArgs` owns
/// command-line parsing and the typed enums stay free of `clap` traits.
///
/// Neither `--document` nor `--config` is a configuration key: `document` is
/// command-line only, and `config` selects the file layers rather than holding
/// a value, so neither appears here.
#[derive(Debug, Default, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "MDAST_CHECK_")]
pub(crate) struct ValidateConfig {
    /// Schema document path.
    #[ortho_config(skip_cli)]
    pub(crate) schema: Option<String>,
    /// Explicit schema format.
    #[ortho_config(skip_cli)]
    pub(crate) schema_format: Option<SchemaFormat>,
    /// Diagnostic output format.
    #[ortho_config(skip_cli)]
    pub(crate) format: OutputFormat,
    /// Stop after the first renderable failure.
    #[ortho_config(skip_cli)]
    pub(crate) fail_fast: bool,
    /// Cap on reported validation failures.
    #[ortho_config(skip_cli)]
    pub(crate) max_errors: Option<std::num::NonZeroUsize>,
    /// Suppress output.
    #[ortho_config(skip_cli)]
    pub(crate) quiet: bool,
}

/// The built-in default layer.
///
/// `format = human`, `fail_fast = false`, and `quiet = false`; `schema`,
/// `schema_format`, and `max_errors` have no default, because their absence is
/// meaningful.
///
/// # Examples
///
/// ```ignore
/// use mdast_check::cli::config::defaults_layer;
///
/// let defaults = defaults_layer();
/// assert_eq!(defaults["fail_fast"], false, "fail_fast must default to false");
/// assert_eq!(defaults["quiet"], false, "quiet must default to false");
/// assert_eq!(defaults["format"], "human", "format must default to human");
/// ```
#[must_use]
pub(crate) fn defaults_layer() -> ortho_config::serde_json::Value {
    ortho_config::serde_json::json!({
        "format": "human",
        "fail_fast": false,
        "quiet": false,
    })
}

/// The inputs a resolution needs besides the arguments themselves.
pub(crate) struct Sources<'a> {
    /// Named environment lookups, including the working directory.
    pub(crate) env: &'a dyn EnvSource,
    /// The prefix scan for configuration variables.
    pub(crate) scan: &'a dyn ScanEnvSource,
    /// The configuration-file source used to read named file chains.
    pub(crate) files: &'a dyn ConfigFileSource,
}

/// Resolves and checks every layer, then merges them.
///
/// # Errors
///
/// Returns the first [`InvocationError`] a layer reports: an unreachable file,
/// an unknown key, a value that fails its check, a bad environment variable, or
/// a missing schema.
pub(crate) fn resolve(
    args: &ValidateArgs,
    sources: &Sources<'_>,
) -> Result<Resolved, InvocationError> {
    let file_layers = file::layers(args.config.as_deref(), sources.env, sources.files)?;
    let merged = resolve_layers(args, file_layers, sources)?;
    Resolved::from_merged(merged, args.document.as_deref())
}

/// Merges checked file layers with the environment and command line.
///
/// This function owns the production layer order so tests can exercise the
/// real composition with in-memory file values. [`resolve`] loads the file
/// chain and delegates the merge here.
///
/// # Errors
///
/// Returns the first error from the environment or command-line layer, or a
/// merge failure if the checked layers cannot be combined.
pub(crate) fn resolve_layers(
    args: &ValidateArgs,
    file_layers: Vec<file::FileLayer>,
    sources: &Sources<'_>,
) -> Result<ValidateConfig, InvocationError> {
    let mut composer = MergeComposer::new();
    composer.push_defaults(defaults_layer());
    for layer in file_layers {
        composer.push_file(layer.value, Some(layer.path));
    }
    composer.push_environment(env::layer(sources.scan)?);
    composer.push_cli(cli_layer(args)?);
    ValidateConfig::merge_from_layers(composer.layers())
        .map_err(|_| InvocationError::ConfigMergeFailed)
}

/// The command-line layer, with absent flags removed.
///
/// `sanitize_value` drops `None`, so a flag that was not supplied contributes
/// nothing to the merge.
fn cli_layer(args: &ValidateArgs) -> Result<ortho_config::serde_json::Value, InvocationError> {
    let layer = CliLayer {
        schema: check_string(
            "--schema",
            args.schema.as_deref(),
            |value| match check_schema(value) {
                ParsedValue::Ok(schema) => ParsedValue::Ok(schema.to_owned()),
                ParsedValue::Invalid(message) => ParsedValue::Invalid(message),
            },
        )?,
        schema_format: check_string(
            "--schema-format",
            args.schema_format.as_deref(),
            check_schema_format,
        )?
        .map(|format| format.as_str().to_owned()),
        format: check_string("--format", args.format.as_deref(), check_format)?
            .map(|format| format.as_str().to_owned()),
        fail_fast: check_string("--fail-fast", args.fail_fast.as_deref(), check_boolean)?,
        max_errors: check_max_errors(args.max_errors)?,
        quiet: check_string("--quiet", args.quiet.as_deref(), check_boolean)?,
    };
    ortho_config::sanitize_value(&layer).map_err(|_| InvocationError::ConfigMergeFailed)
}

/// The command-line layer's shape, with `None` meaning "not supplied".
#[derive(Debug, Serialize)]
struct CliLayer {
    /// Schema document path.
    schema: Option<String>,
    /// Explicit schema format spelling.
    schema_format: Option<String>,
    /// Diagnostic output format spelling.
    format: Option<String>,
    /// Stop after the first renderable failure.
    fail_fast: Option<bool>,
    /// Cap on reported validation failures.
    max_errors: Option<usize>,
    /// Suppress success output.
    quiet: Option<bool>,
}

/// Checks the optional `--max-errors` value, requiring a positive count.
///
/// `clap` already rejects a non-integer; this check exists so `--max-errors 0`
/// is rejected by the same rule every other source uses, rather than silently
/// yielding a cap of zero.
fn check_max_errors(value: Option<usize>) -> Result<Option<usize>, InvocationError> {
    value.map_or(Ok(None), |count| {
        let text = count.to_string();
        match check_positive(&text) {
            ParsedValue::Ok(parsed) => Ok(Some(parsed.get())),
            ParsedValue::Invalid(message) => Err(InvocationError::Value {
                key: String::from("--max-errors"),
                value: text,
                message,
            }),
        }
    })
}

/// Checks an optional string flag, returning `None` when it was absent.
fn check_string<T>(
    key: &'static str,
    value: Option<&str>,
    check: impl FnOnce(&str) -> ParsedValue<T>,
) -> Result<Option<T>, InvocationError> {
    value.map_or(Ok(None), |text| match check(text) {
        ParsedValue::Ok(parsed) => Ok(Some(parsed)),
        ParsedValue::Invalid(message) => Err(InvocationError::Value {
            key: key.to_owned(),
            value: text.to_owned(),
            message,
        }),
    })
}

/// The merged, checked configuration.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Resolved {
    /// The validation input handed to the pipeline.
    pub(crate) input: ValidationInput,
    /// The report options resolved for later rendering.
    pub(crate) report: ReportOptions,
}

impl Resolved {
    /// Builds the resolved view, requiring a schema and a document.
    fn from_merged(
        merged: ValidateConfig,
        document: Option<&str>,
    ) -> Result<Self, InvocationError> {
        let document_arg = document.ok_or_else(InvocationError::missing_document)?;
        let document_path = match check_non_empty(document_arg) {
            ParsedValue::Ok(value) => value,
            ParsedValue::Invalid(message) => {
                return Err(InvocationError::Value {
                    key: String::from("--document"),
                    value: document_arg.to_owned(),
                    message,
                });
            }
        };
        let schema = merged.schema.ok_or_else(InvocationError::missing_schema)?;
        let input = ValidationInput {
            document: DocumentSource::from_argument(document_path),
            schema: Utf8PathBuf::from(schema),
            schema_format: merged.schema_format,
            fail_fast: merged.fail_fast,
        };
        let report = ReportOptions {
            format: merged.format,
            max_errors: merged.max_errors,
            quiet: merged.quiet,
        };
        Ok(Self { input, report })
    }
}
