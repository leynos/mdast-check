//! Application core: domain value types and the validation-pipeline port.
//!
//! Everything here is free of `clap`, `ortho_config`, Fluent, terminal types,
//! and filesystem I/O. It uses the approved `camino::Utf8PathBuf` path value
//! type for input paths, while the driving adapter in [`crate::cli`] performs
//! file I/O and decides *how* values are gathered; the driven adapter in
//! [`crate::pipeline`] performs the validation work. Failure classification
//! maps to [`crate::outcome::RunOutcome`] through
//! [`crate::app::pipeline::PipelineFailure::outcome`].
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::app::settings::{DocumentSource, OutputFormat, ReportOptions};
//! use mdast_check::app::settings::SchemaFormat;
//!
//! let source = DocumentSource::from_argument("-");
//! assert!(matches!(source, DocumentSource::Stdin), "a dash selects standard input");
//! assert_eq!(OutputFormat::Human.as_str(), "human", "human is the human spelling");
//! assert_eq!(SchemaFormat::Json.as_str(), "json", "json is the JSON spelling");
//! let options = ReportOptions::defaults();
//! assert_eq!(options.format, OutputFormat::Human, "the default output format is human");
//! ```

pub mod pipeline;
pub mod settings;
