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
#[path = "support/shell_examples.rs"]
mod shell_examples;

use markdown_examples::{Example, load};
use shell_examples::{Invocation, parse_invocation};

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
    for (index, example) in examples.iter().enumerate() {
        let recorded_exit = expected_exit(name, example)?;
        if example.language != "sh" {
            continue;
        }
        let exit_code = recorded_exit.ok_or_else(|| {
            format!(
                "{name}: sh example {} has no recorded exit code",
                example.identifier
            )
        })?;
        let expected = expected_stderr(examples, index);
        run_command(&CommandRun {
            name,
            root: dir.path(),
            example,
            expected_exit: exit_code,
            expected_stderr: expected.as_deref(),
            expected_stdout: expected_stdout(example),
        })?;
    }
    Ok(())
}

/// Returns the expected stderr of the `sh` example at `index`, if recorded.
fn expected_stderr(examples: &[Example], index: usize) -> Option<String> {
    examples
        .get(index + 1)
        .filter(|next| next.language == "text")
        .map(|next| next.body.trim().to_owned())
}

/// Returns the recorded exit code for a script example, or `None` for data.
fn expected_exit(name: &str, example: &Example) -> Result<Option<i32>, TestError> {
    match example.language.as_str() {
        "sh" => shell_exit(name, example).map(Some),
        "toml" => toml_data(name, example),
        "text" => Ok(None),
        other => Err(format!("{name}: unknown example language {other}").into()),
    }
}

/// Returns the stdout substring a `sh` example must print, if any.
fn expected_stdout(example: &Example) -> Option<&'static str> {
    match example.identifier.as_str() {
        "locale-japanese" => Some("検証"),
        "locale-fallback" => Some("Markdown document"),
        _ => None,
    }
}

/// Returns the exit code of a named `sh` example.
fn shell_exit(name: &str, example: &Example) -> Result<i32, TestError> {
    match example.identifier.as_str() {
        "readme-usage" | "first-run" | "stdin" | "config-run" | "env" | "override"
        | "boolean-off" => Ok(5),
        "locale-japanese" | "locale-fallback" => Ok(0),
        other => Err(format!("{name}: unknown sh example identifier {other}").into()),
    }
}

/// Returns `Ok(None)` for a TOML data example, or an error for an unknown one.
fn toml_data(name: &str, example: &Example) -> Result<Option<i32>, TestError> {
    match example.identifier.as_str() {
        "config-file" | "config-extends" => Ok(None),
        other => Err(format!("{name}: unknown toml example identifier {other}").into()),
    }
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
    let utf8_root = Utf8Path::from_path(root).ok_or("the temporary path is not UTF-8")?;
    let fs = Dir::open_ambient_dir(utf8_root, ambient_authority())?;
    seed_inputs(&fs)?;
    for example in examples.iter().filter(|example| example.language == "toml") {
        write_example(&fs, example)?;
    }
    Ok(())
}

/// Creates the documents, schemas, and parent configuration the guide names.
fn seed_inputs(fs: &Dir) -> TestResult {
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
    Ok(())
}

/// Writes one TOML example, including the guide's `mdast-check.toml` copy.
fn write_example(fs: &Dir, example: &Example) -> TestResult {
    let name = format!("{}.toml", example.identifier);
    fs.write(name.as_str(), &example.body)?;
    if example.identifier == "config-file" {
        fs.write("mdast-check.toml", &example.body)?;
    }
    Ok(())
}

/// One `sh` example invocation and the behaviour it must produce.
struct CommandRun<'a> {
    /// The document the example came from.
    name: &'a str,
    /// The working directory the binary runs in.
    root: &'a Path,
    /// The example to execute.
    example: &'a Example,
    /// The exit code the run must produce.
    expected_exit: i32,
    /// An optional substring the standard error must contain.
    expected_stderr: Option<&'a str>,
    /// An optional substring standard output must contain.
    expected_stdout: Option<&'a str>,
}

/// Runs one `sh` example and checks its exit code, streams, and optional stderr.
fn run_command(run: &CommandRun<'_>) -> TestResult {
    let invocation = parse_invocation(&run.example.identifier, &run.example.body)?;
    let program = invocation.arguments.first().map_or("", String::as_str);
    if !is_mdast_check_program(program) {
        return Err(format!(
            "{}: example {} must invoke mdast-check, not {program}",
            run.name, run.example.identifier
        )
        .into());
    }
    let output = build_command(run.root, &invocation)?.output()?;
    check_output(run, &output)
}

/// Returns whether `program` names the `mdast-check` binary.
fn is_mdast_check_program(program: &str) -> bool {
    program == "target/debug/mdast-check" || program == "mdast-check"
}

/// Builds a command with a clean environment in `root`.
fn build_command(root: &Path, invocation: &Invocation) -> Result<Command, TestError> {
    let mut command = Command::cargo_bin("mdast-check")?;
    command
        .env_clear()
        .current_dir(root)
        .env("HOME", root)
        .args(invocation.arguments.iter().skip(1));
    for (variable, value) in &invocation.variables {
        command.env(variable, value);
    }
    Ok(command)
}

/// Checks a completed example's exit code and expected output streams.
fn check_output(run: &CommandRun<'_>, output: &std::process::Output) -> TestResult {
    let actual_exit = output.status.code().unwrap_or(-1);
    if actual_exit != run.expected_exit {
        return Err(format!(
            "{}: example {} must exit {}, got {actual_exit}",
            run.name, run.example.identifier, run.expected_exit
        )
        .into());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if let Some(expected) = run.expected_stderr
        && !stderr.contains(expected)
    {
        return Err(format!(
            "{}: example {} must print {expected:?} to standard error, got {stderr:?}",
            run.name, run.example.identifier
        )
        .into());
    }
    if run.expected_stdout.is_some() && !stderr.is_empty() {
        return Err(format!(
            "{}: example {} must not print to standard error, got {stderr:?}",
            run.name, run.example.identifier
        )
        .into());
    }
    if let Some(expected) = run.expected_stdout {
        let stdout = String::from_utf8_lossy(&output.stdout);
        if !stdout.contains(expected) {
            return Err(format!(
                "{}: example {} must print {expected:?} to standard output, got {stdout:?}",
                run.name, run.example.identifier
            )
            .into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Direct tests for example identifier validation.

    use super::{Example, expected_exit};

    /// Unknown data identifiers are rejected even though they are not run.
    #[test]
    fn unknown_toml_identifier_is_rejected() {
        let example = Example {
            identifier: "unknown-toml".to_owned(),
            language: "toml".to_owned(),
            body: "x = 1".to_owned(),
        };
        let error = expected_exit("guide", &example)
            .expect_err("an unknown TOML identifier must be rejected");
        assert!(
            error
                .to_string()
                .contains("unknown toml example identifier"),
            "unexpected error: {error}"
        );
    }
}
