//! Translation of configuration loader and parser failures into catalogue
//! errors.
//!
//! `ortho_config` and `serde` describe their failures in English and do not
//! retain the path of a wrongly typed field. This module classifies each
//! failure into a crate-owned [`MessageId`] and recovers the offending key
//! from the raw file value, so no dependency text reaches a localized
//! diagnostic.

use std::sync::Arc;

use camino::Utf8Path;
use ortho_config::OrthoError;
use ortho_config::serde_json::{Map, Value};

use crate::cli::error::InvocationError;
use crate::cli::l10n::MessageId;

/// A failure while resolving or loading a configuration file.
pub(crate) enum ConfigFileSourceError {
    /// Canonicalizing the requested path failed.
    Resolve(std::io::Error),
    /// Loading the chain failed.
    Load(Arc<OrthoError>),
}

/// Maps a configuration-file source failure to a catalogue diagnostic.
pub(super) fn source_error(config_path: &str, failure: ConfigFileSourceError) -> InvocationError {
    match failure {
        ConfigFileSourceError::Resolve(error) => config_path_error(config_path, error),
        ConfigFileSourceError::Load(error) => load_error(config_path, error),
    }
}

/// Maps a configuration path resolution failure to a catalogue message.
fn config_path_error(config_path: &str, error: std::io::Error) -> InvocationError {
    let message = if error.kind() == std::io::ErrorKind::NotFound {
        MessageId::ConfigFileMissing
    } else {
        MessageId::ConfigFileUnreadable
    };
    InvocationError::Config {
        path: config_path.to_owned(),
        message,
        chain: None,
        source: None,
    }
    .with_source(Arc::new(error))
}

/// Maps a file-chain loading failure to a localized invocation error.
///
/// The original loader error is retained as the invocation error's source so
/// callers can inspect it, while the localized diagnostic uses only the
/// catalogue message.
pub(super) fn load_error(requested_path: &str, error: Arc<OrthoError>) -> InvocationError {
    let failure = match error.as_ref() {
        OrthoError::CyclicExtends { cycle } => InvocationError::Config {
            path: requested_path.to_owned(),
            message: MessageId::ConfigExtendsCycle,
            chain: Some(cycle.clone()),
            source: None,
        },
        OrthoError::File { path, source } => file_failure(path, source.as_ref()),
        _ => InvocationError::Config {
            path: requested_path.to_owned(),
            message: MessageId::ConfigFileMalformed,
            chain: None,
            source: None,
        },
    };
    failure.with_source(error)
}

/// Maps one file loader failure, preserving attribution to a bad `extends`.
fn file_failure(
    path: &std::path::Path,
    source: &(dyn std::error::Error + Send + Sync + 'static),
) -> InvocationError {
    let path_text = path.to_string_lossy().into_owned();
    if let Some(error) = extends_failure(&path_text, source) {
        return error;
    }
    InvocationError::Config {
        path: path_text,
        message: file_error_message(path, source),
        chain: None,
        source: None,
    }
}

/// Recognizes the loader's `extends` validation failures without echoing them.
///
/// The loader reports both cases as `InvalidData`; only the path and key are
/// retained so the catalogue owns the user-facing wording.
fn extends_failure(
    path: &str,
    source: &(dyn std::error::Error + Send + Sync + 'static),
) -> Option<InvocationError> {
    let io = source.downcast_ref::<std::io::Error>()?;
    if io.kind() != std::io::ErrorKind::InvalidData {
        return None;
    }
    let message = io.to_string();
    if message.starts_with("'extends' key must be a non-empty string") {
        return Some(InvocationError::Config {
            path: path.to_owned(),
            message: MessageId::ConfigExtendsNonEmpty,
            chain: None,
            source: None,
        });
    }
    if message.starts_with("'extends' key must be a string") {
        return Some(InvocationError::ConfigValue {
            path: path.to_owned(),
            key: String::from("extends"),
            message: MessageId::ConfigExpectedString,
            source: None,
        });
    }
    None
}

/// Chooses the catalogue message for a file loader failure.
fn file_error_message(
    path: &std::path::Path,
    source: &(dyn std::error::Error + Send + Sync + 'static),
) -> MessageId {
    if is_not_found(source) {
        return MessageId::ConfigFileMissing;
    }
    if is_not_regular(source) {
        return MessageId::ConfigFileNotRegular;
    }
    if is_unsupported_format(path) {
        return MessageId::ConfigFileUnsupportedFormat;
    }
    let io_kind = source
        .downcast_ref::<std::io::Error>()
        .map(std::io::Error::kind);
    match io_kind {
        Some(std::io::ErrorKind::InvalidData) | None => MessageId::ConfigFileMalformed,
        Some(_) => MessageId::ConfigFileUnreadable,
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

/// Reports whether the loader rejects the file's extension in this build.
fn is_unsupported_format(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "json" | "json5" | "yaml" | "yml"
            )
        })
}

/// Validates the raw shape and value types of a configuration file.
///
/// This runs before `serde` because a derived struct with defaulted fields
/// accepts a JSON sequence as if it were a table, so `cmds = []` or
/// `validate = []` would otherwise deserialize as an empty table. Checking the
/// raw value also recovers the offending key without parsing dependency text.
pub(super) fn validate_file(path: &Utf8Path, value: &Value) -> Result<(), InvocationError> {
    let root = root_table(value, path)?;
    reject_unknown_keys(root, &["cmds"], path)?;
    let Some(cmds) = root.get("cmds") else {
        return Ok(());
    };
    let cmds_table = table_at(cmds, path, "cmds")?;
    reject_unknown_keys(cmds_table, &["validate"], path)?;
    let Some(validate) = cmds_table.get("validate") else {
        return Ok(());
    };
    let validate_table = table_at(validate, path, "validate")?;
    validate_values(validate_table, path)
}

/// Returns the root table, reporting a non-table document as malformed.
fn root_table<'a>(
    value: &'a Value,
    path: &Utf8Path,
) -> Result<&'a Map<String, Value>, InvocationError> {
    value.as_object().ok_or_else(|| malformed(path))
}

