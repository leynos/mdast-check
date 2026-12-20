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
//! use clap::Parser as _;
//! use mdast_check::cli::args::{Cli, Command};
//!
//! # fn parse() -> Result<(), clap::Error> {
//! let cli = Cli::try_parse_from(["mdast-check", "validate", "--document", "-"])?;
//! let Command::Validate(args) = cli.command;
//! assert_eq!(
//!     args.document.as_deref(),
//!     Some("-"),
//!     "the document argument must remain \"-\""
//! );
//! assert_eq!(args.schema, None, "an omitted schema must stay unset");
//! # Ok(())
//! # }
//! # parse().expect("the example arguments parse");
//! ```

use clap::{ArgAction, Args, Parser, Subcommand};
use ortho_config::{LocalizeCmd, Localizer};

use crate::cli::l10n::{MessageId, render};

/// Builds the command tree with catalogue-derived help headings.
///
/// `clap`'s `{usage-heading}` token is fixed English, so the template omits it
/// and writes the localized usage heading as literal text before `{usage}`. The
/// option and command headings are assigned directly, because `clap` appends
/// the colon itself and would otherwise fall back to its English defaults. The
/// result is localized before parsing.
#[must_use]
pub(crate) fn localized_command(localizer: &dyn Localizer) -> clap::Command {
    let usage = render(localizer, MessageId::HelpHeadingUsage);
    let options = render(localizer, MessageId::HelpHeadingOptions);
    let commands = render(localizer, MessageId::HelpHeadingCommands);
    let template =
        format!("{{about-with-newline}}\n{usage}: {{usage}}\n\n{{all-args}}{{after-help}}");
    let mut command = <Cli as clap::CommandFactory>::command();
    command = apply_headings(command, &template, &options, &commands);
    for subcommand in command.get_subcommands_mut() {
        *subcommand = apply_headings(subcommand.clone(), &template, &options, &commands);
    }
    command.with_base("mdast-check").localize(localizer)
}

/// Applies the localized help template and headings to one command.
fn apply_headings(
    command: clap::Command,
    template: &str,
    options: &str,
    commands: &str,
) -> clap::Command {
    command
        .help_template(template.to_owned())
        .subcommand_help_heading(commands.to_owned())
        .mut_args(|arg| arg.help_heading(options.to_owned()))
}

/// The root command tree.
#[derive(Debug, Parser)]
#[command(
    name = "mdast-check",
    bin_name = "mdast-check",
    version,
    propagate_version = true,
    disable_help_subcommand = true,
    disable_help_flag = true,
    disable_version_flag = true,
    hide_possible_values = true
)]
pub struct Cli {
    /// The subcommand to run.
    #[command(subcommand)]
    pub command: Command,
    /// Print help.
    #[arg(short = 'h', long = "help", action = ArgAction::Help, help = "Print help.")]
    pub help: Option<bool>,
    /// Print version.
    #[arg(short = 'V', long = "version", action = ArgAction::Version, help = "Print version.")]
    pub version: Option<bool>,
}

/// The subcommands `mdast-check` accepts.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Validate one Markdown document against a schema.
    #[command(
        name = "validate",
        disable_help_flag = true,
        disable_version_flag = true
    )]
    Validate(ValidateArgs),
}

/// The arguments of the `validate` subcommand.
///
/// Every configurable field is optional here; the values are resolved from all
/// sources and required-ness is checked after merging, so a `schema` supplied
/// by a file or the environment is just as valid as one supplied by
/// `--schema`. `--document` is command-line only and required by `clap`.
#[derive(Args, Debug, Default)]
pub struct ValidateArgs {
    /// Markdown document to validate; `-` reads standard input.
    #[arg(long, required = true)]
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
    /// Print help.
    #[arg(short = 'h', long = "help", action = ArgAction::Help, help = "Print help.")]
    pub help: Option<bool>,
    /// Print version.
    #[arg(short = 'V', long = "version", action = ArgAction::Version, help = "Print version.")]
    pub version: Option<bool>,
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
        let cli = Cli::try_parse_from(["mdast-check", "validate", "--document", "a.md", "--quiet"])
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
        let cli = Cli::try_parse_from([
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--quiet=false",
        ])
        .expect("the equals form parses");
        let Command::Validate(args) = cli.command;
        assert_eq!(args.quiet.as_deref(), Some("false"), "the value is carried");

        let rejected = Cli::try_parse_from([
            "mdast-check",
            "validate",
            "--document",
            "a.md",
            "--quiet",
            "false",
        ]);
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
        if field != "document" {
            argv.extend(["--document", "article.md"]);
        }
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
            clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand,
            "a bare invocation reports the missing subcommand"
        );
        assert!(
            !ortho_config::is_display_request(&error),
            "a missing subcommand is an error, not a help or version request"
        );
    }

    /// The explicit help and version flags request display, not a parse error.
    #[test]
    fn explicit_help_and_version_request_display() {
        let help = Cli::try_parse_from(["mdast-check", "validate", "--help"])
            .expect_err("--help is not a command");
        assert_eq!(
            help.kind(),
            clap::error::ErrorKind::DisplayHelp,
            "--help must request help"
        );
        let version = Cli::try_parse_from(["mdast-check", "validate", "--version"])
            .expect_err("--version is not a command");
        assert_eq!(
            version.kind(),
            clap::error::ErrorKind::DisplayVersion,
            "validate --version must request the version"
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
