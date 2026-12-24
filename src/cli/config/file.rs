//! Configuration files named by `--config`, including their `extends` chains.
//!
//! `ortho_config`'s subcommand loaders discover files from ambient directories
//! and offer no input for an explicit path, so this module loads the chain
//! itself with `load_config_file_as_chain` and pushes one layer per file. That
//! keeps file selection explicit and avoids ambient discovery or process state.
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
//! assert_eq!(
//!     rebased["schema"],
//!     "/conf/s.json",
//!     "a relative schema must rebase against the configuration directory",
//! );
//! ```

use camino::{Utf8Path, Utf8PathBuf};
use ortho_config::serde_json::{Map, Value};
use ortho_config::{EnvSource, load_config_file_as_chain};
use serde::Deserialize;

use crate::cli::error::InvocationError;
use crate::cli::l10n::MessageId;
use crate::cli::values::{ParsedValue, check_format, check_schema, check_schema_format};

use super::file_error::{self, ConfigFileSourceError};

/// One checked configuration-file layer, ready to push.
pub(crate) struct FileLayer {
    /// The `cmds.validate` table with absent keys omitted and `schema` rebased.
    pub(crate) value: Value,
    /// The file the layer came from.
    pub(crate) path: Utf8PathBuf,
}

/// One loaded `--config` chain, with each file's canonical path.
pub(crate) struct LoadedChain {
    /// Ancestor-first layer values and each file's canonical path.
    pub(crate) values: Vec<(Value, Utf8PathBuf)>,
}

/// A source of explicit configuration-file chains.
///
/// Production uses [`FileSystemSource`]. Tests inject an in-memory source to
/// prove resolution reads through this seam and performs no writes.
pub(crate) trait ConfigFileSource {
    /// Canonicalizes `path` and loads its `extends` chain.
    ///
    /// # Errors
    ///
    /// Returns a path-resolution or chain-loading failure.
    fn load_chain(&self, path: &Utf8Path) -> Result<Option<LoadedChain>, ConfigFileSourceError>;
}

/// The production source reading explicit configuration files from disk.
pub(crate) struct FileSystemSource;

/// The shared production configuration-file source.
pub(crate) static FILE_SYSTEM: FileSystemSource = FileSystemSource;

impl ConfigFileSource for FileSystemSource {
    fn load_chain(&self, path: &Utf8Path) -> Result<Option<LoadedChain>, ConfigFileSourceError> {
        let canonical_path = path
            .canonicalize_utf8()
            .map_err(ConfigFileSourceError::Resolve)?;
        let chain = load_config_file_as_chain(canonical_path.as_std_path())
            .map_err(ConfigFileSourceError::Load)?;
        Ok(chain.map(|loaded| LoadedChain {
            values: loaded.values,
        }))
    }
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
    files: &dyn ConfigFileSource,
) -> Result<Vec<FileLayer>, InvocationError> {
    let Some(config_path) = config else {
        return Ok(Vec::new());
    };
    let path = absolute_config_path(config_path, env)?;
    let chain = files
        .load_chain(&path)
        .map_err(|error| file_error::source_error(config_path, error))?;
    let Some(loaded) = chain else {
        return Err(InvocationError::Config {
            path: config_path.to_owned(),
            message: MessageId::ConfigFileMissing,
            chain: None,
            source: None,
        });
    };
    loaded
        .values
        .into_iter()
        .map(|(value, file_path)| check_loaded_file(&value, file_path))
        .collect()
}

/// Resolves a relative `--config` against the injected working directory.
fn absolute_config_path(config: &str, env: &dyn EnvSource) -> Result<Utf8PathBuf, InvocationError> {
    let path = Utf8Path::new(config);
    if path.is_absolute() {
        return Ok(path.to_owned());
    }
    let current = env.current_dir().map_err(|_| InvocationError::Config {
        path: config.to_owned(),
        message: MessageId::ConfigPathUnresolved,
        chain: None,
        source: None,
    })?;
    Utf8PathBuf::from_path_buf(current)
        .map(|dir| dir.join(path))
        .map_err(|_| InvocationError::Config {
            path: config.to_owned(),
            message: MessageId::ConfigWorkingDirectoryNonUtf8,
            chain: None,
            source: None,
        })
}

/// Checks one chain layer whose path the source has already canonicalized.
fn check_loaded_file(value: &Value, path: Utf8PathBuf) -> Result<FileLayer, InvocationError> {
    let Some(dir) = path.parent().map(Utf8Path::to_owned) else {
        return Err(unreadable_config(&path));
    };
    check_file_in(value, path, &dir)
}

