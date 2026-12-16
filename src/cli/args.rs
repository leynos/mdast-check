//! The `mdast-check validate` command surface.
//!
//! Every configurable field is an `Option<T>` with no `clap` default. That
//! makes "an absent flag contributes nothing" a property of the type: the
//! command-line layer is produced by `ortho_config::sanitize_value`, which drops
//! `None`, so an unsupplied flag cannot mask a value from the environment or a
//! file.
//!
//! Value checking is deliberately absent here. `clap` parsers would localize
//! their rejection through `clap`'s own error path, which cannot name the source
//! or offer the source-independent catalogue message; [`crate::cli::values`]
//! checks every source's raw text instead. The one exception is `--max-errors`,
//! which `clap` parses as an integer so a non-numeric value is an ordinary
//! localized parse error.
//!
//! Booleans follow `ortho_config`'s `--flag[=BOOL]` convention: a bare flag
//! means `true`, `--quiet=false` turns it off, and `--quiet false` is rejected
//! because the value must be attached with `=`.
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::cli::args::{Cli, Command};
//!
//! # fn parse() -> Result<(), clap::Error> {
//! let cli = Cli::try_parse_from(["mdast-check", "validate", "--document", "-"])?;
//! let Command::Validate(args) = cli.command;
//! assert_eq!(args.document.as_deref(), Some("-"));
//! assert_eq!(args.schema, None);
//! # Ok(())
//! # }
//! # parse().expect("the example arguments parse");
//! ```

use clap::{Args, Parser, Subcommand};

/// The root command.
#[derive(Debug, Parser)]
#[command(
    name = "mdast-check",
    bin_name = "mdast-check",
    version,
    disable_help_subcommand = true,
    hide_possible_values = true
)]
/// The root command tree.
pub struct Cli {
    /// The subcommand to run.
    #[command(subcommand)]
    pub command: Command,
}

/// The subcommands `mdast-check` accepts.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Validate one Markdown document against a schema.
    #[command(name = "validate")]
    Validate(ValidateArgs),
}

/// The arguments of the `validate` subcommand.
///
/// Every field is optional here; the values are resolved from all sources and
/// required-ness is checked after merging, so a `schema` supplied by a file or
/// the environment is just as valid as one supplied by `--schema`.
#[derive(Args, Debug, Default)]
pub struct ValidateArgs {
    /// Markdown document to validate; `-` reads standard input.
    #[arg(long)]
    pub document: Option<String>,
    /// Schema document to validate against.
    #[arg(long)]
    pub schema: Option<String>,
    /// Force the schema language instead of inferring it.
    #[arg(long = "schema-format")]
    pub schema_format: Option<String>,
    /// Configuration file to read settings from.
    #[arg(long)]
    pub config: Option<String>,
    /// Choose the diagnostic format.
    #[arg(long)]
    pub format: Option<String>,
    /// Stop after the first renderable validation failure.
    #[arg(
        long,
        value_name = "BOOL",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "true"
    )]
    pub fail_fast: Option<String>,
    /// Cap the number of reported validation failures.
    #[arg(long = "max-errors")]
    pub max_errors: Option<usize>,
    /// Suppress success output.
    #[arg(
        long,
        value_name = "BOOL",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "true"
    )]
    pub quiet: Option<String>,
}

#[cfg(test)]
mod tests {
    //! Command-surface tests.

    use clap::{CommandFactory, Parser};
    use rstest::rstest;

    use super::{Cli, Command};

    /// The derive describes a valid command tree.
    #[test]
    fn command_tree_is_valid() {
        Cli::command().debug_assert();
    }

    /// A bare boolean flag means `true`.
    #[test]
    fn bare_boolean_flag_is_true() {
        let cli = Cli::try_parse_from(["mdast-check", "validate", "--quiet"])
            .expect("the arguments parse");
        let Command::Validate(args) = cli.command;
        assert_eq!(
            args.quiet.as_deref(),
            Some("true"),
            "a bare --quiet must mean true"
        );
    }

    /// `--quiet=false` is accepted and `--quiet false` is rejected.
    #[test]
    fn boolean_value_must_use_equals() {
        let cli = Cli::try_parse_from(["mdast-check", "validate", "--quiet=false"])
            .expect("the equals form parses");
        let Command::Validate(args) = cli.command;
        assert_eq!(args.quiet.as_deref(), Some("false"), "the value is carried");

        let rejected = Cli::try_parse_from(["mdast-check", "validate", "--quiet", "false"]);
        assert!(
            rejected.is_err(),
            "--quiet false must be rejected because the value needs `=`"
        );
    }

    /// Every documented flag parses into its field.
    #[rstest]
    #[case::document(&["--document", "a.md"], "document", Some("a.md"))]
    #[case::schema(&["--schema", "s.json"], "schema", Some("s.json"))]
    #[case::schema_format(&["--schema-format", "json"], "schema_format", Some("json"))]
    #[case::config(&["--config", "c.toml"], "config", Some("c.toml"))]
    #[case::format(&["--format", "json"], "format", Some("json"))]
    #[case::fail_fast(&["--fail-fast"], "fail_fast", Some("true"))]
    #[case::quiet(&["--quiet"], "quiet", Some("true"))]
    fn flags_parse_into_fields(
        #[case] extra: &[&str],
        #[case] field: &str,
        #[case] expected: Option<&str>,
    ) {
        let mut argv = vec!["mdast-check", "validate"];
        argv.extend_from_slice(extra);
        let cli = Cli::try_parse_from(argv).expect("the arguments parse");
        let Command::Validate(args) = cli.command;
        let actual = match field {
            "document" => args.document,
            "schema" => args.schema,
            "schema_format" => args.schema_format,
            "config" => args.config,
            "format" => args.format,
            "fail_fast" => args.fail_fast,
            "quiet" => args.quiet,
            other => panic!("unknown field {other}"),
        };
        assert_eq!(
            actual.as_deref(),
            expected,
            "flag {field} must parse into its field"
        );
    }

    /// No subcommand is an error, not a help request.
    #[test]
    fn missing_subcommand_is_an_error() {
        let error = Cli::try_parse_from(["mdast-check"]).expect_err("a subcommand is required");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingSubcommand,
            "a bare invocation reports a missing subcommand"
        );
    }

    /// An unknown flag is rejected and names itself.
    #[test]
    fn unknown_flag_is_rejected() {
        let error = Cli::try_parse_from(["mdast-check", "validate", "--colour"])
            .expect_err("an unknown flag is rejected");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::UnknownArgument,
            "an unknown flag reports UnknownArgument"
        );
    }
}
