//! Driven adapter: the validation pipeline.
//!
//! This release ships only [`PendingPipeline`], which reports that validation
//! is not implemented. Roadmap item 1.3.2 replaces it with the real pipeline
//! (schema loading in 1.3.1, parsing in 1.2.1, validation in 1.3.2), and the
//! end-to-end test `placeholder_pipeline_exits_5_until_1_3_2` fails once a
//! correct run starts exiting `0`.
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::app::pipeline::{InternalFailureKind, PipelineFailure};
//! use mdast_check::pipeline::PendingPipeline;
//!
//! let failure = PendingPipeline.report();
//! assert_eq!(
//!     failure,
//!     PipelineFailure::Internal(InternalFailureKind::ValidationUnavailable),
//!     "the placeholder must report validation as unavailable",
//! );
//! ```

use crate::app::pipeline::{InternalFailureKind, PipelineFailure, ValidationPipeline, Verdict};
use crate::app::settings::ValidationInput;

/// The placeholder pipeline shipped until roadmap item 1.3.2.
///
/// It never claims a document is valid. Reporting success would tell CI that an
/// unchecked document passed, and reporting an invocation error would blame a
/// correct command line, so it reports an internal failure instead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PendingPipeline;

impl PendingPipeline {
    /// The failure this placeholder always reports.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::app::pipeline::{InternalFailureKind, PipelineFailure};
    /// use mdast_check::pipeline::PendingPipeline;
    ///
    /// assert_eq!(
    ///     PendingPipeline.report(),
    ///     PipelineFailure::Internal(InternalFailureKind::ValidationUnavailable),
    ///     "the placeholder must report validation as unavailable",
    /// );
    /// ```
    #[must_use]
    pub const fn report(self) -> PipelineFailure {
        PipelineFailure::Internal(InternalFailureKind::ValidationUnavailable)
    }
}

impl ValidationPipeline for PendingPipeline {
    fn validate(&self, _input: &ValidationInput) -> Result<Verdict, PipelineFailure> {
        Err(self.report())
    }
}

#[cfg(test)]
mod tests {
    //! Placeholder behaviour tests.

    use camino::Utf8PathBuf;

    use super::PendingPipeline;
    use crate::app::pipeline::{InternalFailureKind, PipelineFailure, ValidationPipeline};
    use crate::app::settings::{DocumentSource, ValidationInput};

    /// The placeholder fails every input with the internal failure.
    #[test]
    fn pending_pipeline_never_reports_a_verdict() {
        let input = ValidationInput {
            document: DocumentSource::Path(Utf8PathBuf::from("article.md")),
            schema: Utf8PathBuf::from("schema.json"),
            schema_format: None,
            fail_fast: false,
        };
        let result = PendingPipeline.validate(&input);
        assert_eq!(
            result,
            Err(PipelineFailure::Internal(
                InternalFailureKind::ValidationUnavailable
            )),
            "the placeholder must report the internal failure, not a verdict"
        );
    }
}
