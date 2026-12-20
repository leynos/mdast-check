//! Configuration-layer tests: presence, precedence, and rejection.
//!
//! The layer-presence tests enumerate all 64 subsets of the six keys, which is
//! complete for each layer on its own. Precedence is checked against an
//! independent oracle with a deterministic covering array, so the merge order
//! is tested rather than assumed.

use camino::Utf8Path;
use cap_std::fs_utf8::Dir;
use clap::Parser as _;
use ortho_config::MapEnv;
use rstest::rstest;

use super::{ConfigKey, FILE_SYSTEM, Sources, resolve};
use crate::cli::args::{Cli, Command, ValidateArgs};
use crate::cli::error::InvocationError;
use crate::cli::l10n::MessageId;

/// Writes a file into `dir` through `cap_std` and returns its path.
pub(super) fn write_config(dir: &Utf8Path, name: &str, contents: &str) -> camino::Utf8PathBuf {
    let fs = Dir::open_ambient_dir(dir, cap_std::ambient_authority())
        .expect("the temporary directory opens");
    fs.write(name, contents).expect("the file writes");
    dir.join(name)
}

/// A temporary directory that cleans up when dropped.
pub(super) fn temp_dir() -> (tempfile::TempDir, camino::Utf8PathBuf) {
    let dir = tempfile::tempdir().expect("a temporary directory is created");
    let path = camino::Utf8PathBuf::from_path_buf(dir.path().to_path_buf())
        .expect("the temporary path is UTF-8");
    (dir, path)
}

