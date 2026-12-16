//! The environment configuration layer.
//!
//! Variables are read through the injected `ScanEnvSource`, never from the
//! process. Only names with the exact, case-sensitive prefix
//! `MDAST_CHECK_CMDS_VALIDATE_` are considered; the remainder must be one of
//! the six accepted suffixes. Anything else is an error that names the
//! variable, because a misspelt variable that is silently ignored is a
//! configuration bug the user cannot see.
//!
//! `CsvEnv` is deliberately not used: it matches prefixes case-insensitively,
//! splits values on commas, types scalars through Figment (so a path `2024`
//! becomes a number), converts non-UTF-8 values lossily, and loses the original
//! variable name.
//!
//! # Examples
//!
//! ```ignore
//! use mdast_check::cli::config::env::layer;
//! use ortho_config::MapEnv;
//!
//! let env = MapEnv::new().with_var("MDAST_CHECK_CMDS_VALIDATE_QUIET", "true");
//! let value = layer(&env).expect("the variable is accepted");
//! assert_eq!(value["quiet"], true);
//! ```

use std::ffi::OsStr;

use ortho_config::serde_json::{Map, Value};
use ortho_config::ScanEnvSource;

use crate::cli::error::InvocationError;
use crate::cli::l10n::MessageId;

/// The exact, case-sensitive prefix that marks a configuration variable.
pub(crate) const PREFIX: &str = "MDAST_CHECK_CMDS_VALIDATE_";

/// The accepted suffixes, paired with the configuration key each sets.
const SUFFIXES: [(&str, &str); 6] = [
    ("SCHEMA", "schema"),
    ("SCHEMA_FORMAT", "schema_format"),
    ("FORMAT", "format"),
    ("FAIL_FAST", "fail_fast"),
    ("MAX_ERRORS", "max_errors"),
    ("QUIET", "quiet"),
];

/// Builds and checks the environment layer.
///
/// # Errors
///
/// Returns an invocation error naming the variable when it carries the prefix
/// with an unrecognised suffix, is not UTF-8, or holds a value that fails the
/// shared checks.
pub(crate) fn layer(
    scan: &dyn ScanEnvSource,
) -> Result<Value, InvocationError> {
    let mut table = Map::new();
    for (name, value) in scan.scan() {
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(suffix) = name.strip_prefix(PREFIX) else {
            continue;
        };
        let Some(&(_, key)) = SUFFIXES.iter().find(|(suffix_name, _)| *suffix_name == suffix) else {
            return Err(InvocationError::EnvUnknownVariable {
                variable: name.to_owned(),
            });
        };
        let text = value
            .to_str()
            .ok_or_else(|| InvocationError::EnvNonUtf8 {
                variable: name.to_owned(),
            })?;
        table.insert(key.to_owned(), checked_value(name, key, text)?);
    }
    Ok(Value::Object(table))
}

/// Checks one variable's value and returns its typed JSON form.
fn checked_value(name: &str, key: &str, text: &str) -> Result<Value, InvocationError> {
    let invalid = |message: MessageId| InvocationError::Value {
        key: name.to_owned(),
        value: text.to_owned(),
        message,
        source: crate::cli::error::ValueSource::Environment,
    };
    match key {
        "schema" => match crate::cli::values::check_schema(text) {
            crate::cli::values::ParsedValue::Ok(value) => Ok(Value::String(value.to_owned())),
            crate::cli::values::ParsedValue::Invalid(message) => Err(invalid(message)),
        },
        "schema_format" => match crate::cli::values::check_schema_format(text) {
            crate::cli::values::ParsedValue::Ok(format) => {
                Ok(Value::String(format.as_str().to_owned()))
            }
            crate::cli::values::ParsedValue::Invalid(message) => Err(invalid(message)),
        },
        "format" => match crate::cli::values::check_format(text) {
            crate::cli::values::ParsedValue::Ok(format) => {
                Ok(Value::String(format.as_str().to_owned()))
            }
            crate::cli::values::ParsedValue::Invalid(message) => Err(invalid(message)),
        },
        "fail_fast" | "quiet" => match crate::cli::values::check_boolean(text) {
            crate::cli::values::ParsedValue::Ok(flag) => Ok(Value::Bool(flag)),
            crate::cli::values::ParsedValue::Invalid(message) => Err(invalid(message)),
        },
        "max_errors" => match crate::cli::values::check_positive(text) {
            crate::cli::values::ParsedValue::Ok(count) => Ok(Value::from(count.get())),
            crate::cli::values::ParsedValue::Invalid(message) => Err(invalid(message)),
        },
        other => Err(InvocationError::EnvUnknownVariable {
            variable: format!("{PREFIX}{other}"),
        }),
    }
}

/// Reads the accepted variable names, for messages and tests.
///
/// # Examples
///
/// ```ignore
/// use mdast_check::cli::config::env::accepted_variables;
///
/// assert!(accepted_variables().contains(&"MDAST_CHECK_CMDS_VALIDATE_QUIET"));
/// ```
#[must_use]
pub(crate) fn accepted_variables() -> Vec<String> {
    SUFFIXES
        .iter()
        .map(|(suffix, _)| format!("{PREFIX}{suffix}"))
        .collect()
}

/// Returns whether a name carries the exact configuration prefix.
#[must_use]
pub(crate) fn has_prefix(name: &OsStr) -> bool {
    name.to_str()
        .is_some_and(|name| name.starts_with(PREFIX))
}
