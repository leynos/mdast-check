//! Runs every tested example in the user-facing documents.
//!
//! Each `sh` example is executed against the built binary with a clean
//! environment in a temporary directory seeded with the document's `toml`
//! examples. Each `text` example is the expected standard-error substring of
//! the preceding `sh` example. A document that marks an example the runner
//! cannot execute, or leaves a fence unmarked, fails here rather than drifting.

mod support;

use std::path::Path;

use assert_cmd::Command;

use support::markdown_examples::{Example, load};

/// The user-facing documents whose examples must run.
const DOCUMENTS: [(&str, &str); 2] = [
    ("users-guide", include_str!("../docs/users-guide.md")),
    ("readme", include_str!("../README.md")),
];

/// A test failure, as a message rather than a panic.
type TestResult = Result<(), Box<dyn std::error::Error>>;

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
    while index < examples.len() {
        let example = &examples[index];
        if example.language != "sh" {
            index += 1;
            continue;
        }
        let expected = examples
            .get(index + 1)
            .filter(|next| next.language == "text")
            .map(|next| next.body.trim().to_owned());
        run_command(name, dir.path(), example, expected.as_deref())?;
        index += if expected.is_some() { 2 } else { 1 };
    }
    Ok(())
}

/// Writes every `toml` example into the temporary directory.
fn seed_toml_examples(root: &Path, examples: &[Example]) -> TestResult {
    for example in examples.iter().filter(|example| example.language == "toml") {
        std::fs::write(
            root.join(format!("{}.toml", example.identifier)),
            &example.body,
        )?;
    }
    Ok(())
}

/// Runs one `sh` example and checks its optional expected stderr.
fn run_command(
    name: &str,
    root: &Path,
    example: &Example,
    expected_stderr: Option<&str>,
) -> TestResult {
    let mut tokens = example.body.split_whitespace();
    let program = tokens.next().unwrap_or_default();
    if program != "target/debug/mdast-check" && program != "mdast-check" {
        return Err(format!(
            "{name}: example {} must invoke mdast-check, not {program}",
            example.identifier
        )
        .into());
    }
    let output = Command::cargo_bin("mdast-check")?
        .env_clear()
        .current_dir(root)
        .env("HOME", root)
        .args(tokens)
        .output()?;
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
