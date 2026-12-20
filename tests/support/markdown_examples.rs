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
        /// The unrecognized language tag.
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
    let mut loader = Loader::new(markdown);
    loader.run()
}

/// The lines and extraction state for one document.
struct Loader<'a> {
    /// The source lines, split without terminators.
    lines: Vec<&'a str>,
    /// Examples found so far.
    examples: Vec<Example>,
    /// The identifier from the most recent marker, awaiting its fence.
    pending: Option<String>,
}

impl<'a> Loader<'a> {
    /// Splits `markdown` into the state used by one extraction pass.
    fn new(markdown: &'a str) -> Self {
        Self {
            lines: markdown.lines().collect(),
            examples: Vec::new(),
            pending: None,
        }
    }

    /// Walks the lines and returns the examples collected.
    fn run(&mut self) -> Result<Vec<Example>, ExampleError> {
        let mut index = 0;
        while let Some(current) = self.lines.get(index).copied() {
            index = self.advance(index, current)?;
        }
        Ok(std::mem::take(&mut self.examples))
    }

    /// Consumes one source line, returning the index of the next line to read.
    fn advance(&mut self, index: usize, current: &'a str) -> Result<usize, ExampleError> {
        let line_number = index + 1;
        let line = current.trim();
        if let Some(identifier) = marker_identifier(line) {
            if identifier.is_empty() {
                return Err(ExampleError::MissingIdentifier { line: line_number });
            }
            self.pending = Some(identifier);
            return Ok(index + 1);
        }
        if let Some(opening) = fence_opening(line) {
            let (example, next) = self.read_example(index, opening)?;
            self.add_example(example)?;
            return Ok(next);
        }
        self.pending = None;
        Ok(index + 1)
    }

    /// Reads one fenced example whose opening fence is at `index`.
    fn read_example(
        &mut self,
        index: usize,
        opening: Fence,
    ) -> Result<(Example, usize), ExampleError> {
        let line_number = index + 1;
        let identifier = self
            .pending
            .take()
            .ok_or(ExampleError::Unmarked { line: line_number })?;
        if !matches!(opening.language.as_str(), "sh" | "toml" | "text") {
            return Err(ExampleError::UnknownLanguage {
                line: line_number,
                language: opening.language,
            });
        }
        let (body, next) = self.fence_body(index + 1, line_number, &opening)?;
        Ok((
            Example {
                identifier,
                language: opening.language,
                body,
            },
            next,
        ))
    }

    /// Appends an example unless its identifier is already present.
    fn add_example(&mut self, example: Example) -> Result<(), ExampleError> {
        if self
            .examples
            .iter()
            .any(|existing| existing.identifier == example.identifier)
        {
            return Err(ExampleError::Duplicate {
                identifier: example.identifier,
            });
        }
        self.examples.push(example);
        Ok(())
    }

    /// Collects a fenced body until a closing fence matching `opening`.
    fn fence_body(
        &self,
        start: usize,
        fence_line: usize,
        opening: &Fence,
    ) -> Result<(String, usize), ExampleError> {
        let mut body = Vec::new();
        let mut index = start;
        while let Some(current) = self.lines.get(index).copied() {
            if is_closing_fence(current.trim(), opening) {
                return Ok((body.join("\n"), index + 1));
            }
            body.push(current);
            index += 1;
        }
        Err(ExampleError::Unterminated { line: fence_line })
    }
}

/// One fence opener: its delimiter, length, and language tag.
struct Fence {
    /// The delimiter character, either a backtick or a tilde.
    delimiter: char,
    /// How many delimiter characters opened the fence.
    length: usize,
    /// The trimmed language tag after the delimiter.
    language: String,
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

/// Reads a fence opening line, returning its delimiter, length, and language.
fn fence_opening(line: &str) -> Option<Fence> {
    let delimiter = line.chars().next()?;
    if delimiter != '`' && delimiter != '~' {
        return None;
    }
    let length = line.chars().take_while(|c| *c == delimiter).count();
    if length < 3 {
        return None;
    }
    let language = line
        .chars()
        .skip(length)
        .collect::<String>()
        .trim()
        .to_owned();
    Some(Fence {
        delimiter,
        length,
        language,
    })
}

/// Returns whether `line` closes `opening`: same delimiter, at least as long,
/// and nothing but whitespace after it.
fn is_closing_fence(line: &str, opening: &Fence) -> bool {
    let count = line.chars().take_while(|c| *c == opening.delimiter).count();
    count >= opening.length && line.chars().skip(count).all(char::is_whitespace)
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
        assert_eq!(
            examples.first().map(|e| e.identifier.as_str()),
            Some("run"),
            "the marker identifier must be preserved"
        );
        assert_eq!(
            examples.first().map(|e| e.language.as_str()),
            Some("sh"),
            "the fence language must be preserved"
        );
        assert_eq!(
            examples.first().map(|e| e.body.as_str()),
            Some("mdast-check --help"),
            "the fence body must be extracted"
        );
    }

    /// A `~~~` fence is recognized.
    #[test]
    fn recognizes_tilde_fences() {
        let markdown = "<!-- tested-example: run -->\n~~~sh\nmdast-check --help\n~~~\n";
        let examples = load(markdown).expect("the document loads");
        assert_eq!(
            examples.first().map(|e| e.body.as_str()),
            Some("mdast-check --help"),
            "a tilde fence body must be extracted"
        );
    }

    /// A marker followed by prose does not apply to a later fence.
    #[test]
    fn rejects_marker_followed_by_prose() {
        let markdown = concat!(
            "<!-- tested-example: run -->\n",
            "Prose between the marker and the fence.\n",
            "```sh\n",
            "mdast-check --help\n",
            "```\n"
        );
        assert!(
            matches!(load(markdown), Err(ExampleError::Unmarked { line: 3 })),
            "a marker must immediately precede its fence"
        );
    }

    /// A tilde fence is not closed by a bare backtick fence.
    #[test]
    fn tilde_fence_ignores_backtick_delimiter() {
        let markdown = concat!(
            "<!-- tested-example: run -->\n",
            "~~~text\n",
            "```\n",
            "not closed\n",
            "~~~\n"
        );
        let examples = load(markdown).expect("the tilde fence is balanced");
        assert_eq!(
            examples.first().map(|e| e.body.as_str()),
            Some("```\nnot closed"),
            "a backtick line must not close a tilde fence"
        );
    }

    /// A shorter fence does not close a longer opening fence.
    #[test]
    fn shorter_fence_does_not_close_a_longer_fence() {
        let markdown = concat!(
            "<!-- tested-example: run -->\n",
            "````text\n",
            "```\n",
            "still inside\n",
            "````\n"
        );
        let examples = load(markdown).expect("the four-backtick fence is balanced");
        assert_eq!(
            examples.first().map(|e| e.body.as_str()),
            Some("```\nstill inside"),
            "a shorter fence must remain body text"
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
