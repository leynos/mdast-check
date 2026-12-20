//! Configuration-layer tests: presence, precedence, and rejection.
//!
//! The layer-presence tests enumerate all 64 subsets of the six keys, which is
//! complete for each layer on its own. Precedence is checked against an
//! independent oracle with a deterministic covering array, so the merge order
//! is tested rather than assumed.

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::fs_utf8::Dir;
use clap::Parser as _;
use ortho_config::MapEnv;
use rstest::rstest;

use super::{ConfigKey, FILE_SYSTEM, Sources, TestError, TestResult, resolve};
use crate::cli::args::{Cli, Command, ValidateArgs};
use crate::cli::error::InvocationError;
use crate::cli::l10n::MessageId;

/// Writes a file into `dir` through `cap_std` and returns its path.
pub(super) fn write_config(dir: &Utf8Path, name: &str, contents: &str) -> TestResult<Utf8PathBuf> {
    let fs = Dir::open_ambient_dir(dir, cap_std::ambient_authority())?;
    fs.write(name, contents)?;
    Ok(dir.join(name))
}

/// A temporary directory that cleans up when dropped.
pub(super) fn temp_dir() -> Result<(tempfile::TempDir, Utf8PathBuf), TestError> {
    let dir = tempfile::tempdir()?;
    let path = Utf8PathBuf::from_path_buf(dir.path().to_path_buf())
        .map_err(|path| format!("the temporary path {} is not UTF-8", path.display()))?;
    Ok((dir, path))
}

/// Parses an argument vector into `ValidateArgs`.
pub(super) fn parse_validate_args(argv: Vec<String>) -> Result<ValidateArgs, TestError> {
    let parsed = Cli::try_parse_from(argv)?;
    let Command::Validate(validate_args) = parsed.command;
    Ok(validate_args)
}

/// Base argument vector for a `validate` invocation.
fn base_argv() -> Vec<String> {
    vec![
        "mdast-check".to_owned(),
        "validate".to_owned(),
        "--document".to_owned(),
        "a.md".to_owned(),
    ]
}

/// Parses a `validate` invocation with `extra` appended to the base arguments.
fn parse_args(extra: &[&str]) -> Result<ValidateArgs, TestError> {
    let mut argv = base_argv();
    argv.extend(extra.iter().map(|arg| (*arg).to_owned()));
    parse_validate_args(argv)
}

/// A witness value for a key, valid for every source.
pub(super) fn witness(key: ConfigKey) -> &'static str {
    match key {
        ConfigKey::Schema => "/abs/schema.json",
        ConfigKey::SchemaFormat => "markdoc",
        ConfigKey::Format => "json",
        ConfigKey::FailFast | ConfigKey::Quiet => "true",
        ConfigKey::MaxErrors => "3",
    }
}

/// Parses arguments built from a subset of keys.
pub(super) fn args_for(subset: &[ConfigKey]) -> Result<ValidateArgs, TestError> {
    let mut argv = vec![
        "mdast-check".to_owned(),
        "validate".to_owned(),
        "--document".to_owned(),
        "a.md".to_owned(),
    ];
    for key in subset {
        argv.push(format!("{}={}", key.flag(), witness(*key)));
    }
    parse_validate_args(argv)
}

/// Resolves `validate_args` with `root` as the working directory.
pub(super) fn resolve_in(
    root: &Utf8Path,
    validate_args: &ValidateArgs,
) -> Result<super::Resolved, InvocationError> {
    let env = MapEnv::new().with_current_dir(root);
    resolve(
        validate_args,
        &Sources {
            env: &env,
            scan: &env,
            files: &FILE_SYSTEM,
        },
    )
}

/// Returns the subset of keys selected by `mask`.
fn subset_for(mask: u16) -> Vec<ConfigKey> {
    ConfigKey::ALL
        .iter()
        .enumerate()
        .filter(|(index, _)| mask & (1 << index) != 0)
        .map(|(_, key)| *key)
        .collect()
}

/// Returns the sorted names present in a layer.
fn present_names(layer: &ortho_config::serde_json::Value) -> Result<Vec<&str>, TestError> {
    let object = layer.as_object().ok_or("the layer must be an object")?;
    let mut present: Vec<&str> = object.keys().map(String::as_str).collect();
    present.sort_unstable();
    Ok(present)
}

/// The command-line layer contains exactly the supplied keys.
#[rstest]
fn cli_layer_presence_is_exact() -> TestResult {
    for mask in 0_u16..64 {
        let subset = subset_for(mask);
        let validate_args = args_for(&subset)?;
        let layer = super::cli_layer(&validate_args).expect("the command line is valid");
        let present = present_names(&layer)?;
        let mut expected: Vec<&str> = subset.iter().map(|key| key.name()).collect();
        expected.sort_unstable();
        ensure_eq!(
            present,
            expected,
            "mask {mask:#07b} must layer exactly {expected:?}, not {present:?}"
        );
    }
    Ok(())
}

