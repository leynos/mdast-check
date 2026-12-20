//! Uniform value-check tests across the three configuration sources.
//!
//! The same spelling must be accepted or rejected identically from the command
//! line, the environment, and a configuration file, and a rejection must carry
//! the same catalogue message everywhere. The file source is exercised only
//! for values TOML can represent: TOML has no string spelling for booleans, so
//! a non-boolean TOML value is a wrong-type file error, not a value check.

use camino::Utf8Path;
use ortho_config::MapEnv;
use rstest::rstest;

use super::ConfigKey;
use super::tests_fixtures::{parse_validate_args, resolve_in, temp_dir, write_config};
use super::{FILE_SYSTEM, Resolved, Sources, resolve};
use crate::cli::error::InvocationError;
use crate::cli::l10n::MessageId;

/// One value and the error its rejection must report.
#[derive(Clone, Copy)]
struct ValueCase {
    /// The key whose value is checked.
    key: ConfigKey,
    /// The spelling supplied by each source.
    value: &'static str,
    /// The expected error, or `None` when the value is accepted.
    expected_error: Option<MessageId>,
}

/// The configuration source a value came from.
#[derive(Clone, Copy)]
enum Source {
    /// Command-line flags.
    Cli,
    /// Environment variables.
    Env,
    /// A configuration file.
    File,
}

impl Source {
    /// A label naming this source and `key` in assertion messages.
    fn label(self, key: ConfigKey) -> String {
        let source = match self {
            Self::Cli => "command line",
            Self::Env => "environment",
            Self::File => "file",
        };
        format!("{source} for {}", key.name())
    }
}

/// Renders one key and value as a TOML table body.
fn toml_body(key: ConfigKey, value: &str) -> String {
    match key {
        ConfigKey::FailFast | ConfigKey::Quiet | ConfigKey::MaxErrors => {
            format!("{} = {value}\n", key.name())
        }
        _ => format!("{} = \"{value}\"\n", key.name()),
    }
}

/// Returns the common arguments, supplying a schema when `key` is not schema.
fn base_args(key: ConfigKey) -> Vec<String> {
    let mut argv = vec![
        "mdast-check".to_owned(),
        "validate".to_owned(),
        "--document".to_owned(),
        "a.md".to_owned(),
    ];
    if key != ConfigKey::Schema {
        argv.push(String::from("--schema=/abs/s.json"));
    }
    argv
}

/// Resolves one value supplied by the command line.
fn via_cli(root: &Utf8Path, case: &ValueCase) -> Result<Resolved, InvocationError> {
    let mut argv = base_args(case.key);
    argv.push(format!("{}={}", case.key.flag(), case.value));
    let validate_args = parse_validate_args(argv);
    resolve_in(root, &validate_args)
}

/// Resolves one value supplied by the environment.
fn via_env(case: &ValueCase) -> Result<Resolved, InvocationError> {
    let validate_args = parse_validate_args(base_args(case.key));
    let env = MapEnv::new().with_var(case.key.env_name(), case.value);
    resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
            files: &FILE_SYSTEM,
        },
    )
}

/// Resolves one value supplied by a configuration file.
fn via_file(root: &Utf8Path, case: &ValueCase) -> Result<Resolved, InvocationError> {
    let contents = format!("[cmds.validate]\n{}", toml_body(case.key, case.value));
    let config = write_config(root, "c.toml", &contents);
    let mut argv = base_args(case.key);
    argv.extend([String::from("--config"), config.to_string()]);
    let validate_args = parse_validate_args(argv);
    resolve_in(root, &validate_args)
}

/// Checks one source's result against the expected acceptance.
fn assert_outcome(source: Source, case: &ValueCase, result: &Result<Resolved, InvocationError>) {
    let label = source.label(case.key);
    match case.expected_error {
        None => {
            assert!(
                result.is_ok(),
                "{label} must accept the value, got {:?}",
                result.as_ref().err()
            );
        }
        Some(expected) => {
            let error = result
                .as_ref()
                .expect_err("an invalid value must be rejected");
            assert_eq!(
                error.message(),
                Some(expected),
                "{label} must reject with {expected:?}"
            );
        }
    }
}