/// Returns the table stored under `key`, or reports that it is not a table.
fn table_at<'a>(
    value: &'a Value,
    path: &Utf8Path,
    key: &str,
) -> Result<&'a Map<String, Value>, InvocationError> {
    value.as_object().ok_or_else(|| table_error(path, key))
}

/// Rejects any key in `table` that `allowed` does not name.
fn reject_unknown_keys(
    table: &Map<String, Value>,
    allowed: &[&str],
    path: &Utf8Path,
) -> Result<(), InvocationError> {
    if let Some(key) = table.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(unknown_key_error(path, key.as_str()));
    }
    Ok(())
}

/// Reports the first known key whose raw value has the wrong type.
fn validate_values(table: &Map<String, Value>, path: &Utf8Path) -> Result<(), InvocationError> {
    if let Some(error) = table
        .iter()
        .find_map(|(key, raw)| value_error(path, key, raw))
    {
        return Err(error);
    }
    Ok(())
}

/// Reports a file that is not a valid configuration document.
pub(super) fn malformed(path: &Utf8Path) -> InvocationError {
    InvocationError::Config {
        path: path.to_string(),
        message: MessageId::ConfigFileMalformed,
        chain: None,
        source: None,
    }
}

/// Reports an unknown key in the file named by `path`.
fn unknown_key_error(path: &Utf8Path, key: &str) -> InvocationError {
    InvocationError::ConfigUnknownKey {
        path: path.to_string(),
        key: key.to_owned(),
    }
}

/// Reports a value that must be a table.
fn table_error(path: &Utf8Path, key: &str) -> InvocationError {
    InvocationError::ConfigValue {
        path: path.to_string(),
        key: key.to_owned(),
        message: MessageId::ConfigExpectedTable,
        source: None,
    }
}

/// Reports an unknown key or a known key whose raw value has the wrong type.
fn value_error(path: &Utf8Path, key: &str, raw: &Value) -> Option<InvocationError> {
    let Some(expected) = expected_type(key) else {
        return Some(unknown_key_error(path, key));
    };
    if matches_type(expected, raw) {
        return None;
    }
    Some(InvocationError::ConfigValue {
        path: path.to_string(),
        key: key.to_owned(),
        message: expected,
        source: None,
    })
}

/// Returns the catalogue message for a known configuration key's type.
fn expected_type(key: &str) -> Option<MessageId> {
    match key {
        "schema" | "schema_format" | "format" => Some(MessageId::ConfigExpectedString),
        "fail_fast" | "quiet" => Some(MessageId::ConfigExpectedBoolean),
        "max_errors" => Some(MessageId::ConfigExpectedInteger),
        _ => None,
    }
}

/// Reports whether a raw value satisfies the expected type.
fn matches_type(expected: MessageId, raw: &Value) -> bool {
    match expected {
        MessageId::ConfigExpectedString => raw.is_string(),
        MessageId::ConfigExpectedBoolean => raw.is_boolean(),
        MessageId::ConfigExpectedInteger => raw
            .as_u64()
            .is_some_and(|count| usize::try_from(count).is_ok()),
        _ => true,
    }
}
