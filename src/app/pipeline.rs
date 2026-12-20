//! The validation-pipeline port and its failure classification.
//!
//! The pipeline is the driven side of the hexagon: the CLI asks it to validate
//! one input and maps the result to a [`RunOutcome`]. [`PipelineFailure`]
//! exposes the approved failure-to-outcome classification through
//! [`PipelineFailure::outcome`], while the binary converts outcomes to process
//! exit codes. This milestone defines only the boundary, because the schema
//! loader, Markdown parser, and validator arrive in roadmap items 1.2.1 to
//! 1.3.2.
//!
//! [`PipelineFailure`] is deliberately provisional: its `Display` output is
//! diagnostic text for logs and error sources, while every message the CLI
//! prints is rendered from the message catalogue, so the failure still only
//! says which category it belongs to. Roadmap item 1.1.2 replaces this enum
//! with the crate's error taxonomy.
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::app::pipeline::{PipelineFailure, Verdict};
//! use mdast_check::outcome::RunOutcome;
//!
//! assert_eq!(
//!     PipelineFailure::Schema.outcome(),
//!     RunOutcome::SchemaFailure,
//!     "a schema failure must map to the schema outcome",
//! );
//! assert_eq!(Verdict::Valid, Verdict::Valid, "a valid verdict equals itself");
//! ```

use crate::outcome::RunOutcome;

/// The outcome of validating one document against one schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The document satisfies the schema.
    Valid,
    /// The document does not satisfy the schema.
    Invalid,
}

/// Why the pipeline could not produce a verdict.
///
/// Provisional: roadmap item 1.1.2 replaces this with the crate's error
/// taxonomy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PipelineFailure {
    /// The schema document is invalid or unsupported.
    #[error("the schema document is invalid or unsupported")]
    Schema,
    /// The Markdown document could not be parsed.
    #[error("the Markdown document could not be parsed")]
    MarkdownParse,
    /// An unexpected internal failure, classified by kind.
    #[error("internal pipeline failure: {0}")]
    Internal(InternalFailureKind),
}

/// The kinds of internal failure the pipeline can report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InternalFailureKind {
    /// The validation pipeline is not implemented in this release.
    #[error("validation is unavailable in this release")]
    ValidationUnavailable,
}

impl PipelineFailure {
    /// Returns the run outcome this failure maps to.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::app::pipeline::{InternalFailureKind, PipelineFailure};
    /// use mdast_check::outcome::RunOutcome;
    ///
    /// assert_eq!(
    ///     PipelineFailure::MarkdownParse.outcome(),
    ///     RunOutcome::MarkdownParseFailure,
    ///     "a parse failure must map to the Markdown outcome",
    /// );
    /// assert_eq!(
    ///     PipelineFailure::Internal(InternalFailureKind::ValidationUnavailable).outcome(),
    ///     RunOutcome::InternalFailure,
    ///     "an internal failure must map to the internal outcome",
    /// );
    /// ```
    #[must_use]
    pub const fn outcome(&self) -> RunOutcome {
        match self {
            Self::Schema => RunOutcome::SchemaFailure,
            Self::MarkdownParse => RunOutcome::MarkdownParseFailure,
            Self::Internal(_) => RunOutcome::InternalFailure,
        }
    }
}

/// Validates Markdown documents against schemas.
///
/// The trait is provisional. Later roadmap items extend [`ValidationInput`]
/// and add structured failures; this release's only implementation is the
/// placeholder in [`crate::pipeline`].
///
/// [`ValidationInput`]: crate::app::settings::ValidationInput
pub trait ValidationPipeline {
    /// Runs schema loading, parsing, and validation for one input.
    ///
    /// # Errors
    ///
    /// Returns a [`PipelineFailure`] when no verdict can be produced: the
    /// schema is unusable, the Markdown will not parse, or an internal failure
    /// occurred.
    fn validate(
        &self,
        input: &crate::app::settings::ValidationInput,
    ) -> Result<Verdict, PipelineFailure>;
}

#[cfg(test)]
mod tests {
    //! Failure-to-outcome mapping tests.

    use rstest::rstest;

    use super::{InternalFailureKind, PipelineFailure};
    use crate::outcome::RunOutcome;

    /// Each failure maps to the outcome the design's table names.
    #[rstest]
    #[case::schema(PipelineFailure::Schema, RunOutcome::SchemaFailure)]
    #[case::markdown_parse(PipelineFailure::MarkdownParse, RunOutcome::MarkdownParseFailure)]
    #[case::internal(
        PipelineFailure::Internal(InternalFailureKind::ValidationUnavailable),
        RunOutcome::InternalFailure
    )]
    fn failure_outcomes_match_the_table(
        #[case] failure: PipelineFailure,
        #[case] expected: RunOutcome,
    ) {
        assert_eq!(
            failure.outcome(),
            expected,
            "failure {failure:?} must map to {expected:?}"
        );
    }
}