/// Every source accepts and rejects the same value with the same message.
#[rstest]
#[case::schema_valid(ValueCase { key: ConfigKey::Schema, value: "schema.json", expected_error: None })]
#[case::schema_empty(ValueCase { key: ConfigKey::Schema, value: "", expected_error: Some(MessageId::ValueEmpty) })]
#[case::schema_dash(ValueCase { key: ConfigKey::Schema, value: "-", expected_error: Some(MessageId::ValueSchemaDashReserved) })]
#[case::schema_format_valid(ValueCase { key: ConfigKey::SchemaFormat, value: "json", expected_error: None })]
#[case::schema_format_invalid(ValueCase { key: ConfigKey::SchemaFormat, value: "yaml", expected_error: Some(MessageId::ValueInvalidSchemaFormat) })]
#[case::format_valid(ValueCase { key: ConfigKey::Format, value: "json", expected_error: None })]
#[case::format_invalid(ValueCase { key: ConfigKey::Format, value: "xml", expected_error: Some(MessageId::ValueInvalidFormat) })]
#[case::fail_fast_valid(ValueCase { key: ConfigKey::FailFast, value: "true", expected_error: None })]
#[case::fail_fast_invalid(ValueCase { key: ConfigKey::FailFast, value: "1", expected_error: Some(MessageId::ValueInvalidBoolean) })]
#[case::quiet_valid(ValueCase { key: ConfigKey::Quiet, value: "false", expected_error: None })]
#[case::quiet_invalid(ValueCase { key: ConfigKey::Quiet, value: "1", expected_error: Some(MessageId::ValueInvalidBoolean) })]
#[case::max_errors_valid(ValueCase { key: ConfigKey::MaxErrors, value: "3", expected_error: None })]
#[case::max_errors_zero(ValueCase { key: ConfigKey::MaxErrors, value: "0", expected_error: Some(MessageId::ValueNotPositive) })]
fn values_are_checked_uniformly(#[case] case: ValueCase) {
    let (_dir, root) = temp_dir();
    assert_outcome(Source::Cli, &case, &via_cli(&root, &case));
    assert_outcome(Source::Env, &case, &via_env(&case));
    let file_representable = !matches!(
        (case.key, case.expected_error),
        (
            ConfigKey::FailFast | ConfigKey::Quiet,
            Some(MessageId::ValueInvalidBoolean)
        )
    );
    if file_representable {
        assert_outcome(Source::File, &case, &via_file(&root, &case));
    }
}

/// An empty `--document` value is rejected before the pipeline boundary.
#[test]
fn empty_document_is_rejected() {
    let (_dir, root) = temp_dir();
    let validate_args = parse_validate_args(vec![
        String::from("mdast-check"),
        String::from("validate"),
        String::from("--document"),
        String::new(),
        String::from("--schema=/abs/s.json"),
    ]);
    let error = resolve_in(&root, &validate_args).expect_err("an empty document is rejected");
    let InvocationError::Value { key, message, .. } = &error else {
        panic!("expected a value error, got {error:?}");
    };
    assert_eq!(key, "--document", "the error must name --document");
    assert_eq!(
        *message,
        MessageId::ValueEmpty,
        "an empty document must report ValueEmpty"
    );
}

/// A non-UTF-8 environment value is rejected and names the variable.
#[cfg(unix)]
#[test]
fn non_utf8_environment_value_is_rejected() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let name = "MDAST_CHECK_CMDS_VALIDATE_SCHEMA";
    let value = OsString::from_vec(vec![b'/', 0xff, b'.', b'j', b's', b'o', b'n']);
    let mut env = MapEnv::new();
    env.insert(name, value);
    let error = super::env::layer(&env).expect_err("a non-UTF-8 value is rejected");
    let InvocationError::EnvNonUtf8 { variable } = &error else {
        panic!("expected an EnvNonUtf8 error, got {error:?}");
    };
    assert_eq!(variable, name, "the error must name the variable");
}

/// A raw scan source for testing non-UTF-8 variable names on Unix.
#[cfg(unix)]
#[derive(Debug)]
struct RawScanEnv(Vec<(std::ffi::OsString, std::ffi::OsString)>);

/// Returns the captured variables unchanged, including non-UTF-8 names.
#[cfg(unix)]
impl ortho_config::ScanEnvSource for RawScanEnv {
    fn scan(&self) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
        self.0.clone()
    }
}

/// A non-UTF-8 name under the exact prefix is rejected as an unknown variable.
#[cfg(unix)]
#[test]
fn non_utf8_environment_name_under_prefix_is_rejected() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let mut name = super::env::PREFIX.as_bytes().to_vec();
    name.push(0xff);
    let scan = RawScanEnv(vec![(OsString::from_vec(name), OsString::from("true"))]);
    let error =
        super::env::layer(&scan).expect_err("a non-UTF-8 name under the prefix is rejected");
    let InvocationError::EnvUnknownVariable { variable } = &error else {
        panic!("expected an EnvUnknownVariable error, got {error:?}");
    };
    assert!(
        variable.starts_with(super::env::PREFIX),
        "the error must name the prefixed variable, got {variable:?}"
    );
    assert!(
        variable.contains('\u{FFFD}'),
        "the invalid byte must be shown lossily, got {variable:?}"
    );
}

/// A non-UTF-8 name outside the prefix is ignored.
#[cfg(unix)]
#[test]
fn non_utf8_environment_name_outside_prefix_is_ignored() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let scan = RawScanEnv(vec![(
        OsString::from_vec(vec![0xff, b'X']),
        OsString::from("true"),
    )]);
    let layer = super::env::layer(&scan).expect("an unrelated name is ignored");
    assert_eq!(
        layer,
        ortho_config::serde_json::json!({}),
        "a non-UTF-8 name outside the prefix must not enter the layer"
    );
}
