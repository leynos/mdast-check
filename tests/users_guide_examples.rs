//! Runs every tested example in the user-facing documents.
//!
//! Each `sh` example is executed against the built binary with a clean
//! environment in a temporary directory seeded with the document's `toml`
//! examples. Each `text` example is the expected standard-error substring of
//! the preceding `sh` example. A document that marks an example the runner
//! cannot execute, or leaves a fence unmarked, fails here rather than drifting.

use std::path::Path;

use assert_cmd::Command;
use camino::Utf8Path;
use cap_std::ambient_authority;
use cap_std::fs_utf8::Dir;

#[path = "support/markdown_examples.rs"]
mod markdown_examples;

use markdown_examples::{Example, load};

/// The user-facing documents whose examples must run.
const DOCUMENTS: [(&str, &str); 2] = [
    ("users-guide", include_str!("../docs/users-guide.md")),
    ("readme", include_str!("../README.md")),
];

/// A test failure, as a message rather than a panic.
type TestError = Box<dyn std::error::Error>;

/// A test that either passes or reports a [`TestError`].
type TestResult = Result<(), TestError>;

/// Every document loads without an unmarked, unknown, or duplicate example.
#[test]
fn every_document_has_well_formed_examples() -> TestResult {
    for (name, document) in DOCUMENTS {
        let examples =
            load(document).map_err(|error| format!("{name} has a malformed example: {error}"))?;
        if examples.is_empty() {
            return Err(format!("{name} must contain at least one tested example").into());
        }
    }
    Ok(())
}

/// Every `sh` example runs against the binary.
#[test]
fn every_command_example_runs() -> TestResult {
    for (name, document) in DOCUMENTS {
        let examples = load(document)?;
        run_document(name, &examples)?;
    }
    Ok(())
}

/// Runs one document's examples in a fresh temporary directory.
fn run_document(name: &str, examples: &[Example]) -> TestResult {
    let dir = tempfile::tempdir()?;
    seed_toml_examples(dir.path(), examples)?;
    let mut index = 0;
    while let Some(example) = examples.get(index) {
        let expected_exit = expected_exit(name, example)?;
        if example.language != "sh" {
            index += 1;
            continue;
        }
        let expected = examples
            .get(index + 1)
            .filter(|next| next.language == "text")
            .map(|next| next.body.trim().to_owned());
        let Some(exit_code) = expected_exit else {
            return Err(format!(
                "{name}: sh example {} has no recorded exit code",
                example.identifier
            )
            .into());
        };
        run_command(name, dir.path(), example, exit_code, expected.as_deref())?;
        index += if expected.is_some() { 2 } else { 1 };
    }
    Ok(())
}

/// Returns the recorded exit code for a script example, or `None` for data.
fn expected_exit(name: &str, example: &Example) -> Result<Option<i32>, TestError> {
    let exit_code = match example.language.as_str() {
        "sh" => match example.identifier.as_str() {
            "readme-usage" | "first-run" | "stdin" | "config-run" | "env" | "override"
            | "boolean-off" => Some(5),
            "locale-japanese" | "locale-fallback" => Some(0),
            other => {
                return Err(format!("{name}: unknown sh example identifier {other}").into());
            }
        },
        "toml" => match example.identifier.as_str() {
            "config-file" | "config-extends" => None,
            other => {
                return Err(format!("{name}: unknown toml example identifier {other}").into());
            }
        },
        "text" => None,
        other => {
            return Err(format!("{name}: unknown example language {other}").into());
        }
    };
    Ok(exit_code)
}

/// Writes every `toml` example into the temporary directory.
///
/// Each example is written under its identifier; `config-file` is also written
/// as `mdast-check.toml`, the name the guide's `config-run` example passes to
/// `--config`. A minimal `base.toml` parent exists for the `config-extends`
/// example, which refers to one, and the document and schema the examples name
/// are created so the runs reach the placeholder rather than failing on the
/// configuration.
fn seed_toml_examples(root: &Path, examples: &[Example]) -> TestResult {
    let root = Utf8Path::from_path(root).ok_or("the temporary path is not UTF-8")?;
    let fs = Dir::open_ambient_dir(root, ambient_authority())?;
    fs.create_dir_all("docs")?;
    fs.create_dir_all("schema")?;
    fs.create_dir_all("schemas")?;
    fs.write("docs/article.md", "# Article\n")?;
    fs.write("schemas/article.json", "{}\n")?;
    fs.write("schema/article.json", "{}\n")?;
    fs.write(
        "base.toml",
        "[cmds.validate]\nschema = \"schema/article.json\"\n",
    )?;
    for example in examples.iter().filter(|example| example.language == "toml") {
        let name = format!("{}.toml", example.identifier);
        fs.write(name.as_str(), &example.body)?;
        if example.identifier == "config-file" {
            fs.write("mdast-check.toml", &example.body)?;
        }
    }
    Ok(())
}

/// Splits leading `NAME=value` tokens from the command and its arguments.
///
/// A user's guide example may set environment variables inline, as a shell
/// does; those reach the child through `Command::env`, not as arguments. Shell
/// metacharacters are rejected, because the runner executes no shell.
fn split_environment<'a>(
    tokens: impl Iterator<Item = &'a str>,
) -> (Vec<(String, String)>, Vec<String>) {
    let mut variables = Vec::new();
    let mut arguments = Vec::new();
    for token in tokens {
        if arguments.is_empty()
            && let Some((name, value)) = assignment(token)
        {
            variables.push((name, value));
            continue;
        }
        arguments.push(token.to_owned());
    }
    (variables, arguments)
}

/// Reads a leading `NAME=value` assignment, if `token` is one.
fn assignment(token: &str) -> Option<(String, String)> {
    let (name, value) = token.split_once('=')?;
    let is_name = !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
        && name.starts_with(|character: char| character.is_ascii_alphabetic() || character == '_');
    is_name.then(|| (name.to_owned(), value.to_owned()))
}

/// Runs one `sh` example and checks its optional expected stderr.
fn run_command(
    name: &str,
    root: &Path,
    example: &Example,
    expected_exit: i32,
    expected_stderr: Option<&str>,
) -> TestResult {
    let command_line = example.body.replace("\\\n", " ");
    let (variables, arguments) = split_environment(command_line.split_whitespace());
    let program = arguments.first().map_or("", String::as_str);
    if program != "target/debug/mdast-check" && program != "mdast-check" {
        return Err(format!(
            "{name}: example {} must invoke mdast-check, not {program}",
            example.identifier
        )
        .into());
    }
    let mut command = Command::cargo_bin("mdast-check")?;
    command
        .env_clear()
        .current_dir(root)
        .env("HOME", root)
        .args(arguments.iter().skip(1));
    for (variable, value) in variables {
        command.env(variable, value);
    }
    let output = command.output()?;
    let actual_exit = output.status.code().unwrap_or(-1);
    if actual_exit != expected_exit {
        return Err(format!(
            "{name}: example {} must exit {expected_exit}, got {actual_exit}",
            example.identifier
        )
        .into());
    }
    if let Some(expected) = expected_stderr {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !stderr.contains(expected) {
            return Err(format!(
                "{name}: example {} must print {expected:?}, got {stderr:?}",
                example.identifier
            )
            .into());
        }
    }
    Ok(())
}
