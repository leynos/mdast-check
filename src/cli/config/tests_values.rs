//! Uniform value-check tests across the three configuration sources.
//!
//! The same spelling must be accepted or rejected identically from the command
//! line, the environment, and a configuration file, and a rejection must carry
//! the same catalogue message everywhere. The file source is exercised only
//! for values TOML can represent: TOML has no string spelling for booleans, so
//! a non-boolean TOML value is a malformed-file error, not a value-check error.

use ortho_config::MapEnv;
use rstest::rstest;

use super::tests_fixtures::{parse_validate_args, temp_dir, write_config};
use super::{Resolved, Sources, resolve};
use crate::cli::error::InvocationError;
use crate::cli::l10n::MessageId;

/// Returns the flag spelling for a configuration key.
fn flag_name(key: &str) -> &'static str {
    match key {
        "schema" => "--schema",
        "schema_format" => "--schema-format",
        "format" => "--format",
        "fail_fast" => "--fail-fast",
        "max_errors" => "--max-errors",
        "quiet" => "--quiet",
        other => panic!("unknown key {other}"),
    }
}

/// Returns the environment variable name for a configuration key.
fn env_name(key: &str) -> String {
    format!("MDAST_CHECK_CMDS_VALIDATE_{}", key.to_uppercase())
}

/// Renders one key and value as a TOML table body.
fn toml_body(key: &str, value: &str) -> String {
    match key {
        "fail_fast" | "quiet" | "max_errors" => format!("{key} = {value}\n"),
        _ => format!("{key} = \"{value}\"\n"),
    }
}

/// Returns the common arguments, supplying a schema when `key` is not schema.
fn base_args(key: &str) -> Vec<String> {
    let mut argv = vec![
        String::from("mdast-check"),
        String::from("validate"),
        String::from("--document"),
        String::from("a.md"),
    ];
    if key != "schema" {
        argv.push(String::from("--schema=/abs/s.json"));
    }
    argv
}

/// Resolves one value supplied by the command line.
fn via_cli(key: &str, value: &str) -> Result<Resolved, InvocationError> {
    let mut argv = base_args(key);
    argv.push(format!("{}={value}", flag_name(key)));
    let validate_args = parse_validate_args(argv);
    let env = MapEnv::new();
    resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
        },
    )
}

/// Resolves one value supplied by the environment.
fn via_env(key: &str, value: &str) -> Result<Resolved, InvocationError> {
    let validate_args = parse_validate_args(base_args(key));
    let env = MapEnv::new().with_var(env_name(key), value);
    resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
        },
    )
}

/// Resolves one value supplied by a configuration file.
fn via_file(key: &str, value: &str) -> Result<Resolved, InvocationError> {
    let (_dir, root) = temp_dir();
    let contents = format!("[cmds.validate]\n{}", toml_body(key, value));
    let config = write_config(&root, "c.toml", &contents);
    let mut argv = base_args(key);
    argv.extend([String::from("--config"), config.to_string()]);
    let validate_args = parse_validate_args(argv);
    let env = MapEnv::new().with_current_dir(&root);
    resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
        },
    )
}

/// Checks one source's result against the expected acceptance.
fn assert_outcome(
    label: &str,
    result: &Result<Resolved, InvocationError>,
    expected_error: Option<MessageId>,
) {
    match expected_error {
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
#[case::schema_valid("schema", "schema.json", None)]
#[case::schema_empty("schema", "", Some(MessageId::ValueEmpty))]
#[case::schema_dash("schema", "-", Some(MessageId::ValueSchemaDashReserved))]
#[case::schema_format_valid("schema_format", "json", None)]
#[case::schema_format_invalid("schema_format", "yaml", Some(MessageId::ValueInvalidSchemaFormat))]
#[case::format_valid("format", "json", None)]
#[case::format_invalid("format", "xml", Some(MessageId::ValueInvalidFormat))]
#[case::fail_fast_valid("fail_fast", "true", None)]
#[case::fail_fast_invalid("fail_fast", "1", Some(MessageId::ValueInvalidBoolean))]
#[case::quiet_valid("quiet", "false", None)]
#[case::quiet_invalid("quiet", "1", Some(MessageId::ValueInvalidBoolean))]
#[case::max_errors_valid("max_errors", "3", None)]
#[case::max_errors_zero("max_errors", "0", Some(MessageId::ValueNotPositive))]
fn values_are_checked_uniformly(
    #[case] key: &str,
    #[case] value: &str,
    #[case] expected_error: Option<MessageId>,
) {
    assert_outcome(
        &format!("command line for {key}"),
        &via_cli(key, value),
        expected_error,
    );
    assert_outcome(
        &format!("environment for {key}"),
        &via_env(key, value),
        expected_error,
    );
    let file_representable = !matches!(
        (key, expected_error),
        ("fail_fast" | "quiet", Some(MessageId::ValueInvalidBoolean))
    );
    if file_representable {
        assert_outcome(
            &format!("file for {key}"),
            &via_file(key, value),
            expected_error,
        );
    }
}

/// An empty `--document` value is rejected before the pipeline boundary.
#[test]
fn empty_document_is_rejected() {
    let validate_args = parse_validate_args(vec![
        String::from("mdast-check"),
        String::from("validate"),
        String::from("--document"),
        String::new(),
        String::from("--schema=/abs/s.json"),
    ]);
    let env = MapEnv::new();
    let error = resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
        },
    )
    .expect_err("an empty document is rejected");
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
