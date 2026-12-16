//! `mdast-check`: validate a Markdown document's abstract syntax tree against a
//! JSON Schema document.
//!
//! The crate is split along a hexagonal boundary. The application core
//! (`app`) holds domain types and the validation-pipeline port and knows
//! nothing of `clap`, configuration files, Fluent, the filesystem, or the
//! terminal. The driving adapter (`cli`) parses arguments, layers
//! configuration, and renders messages. The driven adapter (`pipeline`)
//! implements the port. [`outcome`] owns the stable exit-code table.
//!
//! This milestone establishes the outcome contract, the application core's
//! value types and pipeline port, and the placeholder driven adapter; later
//! roadmap items add the command surface, configuration, and validation
//! stages.
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::outcome::RunOutcome;
//!
//! assert_eq!(RunOutcome::Success.exit_code(), 0);
//! ```

pub mod app;
pub mod cli;
pub mod outcome;
pub mod pipeline;
