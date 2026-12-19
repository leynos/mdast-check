//! Translation of configuration loader and parser failures into catalogue
//! errors.
//!
//! `ortho_config` and `serde` describe their failures in English and do not
//! retain the path of a wrongly typed field. This module classifies each
//! failure into a crate-owned [`MessageId`] and recovers the offending key
//! from the raw file value, so no dependency text reaches a localized
//! diagnostic.

use camino::Utf8Path;
use ortho_config::OrthoError;
use ortho_config::serde_json::Value;

use crate::cli::error::InvocationError;
use crate::cli::l10n::MessageId;

/// Maps a file-chain loading failure to a localized invocation error.
pub(super) fn load_error(requested_path: &str, error: &OrthoError) -> InvocationError {
    match error {
        OrthoError::CyclicExtends { cycle } => InvocationError::Config {
            path: requested_path.to_owned(),
            message: MessageId::ConfigExtendsCycle,
            chain: Some(cycle.clone()),
        },
        OrthoError::File { path, source } => InvocationError::Config {
            path: path.to_string_lossy().into_owned(),
            message: file_error_message(path, source.as_ref()),
            chain: None,
        },
        _ => InvocationError::Config {
            path: requested_path.to_owned(),
            message: MessageId::ConfigFileMalformed,
            chain: None,
        },
    }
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

/// Maps a strict-file deserialization failure to a localized error.
///
/// Classification reads the raw file value rather than `serde`'s message, so
/// the offending key is recovered without parsing dependency text.
pub(super) fn parse_error(path: &Utf8Path, value: &Value) -> InvocationError {
    classify(path, value).unwrap_or_else(|| InvocationError::Config {
        path: path.to_string(),
        message: MessageId::ConfigFileMalformed,
        chain: None,
    })
}

/// Classifies a file value that failed strict deserialization.
fn classify(path: &Utf8Path, value: &Value) -> Option<InvocationError> {
    let root = value.as_object()?;
    if let Some(key) = root.keys().find(|key| key.as_str() != "cmds") {
        return Some(unknown_key_error(path, key.as_str()));
    }
    let cmds = root.get("cmds")?;
    let Some(cmds_table) = cmds.as_object() else {
        return Some(table_error(path, "cmds"));
    };
    if let Some(key) = cmds_table.keys().find(|key| key.as_str() != "validate") {
        return Some(unknown_key_error(path, key.as_str()));
    }
    let validate = cmds_table.get("validate")?;
    let Some(validate_table) = validate.as_object() else {
        return Some(table_error(path, "validate"));
    };
    validate_table
        .iter()
        .find_map(|(key, raw)| value_error(path, key, raw))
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