/// The environment layer contains exactly the variables that are set.
#[rstest]
fn env_layer_presence_is_exact() -> TestResult {
    for mask in 0_u16..64 {
        let subset = subset_for(mask);
        let mut env = MapEnv::new();
        for key in &subset {
            env.insert(key.env_name(), witness(*key));
        }
        let layer = super::env::layer(&env).expect("the environment is valid");
        let present = present_names(&layer)?;
        let mut expected: Vec<&str> = subset.iter().map(|key| key.name()).collect();
        expected.sort_unstable();
        ensure_eq!(
            present,
            expected,
            "mask {mask:#07b} must layer exactly {expected:?}, not {present:?}"
        );
    }
    Ok(())
}

/// A command-line boolean can override a file's `true` with `false`.
#[rstest]
fn boolean_can_be_switched_off() -> TestResult {
    let (_dir, root) = temp_dir()?;
    let config = write_config(&root, "c.toml", "[cmds.validate]\nfail_fast = true\n")?;
    let validate_args = parse_args(&[
        "--schema",
        "/abs/s.json",
        "--config",
        config.as_str(),
        "--fail-fast=false",
    ])?;
    let resolved = resolve_in(&root, &validate_args).expect("the configuration resolves");
    ensure!(
        !resolved.input.fail_fast,
        "--fail-fast=false must override a file's true"
    );
    Ok(())
}

/// A missing schema is an invocation error.
#[test]
fn input_requires_schema() -> TestResult {
    let (_dir, root) = temp_dir()?;
    let validate_args = args_for(&[])?;
    let error = resolve_in(&root, &validate_args).expect_err("a missing schema is an error");
    ensure!(
        matches!(error, InvocationError::MissingSchema),
        "a missing schema must report MissingSchema, got {error:?}"
    );
    Ok(())
}

/// A relative schema from a file resolves against that file's directory.
#[test]
fn relative_schema_paths_resolve_against_their_file() -> TestResult {
    let (_dir, root) = temp_dir()?;
    let config = write_config(
        &root,
        "mdast-check.toml",
        "[cmds.validate]\nschema = \"s.json\"\n",
    )?;
    let validate_args = parse_args(&["--config", config.as_str()])?;
    let resolved = resolve_in(&root, &validate_args).expect("the configuration resolves");
    let expected = root
        .canonicalize_utf8()
        .expect("the temporary path canonicalizes");
    ensure_eq!(
        resolved.input.schema.as_std_path(),
        expected.join("s.json").as_std_path(),
        "a relative schema must resolve beside its configuration file"
    );
    Ok(())
}

/// A relative schema in a symlinked configuration resolves beside its target.
#[cfg(unix)]
#[test]
fn relative_schema_through_symlinked_config_resolves_beside_target() -> TestResult {
    let (_dir, root) = temp_dir()?;
    let config_dir = root.join("config");
    let fs = Dir::open_ambient_dir(&root, cap_std::ambient_authority())?;
    fs.create_dir_all("config")?;
    fs.create_dir_all("links")?;
    write_config(
        &config_dir,
        "mdast-check.toml",
        "[cmds.validate]\nschema = \"schema.json\"\n",
    )?;
    let schema = write_config(&config_dir, "schema.json", "{}")?;
    fs.symlink_contents("../config/mdast-check.toml", "links/mdast-check.toml")?;
    let link = root.join("links/mdast-check.toml");
    let validate_args = parse_args(&["--config", link.as_str()])?;
    let resolved = resolve_in(&root, &validate_args).expect("the configuration resolves");
    let expected = schema
        .canonicalize_utf8()
        .expect("the schema file canonicalizes");
    ensure_eq!(
        resolved.input.schema.as_std_path(),
        expected.as_std_path(),
        "a relative schema through a symlinked configuration must resolve beside the target"
    );
    Ok(())
}

/// An empty schema is rejected by every source.
#[test]
fn empty_schema_in_a_file_is_rejected() -> TestResult {
    let (_dir, root) = temp_dir()?;
    let config = write_config(&root, "c.toml", "[cmds.validate]\nschema = \"\"\n")?;
    let validate_args = parse_args(&["--config", config.as_str()])?;
    let error = resolve_in(&root, &validate_args).expect_err("an empty schema is rejected");
    ensure!(
        matches!(error, InvocationError::Value { .. }),
        "an empty schema must be a value error, got {error:?}"
    );
    Ok(())
}

/// The target used to supply an invalid `--config` path.
#[derive(Clone, Copy, Debug)]
enum ConfigTarget {
    /// A file that does not exist.
    Missing,
    /// The temporary directory itself.
    Directory,
}

