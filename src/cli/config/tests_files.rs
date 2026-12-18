//! Configuration-file tests: `extends` chains, cycles, and malformed files.

use camino::Utf8Path;
use ortho_config::MapEnv;
use rstest::rstest;

use super::tests_fixtures::{parse_validate_args, temp_dir, write_config};
use super::{Resolved, Sources, resolve};
use crate::app::settings::OutputFormat;
use crate::cli::error::InvocationError;
use crate::cli::l10n::MessageId;

/// Resolves configuration named by `config`, adding any extra arguments.
fn resolve_config(
    root: &Utf8Path,
    config: &Utf8Path,
    extra: &[&str],
) -> Result<Resolved, InvocationError> {
    let mut argv = vec![
        String::from("mdast-check"),
        String::from("validate"),
        String::from("--document"),
        String::from("a.md"),
        String::from("--config"),
        config.to_string(),
    ];
    argv.extend(extra.iter().map(|argument| (*argument).to_owned()));
    let validate_args = parse_validate_args(argv);
    let env = MapEnv::new().with_current_dir(root);
    resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
        },
    )
}

/// A child file overrides a key its parent sets.
#[test]
fn child_file_overrides_parent_format() {
    let (_dir, root) = temp_dir();
    write_config(
        &root,
        "parent.toml",
        "[cmds.validate]\nschema = \"/abs/s.json\"\nformat = \"json\"\n",
    );
    let child = write_config(
        &root,
        "child.toml",
        "extends = \"parent.toml\"\n[cmds.validate]\nformat = \"human\"\n",
    );
    let resolved = resolve_config(&root, &child, &[]).expect("the chain resolves");
    assert_eq!(
        resolved.report.format,
        OutputFormat::Human,
        "the child must override the parent's format"
    );
}

/// A child file inherits a key it does not set from its parent.
#[test]
fn child_without_key_inherits_parent_format() {
    let (_dir, root) = temp_dir();
    write_config(
        &root,
        "parent.toml",
        "[cmds.validate]\nschema = \"/abs/s.json\"\nformat = \"json\"\n",
    );
    let child = write_config(
        &root,
        "child.toml",
        "extends = \"parent.toml\"\n[cmds.validate]\nquiet = true\n",
    );
    let resolved = resolve_config(&root, &child, &[]).expect("the chain resolves");
    assert_eq!(
        resolved.report.format,
        OutputFormat::Json,
        "the child must inherit the parent's format"
    );
    assert!(resolved.report.quiet, "the child's quiet must apply");
}

/// An unknown key in a parent file names that parent.
#[test]
fn parent_unknown_key_is_rejected_naming_parent() {
    let (_dir, root) = temp_dir();
    let _parent = write_config(&root, "parent.toml", "unknown = true\n");
    let child = write_config(&root, "child.toml", "extends = \"parent.toml\"\n");
    let error = resolve_config(&root, &child, &[]).expect_err("the unknown key is rejected");
    let InvocationError::ConfigUnknownKey { path, key } = &error else {
        panic!("expected an unknown-key error, got {error:?}");
    };
    assert_eq!(key, "unknown", "the parent's key must be named");
    assert!(
        path.ends_with("parent.toml"),
        "the error must name the parent file, got {path}"
    );
}

/// An `extends` cycle is reported as a cycle.
#[test]
fn extends_cycle_is_rejected() {
    let (_dir, root) = temp_dir();
    write_config(&root, "a.toml", "extends = \"b.toml\"\n");
    let root_file = write_config(&root, "b.toml", "extends = \"a.toml\"\n");
    let error = resolve_config(&root, &root_file, &[]).expect_err("the cycle is rejected");
    let InvocationError::Config { message, .. } = &error else {
        panic!("expected a configuration error, got {error:?}");
    };
    assert_eq!(
        *message,
        MessageId::ConfigExtendsCycle,
        "an extends cycle must report ConfigExtendsCycle"
    );
}

/// Malformed TOML and wrongly typed keys report a malformed file.
#[rstest]
#[case::not_toml("not toml at all\n")]
#[case::wrong_type("[cmds.validate]\nfail_fast = \"yes\"\n")]
fn malformed_file_is_rejected(#[case] contents: &str) {
    let (_dir, root) = temp_dir();
    let config = write_config(&root, "c.toml", contents);
    let error = resolve_config(&root, &config, &[]).expect_err("the file is rejected");
    let InvocationError::Config { message, .. } = &error else {
        panic!("expected a configuration error, got {error:?}");
    };
    assert_eq!(
        *message,
        MessageId::ConfigFileMalformed,
        "malformed content must report ConfigFileMalformed"
    );
}

/// An extensionless file is parsed as TOML and accepted.
#[test]
fn extensionless_config_file_is_accepted() {
    let (_dir, root) = temp_dir();
    let config = write_config(
        &root,
        "mdast-check",
        "[cmds.validate]\nschema = \"/abs/s.json\"\n",
    );
    let resolved = resolve_config(&root, &config, &[]).expect("an extensionless file resolves");
    assert_eq!(
        resolved.input.schema.as_str(),
        "/abs/s.json",
        "the file must supply the schema"
    );
}

/// A `.json` configuration file is rejected as unsupported.
#[test]
fn json_extension_is_rejected() {
    let (_dir, root) = temp_dir();
    let config = write_config(
        &root,
        "mdast-check.json",
        "[cmds.validate]\nschema = \"/abs/s.json\"\n",
    );
    let error = resolve_config(&root, &config, &[]).expect_err("a JSON file is not supported");
    let InvocationError::Config { message, .. } = &error else {
        panic!("expected a configuration error, got {error:?}");
    };
    assert_eq!(
        *message,
        MessageId::ConfigFileMalformed,
        "an unsupported extension must be reported as malformed"
    );
}