/// Parses an argument vector into `ValidateArgs`.
pub(super) fn parse_validate_args(argv: Vec<String>) -> ValidateArgs {
    let parsed = Cli::try_parse_from(argv).expect("the arguments parse");
    let Command::Validate(validate_args) = parsed.command;
    validate_args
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
pub(super) fn args_for(subset: &[ConfigKey]) -> ValidateArgs {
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
fn present_names(layer: &ortho_config::serde_json::Value) -> Vec<&str> {
    let object = layer.as_object().expect("the layer is an object");
    let mut present: Vec<&str> = object.keys().map(String::as_str).collect();
    present.sort_unstable();
    present
}

/// The command-line layer contains exactly the supplied keys.
#[rstest]
fn cli_layer_presence_is_exact() {
    for mask in 0_u16..64 {
        let subset = subset_for(mask);
        let validate_args = args_for(&subset);
        let layer = super::cli_layer(&validate_args).expect("the command line is valid");
        let present = present_names(&layer);
        let mut expected: Vec<&str> = subset.iter().map(|key| key.name()).collect();
        expected.sort_unstable();
        assert_eq!(
            present, expected,
            "mask {mask:#07b} must layer exactly {expected:?}, not {present:?}"
        );
    }
}

/// The environment layer contains exactly the variables that are set.
#[rstest]
fn env_layer_presence_is_exact() {
    for mask in 0_u16..64 {
        let subset = subset_for(mask);
        let mut env = MapEnv::new();
        for key in &subset {
            env.insert(key.env_name(), witness(*key));
        }
        let layer = super::env::layer(&env).expect("the environment is valid");
        let present = present_names(&layer);
        let mut expected: Vec<&str> = subset.iter().map(|key| key.name()).collect();
        expected.sort_unstable();
        assert_eq!(
            present, expected,
            "mask {mask:#07b} must layer exactly {expected:?}, not {present:?}"
        );
    }
}

/// A command-line boolean can override a file's `true` with `false`.
#[rstest]
fn boolean_can_be_switched_off() {
    let (_dir, root) = temp_dir();
    let config = write_config(&root, "c.toml", "[cmds.validate]\nfail_fast = true\n");
    let validate_args = parse_validate_args(vec![
        "mdast-check".to_owned(),
        "validate".to_owned(),
        "--document".to_owned(),
        "a.md".to_owned(),
        "--schema".to_owned(),
        "/abs/s.json".to_owned(),
        "--config".to_owned(),
        config.to_string(),
        "--fail-fast=false".to_owned(),
    ]);
    let resolved = resolve_in(&root, &validate_args).expect("the configuration resolves");
    assert!(
        !resolved.input.fail_fast,
        "--fail-fast=false must override a file's true"
    );
}

/// A missing schema is an invocation error.
#[test]
fn input_requires_schema() {
    let (_dir, root) = temp_dir();
    let validate_args = args_for(&[]);
    let error = resolve_in(&root, &validate_args).expect_err("a missing schema is an error");
    assert!(
        matches!(error, InvocationError::MissingSchema),
        "a missing schema must report MissingSchema, got {error:?}"
    );
}

/// A relative schema from a file resolves against that file's directory.
#[test]
fn relative_schema_paths_resolve_against_their_file() {
    let (_dir, root) = temp_dir();
    let config = write_config(
        &root,
        "mdast-check.toml",
        "[cmds.validate]\nschema = \"s.json\"\n",
    );
    let validate_args = parse_validate_args(vec![
        "mdast-check".to_owned(),
        "validate".to_owned(),
        "--document".to_owned(),
        "a.md".to_owned(),
        "--config".to_owned(),
        config.to_string(),
    ]);
    let resolved = resolve_in(&root, &validate_args).expect("the configuration resolves");
    let expected = root
        .canonicalize_utf8()
        .expect("the temporary path canonicalizes");
    assert_eq!(
        resolved.input.schema.as_std_path(),
        expected.join("s.json").as_std_path(),
        "a relative schema must resolve beside its configuration file"
    );
}

/// A relative schema in a symlinked configuration resolves beside its target.
#[cfg(unix)]
#[test]
fn relative_schema_through_symlinked_config_resolves_beside_target() {
    let (_dir, root) = temp_dir();
    let config_dir = root.join("config");
    let fs = Dir::open_ambient_dir(&root, cap_std::ambient_authority())
        .expect("the temporary directory opens");
    fs.create_dir_all("config")
        .expect("the configuration directory is created");
    fs.create_dir_all("links")
        .expect("the links directory is created");
    write_config(
        &config_dir,
        "mdast-check.toml",
        "[cmds.validate]\nschema = \"schema.json\"\n",
    );
    let schema = write_config(&config_dir, "schema.json", "{}");
    fs.symlink_contents("../config/mdast-check.toml", "links/mdast-check.toml")
        .expect("the configuration symlink is created");
    let link = root.join("links/mdast-check.toml");
    let validate_args = parse_validate_args(vec![
        "mdast-check".to_owned(),
        "validate".to_owned(),
        "--document".to_owned(),
        "a.md".to_owned(),
        "--config".to_owned(),
        link.to_string(),
    ]);
    let resolved = resolve_in(&root, &validate_args).expect("the configuration resolves");
    let expected = schema
        .canonicalize_utf8()
        .expect("the schema file canonicalizes");
    assert_eq!(
        resolved.input.schema.as_std_path(),
        expected.as_std_path(),
        "a relative schema through a symlinked configuration must resolve beside the target"
    );
}

/// An empty schema is rejected by every source.
#[test]
fn empty_schema_in_a_file_is_rejected() {
    let (_dir, root) = temp_dir();
    let config = write_config(&root, "c.toml", "[cmds.validate]\nschema = \"\"\n");
    let validate_args = parse_validate_args(vec![
        "mdast-check".to_owned(),
        "validate".to_owned(),
        "--document".to_owned(),
        "a.md".to_owned(),
        "--config".to_owned(),
        config.to_string(),
    ]);
    let error = resolve_in(&root, &validate_args).expect_err("an empty schema is rejected");
    assert!(
        matches!(error, InvocationError::Value { .. }),
        "an empty schema must be a value error, got {error:?}"
    );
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
fn invalid_config_path_is_rejected(#[case] target: ConfigTarget, #[case] expected: MessageId) {
    let (_dir, root) = temp_dir();
    let mut validate_args = args_for(&[]);
    validate_args.config = Some(match target {
        ConfigTarget::Missing => root.join("missing.toml").to_string(),
        ConfigTarget::Directory => root.to_string(),
    });
    let error = resolve_in(&root, &validate_args).expect_err("the config path is rejected");
    let InvocationError::Config { message, .. } = &error else {
        panic!("expected a configuration error, got {error:?}");
    };
    assert_eq!(
        *message, expected,
        "target {target:?} must report {expected:?}"
    );
}

/// A loader failure retains the original error as its source.
#[test]
fn loader_failure_retains_original_error_source() {
    let (_dir, root) = temp_dir();
    let mut validate_args = args_for(&[]);
    validate_args.config = Some(write_config(&root, "c.toml", "not toml at all\n").to_string());
    let error = resolve_in(&root, &validate_args).expect_err("the malformed file is rejected");
    let source =
        std::error::Error::source(&error).expect("a loader failure must retain its original error");
    assert!(
        source.downcast_ref::<ortho_config::OrthoError>().is_some(),
        "the retained source must be the original OrthoError, got {source}"
    );
    let dependency_text = source.to_string();
    assert!(
        error
            .arguments()
            .iter()
            .all(|(_, value)| !value.contains(&dependency_text)),
        "localized interpolation must not include dependency text, got {:?}",
        error.arguments()
    );
}

/// An unknown key in a file is rejected and names the key.
#[test]
fn unknown_keys_are_rejected() {
    let cases = [
        ("[cmds.validate]\nfail-fast = true\n", "fail-fast"),
        ("schema = \"s.json\"\n", "schema"),
        ("[cmd.validate]\nquiet = true\n", "cmd"),
        ("[cmds.lint]\nquiet = true\n", "lint"),
        ("[cmds.validate]\ndocument = \"a.md\"\n", "document"),
        ("[cmds.validate]\nconfig = \"c.toml\"\n", "config"),
    ];
    for (contents, key) in cases {
        let (_dir, root) = temp_dir();
        let config = write_config(&root, "c.toml", contents);
        let mut validate_args = args_for(&[]);
        validate_args.config = Some(config.to_string());
        let error = resolve_in(&root, &validate_args).expect_err("an unknown key is rejected");
        let InvocationError::ConfigUnknownKey { key: reported, .. } = &error else {
            panic!("expected an unknown-key error, got {error:?}");
        };
        assert!(
            reported.contains(key),
            "the error must name {key}, got {reported}"
        );
    }
}

/// The environment layer rejects a misspelt variable.
#[test]
fn misspelt_environment_variable_is_rejected() {
    let env = MapEnv::new().with_var("MDAST_CHECK_CMDS_VALIDATE_FAILFAST", "true");
    let error = super::env::layer(&env).expect_err("a misspelt variable is rejected");
    let InvocationError::EnvUnknownVariable { variable } = &error else {
        panic!("expected an unknown-variable error, got {error:?}");
    };
    assert_eq!(
        variable, "MDAST_CHECK_CMDS_VALIDATE_FAILFAST",
        "the error must name the variable"
    );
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
