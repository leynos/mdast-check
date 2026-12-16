//! Application core: domain value types and the validation-pipeline port.
//!
//! Everything here is free of `clap`, `ortho_config`, Fluent, filesystem, and
//! terminal types. The core describes *what* a validation run needs; the
//! driving adapter in [`crate::cli`] decides *how* those values are gathered
//! and the driven adapter in [`crate::pipeline`] performs the work.
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::app::settings::{DocumentSource, OutputFormat, ReportOptions};
//! use mdast_check::app::settings::SchemaFormat;
//!
//! let source = DocumentSource::from_argument("-");
//! assert!(matches!(source, DocumentSource::Stdin));
//! assert_eq!(OutputFormat::Human.as_str(), "human");
//! assert_eq!(SchemaFormat::Json.as_str(), "json");
//! let options = ReportOptions::defaults();
//! assert_eq!(options.format, OutputFormat::Human);
//! ```

pub mod pipeline;
pub mod settings;
