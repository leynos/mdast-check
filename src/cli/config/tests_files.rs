//! Configuration-file tests: `extends` chains, cycles, and malformed files.

use camino::{Utf8Path, Utf8PathBuf};
use ortho_config::MapEnv;
use rstest::rstest;

use super::tests_fixtures::{parse_validate_args, temp_dir, write_config};
use super::{Resolved, Sources, resolve};
use crate::app::settings::OutputFormat;
use crate::cli::error::InvocationError;
use crate::cli::l10n::MessageId;

/// A configuration file to write into a temporary directory.
struct ConfigFile {
    /// The file name, including any extension.
    name: &'static str,
    /// The TOML contents.
    contents: &'static str,
}

impl ConfigFile {
    /// Writes the file into `root` and returns its path.
    fn write(&self, root: &Utf8Path) -> Utf8PathBuf {
        write_config(root, self.name, self.contents)
    }
}

/// A configuration file named `c.toml` with `contents`.
fn c_toml(contents: &'static str) -> ConfigFile {
    ConfigFile {
        name: "c.toml",
        contents,
    }
}

/// One standalone file-failure case.
struct FileFailureCase {
    /// The file written before resolving.
    file: ConfigFile,
    /// The catalogue message the failure must report.
    message: MessageId,
    /// The suffix of the file path the failure must name.
    reported_suffix: &'static str,
}

/// One wrong-type case naming its key and expected message.
struct WrongTypeCase {
    /// The file written before resolving.
    file: ConfigFile,
    /// The key the failure must name.
    key: &'static str,
    /// The catalogue message the failure must report.
    message: MessageId,
}

/// Resolves `config` from `root` as the document `a.md`.
fn resolve_config(root: &Utf8Path, config: &Utf8Path) -> Result<Resolved, InvocationError> {
    let validate_args = parse_validate_args(vec![
        String::from("mdast-check"),
        String::from("validate"),
        String::from("--document"),
        String::from("a.md"),
        String::from("--config"),
        config.to_string(),
    ]);
    let env = MapEnv::new().with_current_dir(root);
    resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
        },
    )
}

/// Writes a parent and child file chain in `root` and resolves the child.
fn resolve_child_chain(root: &Utf8Path, child: &ConfigFile) -> Result<Resolved, InvocationError> {
    write_config(
        root,
        "parent.toml",
        "[cmds.validate]\nschema = \"/abs/s.json\"\nformat = \"json\"\n",
    );
    let path = child.write(root);
    resolve_config(root, &path)
}

/// A child file overrides a key its parent sets and inherits the others.
#[rstest]
#[case::child_overrides(
    ConfigFile {
        name: "child.toml",
        contents: "extends = \"parent.toml\"\n[cmds.validate]\nformat = \"human\"\n",
    },
    OutputFormat::Human,
    false
)]
#[case::child_inherits(
    ConfigFile {
        name: "child.toml",
        contents: "extends = \"parent.toml\"\n[cmds.validate]\nquiet = true\n",
    },
    OutputFormat::Json,
    true
)]
fn child_chain_overrides_or_inherits_parent(
    #[case] child: ConfigFile,
    #[case] expected_format: OutputFormat,
    #[case] expected_quiet: bool,
) {
    let (_dir, root) = temp_dir();
    let resolved = resolve_child_chain(&root, &child).expect("the chain resolves");
    assert_eq!(
        resolved.report.format, expected_format,
        "child {:?} must resolve format to {expected_format:?}",
        child.contents
    );
    assert_eq!(
        resolved.report.quiet, expected_quiet,
        "child {:?} must resolve quiet to {expected_quiet}",
        child.contents
    );
}

/// An unknown key in a parent file names that parent.
#[test]
fn parent_unknown_key_is_rejected_naming_parent() {
    let (_dir, root) = temp_dir();
    let _parent = write_config(&root, "parent.toml", "unknown = true\n");
    let child = write_config(&root, "child.toml", "extends = \"parent.toml\"\n");
    let error = resolve_config(&root, &child).expect_err("the unknown key is rejected");
    let InvocationError::ConfigUnknownKey { path, key } = &error else {
        panic!("expected an unknown-key error, got {error:?}");
    };
    assert_eq!(key, "unknown", "the parent's key must be named");
    assert!(
        path.ends_with("parent.toml"),
        "the error must name the parent file, got {path}"
    );
}

