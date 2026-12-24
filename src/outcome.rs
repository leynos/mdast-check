//! Stable process exit outcomes for one `mdast-check` run.
//!
//! Every code path that can end a run returns exactly one [`RunOutcome`], and
//! the binary turns it into the process exit status. Keeping the mapping in one
//! place means the design's exit-code table is defined once and can be checked
//! exhaustively, rather than being reconstructed at each failure site.
//!
//! The codes mirror the CLI design's exit-code table:
//!
//! - `0` success: the document satisfied the schema;
//! - `1` validation failed: the document does not satisfy the schema;
//! - `2` invalid invocation or configuration;
//! - `3` the schema document is invalid or unsupported;
//! - `4` Markdown parsing failed;
//! - `5` unexpected internal failure.
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::outcome::RunOutcome;
//!
//! assert_eq!(RunOutcome::Success.exit_code(), 0, "success must exit 0");
//! assert_eq!(RunOutcome::InvalidInvocation.exit_code(), 2, "invalid invocation must exit 2");
//! assert_ne!(
//!     RunOutcome::Success.exit_code(),
//!     RunOutcome::ValidationFailed.exit_code(),
//!     "success and validation failure must have distinct codes",
//! );
//! ```

/// The single outcome of one `mdast-check` run.
///
/// Each variant maps to one process exit code through [`RunOutcome::exit_code`],
/// and [`RunOutcome::ALL`] lists every variant so tests can check the table is
/// complete and that the codes are pairwise distinct.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RunOutcome {
    /// The document satisfied the schema.
    Success,
    /// The document does not satisfy the schema.
    ValidationFailed,
    /// The command line or configuration was invalid.
    InvalidInvocation,
    /// The schema document is invalid or unsupported.
    SchemaFailure,
    /// The Markdown document could not be parsed.
    MarkdownParseFailure,
    /// An unexpected internal failure occurred.
    InternalFailure,
}

impl RunOutcome {
    /// Every outcome, in code order.
    ///
    /// Tests iterate this so a new variant cannot be added without a matching
    /// exit-code row and a distinctness check.
    pub const ALL: [Self; 6] = [
        Self::Success,
        Self::ValidationFailed,
        Self::InvalidInvocation,
        Self::SchemaFailure,
        Self::MarkdownParseFailure,
        Self::InternalFailure,
    ];

    /// Returns the stable process exit code for this outcome.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::outcome::RunOutcome;
    ///
    /// assert_eq!(RunOutcome::SchemaFailure.exit_code(), 3, "schema failure must exit 3");
    /// assert_eq!(
    ///     RunOutcome::MarkdownParseFailure.exit_code(),
    ///     4,
    ///     "Markdown parse failure must exit 4",
    /// );
    /// assert_eq!(RunOutcome::InternalFailure.exit_code(), 5, "internal failure must exit 5");
    /// ```
    #[must_use]
    pub const fn exit_code(self) -> u8 {
        match self {
            Self::Success => 0,
            Self::ValidationFailed => 1,
            Self::InvalidInvocation => 2,
            Self::SchemaFailure => 3,
            Self::MarkdownParseFailure => 4,
            Self::InternalFailure => 5,
        }
    }
}

impl From<RunOutcome> for std::process::ExitCode {
    fn from(outcome: RunOutcome) -> Self {
        Self::from(outcome.exit_code())
    }
}

#[cfg(test)]
mod tests {
    //! Exit-code table and distinctness tests.

    use std::collections::HashSet;

    use rstest::rstest;

    use super::RunOutcome;

    /// Each outcome's code matches the design's exit-code table.
    #[rstest]
    #[case::success(RunOutcome::Success, 0)]
    #[case::validation_failed(RunOutcome::ValidationFailed, 1)]
    #[case::invalid_invocation(RunOutcome::InvalidInvocation, 2)]
    #[case::schema_failure(RunOutcome::SchemaFailure, 3)]
    #[case::markdown_parse_failure(RunOutcome::MarkdownParseFailure, 4)]
    #[case::internal_failure(RunOutcome::InternalFailure, 5)]
    fn exit_codes_match_design(#[case] outcome: RunOutcome, #[case] expected: u8) {
        assert_eq!(
            outcome.exit_code(),
            expected,
            "outcome {outcome:?} must map to exit code {expected}"
        );
    }

    /// The six codes are pairwise distinct and only success is `0`.
    #[test]
    fn codes_are_distinct_and_zero_only_for_success() {
        let codes: Vec<u8> = RunOutcome::ALL.iter().map(|o| o.exit_code()).collect();
        let unique: HashSet<u8> = codes.iter().copied().collect();
        assert_eq!(
            unique.len(),
            RunOutcome::ALL.len(),
            "every outcome must map to a distinct exit code, got {codes:?}"
        );
        for outcome in RunOutcome::ALL {
            assert_eq!(
                outcome.exit_code() == 0,
                outcome == RunOutcome::Success,
                "only Success may map to 0, but {outcome:?} maps to {}",
                outcome.exit_code()
            );
        }
    }

    /// `ALL` lists every variant exactly once.
    #[test]
    fn all_lists_every_variant_once() {
        let unique: HashSet<RunOutcome> = RunOutcome::ALL.into_iter().collect();
        assert_eq!(
            unique.len(),
            RunOutcome::ALL.len(),
            "ALL must not repeat a variant, got {:?}",
            RunOutcome::ALL
        );
    }

    /// `ExitCode` inherits the table through `From`.
    #[rstest]
    #[case::success(RunOutcome::Success)]
    #[case::internal_failure(RunOutcome::InternalFailure)]
    fn exit_code_conversion_uses_the_table(#[case] outcome: RunOutcome) {
        let code = std::process::ExitCode::from(outcome);
        let rendered = format!("{code:?}");
        assert_eq!(
            rendered,
            format!("{:?}", std::process::ExitCode::from(outcome.exit_code())),
            "ExitCode conversion must use exit_code()"
        );
    }
}
