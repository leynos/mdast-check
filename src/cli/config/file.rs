//! Configuration files named by `--config`, including their `extends` chains.
//!
//! `ortho_config`'s subcommand loaders discover files from ambient directories
//! and offer no input for an explicit path, so this module loads the chain
//! itself with `load_config_file_as_chain` and pushes one layer per file. That
//! keeps file selection explicit and process-free.
//!
//! Each file is checked before its layer is pushed:
//!
//! - the root table may hold only `cmds`;
//! - `cmds` may hold only `validate`;
//! - `validate` may hold only the six configuration keys, each optional;
//! - every present value passes the shared checks.
//!
//! A relative `schema` from a file is resolved against that file's canonical
//! directory, because a path in a file is meant to sit beside the file that
//! names it. Values from the environment or the command line stay relative to
//! the working directory instead. Checking happens before rebasing, so an empty
//! value or the reserved `-` is rejected by the same rule as every other
//! source.
//!
//! # Examples
//!
//! ```ignore
//! use mdast_check::cli::config::file::rebase_schema;
//! use ortho_config::serde_json::json;
//!
//! let value = json!({ "schema": "s.json" });
//! let rebased = rebase_schema(value, camino::Utf8Path::new("/conf"));
//! assert_eq!(rebased["schema"], "/conf/s.json");
//! ```

use camino::{Utf8Path, Utf8PathBuf};
use ortho_config::serde_json::{Map, Value};
use ortho_config::{EnvSource, load_config_file_as_chain};
use serde::Deserialize;

use crate::cli::error::InvocationError;
use crate::cli::l10n::MessageId;

/// One checked configuration-file layer, ready to push.
pub(crate) struct FileLayer {
    /// The `cmds.validate` table with absent keys omitted and `schema` rebased.
    pub(crate) value: Value,
    /// The file the layer came from.
    pub(crate) path: Utf8PathBuf,
}

/// Loads and checks every layer for an explicit `--config` path.
///
/// A relative path is resolved against `env`'s working directory. When no path
/// was given, no file is read at all.
///
/// # Errors
///
/// Returns an invocation error naming the file for a missing file, a directory,
/// a parse failure, an `extends` cycle, an unknown key, or a bad value.
pub(crate) fn layers(
    config: Option<&str>,
    env: &dyn EnvSource,
) -> Result<Vec<FileLayer>, InvocationError> {
    let Some(config_path) = config else {
        return Ok(Vec::new());
    };
    let path = absolute_config_path(config_path, env)?;
    let chain =
        load_config_file_as_chain(path.as_std_path()).map_err(|error| InvocationError::Config {
            path: config_path.to_owned(),
            message: file_error_message(&error),
            detail: Some(error.to_string()),
        })?;
    let Some(loaded_chain) = chain else {
        return Err(InvocationError::Config {
            path: config_path.to_owned(),
            message: MessageId::ConfigFileMissing,
            detail: None,
        });
    };
    loaded_chain
        .values
        .into_iter()
        .map(|(value, file_path)| check_file(value, file_path))
        .collect()
}

/// Resolves a relative `--config` against the injected working directory.
fn absolute_config_path(config: &str, env: &dyn EnvSource) -> Result<Utf8PathBuf, InvocationError> {
    let path = Utf8Path::new(config);
    if path.is_absolute() {
        return Ok(path.to_owned());
    }
    let current = env.current_dir().map_err(|error| InvocationError::Config {
        path: config.to_owned(),
        message: MessageId::ConfigFileMissing,
        detail: Some(error.to_string()),
    })?;
    Utf8PathBuf::from_path_buf(current)
        .map(|dir| dir.join(path))
        .map_err(|_| InvocationError::EnvNonUtf8 {
            variable: String::from("(working directory)"),
        })
}

/// Chooses the catalogue message for a file-loading error.
fn file_error_message(error: &ortho_config::OrthoError) -> MessageId {
    match error {
        ortho_config::OrthoError::CyclicExtends { .. } => MessageId::ConfigExtendsCycle,
        ortho_config::OrthoError::File { source, .. } if is_not_found(source.as_ref()) => {
            MessageId::ConfigFileMissing
        }
        ortho_config::OrthoError::File { source, .. } if is_not_regular(source.as_ref()) => {
            MessageId::ConfigFileNotRegular
        }
        _ => MessageId::ConfigFileMalformed,
    }
}

/// Reports whether an error is a "file not found" I/O failure.
fn is_not_found(error: &(dyn std::error::Error + Send + Sync + 'static)) -> bool {
    error
        .downcast_ref::<std::io::Error>()
        .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound)
}