/// Checks one file's value against `path` and rebases it against `dir`.
///
/// The caller supplies the canonical directory so this seam performs no
/// filesystem I/O; the in-memory precedence tests use it directly.
pub(super) fn check_file_in(
    value: &Value,
    path: Utf8PathBuf,
    dir: &Utf8Path,
) -> Result<FileLayer, InvocationError> {
    let checked = checked_values(value, &path)?;
    Ok(layer_from_checked(checked, path, dir))
}

/// Parses and checks a file value, returning its `cmds.validate` table.
fn checked_values(value: &Value, path: &Utf8Path) -> Result<Map<String, Value>, InvocationError> {
    file_error::validate_file(path, value)?;
    let root: StrictRoot = ortho_config::serde_json::from_value(value.clone())
        .map_err(|_| file_error::malformed(path))?;
    root.cmds
        .and_then(|cmds| cmds.validate)
        .map_or_else(|| Ok(Map::new()), |parsed| check_values(&parsed, path))
}

/// Rebases checked values against `dir` and packages the file layer.
fn layer_from_checked(checked: Map<String, Value>, path: Utf8PathBuf, dir: &Utf8Path) -> FileLayer {
    FileLayer {
        value: Value::Object(rebase_schema(checked, dir)),
        path,
    }
}

/// Reports that a configuration file's path cannot be resolved.
fn unreadable_config(path: &Utf8Path) -> InvocationError {
    InvocationError::Config {
        path: path.to_string(),
        message: MessageId::ConfigFileUnreadable,
        chain: None,
        source: None,
    }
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
/// assert_eq!(
///     rebase_schema(absolute.clone(), camino::Utf8Path::new("/conf")),
///     absolute,
///     "an absolute schema must stay unchanged",
/// );
/// ```
#[must_use]
pub(crate) fn rebase_schema(mut value: Map<String, Value>, dir: &Utf8Path) -> Map<String, Value> {
    if let Some(Value::String(schema)) = value.get_mut("schema")
        && needs_rebase(schema)
    {
        *schema = dir.join(&*schema).into_string();
    }
    value
}

/// Returns whether a schema path is non-empty and relative.
fn needs_rebase(schema: &str) -> bool {
    !schema.is_empty() && !Utf8Path::new(schema).is_absolute()
}

/// Accumulates the checked `validate` table and reports errors with the file.
struct CheckedTable<'a> {
    /// The file the values came from.
    path: &'a Utf8Path,
    /// The checked values accumulated so far.
    values: Map<String, Value>,
}

impl<'a> CheckedTable<'a> {
    /// Creates an empty table for `path`.
    fn new(path: &'a Utf8Path) -> Self {
        Self {
            path,
            values: Map::new(),
        }
    }

    /// Checks one optional raw string and inserts its normalized JSON value.
    fn insert_string(
        &mut self,
        key: &'static str,
        raw: Option<&str>,
        check: impl FnOnce(&str) -> ParsedValue<Value>,
    ) -> Result<(), InvocationError> {
        let Some(text) = raw else {
            return Ok(());
        };
        match check(text) {
            ParsedValue::Ok(value) => {
                self.values.insert(key.to_owned(), value);
                Ok(())
            }
            ParsedValue::Invalid(message) => Err(value_error(self.path, key, text, message)),
        }
    }

    /// Inserts a value when it is present.
    fn insert_value(&mut self, key: &'static str, value: Option<Value>) {
        if let Some(checked) = value {
            self.values.insert(key.to_owned(), checked);
        }
    }
}

/// Converts a checked value into its JSON representation.
fn into_json<T>(parsed: ParsedValue<T>, convert: impl FnOnce(T) -> Value) -> ParsedValue<Value> {
    match parsed {
        ParsedValue::Ok(value) => ParsedValue::Ok(convert(value)),
        ParsedValue::Invalid(message) => ParsedValue::Invalid(message),
    }
}

/// Applies the shared value checks to a file's table.
///
/// Each key is checked by the same function the command line and the
/// environment use, so a spelling accepted in one source is accepted in all.
fn check_values(
    parsed: &StrictValidate,
    path: &Utf8Path,
) -> Result<Map<String, Value>, InvocationError> {
    let mut checked = CheckedTable::new(path);
    checked.insert_string("schema", parsed.schema.as_deref(), |raw| {
        into_json(check_schema(raw), |value| Value::String(value.to_owned()))
    })?;
    checked.insert_string("schema_format", parsed.schema_format.as_deref(), |raw| {
        into_json(check_schema_format(raw), |value| {
            Value::String(value.as_str().to_owned())
        })
    })?;
    checked.insert_string("format", parsed.format.as_deref(), |raw| {
        into_json(check_format(raw), |value| {
            Value::String(value.as_str().to_owned())
        })
    })?;
    check_max_errors(parsed, path, &mut checked.values)?;
    checked.insert_value("fail_fast", parsed.fail_fast.map(Value::Bool));
    checked.insert_value("quiet", parsed.quiet.map(Value::Bool));
    Ok(checked.values)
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
