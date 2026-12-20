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
//! assert_eq!(value["quiet"], true, "the quiet variable must become a boolean");
//! ```

use ortho_config::ScanEnvSource;
use ortho_config::serde_json::{Map, Value};

use crate::cli::error::InvocationError;
use crate::cli::l10n::MessageId;
use crate::cli::values::{
    ParsedValue, check_boolean, check_format, check_positive, check_schema, check_schema_format,
};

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
/// with an unrecognized suffix, is not UTF-8, or holds a value that fails the
/// shared checks.
pub(crate) fn layer(scan: &dyn ScanEnvSource) -> Result<Value, InvocationError> {
    let mut table = Map::new();
    for (raw_name, value) in scan.scan() {
        if !raw_name.as_encoded_bytes().starts_with(PREFIX.as_bytes()) {
            continue;
        }
        let Some(name) = raw_name.to_str() else {
            return Err(InvocationError::EnvUnknownVariable {
                variable: raw_name.to_string_lossy().into_owned(),
            });
        };
        let Some(suffix) = name.strip_prefix(PREFIX) else {
            continue;
        };
        let Some(&(_, key)) = SUFFIXES
            .iter()
            .find(|(suffix_name, _)| *suffix_name == suffix)
        else {
            return Err(InvocationError::EnvUnknownVariable {
                variable: name.to_owned(),
            });
        };
        let text = value.to_str().ok_or_else(|| InvocationError::EnvNonUtf8 {
            variable: name.to_owned(),
        })?;
        table.insert(key.to_owned(), checked_value(name, key, text)?);
    }
    Ok(Value::Object(table))
}

/// Checks one variable's value and returns its typed JSON form.
fn checked_value(name: &str, key: &str, text: &str) -> Result<Value, InvocationError> {
    let checked = match key {
        "schema" => to_json(check_schema(text), |value| Value::String(value.to_owned())),
        "schema_format" => to_json(check_schema_format(text), |format| {
            Value::String(format.as_str().to_owned())
        }),
        "format" => to_json(check_format(text), |format| {
            Value::String(format.as_str().to_owned())
        }),
        "fail_fast" | "quiet" => to_json(check_boolean(text), Value::Bool),
        "max_errors" => to_json(check_positive(text), |count| Value::from(count.get())),
        other => {
            return Err(InvocationError::EnvUnknownVariable {
                variable: format!("{PREFIX}{other}"),
            });
        }
    };
    checked.map_err(|message| InvocationError::Value {
        key: name.to_owned(),
        value: text.to_owned(),
        message,
    })
}

/// Converts a shared check outcome into JSON, keeping its rejection message.
fn to_json<T>(
    parsed: ParsedValue<T>,
    convert: impl FnOnce(T) -> Value,
) -> Result<Value, MessageId> {
    match parsed {
        ParsedValue::Ok(value) => Ok(convert(value)),
        ParsedValue::Invalid(message) => Err(message),
    }
}