/// An `extends` cycle is reported with the chain.
#[test]
fn extends_cycle_is_rejected() {
    let (_dir, root) = temp_dir();
    write_config(&root, "a.toml", "extends = \"b.toml\"\n");
    let root_file = write_config(&root, "b.toml", "extends = \"a.toml\"\n");
    let error = resolve_config(&root, &root_file).expect_err("the cycle is rejected");
    let InvocationError::Config { message, chain, .. } = &error else {
        panic!("expected a configuration error, got {error:?}");
    };
    assert_eq!(
        *message,
        MessageId::ConfigExtendsCycle,
        "an extends cycle must report ConfigExtendsCycle"
    );
    let cycle_chain = chain.as_deref().expect("the cycle must carry its chain");
    assert!(
        cycle_chain.contains("a.toml") && cycle_chain.contains("b.toml"),
        "the chain must name both files, got {cycle_chain}"
    );
}

/// A malformed file or missing extended file reports the file it names.
#[rstest]
#[case::not_toml(FileFailureCase {
    file: c_toml("not toml at all\n"),
    message: MessageId::ConfigFileMalformed,
    reported_suffix: "c.toml",
})]
#[case::extends_empty(FileFailureCase {
    file: c_toml("extends = \"\"\n"),
    message: MessageId::ConfigExtendsNonEmpty,
    reported_suffix: "c.toml",
})]
#[case::missing_parent(FileFailureCase {
    file: ConfigFile {
        name: "child.toml",
        contents: "extends = \"missing.toml\"\n",
    },
    message: MessageId::ConfigFileMissing,
    reported_suffix: "missing.toml",
})]
fn file_failure_names_the_file(#[case] case: FileFailureCase) {
    let (_dir, root) = temp_dir();
    let config = case.file.write(&root);
    let error = resolve_config(&root, &config).expect_err("the file is rejected");
    let InvocationError::Config {
        path,
        message,
        chain,
        ..
    } = &error
    else {
        panic!("expected a configuration error, got {error:?}");
    };
    assert_eq!(
        *message, case.message,
        "case must report {:?}, got {message:?}",
        case.message
    );
    assert!(
        path.ends_with(case.reported_suffix),
        "the error must name {}, got {path}",
        case.reported_suffix
    );
    assert!(chain.is_none(), "this failure has no extends chain");
}

/// A wrong TOML value type names the file and the offending key.
#[rstest]
#[case::boolean(WrongTypeCase {
    file: c_toml("[cmds.validate]\nfail_fast = \"yes\"\n"),
    key: "fail_fast",
    message: MessageId::ConfigExpectedBoolean,
})]
#[case::string_mimics_unknown_key(WrongTypeCase {
    file: c_toml("[cmds.validate]\nfail_fast = \"unknown field `x`\"\n"),
    key: "fail_fast",
    message: MessageId::ConfigExpectedBoolean,
})]
#[case::string(WrongTypeCase {
    file: c_toml("[cmds.validate]\nschema = 5\n"),
    key: "schema",
    message: MessageId::ConfigExpectedString,
})]
#[case::integer(WrongTypeCase {
    file: c_toml("[cmds.validate]\nmax_errors = \"3\"\n"),
    key: "max_errors",
    message: MessageId::ConfigExpectedInteger,
})]
#[case::extends_type(WrongTypeCase {
    file: c_toml("extends = 5\n"),
    key: "extends",
    message: MessageId::ConfigExpectedString,
})]
#[case::validate_table(WrongTypeCase {
    file: c_toml("[cmds]\nvalidate = \"yes\"\n"),
    key: "validate",
    message: MessageId::ConfigExpectedTable,
})]
#[case::validate_array(WrongTypeCase {
    file: c_toml("[cmds]\nvalidate = []\n"),
    key: "validate",
    message: MessageId::ConfigExpectedTable,
})]
#[case::cmds_table(WrongTypeCase {
    file: c_toml("cmds = 5\n"),
    key: "cmds",
    message: MessageId::ConfigExpectedTable,
})]
#[case::cmds_array(WrongTypeCase {
    file: c_toml("cmds = []\n"),
    key: "cmds",
    message: MessageId::ConfigExpectedTable,
})]
fn wrong_type_names_key(#[case] case: WrongTypeCase) {
    let (_dir, root) = temp_dir();
    let config = case.file.write(&root);
    let error = resolve_config(&root, &config).expect_err("the wrong type is rejected");
    let InvocationError::ConfigValue {
        path, key, message, ..
    } = &error
    else {
        panic!("expected a wrong-type error, got {error:?}");
    };
    assert_eq!(
        *message, case.message,
        "wrong type for {} must report {:?}",
        case.key, case.message
    );
    assert_eq!(key, case.key, "the error must name the offending key");
    assert!(
        path.ends_with("c.toml"),
        "the error must name the file, got {path}"
    );
    assert_eq!(
        error.arguments(),
        vec![("path", path.clone()), ("key", case.key.to_owned())],
        "the rendered error must interpolate only the path and key"
    );
}

