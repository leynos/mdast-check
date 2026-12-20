//! `mdast-check`: validate a Markdown document's abstract syntax tree against a
//! JSON Schema document.
//!
//! The crate is split along a hexagonal boundary. The application core
//! (`app`) holds domain types and the validation-pipeline port and performs no
//! `clap`, configuration-file, Fluent, filesystem I/O, or terminal work; its
//! input path values use `camino::Utf8PathBuf` without performing I/O. The
//! driving adapter (`cli`) parses arguments, layers configuration, and renders
//! messages. The driven adapter (`pipeline`) implements the port. [`outcome`]
//! owns the stable exit-code table.
//!
//! This milestone delivers the outcome contract, the application core's value
//! types and pipeline port, the `validate` command surface and configuration
//! layers, and the placeholder driven adapter; later roadmap items add the
//! validation stages.
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::outcome::RunOutcome;
//!
//! assert_eq!(RunOutcome::Success.exit_code(), 0, "success must exit 0");
//! ```

pub mod app;
pub mod cli;
pub mod outcome;
pub mod pipeline;
