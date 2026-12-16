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
//! assert_eq!(defaults["format"], "human");
//! ```

pub(crate) mod env;
pub(crate) mod file;

#[cfg(test)]
mod tests_fixtures;
#[cfg(test)]
mod tests_precedence;

use camino::Utf8PathBuf;
use ortho_config::declarative::MergeComposer;
use ortho_config::{EnvSource, OrthoConfig, ScanEnvSource};
use serde::{Deserialize, Serialize};

use crate::app::settings::{
    DocumentSource, OutputFormat, ReportOptions, SchemaFormat, ValidationInput,
};
use crate::cli::args::ValidateArgs;
use crate::cli::error::{InvocationError, ValueSource};
use crate::cli::l10n::MessageId;
use crate::cli::values::{
    ParsedValue, check_boolean, check_format, check_schema, check_schema_format,
};

/// The configuration keys, in the order this module checks them.
pub(crate) const KEYS: [&str; 6] = [
    "schema",
    "schema_format",
    "format",
    "fail_fast",
    "max_errors",
    "quiet",
];

/// The configuration struct `ortho_config` merges into.
///
/// `document` and `config` are skipped: neither is a configuration key.
/// `document` is command-line only, and `config` selects the file layers rather
/// than holding a value.
#[derive(Debug, Default, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "MDAST_CHECK_")]
pub(crate) struct ValidateConfig {
    /// The document argument, carried only so the derive has the field.
    #[serde(skip)]
    pub(crate) document: Option<String>,
    /// The configuration-file selector, never a configuration value.
    #[serde(skip)]
    pub(crate) config: Option<String>,
    /// Schema document path.
    pub(crate) schema: Option<String>,
    /// Explicit schema format.
    pub(crate) schema_format: Option<String>,
    /// Diagnostic output format.
    pub(crate) format: Option<String>,
    /// Stop after the first renderable failure.
    pub(crate) fail_fast: Option<bool>,
    /// Cap on reported validation failures.
    pub(crate) max_errors: Option<usize>,
    /// Suppress success output.
    pub(crate) quiet: Option<bool>,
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
/// assert_eq!(defaults["fail_fast"], false);
/// assert_eq!(defaults["quiet"], false);
/// assert_eq!(defaults["format"], "human");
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
    let mut composer = MergeComposer::new();
    composer.push_defaults(defaults_layer());

    for layer in file::layers(args.config.as_deref(), sources.env)? {
        composer.push_file(layer.value, Some(layer.path));
    }

    composer.push_environment(env::layer(sources.scan)?);
    composer.push_cli(cli_layer(args)?);

    let merged = ValidateConfig::merge_from_layers(composer.layers()).map_err(|error| {
        InvocationError::Config {
            path: String::from("(merged configuration)"),
            message: MessageId::ConfigFileMalformed,
            detail: Some(error.to_string()),
        }
    })?;
    Resolved::from_merged(merged, args.document.as_deref())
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
        max_errors: args.max_errors,
        quiet: check_string("--quiet", args.quiet.as_deref(), check_boolean)?,
    };
    ortho_config::sanitize_value(&layer).map_err(|error| InvocationError::Config {
        path: String::from("(command line)"),
        message: MessageId::ConfigFileMalformed,
        detail: Some(error.to_string()),
    })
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

/// Checks an optional string flag, returning `None` when it was absent.
fn check_string<T>(
    key: &'static str,
    value: Option<&str>,
    check: impl FnOnce(&str) -> ParsedValue<T>,
) -> Result<Option<T>, InvocationError> {
    match value {
        None => Ok(None),
        Some(text) => match check(text) {
            ParsedValue::Ok(parsed) => Ok(Some(parsed)),
            ParsedValue::Invalid(message) => Err(InvocationError::Value {
                key: key.to_owned(),
                value: text.to_owned(),
                message,
                source: ValueSource::CommandLine,
            }),
        },
    }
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
        let schema = merged.schema.ok_or_else(InvocationError::missing_schema)?;
        let document = document.ok_or_else(InvocationError::missing_schema)?;
        let input = ValidationInput {
            document: DocumentSource::from_argument(document),
            schema: Utf8PathBuf::from(schema),
            schema_format: merged
                .schema_format
                .as_deref()
                .and_then(SchemaFormat::parse),
            fail_fast: merged.fail_fast.unwrap_or_default(),
        };
        let report = ReportOptions {
            format: merged
                .format
                .as_deref()
                .and_then(OutputFormat::parse)
                .unwrap_or(OutputFormat::Human),
            max_errors: merged.max_errors.and_then(std::num::NonZeroUsize::new),
            quiet: merged.quiet.unwrap_or_default(),
        };
        Ok(Self { input, report })
    }
}
