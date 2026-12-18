//! End-to-end tests of the `mdast-check` binary.
//!
//! These run the real binary with `assert_cmd`, clearing the environment and
//! pinning the working directory so the process cannot inherit the developer's
//! configuration. They assert the observable contract: exit codes and which
//! stream carries which text.

use std::path::Path;
use std::process::Output;

use assert_cmd::Command;

/// Runs the binary with a clean environment in a temporary directory.
fn run(root: &Path, arguments: &[&str]) -> Result<Output, Box<dyn std::error::Error>> {
    run_with_env(root, arguments, &[])
}

/// Runs the binary with the given environment additions.
fn run_with_env(
    root: &Path,
    arguments: &[&str],
    variables: &[(&str, &str)],
) -> Result<Output, Box<dyn std::error::Error>> {
    let mut command = Command::cargo_bin("mdast-check")?;
    command
        .env_clear()
        .current_dir(root)
        .env("HOME", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .args(arguments);
    for (name, value) in variables {
        command.env(name, value);
    }
    Ok(command.output()?)
}

/// The exit status of a finished process.
fn code(output: &std::process::Output) -> i32 {
    output.status.code().unwrap_or(-1)
}

/// A finished process's standard output.
fn stdout(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// A finished process's standard error.
fn stderr(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A temporary directory for one test.
fn temp_dir() -> Result<tempfile::TempDir, Box<dyn std::error::Error>> {
    Ok(tempfile::tempdir()?)
}

/// `--help` exits 0 and lists the subcommand on standard output.
#[test]
fn help_lists_the_validate_flags() {
    let dir = temp_dir().expect("a temporary directory is created");
    let output = run(dir.path(), &["--help"]).expect("the binary runs");
    assert_eq!(code(&output), 0, "help exits 0");
    assert!(
        stdout(&output).contains("validate"),
        "help must list the validate subcommand: {}",
        stdout(&output)
    );
    assert!(
        stderr(&output).is_empty(),
        "help must not write to stderr: {}",
        stderr(&output)
    );
}

/// `validate --help` lists every documented flag.
#[test]
fn validate_help_lists_every_flag() {
    let dir = temp_dir().expect("a temporary directory is created");
    let output = run(dir.path(), &["validate", "--help"]).expect("the binary runs");
    assert_eq!(code(&output), 0, "validate help exits 0");
    let text = stdout(&output);
    for flag in [
        "--document",
        "--schema",
        "--schema-format",
        "--config",
        "--format",
        "--fail-fast",
        "--max-errors",
        "--quiet",
    ] {
        assert!(text.contains(flag), "help must list {flag}:\n{text}");
    }
    assert!(stderr(&output).is_empty(), "help must not write to stderr");
}

/// `--version` prints the package version and exits 0.
#[test]
fn version_prints_the_package_version() {
    let dir = temp_dir().expect("a temporary directory is created");
    let output = run(dir.path(), &["--version"]).expect("the binary runs");
    assert_eq!(code(&output), 0, "version exits 0");
    assert!(
        stdout(&output).contains(env!("CARGO_PKG_VERSION")),
        "version prints the package version: {}",
        stdout(&output)
    );
}

/// A bare invocation exits 2 and explains itself on standard error.
#[test]
fn missing_subcommand_exits_2() {
    let dir = temp_dir().expect("a temporary directory is created");
    let output = run(dir.path(), &[]).expect("the binary runs");
    assert_eq!(code(&output), 2, "a bare run exits 2");
    assert!(stdout(&output).is_empty(), "a bare run writes no stdout");
    assert!(!stderr(&output).is_empty(), "a bare run explains itself");
}

/// An unknown flag exits 2 and names itself.
#[test]
fn unknown_flag_exits_2() {
    let dir = temp_dir().expect("a temporary directory is created");
    let output = run(dir.path(), &["validate", "--colour"]).expect("the binary runs");
    assert_eq!(code(&output), 2, "an unknown flag exits 2");
    assert!(
        stderr(&output).contains("--colour"),
        "standard error must name the argument: {}",
        stderr(&output)
    );
}

/// A non-UTF-8 argument exits 2 on Unix.
#[cfg(unix)]
#[test]
fn non_utf8_argument_exits_2() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let dir = temp_dir().expect("a temporary directory is created");
    let mut command = Command::cargo_bin("mdast-check").expect("the binary resolves");
    command
        .env_clear()
        .current_dir(dir.path())
        .args(["validate", "--document"])
        .arg(OsStr::from_bytes(b"\xff.md"))
        .args(["--schema", "schema.json"]);
    let output = command.output().expect("the binary runs");
    assert_eq!(code(&output), 2, "a non-UTF-8 argument exits 2");
    assert!(
        !stderr(&output).is_empty(),
        "standard error must explain the rejection"
    );
}

/// A missing `--schema` exits 2 and mentions the schema.
#[test]
fn missing_schema_exits_2() {
    let dir = temp_dir().expect("a temporary directory is created");
    let output =
        run(dir.path(), &["validate", "--document", "article.md"]).expect("the binary runs");
    assert_eq!(code(&output), 2, "a missing schema exits 2");
    assert!(
        stderr(&output).contains("schema"),
        "standard error must mention the schema: {}",
        stderr(&output)
    );
}

/// A misspelt environment variable exits 2 and names the variable.
#[test]
fn misspelt_environment_variable_exits_2() {
    let dir = temp_dir().expect("a temporary directory is created");
    let output = run_with_env(
        dir.path(),
        &[
            "validate",
            "--document",
            "article.md",
            "--schema",
            "schema.json",
        ],
        &[("MDAST_CHECK_CMDS_VALIDATE_FAILFAST", "true")],
    )
    .expect("the binary runs");
    assert_eq!(code(&output), 2, "a misspelt variable exits 2");
    assert!(
        stderr(&output).contains("MDAST_CHECK_CMDS_VALIDATE_FAILFAST"),
        "standard error must name the variable: {}",
        stderr(&output)
    );
}

/// A missing configuration file exits 2 and names the file.
#[test]
fn missing_config_file_exits_2() {
    let dir = temp_dir().expect("a temporary directory is created");
    let output = run(
        dir.path(),
        &[
            "validate",
            "--document",
            "article.md",
            "--schema",
            "schema.json",
            "--config",
            "missing.toml",
        ],
    )
    .expect("the binary runs");
    assert_eq!(code(&output), 2, "a missing file exits 2");
    assert!(
        stderr(&output).contains("missing.toml"),
        "standard error must name the file: {}",
        stderr(&output)
    );
}

/// Ambient configuration is ignored: only `--config` reads a file.
#[test]
fn ambient_configuration_is_ignored() {
    let dir = temp_dir().expect("a temporary directory is created");
    let root = camino::Utf8Path::from_path(dir.path()).expect("the temporary path is UTF-8");
    let fs = cap_std::fs_utf8::Dir::open_ambient_dir(root, cap_std::ambient_authority())
        .expect("the temporary directory opens");
    let contents = "[cmds.validate]\nschema = \"s.json\"\n";
    fs.write(".mdast-check.toml", contents)
        .expect("the ambient configuration writes");
    fs.create_dir_all("config")
        .expect("the XDG configuration directory creates");
    fs.write("config/mdast-check.toml", contents)
        .expect("the XDG configuration writes");
    let output =
        run(dir.path(), &["validate", "--document", "article.md"]).expect("the binary runs");
    assert_eq!(code(&output), 2, "an ambient file is not read");
    assert!(
        stderr(&output).contains("schema"),
        "the missing-schema message must report no schema: {}",
        stderr(&output)
    );

    let explicit = run(
        dir.path(),
        &[
            "validate",
            "--document",
            "article.md",
            "--config",
            ".mdast-check.toml",
        ],
    )
    .expect("the binary runs");
    assert_eq!(
        code(&explicit),
        5,
        "an explicit --config reaches the placeholder"
    );
}

/// A well-formed run reaches the placeholder and exits 5.
///
/// Tripwire: roadmap item 1.3.2 replaces `PendingPipeline`; when a correct run
/// starts exiting `0`, this test fails and must be replaced.
#[test]
fn placeholder_pipeline_exits_5_until_1_3_2() {
    let dir = temp_dir().expect("a temporary directory is created");
    let output = run(
        dir.path(),
        &[
            "validate",
            "--document",
            "article.md",
            "--schema",
            "schema.json",
        ],
    )
    .expect("the binary runs");
    assert_eq!(code(&output), 5, "the placeholder exits 5");
    assert!(
        stdout(&output).is_empty(),
        "the placeholder writes no stdout"
    );
    assert!(
        stderr(&output).contains("not implemented"),
        "standard error explains the placeholder: {}",
        stderr(&output)
    );
}

/// `LANG=C` uses English help.
#[test]
fn lang_c_uses_english_help() {
    let dir = temp_dir().expect("a temporary directory is created");
    let output = run_with_env(dir.path(), &["validate", "--help"], &[("LANG", "C")])
        .expect("the binary runs");
    assert_eq!(code(&output), 0, "help exits 0");
    assert!(
        stdout(&output).contains("Markdown document"),
        "LANG=C must use English help: {}",
        stdout(&output)
    );
}

/// `LANG=ja_JP.UTF-8` renders Japanese help.
#[test]
fn japanese_locale_renders_japanese_help() {
    let dir = temp_dir().expect("a temporary directory is created");
    let output = run_with_env(
        dir.path(),
        &["validate", "--help"],
        &[("LANG", "ja_JP.UTF-8")],
    )
    .expect("the binary runs");
    assert_eq!(code(&output), 0, "help exits 0");
    assert!(
        stdout(&output).contains("検証"),
        "LANG=ja_JP.UTF-8 must use Japanese help: {}",
        stdout(&output)
    );
}

/// An unknown locale falls back to English.
#[test]
fn unknown_locale_falls_back_to_english() {
    let dir = temp_dir().expect("a temporary directory is created");
    let output = run_with_env(
        dir.path(),
        &["validate", "--help"],
        &[("LANG", "zz_ZZ.UTF-8")],
    )
    .expect("the binary runs");
    assert_eq!(code(&output), 0, "help exits 0");
    assert!(
        stdout(&output).contains("Markdown document"),
        "an unknown locale falls back to English: {}",
        stdout(&output)
    );
}