/// A file whose directory cannot be canonicalized is reported by name.
#[test]
fn canonicalization_failure_names_the_file() {
    let (_dir, root) = temp_dir();
    let missing = root.join("gone.toml");
    let value = ortho_config::serde_json::json!({
        "cmds": { "validate": { "schema": "s.json" } }
    });
    let Err(error) = super::file::check_file(&value, missing) else {
        panic!("a path that cannot be canonicalized is rejected");
    };
    let InvocationError::Config {
        path,
        message,
        chain,
        ..
    } = &error
    else {
        panic!("expected a configuration error, got {error:?}");
    };
    assert_eq!(
        *message,
        MessageId::ConfigFileUnreadable,
        "an unresolvable path must report ConfigFileUnreadable"
    );
    assert!(
        path.ends_with("gone.toml"),
        "the error must name the file, got {path}"
    );
    assert!(chain.is_none(), "this failure has no extends chain");
}

/// A non-UTF-8 working directory is reported with the requested config path.
#[cfg(unix)]
#[test]
fn non_utf8_working_directory_names_requested_config() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let bad_dir = OsString::from_vec(vec![b'/', b'b', b'a', b'd', 0xff]);
    let env = MapEnv::new().with_current_dir(bad_dir);
    let validate_args = parse_validate_args(vec![
        String::from("mdast-check"),
        String::from("validate"),
        String::from("--document"),
        String::from("a.md"),
        String::from("--config"),
        String::from("conf.toml"),
    ]);
    let error = resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
        },
    )
    .expect_err("a non-UTF-8 working directory is rejected");
    let InvocationError::Config {
        path,
        message,
        chain,
        ..
    } = &error
    else {
        panic!("expected a configuration error, got {error:?}");
    };
    assert_eq!(
        *message,
        MessageId::ConfigWorkingDirectoryNonUtf8,
        "a non-UTF-8 working directory must report its own message"
    );
    assert_eq!(
        path, "conf.toml",
        "the message must keep the requested configuration path"
    );
    assert!(chain.is_none(), "this failure has no extends chain");
}

/// An extensionless file is parsed as TOML and accepted.
#[test]
fn extensionless_config_file_is_accepted() {
    let (_dir, root) = temp_dir();
    let file = ConfigFile {
        name: "mdast-check",
        contents: "[cmds.validate]\nschema = \"/abs/s.json\"\n",
    };
    let config = file.write(&root);
    let resolved = resolve_config(&root, &config).expect("an extensionless file resolves");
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
    let file = ConfigFile {
        name: "mdast-check.json",
        contents: "[cmds.validate]\nschema = \"/abs/s.json\"\n",
    };
    let config = file.write(&root);
    let error = resolve_config(&root, &config).expect_err("a JSON file is not supported");
    let InvocationError::Config { message, chain, .. } = &error else {
        panic!("expected a configuration error, got {error:?}");
    };
    assert_eq!(
        *message,
        MessageId::ConfigFileUnsupportedFormat,
        "an unsupported extension must report ConfigFileUnsupportedFormat"
    );
    assert!(chain.is_none(), "an unsupported file has no extends chain");
}