/// Reports whether an error is the loader's "not a regular file" rejection.
fn is_not_regular(error: &(dyn std::error::Error + Send + Sync + 'static)) -> bool {
    error.downcast_ref::<std::io::Error>().is_some_and(|io| {
        io.kind() == std::io::ErrorKind::InvalidInput
            && io.to_string().contains("not a regular file")
    })
}

/// Checks one file's value and reduces it to its `cmds.validate` table.
pub(super) fn check_file(value: Value, path: Utf8PathBuf) -> Result<FileLayer, InvocationError> {
    let root: StrictRoot = ortho_config::serde_json::from_value(value)
        .map_err(|error| file_parse_error(&path, &error))?;
    let table = root
        .cmds
        .and_then(|cmds| cmds.validate)
        .map_or_else(Map::new, StrictValidate::into_value);
    let checked = check_values(table, &path)?;
    let canonical = canonical_dir(&path);
    Ok(FileLayer {
        value: Value::Object(rebase_schema(checked, &canonical)),
        path,
    })
}

/// Maps a `serde` rejection to an unknown-key or malformed-file error.
fn file_parse_error(path: &Utf8Path, error: &ortho_config::serde_json::Error) -> InvocationError {
    if let Some(key) = unknown_field(error) {
        return InvocationError::ConfigUnknownKey {
            path: path.to_string(),
            key,
        };
    }
    InvocationError::Config {
        path: path.to_string(),
        message: MessageId::ConfigFileMalformed,
        detail: Some(error.to_string()),
    }
}

/// Returns the unknown-field name when `serde` rejected an unknown key.
fn unknown_field(error: &ortho_config::serde_json::Error) -> Option<String> {
    let text = error.to_string();
    let (_, rest) = text.split_once("unknown field `")?;
    let (key, _) = rest.split_once('`')?;
    Some(key.to_owned())
}

/// Returns the canonical directory of a file, or the file's own directory.
fn canonical_dir(path: &Utf8Path) -> Utf8PathBuf {
    path.canonicalize_utf8()
        .ok()
        .and_then(|canonical| canonical.parent().map(Utf8Path::to_owned))
        .or_else(|| path.parent().map(Utf8Path::to_owned))
        .unwrap_or_default()
}

/// Rebases a relative `schema` value against `dir`.
///
/// Absolute values and an absent `schema` are returned unchanged.
///
/// # Examples
///
/// ```ignore
/// use mdast_check::cli::config::file::rebase_schema;
/// use ortho_config::serde_json::json;
///
/// let absolute = json!({ "schema": "/etc/s.json" });
/// assert_eq!(rebase_schema(absolute.clone(), camino::Utf8Path::new("/conf")), absolute);
/// ```
#[must_use]
pub(crate) fn rebase_schema(mut value: Map<String, Value>, dir: &Utf8Path) -> Map<String, Value> {
    if let Some(Value::String(schema)) = value.get_mut("schema")
        && !schema.is_empty()
        && !Utf8Path::new(schema).is_absolute()
    {
        *schema = dir.join(&*schema).into_string();
    }
    value
}

/// Applies the shared value checks to a file's table.
///
/// Each key is checked by the same function the command line and the
/// environment use, so a spelling accepted in one source is accepted in all.
fn check_values(
    table: Map<String, Value>,
    path: &Utf8Path,
) -> Result<Map<String, Value>, InvocationError> {
    let parsed: StrictValidate = ortho_config::serde_json::from_value(Value::Object(table))
        .map_err(|error| InvocationError::Config {
            path: path.to_string(),
            message: MessageId::ConfigFileMalformed,
            detail: Some(error.to_string()),
        })?;
    let mut checked = Map::new();
    check_schema(&parsed, path, &mut checked)?;
    check_schema_format(&parsed, path, &mut checked)?;
    check_format(&parsed, path, &mut checked)?;
    check_max_errors(&parsed, path, &mut checked)?;
    if let Some(fail_fast) = parsed.fail_fast {
        checked.insert("fail_fast".to_owned(), Value::Bool(fail_fast));
    }
    if let Some(quiet) = parsed.quiet {
        checked.insert("quiet".to_owned(), Value::Bool(quiet));
    }
    Ok(checked)
}

/// Checks and inserts `schema`.
fn check_schema(
    parsed: &StrictValidate,
    path: &Utf8Path,
    checked: &mut Map<String, Value>,
) -> Result<(), InvocationError> {
    let Some(schema) = parsed.schema.as_deref() else {
        return Ok(());
    };
    match crate::cli::values::check_schema(schema) {
        crate::cli::values::ParsedValue::Ok(value) => {
            checked.insert("schema".to_owned(), Value::String(value.to_owned()));
            Ok(())
        }
        crate::cli::values::ParsedValue::Invalid(message) => {
            Err(value_error(path, "schema", schema, message))
        }
    }
}

/// Checks and inserts `schema_format`.
fn check_schema_format(
    parsed: &StrictValidate,
    path: &Utf8Path,
    checked: &mut Map<String, Value>,
) -> Result<(), InvocationError> {
    let Some(format) = parsed.schema_format.as_deref() else {
        return Ok(());
    };
    match crate::cli::values::check_schema_format(format) {
        crate::cli::values::ParsedValue::Ok(parsed_format) => {
            checked.insert(
                "schema_format".to_owned(),
                Value::String(parsed_format.as_str().to_owned()),
            );
            Ok(())
        }
        crate::cli::values::ParsedValue::Invalid(message) => {
            Err(value_error(path, "schema_format", format, message))
        }
    }
}

/// Checks and inserts `format`.
fn check_format(
    parsed: &StrictValidate,
    path: &Utf8Path,
    checked: &mut Map<String, Value>,
) -> Result<(), InvocationError> {
    let Some(format) = parsed.format.as_deref() else {
        return Ok(());
    };
    match crate::cli::values::check_format(format) {
        crate::cli::values::ParsedValue::Ok(parsed_format) => {
            checked.insert(
                "format".to_owned(),
                Value::String(parsed_format.as_str().to_owned()),
            );
            Ok(())
        }
        crate::cli::values::ParsedValue::Invalid(message) => {
            Err(value_error(path, "format", format, message))
        }
    }
}

/// Checks and inserts `max_errors`, requiring a positive integer.
fn check_max_errors(
    parsed: &StrictValidate,
    path: &Utf8Path,
    checked: &mut Map<String, Value>,
) -> Result<(), InvocationError> {
    let Some(max_errors) = parsed.max_errors else {
        return Ok(());
    };
    std::num::NonZeroUsize::new(max_errors).map_or_else(
        || {
            Err(value_error(
                path,
                "max_errors",
                &max_errors.to_string(),
                MessageId::ValueNotPositive,
            ))
        },
        |count| {
            checked.insert("max_errors".to_owned(), Value::from(count.get()));
            Ok(())
        },
    )
}

/// Reports a file value that failed its check.
fn value_error(path: &Utf8Path, key: &str, value: &str, message: MessageId) -> InvocationError {
    InvocationError::Value {
        key: format!("{path}: {key}"),
        value: value.to_owned(),
        message,
    }
}

/// The strict root table: only `cmds` is accepted.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictRoot {
    /// The subcommand table.
    #[serde(default)]
    cmds: Option<StrictCmds>,
}