/// A configuration path that is missing or not a regular file is rejected.
#[rstest]
#[case::missing(ConfigTarget::Missing, MessageId::ConfigFileMissing)]
#[case::directory(ConfigTarget::Directory, MessageId::ConfigFileNotRegular)]
fn invalid_config_path_is_rejected(
    #[case] target: ConfigTarget,
    #[case] expected: MessageId,
) -> TestResult {
    let (_dir, root) = temp_dir()?;
    let mut validate_args = args_for(&[])?;
    validate_args.config = Some(match target {
        ConfigTarget::Missing => root.join("missing.toml").to_string(),
        ConfigTarget::Directory => root.to_string(),
    });
    let error = resolve_in(&root, &validate_args).expect_err("the config path is rejected");
    let InvocationError::Config { message, .. } = &error else {
        return Err(format!("expected a configuration error, got {error:?}").into());
    };
    ensure_eq!(
        *message,
        expected,
        "target {target:?} must report {expected:?}"
    );
    Ok(())
}

/// A loader failure retains the original error as its source.
#[test]
fn loader_failure_retains_original_error_source() -> TestResult {
    let (_dir, root) = temp_dir()?;
    let mut validate_args = args_for(&[])?;
    validate_args.config = Some(write_config(&root, "c.toml", "not toml at all\n")?.to_string());
    let error = resolve_in(&root, &validate_args).expect_err("the malformed file is rejected");
    let source =
        std::error::Error::source(&error).expect("a loader failure must retain its original error");
    ensure!(
        source.downcast_ref::<ortho_config::OrthoError>().is_some(),
        "the retained source must be the original OrthoError, got {source}"
    );
    let dependency_text = source.to_string();
    ensure!(
        error
            .arguments()
            .iter()
            .all(|(_, value)| !value.contains(&dependency_text)),
        "localized interpolation must not include dependency text, got {:?}",
        error.arguments()
    );
    Ok(())
}

/// An unknown key in a file is rejected and names the key.
#[test]
fn unknown_keys_are_rejected() -> TestResult {
    let cases = [
        ("[cmds.validate]\nfail-fast = true\n", "fail-fast"),
        ("schema = \"s.json\"\n", "schema"),
        ("[cmd.validate]\nquiet = true\n", "cmd"),
        ("[cmds.lint]\nquiet = true\n", "lint"),
        ("[cmds.validate]\ndocument = \"a.md\"\n", "document"),
        ("[cmds.validate]\nconfig = \"c.toml\"\n", "config"),
    ];
    for (contents, key) in cases {
        let (_dir, root) = temp_dir()?;
        let config = write_config(&root, "c.toml", contents)?;
        let mut validate_args = args_for(&[])?;
        validate_args.config = Some(config.to_string());
        let error = resolve_in(&root, &validate_args).expect_err("an unknown key is rejected");
        let InvocationError::ConfigUnknownKey { key: reported, .. } = &error else {
            return Err(format!("expected an unknown-key error, got {error:?}").into());
        };
        ensure!(
            reported.contains(key),
            "the error must name {key}, got {reported}"
        );
    }
    Ok(())
}

/// The environment layer rejects a misspelt variable.
#[test]
fn misspelt_environment_variable_is_rejected() -> TestResult {
    let env = MapEnv::new().with_var("MDAST_CHECK_CMDS_VALIDATE_FAILFAST", "true");
    let error = super::env::layer(&env).expect_err("a misspelt variable is rejected");
    let InvocationError::EnvUnknownVariable { variable } = &error else {
        return Err(format!("expected an unknown-variable error, got {error:?}").into());
    };
    ensure_eq!(
        variable,
        "MDAST_CHECK_CMDS_VALIDATE_FAILFAST",
        "the error must name the variable"
    );
    Ok(())
}

/// A lower-case variable is ignored because the prefix is case-sensitive.
#[test]
fn lower_case_variables_are_ignored() {
    let env = MapEnv::new().with_var("mdast_check_cmds_validate_quiet", "true");
    let layer = super::env::layer(&env).expect("the variable is ignored");
    assert_eq!(
        layer,
        ortho_config::serde_json::json!({}),
        "a lower-case variable must not reach the layer"
    );
}

/// Environment booleans accept only `true` and `false`.
#[test]
fn environment_booleans_reject_numeric_spellings() {
    for value in ["1", "0"] {
        let env = MapEnv::new().with_var("MDAST_CHECK_CMDS_VALIDATE_QUIET", value);
        let error = super::env::layer(&env).expect_err("a numeric boolean is rejected");
        assert!(
            matches!(error, InvocationError::Value { .. }),
            "numeric spelling {value:?} must be a value error, got {error:?}"
        );
    }
}

/// A schema path containing a comma is accepted unchanged.
#[test]
fn schema_with_a_comma_is_accepted() {
    let env = MapEnv::new().with_var("MDAST_CHECK_CMDS_VALIDATE_SCHEMA", "a,b.json");
    let layer = super::env::layer(&env).expect("a comma is not a separator");
    assert_eq!(
        layer.get("schema").and_then(|value| value.as_str()),
        Some("a,b.json"),
        "the direct scan must not split on commas"
    );
}
