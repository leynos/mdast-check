//! Domain value types describing one validation run.
//!
//! These types are produced by the CLI adapter after configuration is merged
//! and checked, and consumed by the validation-pipeline port. They hold no I/O;
//! `serde` derives describe their data shape only. `ReportOptions` carries the
//! approved reporting inputs that later presentation stages consume, while the
//! CLI reporting boundary owns output rendering.
//!
//! # Examples
//!
//! ```rust
//! use std::num::NonZeroUsize;
//!
//! use mdast_check::app::settings::{
//!     DocumentSource, OutputFormat, ReportOptions, SchemaFormat, ValidationInput,
//! };
//! use camino::Utf8PathBuf;
//!
//! let input = ValidationInput {
//!     document: DocumentSource::Path(Utf8PathBuf::from("article.md")),
//!     schema: Utf8PathBuf::from("schema.json"),
//!     schema_format: Some(SchemaFormat::Json),
//!     fail_fast: false,
//! };
//! assert_eq!(input.schema.as_str(), "schema.json", "the schema path is kept verbatim");
//!
//! let options = ReportOptions {
//!     format: OutputFormat::Json,
//!     max_errors: NonZeroUsize::new(3),
//!     quiet: true,
//! };
//! assert_eq!(
//!     options.max_errors.map(|n| n.get()),
//!     Some(3),
//!     "the max_errors cap must round-trip through the options",
//! );
//! ```

use std::num::NonZeroUsize;

use camino::Utf8PathBuf;
use serde::{Deserialize, Serialize};

/// Where the Markdown document for a run comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentSource {
    /// Read the document from standard input (the `-` argument).
    Stdin,
    /// Read the document from the named path.
    Path(Utf8PathBuf),
}

impl DocumentSource {
    /// Classifies a non-empty `--document` value.
    ///
    /// A value of exactly `-` selects standard input; every other value is a
    /// path. The caller has already rejected an empty value, because an empty
    /// path is a value-check failure rather than a source choice.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use camino::Utf8PathBuf;
    ///
    /// use mdast_check::app::settings::DocumentSource;
    ///
    /// assert_eq!(
    ///     DocumentSource::from_argument("-"),
    ///     DocumentSource::Stdin,
    ///     "a dash must select standard input",
    /// );
    /// assert_eq!(
    ///     DocumentSource::from_argument("notes.md"),
    ///     DocumentSource::Path(Utf8PathBuf::from("notes.md")),
    ///     "a path argument must select that path",
    /// );
    /// ```
    #[must_use]
    pub fn from_argument(value: &str) -> Self {
        if value == "-" {
            Self::Stdin
        } else {
            Self::Path(Utf8PathBuf::from(value))
        }
    }
}

/// How the schema document should be parsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SchemaFormat {
    /// A JSON Schema document.
    Json,
    /// An experimental Markdoc-native schema document.
    Markdoc,
}

impl SchemaFormat {
    /// The accepted spelling for this format.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::app::settings::SchemaFormat;
    ///
    /// assert_eq!(SchemaFormat::Json.as_str(), "json", "JSON spells as json");
    /// assert_eq!(SchemaFormat::Markdoc.as_str(), "markdoc", "Markdoc spells as markdoc");
    /// ```
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Markdoc => "markdoc",
        }
    }

    /// Parses an accepted spelling, returning `None` for anything else.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::app::settings::SchemaFormat;
    ///
    /// assert_eq!(
    ///     SchemaFormat::parse("markdoc"),
    ///     Some(SchemaFormat::Markdoc),
    ///     "markdoc must parse to Markdoc",
    /// );
    /// assert_eq!(SchemaFormat::parse("yaml"), None, "yaml is not a schema format");
    /// ```
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "json" => Some(Self::Json),
            "markdoc" => Some(Self::Markdoc),
            _ => None,
        }
    }
}

/// How validation results should be rendered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    /// Human-readable diagnostics.
    #[default]
    Human,
    /// A machine-readable JSON envelope.
    Json,
}

impl OutputFormat {
    /// The accepted spelling for this format.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::app::settings::OutputFormat;
    ///
    /// assert_eq!(OutputFormat::Human.as_str(), "human", "human spells as human");
    /// assert_eq!(OutputFormat::Json.as_str(), "json", "JSON spells as json");
    /// ```
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Json => "json",
        }
    }

    /// Parses an accepted spelling, returning `None` for anything else.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::app::settings::OutputFormat;
    ///
    /// assert_eq!(
    ///     OutputFormat::parse("human"),
    ///     Some(OutputFormat::Human),
    ///     "human must parse to Human",
    /// );
    /// assert_eq!(OutputFormat::parse("yaml"), None, "yaml is not an output format");
    /// ```
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "human" => Some(Self::Human),
            "json" => Some(Self::Json),
            _ => None,
        }
    }
}

/// Everything the validation pipeline needs to validate one document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationInput {
    /// Where the Markdown document comes from.
    pub document: DocumentSource,
    /// The schema document to validate against.
    pub schema: Utf8PathBuf,
    /// An explicit schema format, or `None` to infer it later.
    pub schema_format: Option<SchemaFormat>,
    /// Stop after the first renderable validation failure.
    pub fail_fast: bool,
}

/// Output choices that shape how results are rendered.
///
/// This release resolves and checks these values, and later roadmap items
/// (2.1.2, 2.2.1, 2.2.2) give them behaviour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReportOptions {
    /// Diagnostic output format.
    pub format: OutputFormat,
    /// Cap on reported validation failures.
    pub max_errors: Option<NonZeroUsize>,
    /// Suppress success output.
    pub quiet: bool,
}

impl ReportOptions {
    /// The built-in defaults: human output, no cap, not quiet.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use mdast_check::app::settings::{OutputFormat, ReportOptions};
    ///
    /// let defaults = ReportOptions::defaults();
    /// assert_eq!(defaults.format, OutputFormat::Human, "default format must be human");
    /// assert_eq!(defaults.max_errors, None, "there is no default error cap");
    /// assert!(!defaults.quiet, "default reporting must not be quiet");
    /// ```
    #[must_use]
    pub const fn defaults() -> Self {
        Self {
            format: OutputFormat::Human,
            max_errors: None,
            quiet: false,
        }
    }
}