/// The strict `cmds` table: only `validate` is accepted.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictCmds {
    /// The `validate` subcommand table.
    #[serde(default)]
    validate: Option<StrictValidate>,
}

/// The strict `[cmds.validate]` table.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictValidate {
    /// Schema path.
    #[serde(default)]
    schema: Option<String>,
    /// Schema format.
    #[serde(default)]
    schema_format: Option<String>,
    /// Output format.
    #[serde(default)]
    format: Option<String>,
    /// Fail-fast flag.
    #[serde(default)]
    fail_fast: Option<bool>,
    /// Error cap.
    #[serde(default)]
    max_errors: Option<usize>,
    /// Quiet flag.
    #[serde(default)]
    quiet: Option<bool>,
}

impl StrictValidate {
    /// Reduces the table to a map containing only the keys that were present.
    fn into_value(self) -> Map<String, Value> {
        let mut table = Map::new();
        if let Some(schema) = self.schema {
            table.insert("schema".to_owned(), Value::String(schema));
        }
        if let Some(schema_format) = self.schema_format {
            table.insert("schema_format".to_owned(), Value::String(schema_format));
        }
        if let Some(format) = self.format {
            table.insert("format".to_owned(), Value::String(format));
        }
        if let Some(fail_fast) = self.fail_fast {
            table.insert("fail_fast".to_owned(), Value::Bool(fail_fast));
        }
        if let Some(max_errors) = self.max_errors {
            table.insert("max_errors".to_owned(), Value::from(max_errors));
        }
        if let Some(quiet) = self.quiet {
            table.insert("quiet".to_owned(), Value::Bool(quiet));
        }
        table
    }
}
