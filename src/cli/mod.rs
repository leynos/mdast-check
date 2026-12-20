//! Driving adapter: the command line.
//!
//! This layer alone uses `clap`, `ortho_config`, Fluent, and the catalogues. It
//! parses arguments, layers configuration, resolves the locale, and renders
//! every message, then hands the application core a [`ValidationInput`] and
//! maps the pipeline's result to a [`RunOutcome`].
//!
//! [`ValidationInput`]: crate::app::settings::ValidationInput
//! [`RunOutcome`]: crate::outcome::RunOutcome
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::cli::l10n::MessageId;
//!
//! assert_eq!(
//!     MessageId::MissingSchema.as_str(),
//!     "mdast-check-msg-missing-schema",
//!     "the missing-schema identifier must match the catalogue",
//! );
//! ```

pub mod args;
pub(crate) mod config;
pub(crate) mod error;
pub mod l10n;
pub mod run;
pub mod values;

pub use l10n::{Catalogues, MessageId};
pub use run::{RunContext, RunEnvironment, Streams, run};
