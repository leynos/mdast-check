//! Loader for tested examples in user-facing Markdown documents.
//!
//! A user-facing document marks each fenced example with
//! `<!-- tested-example: <identifier> -->` on the line before the fence. This
//! module finds those fences and returns `(identifier, language, body)`, so a
//! test can run the shipped text rather than a copied fixture.
//!
//! Recognised languages are `sh` (one `mdast-check` command), `toml` (a
//! configuration file), and `text` (an expected standard-error substring for
//! the preceding `sh` example). Any other fence language, an unmarked fence, or
//! a duplicate identifier is an error, so a document cannot silently contain an
//! unchecked example.

/// Why a document's examples could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum ExampleError {
    /// A marker named no identifier.
    #[error("line {line}: tested-example marker has no identifier")]
    MissingIdentifier {
        /// The line the marker was on.
        line: usize,
    },
    /// A fenced block ends the document without a closing fence.
    #[error("line {line}: fenced block is not terminated")]
    Unterminated {
        /// The line the fence opened on.
        line: usize,
    },
    /// Two examples share an identifier.
    #[error("duplicate tested-example identifier {identifier:?}")]
    Duplicate {
        /// The repeated identifier.
        identifier: String,
    },
    /// A fenced block has no preceding marker.
    #[error("line {line}: fenced block is not preceded by a tested-example marker")]
    Unmarked {
        /// The line the fence opened on.
        line: usize,
    },
    /// A fenced block uses a language the loader cannot run.
    #[error("line {line}: unknown example language {language:?}")]
    UnknownLanguage {
        /// The line the fence opened on.
        line: usize,
        /// The unrecognised language tag.
        language: String,
    },
}

/// One tested example.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Example {
    /// The stable identifier from the marker.
    pub identifier: String,
    /// The fence's language tag.
    pub language: String,
    /// The fenced body, without the fences.
    pub body: String,
}

/// Extracts every tested example from `markdown`.
///
/// # Errors
///
/// Returns the first [`ExampleError`] the document contains.
pub fn load(markdown: &str) -> Result<Vec<Example>, ExampleError> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut examples: Vec<Example> = Vec::new();
    let mut pending: Option<String> = None;
    let mut index = 0;
    while let Some(current) = lines.get(index) {
        let line_number = index + 1;
        let line = current.trim();
        if let Some(identifier) = marker_identifier(line) {
            if identifier.is_empty() {
                return Err(ExampleError::MissingIdentifier { line: line_number });
            }
            pending = Some(identifier);
            index += 1;
            continue;
        }
        if let Some(language) = fence_language(line) {
            let identifier = pending
                .take()
                .ok_or(ExampleError::Unmarked { line: line_number })?;
            if !matches!(language.as_str(), "sh" | "toml" | "text") {
                return Err(ExampleError::UnknownLanguage {
                    line: line_number,
                    language,
                });
            }
            let (body, next) = fence_body(&lines, index + 1, line_number)?;
            if examples
                .iter()
                .any(|example| example.identifier == identifier)
            {
                return Err(ExampleError::Duplicate { identifier });
            }
            examples.push(Example {
                identifier,
                language,
                body,
            });
            index = next;
            continue;
        }
        index += 1;
    }
    Ok(examples)
}

/// Reads a marker line, returning its identifier.
fn marker_identifier(line: &str) -> Option<String> {
    let inner = line
        .strip_prefix("<!--")
        .and_then(|rest| rest.strip_suffix("-->"))
        .map(str::trim)?;
    let identifier = inner.strip_prefix("tested-example:")?.trim().to_owned();
    Some(identifier)
}

/// Reads a fence opening line, returning its language.
fn fence_language(line: &str) -> Option<String> {
    let rest = line
        .strip_prefix("```")
        .or_else(|| line.strip_prefix("~~~"))?;
    Some(rest.trim().to_owned())
}

/// Collects a fenced body until its closing fence.
fn fence_body(
    lines: &[&str],
    start: usize,
    fence_line: usize,
) -> Result<(String, usize), ExampleError> {
    let mut body = Vec::new();
    let mut index = start;
    while let Some(current) = lines.get(index) {
        let line = current.trim();
        if line == "```" || line == "~~~" {
            return Ok((body.join("\n"), index + 1));
        }
        body.push(*current);
        index += 1;
    }
    Err(ExampleError::Unterminated { line: fence_line })
}

#[cfg(test)]
mod tests {
    //! Loader unit tests.

    use super::{ExampleError, load};

    /// A marked `sh` example is extracted.
    #[test]
    fn extracts_a_marked_example() {
        let markdown = "<!-- tested-example: run -->\n```sh\nmdast-check --help\n```\n";
        let examples = load(markdown).expect("the document loads");
        assert_eq!(examples.len(), 1, "one example is extracted");
        assert_eq!(examples.first().map(|e| e.identifier.as_str()), Some("run"));
        assert_eq!(examples.first().map(|e| e.language.as_str()), Some("sh"));
        assert_eq!(
            examples.first().map(|e| e.body.as_str()),
            Some("mdast-check --help")
        );
    }

    /// A `~~~` fence is recognised.
    #[test]
    fn recognises_tilde_fences() {
        let markdown = "<!-- tested-example: run -->\n~~~sh\nmdast-check --help\n~~~\n";
        let examples = load(markdown).expect("the document loads");
        assert_eq!(
            examples.first().map(|e| e.body.as_str()),
            Some("mdast-check --help")
        );
    }

    /// An unmarked fence is rejected.
    #[test]
    fn rejects_an_unmarked_fence() {
        let markdown = "```sh\nmdast-check --help\n```\n";
        assert!(
            matches!(load(markdown), Err(ExampleError::Unmarked { .. })),
            "an unmarked fence must be rejected"
        );
    }

    /// An unknown language is rejected.
    #[test]
    fn rejects_an_unknown_language() {
        let markdown = "<!-- tested-example: run -->\n```python\nprint(1)\n```\n";
        assert!(
            matches!(load(markdown), Err(ExampleError::UnknownLanguage { .. })),
            "an unknown language must be rejected"
        );
    }

    /// A duplicate identifier is rejected.
    #[test]
    fn rejects_a_duplicate_identifier() {
        let markdown = concat!(
            "<!-- tested-example: run -->\n```sh\none\n```\n",
            "<!-- tested-example: run -->\n```sh\ntwo\n```\n"
        );
        assert!(
            matches!(load(markdown), Err(ExampleError::Duplicate { .. })),
            "a duplicate identifier must be rejected"
        );
    }

    /// An unterminated fence is rejected.
    #[test]
    fn rejects_an_unterminated_fence() {
        let markdown = "<!-- tested-example: run -->\n```sh\nmdast-check --help\n";
        assert!(
            matches!(load(markdown), Err(ExampleError::Unterminated { .. })),
            "an unterminated fence must be rejected"
        );
    }
}
