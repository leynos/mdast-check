//! End-to-end tests of the `mdast-check` binary.
//!
//! These run the real binary with `assert_cmd`, clearing the environment and
//! pinning the working directory so the process cannot inherit the developer's
//! configuration. They assert the observable contract: exit codes and which
//! stream carries which text.

use std::path::Path;
use std::process::Output;

use assert_cmd::Command;

/// A test failure, as a message rather than a panic.
type TestResult = Result<(), Box<dyn std::error::Error>>;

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
fn help_lists_the_validate_flags() -> TestResult {
    let dir = temp_dir()?;
    let output = run(dir.path(), &["--help"])?;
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
    Ok(())
}

/// `validate --help` lists every documented flag.
#[test]
fn validate_help_lists_every_flag() -> TestResult {
    let dir = temp_dir()?;
    let output = run(dir.path(), &["validate", "--help"])?;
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
    Ok(())
}

/// `--version` prints the package version and exits 0.
#[test]
fn version_prints_the_package_version() -> TestResult {
    let dir = temp_dir()?;
    let output = run(dir.path(), &["--version"])?;
    assert_eq!(code(&output), 0, "version exits 0");
    assert!(
        stdout(&output).contains(env!("CARGO_PKG_VERSION")),
        "version prints the package version: {}",
        stdout(&output)
    );
    Ok(())
}

/// A bare invocation exits 2 and explains itself on standard error.
#[test]
fn missing_subcommand_exits_2() -> TestResult {
    let dir = temp_dir()?;
    let output = run(dir.path(), &[])?;
    assert_eq!(code(&output), 2, "a bare run exits 2");
    assert!(stdout(&output).is_empty(), "a bare run writes no stdout");
    assert!(!stderr(&output).is_empty(), "a bare run explains itself");
    Ok(())
}

/// An unknown flag exits 2 and names itself.
#[test]
fn unknown_flag_exits_2() -> TestResult {
    let dir = temp_dir()?;
    let output = run(dir.path(), &["validate", "--colour"])?;
    assert_eq!(code(&output), 2, "an unknown flag exits 2");
    assert!(
        stderr(&output).contains("--colour"),
        "standard error must name the argument: {}",
        stderr(&output)
    );
    Ok(())
}

/// A missing `--schema` exits 2 and mentions the schema.
#[test]
fn missing_schema_exits_2() -> TestResult {
    let dir = temp_dir()?;
    let output = run(dir.path(), &["validate", "--document", "article.md"])?;
    assert_eq!(code(&output), 2, "a missing schema exits 2");
    assert!(
        stderr(&output).contains("schema"),
        "standard error must mention the schema: {}",
        stderr(&output)
    );
    Ok(())
}

/// A misspelt environment variable exits 2 and names the variable.
#[test]
fn misspelt_environment_variable_exits_2() -> TestResult {
    let dir = temp_dir()?;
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
    )?;
    assert_eq!(code(&output), 2, "a misspelt variable exits 2");
    assert!(
        stderr(&output).contains("MDAST_CHECK_CMDS_VALIDATE_FAILFAST"),
        "standard error must name the variable: {}",
        stderr(&output)
    );
    Ok(())
}

/// A missing configuration file exits 2 and names the file.
#[test]
fn missing_config_file_exits_2() -> TestResult {
    let dir = temp_dir()?;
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
    )?;
    assert_eq!(code(&output), 2, "a missing file exits 2");
    assert!(
        stderr(&output).contains("missing.toml"),
        "standard error must name the file: {}",
        stderr(&output)
    );
    Ok(())
}

/// Ambient configuration is ignored: only `--config` reads a file.
#[test]
fn ambient_configuration_is_ignored() -> TestResult {
    let dir = temp_dir()?;
    std::fs::write(
        dir.path().join(".mdast-check.toml"),
        "[cmds.validate]\nschema = \"s.json\"\n",
    )?;
    let output = run(dir.path(), &["validate", "--document", "article.md"])?;
    assert_eq!(code(&output), 2, "an ambient file is not read");
    assert!(
        stderr(&output).contains("schema"),
        "the missing-schema message must report no schema: {}",
        stderr(&output)
    );
    Ok(())
}

/// A well-formed run reaches the placeholder and exits 5.
///
/// Tripwire: roadmap item 1.3.2 replaces `PendingPipeline`; when a correct run
/// starts exiting `0`, this test fails and must be replaced.
#[test]
fn placeholder_pipeline_exits_5_until_1_3_2() -> TestResult {
    let dir = temp_dir()?;
    let output = run(
        dir.path(),
        &[
            "validate",
            "--document",
            "article.md",
            "--schema",
            "schema.json",
        ],
    )?;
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
    Ok(())
}

/// `LANG=C` uses English help.
#[test]
fn lang_c_uses_english_help() -> TestResult {
    let dir = temp_dir()?;
    let output = run_with_env(dir.path(), &["validate", "--help"], &[("LANG", "C")])?;
    assert_eq!(code(&output), 0, "help exits 0");
    assert!(
        stdout(&output).contains("Markdown document"),
        "LANG=C must use English help: {}",
        stdout(&output)
    );
    Ok(())
}

/// `LANG=ja_JP.UTF-8` renders Japanese help.
#[test]
fn japanese_locale_renders_japanese_help() -> TestResult {
    let dir = temp_dir()?;
    let output = run_with_env(
        dir.path(),
        &["validate", "--help"],
        &[("LANG", "ja_JP.UTF-8")],
    )?;
    assert_eq!(code(&output), 0, "help exits 0");
    assert!(
        stdout(&output).contains("検証"),
        "LANG=ja_JP.UTF-8 must use Japanese help: {}",
        stdout(&output)
    );
    Ok(())
}

/// An unknown locale falls back to English.
#[test]
fn unknown_locale_falls_back_to_english() -> TestResult {
    let dir = temp_dir()?;
    let output = run_with_env(
        dir.path(),
        &["validate", "--help"],
        &[("LANG", "zz_ZZ.UTF-8")],
    )?;
    assert_eq!(code(&output), 0, "help exits 0");
    assert!(
        stdout(&output).contains("Markdown document"),
        "an unknown locale falls back to English: {}",
        stdout(&output)
    );
    Ok(())
}
