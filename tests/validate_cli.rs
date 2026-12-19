//! End-to-end tests of the `mdast-check` binary.
//!
//! These run the real binary with `assert_cmd`, clearing the environment and
//! pinning the working directory so the process cannot inherit the developer's
//! configuration. They assert the observable contract: exit codes and which
//! stream carries which text.

use std::path::Path;
use std::process::Output;

use assert_cmd::Command;

/// One invocation of the binary under test.
struct Invocation<'a> {
    /// The command-line arguments.
    arguments: &'a [&'a str],
    /// Environment variables set for the child.
    variables: &'a [(&'a str, &'a str)],
}

/// No environment additions for an invocation.
const NO_VARIABLES: &[(&str, &str)] = &[];

/// Runs the binary with a clean environment in a temporary directory.
fn run(root: &Path, invocation: &Invocation<'_>) -> Result<Output, Box<dyn std::error::Error>> {
    let mut command = Command::cargo_bin("mdast-check")?;
    command
        .env_clear()
        .current_dir(root)
        .env("HOME", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .args(invocation.arguments);
    for (name, value) in invocation.variables {
        command.env(name, value);
    }
    Ok(command.output()?)
}

/// The exit status of a finished process.
fn code(output: &Output) -> i32 {
    output.status.code().unwrap_or(-1)
}

/// A finished process's standard output.
fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// A finished process's standard error.
fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A temporary directory for one test.
fn temp_dir() -> Result<tempfile::TempDir, Box<dyn std::error::Error>> {
    Ok(tempfile::tempdir()?)
}

/// Runs an invocation in a fresh directory and checks its exit and streams.
fn assert_run(invocation: &Invocation<'_>, expected: Expected<'_>) {
    let dir = temp_dir().expect("a temporary directory is created");
    let output = run(dir.path(), invocation).expect("the binary runs");
    assert_eq!(
        code(&output),
        expected.exit,
        "{} must exit {}",
        expected.label,
        expected.exit
    );
    assert!(
        stdout(&output).is_empty(),
        "{} writes no stdout",
        expected.label
    );
    assert!(
        !stderr(&output).is_empty(),
        "{} explains itself on stderr",
        expected.label
    );
    if let Some(token) = expected.stderr_contains {
        assert!(
            stderr(&output).contains(token),
            "{} must name {token}: {}",
            expected.label,
            stderr(&output)
        );
    }
}

/// The expected outcome of a failing invocation.
#[derive(Clone, Copy)]
struct Expected<'a> {
    /// A label for assertion messages.
    label: &'a str,
    /// The exit code the run must produce.
    exit: i32,
    /// A token the standard error must contain, if any.
    stderr_contains: Option<&'a str>,
}

/// `--help` exits 0 and lists the subcommand on standard output.
#[test]
fn help_lists_the_validate_flags() {
    let dir = temp_dir().expect("a temporary directory is created");
    let invocation = Invocation {
        arguments: &["--help"],
        variables: NO_VARIABLES,
    };
    let output = run(dir.path(), &invocation).expect("the binary runs");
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
    let invocation = Invocation {
        arguments: &["validate", "--help"],
        variables: NO_VARIABLES,
    };
    let output = run(dir.path(), &invocation).expect("the binary runs");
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
    let invocation = Invocation {
        arguments: &["--version"],
        variables: NO_VARIABLES,
    };
    let output = run(dir.path(), &invocation).expect("the binary runs");
    assert_eq!(code(&output), 0, "version exits 0");
    assert!(
        stdout(&output).contains(env!("CARGO_PKG_VERSION")),
        "version prints the package version: {}",
        stdout(&output)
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

/// Simple invocation failures that need no files or environment.
#[test]
fn invalid_invocations_exit_2() {
    let cases = [
        InvalidCase {
            invocation: Invocation {
                arguments: &[],
                variables: NO_VARIABLES,
            },
            label: "a bare run",
            stderr_contains: None,
        },
        InvalidCase {
            invocation: Invocation {
                arguments: &["validate", "--colour"],
                variables: NO_VARIABLES,
            },
            label: "an unknown flag",
            stderr_contains: Some("--colour"),
        },
        InvalidCase {
            invocation: Invocation {
                arguments: &["validate", "--document", "article.md"],
                variables: NO_VARIABLES,
            },
            label: "a missing schema",
            stderr_contains: Some("schema"),
        },
        InvalidCase {
            invocation: Invocation {
                arguments: &[
                    "validate",
                    "--document",
                    "article.md",
                    "--schema",
                    "schema.json",
                    "--config",
                    "missing.toml",
                ],
                variables: NO_VARIABLES,
            },
            label: "a missing configuration file",
            stderr_contains: Some("missing.toml"),
        },
        InvalidCase {
            invocation: Invocation {
                arguments: &[
                    "validate",
                    "--document",
                    "article.md",
                    "--schema",
                    "schema.json",
                ],
                variables: &[("MDAST_CHECK_CMDS_VALIDATE_FAILFAST", "true")],
            },
            label: "a misspelt environment variable",
            stderr_contains: Some("MDAST_CHECK_CMDS_VALIDATE_FAILFAST"),
        },
    ];
    for case in &cases {
        assert_run(
            &case.invocation,
            Expected {
                label: case.label,
                exit: 2,
                stderr_contains: case.stderr_contains,
            },
        );
    }
}

/// One failing invocation built from in-memory arguments and variables.
struct InvalidCase<'a> {
    /// The invocation to run.
    invocation: Invocation<'a>,
    /// A label for assertion messages.
    label: &'a str,
    /// A token the standard error must contain, if any.
    stderr_contains: Option<&'a str>,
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
    let implicit = Invocation {
        arguments: &["validate", "--document", "article.md"],
        variables: NO_VARIABLES,
    };
    let output = run(dir.path(), &implicit).expect("the binary runs");
    assert_eq!(code(&output), 2, "an ambient file is not read");
    assert!(
        stderr(&output).contains("schema"),
        "the missing-schema message must report no schema: {}",
        stderr(&output)
    );

    let explicit = Invocation {
        arguments: &[
            "validate",
            "--document",
            "article.md",
            "--config",
            ".mdast-check.toml",
        ],
        variables: NO_VARIABLES,
    };
    let explicit_output = run(dir.path(), &explicit).expect("the binary runs");
    assert_eq!(
        code(&explicit_output),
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
    let invocation = Invocation {
        arguments: &[
            "validate",
            "--document",
            "article.md",
            "--schema",
            "schema.json",
        ],
        variables: NO_VARIABLES,
    };
    let output = run(dir.path(), &invocation).expect("the binary runs");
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

/// Help follows the selected locale and falls back to English.
#[test]
fn help_follows_locale() {
    let cases = [
        LocaleCase {
            locale: "C",
            expected: "Markdown document",
        },
        LocaleCase {
            locale: "ja_JP.UTF-8",
            expected: "検証",
        },
        LocaleCase {
            locale: "zz_ZZ.UTF-8",
            expected: "Markdown document",
        },
    ];
    for case in cases {
        let dir = temp_dir().expect("a temporary directory is created");
        let invocation = Invocation {
            arguments: &["validate", "--help"],
            variables: &[("LANG", case.locale)],
        };
        let output = run(dir.path(), &invocation).expect("the binary runs");
        assert_eq!(code(&output), 0, "LANG={} help exits 0", case.locale);
        assert!(
            stdout(&output).contains(case.expected),
            "LANG={} must render {:?}: {}",
            case.locale,
            case.expected,
            stdout(&output)
        );
    }
}

/// One locale and the help text it must render.
struct LocaleCase {
    /// The `LANG` value to set.
    locale: &'static str,
    /// A substring the help must contain.
    expected: &'static str,
}
