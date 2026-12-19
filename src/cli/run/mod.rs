//! The in-process run boundary: parse, resolve, validate, and report.
//!
//! [`run`] takes the argument vector, an injected environment, injected
//! streams, an injected pipeline, and injected catalogues, and returns exactly
//! one [`RunOutcome`]. Nothing here reads the process or the terminal, so a
//! test can drive every outcome and every language in-process.
//!
//! Stages, stopping early on any failure before the pipeline:
//!
//! 1. resolve the locale and build the localizer;
//! 2. parse the arguments, handling help and version;
//! 3. resolve and check the configuration layers;
//! 4. call the pipeline once;
//! 5. report the outcome through the single reporting function.
//!
//! Help and version go to standard output and exit `0`; every diagnostic goes
//! to standard error. A failed write to standard output while printing help or
//! version yields `5`; a failed write to standard error leaves the decided
//! status unchanged, because there is nowhere left to report the failure.
//!
//! # Examples
//!
//! ```rust
//! use std::io;
//!
//! use mdast_check::cli::l10n::Catalogues;
//! use mdast_check::cli::run::{RunContext, Streams, run};
//! use mdast_check::outcome::RunOutcome;
//! use mdast_check::pipeline::PendingPipeline;
//! use ortho_config::MapEnv;
//!
//! let env = MapEnv::new();
//! let mut stdout = Vec::new();
//! let mut stderr = Vec::new();
//! let mut context = RunContext {
//!     env: &env,
//!     streams: Streams { stdout: &mut stdout, stderr: &mut stderr },
//!     pipeline: &PendingPipeline,
//!     catalogues: &Catalogues::shipped(),
//! };
//! let outcome = run(["mdast-check", "validate", "--document", "a.md", "--schema", "s.json"], &mut context);
//! assert_eq!(outcome, RunOutcome::InternalFailure);
//! ```

use std::io::Write;

use ortho_config::{EnvSource, LocalizeCmd, ScanEnvSource};

use crate::app::pipeline::ValidationPipeline;
use crate::cli::args::{Cli, Command};
use crate::cli::config::{self, Sources};
use crate::cli::error::InvocationError;
use crate::cli::l10n::{
    Catalogues, MessageId, build_localizer, render, render_with, resolve_locale,
};
use crate::outcome::RunOutcome;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_env;
#[cfg(test)]
mod tests_io;
#[cfg(test)]
mod tests_localized;
#[cfg(test)]
mod tests_localized_config;
#[cfg(test)]
mod tests_property;

/// Where a run writes its two streams.
///
/// The CLI never touches the terminal directly; `main` supplies the locked
/// standard streams and tests supply buffers.
pub struct Streams<'a> {
    /// Standard output, for help and version.
    pub stdout: &'a mut dyn Write,
    /// Standard error, for every diagnostic.
    pub stderr: &'a mut dyn Write,
}

/// The injected environment: named lookups and prefix scans.
///
/// `ortho_config`'s two traits are combined here so a run takes one object.
/// `ProcessEnv` is supplied by `main`; tests supply `MapEnv` or a recording
/// wrapper.
pub trait RunEnvironment: EnvSource + ScanEnvSource {}

impl<T: EnvSource + ScanEnvSource> RunEnvironment for T {}

/// Everything a run needs besides its arguments.
pub struct RunContext<'a> {
    /// The injected environment.
    pub env: &'a dyn RunEnvironment,
    /// The output streams.
    pub streams: Streams<'a>,
    /// The validation pipeline.
    pub pipeline: &'a dyn ValidationPipeline,
    /// The message catalogues.
    pub catalogues: &'a Catalogues,
}

/// Runs one invocation and returns its outcome.
///
/// # Examples
///
/// ```rust
/// use mdast_check::cli::l10n::Catalogues;
/// use mdast_check::cli::run::{RunContext, Streams, run};
/// use mdast_check::outcome::RunOutcome;
/// use mdast_check::pipeline::PendingPipeline;
/// use ortho_config::MapEnv;
///
/// let env = MapEnv::new();
/// let mut stdout = Vec::new();
/// let mut stderr = Vec::new();
/// let mut context = RunContext {
///     env: &env,
///     streams: Streams { stdout: &mut stdout, stderr: &mut stderr },
///     pipeline: &PendingPipeline,
///     catalogues: &Catalogues::shipped(),
/// };
/// assert_eq!(run(["mdast-check", "--help"], &mut context), RunOutcome::Success);
/// ```
#[must_use]
pub fn run<I, T>(args: I, context: &mut RunContext<'_>) -> RunOutcome
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
{
    let language = resolve_locale(context.env, context.catalogues);
    let localizer = build_localizer(&language, context.catalogues);

    match parse(args, localizer.as_ref()) {
        Ok(Parsed::Display { text }) => display(&text, &mut *context.streams.stdout),
        Ok(Parsed::Validate {
            args: validate_args,
        }) => validate_and_report(&validate_args, context, localizer.as_ref()),
        Err(error) => {
            write_diagnostic(&mut *context.streams.stderr, &error, localizer.as_ref()).ok();
            RunOutcome::InvalidInvocation
        }
    }
}

/// The result of a successful parse.
enum Parsed {
    /// A help or version request, whose localized text is ready to print.
    Display { text: String },
    /// A `validate` invocation.
    Validate {
        args: Box<crate::cli::args::ValidateArgs>,
    },
}

/// Parses the arguments, localizing help, version, and errors.
///
/// The command tree is built from [`Cli::command`] and given a help template
/// whose headings come from the catalogue, because `clap` hard-codes "Usage:"
/// and the section headings. `parse_localized_command` then localizes the
/// command metadata and the errors in one pass.
fn parse<I, T>(args: I, localizer: &dyn ortho_config::Localizer) -> Result<Parsed, InvocationError>
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
{
    let command = localized_command(localizer);
    match ortho_config::parse_localized_command::<Cli, _, _>(command, args, localizer) {
        Ok((cli, _matches)) => {
            let Command::Validate(validate_args) = cli.command;
            Ok(Parsed::Validate {
                args: Box::new(validate_args),
            })
        }
        Err(error) => display_request(error),
    }
}

/// Builds the command tree with catalogue-derived help headings.
///
/// `clap`'s `{usage-heading}` token is fixed English, so the template omits it
/// and writes the localized usage heading as literal text before `{usage}`. The
/// option and command headings are assigned directly, because `clap` appends
/// the colon itself and would otherwise fall back to its English defaults. The
/// result is localized before parsing.
#[must_use]
pub(crate) fn localized_command(localizer: &dyn ortho_config::Localizer) -> clap::Command {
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

/// Turns a `clap` error into a display request when it asks for help or
/// version, and an invocation error otherwise.
fn display_request(error: clap::Error) -> Result<Parsed, InvocationError> {
    if ortho_config::is_display_request(&error) {
        return Ok(Parsed::Display {
            text: error.to_string(),
        });
    }
    Err(InvocationError::usage(error))
}

/// Replaces `clap`'s English error tail with the catalogue's "try help" line.
///
/// Only the first line is localized by `ortho_config`; the tail is `clap`'s
/// usage block followed by "For more information, try '--help'.". The raw
/// localized error already carries `clap`'s English `error: ` prefix, which is
/// stripped here so the caller can add the catalogue's own diagnostic prefix
/// once.
fn render_error_tail(error: &clap::Error, localizer: &dyn ortho_config::Localizer) -> String {
    let message = usage_error_message(error, localizer);
    format!("{message}\n{}", render(localizer, MessageId::TryHelp))
}

/// Returns the localized first line of a `clap` usage error.
///
/// `clap` reports an option that was given without a value as `InvalidValue`
/// with an empty value, and a numeric value parser reports an empty attached
/// value as `ValueValidation`; `ortho_config` drops empty contexts, so its
/// catalogue lookup fails and leaves the English `clap` sentence in place. This
/// function recognizes both shapes and renders the catalogue's missing-value
/// message instead.
#[must_use]
pub(crate) fn usage_error_message(
    error: &clap::Error,
    localizer: &dyn ortho_config::Localizer,
) -> String {
    if let Some(argument) = missing_value_argument(error) {
        return render_with(
            localizer,
            MessageId::MissingValue,
            &[("argument", argument)],
        );
    }
    let rendered = error.to_string();
    let first = rendered.lines().next().unwrap_or_default();
    first.strip_prefix("error: ").unwrap_or(first).to_owned()
}

/// Returns the argument named by an empty value error, if this is one.
fn missing_value_argument(error: &clap::Error) -> Option<&str> {
    if !matches!(
        error.kind(),
        clap::error::ErrorKind::InvalidValue | clap::error::ErrorKind::ValueValidation
    ) {
        return None;
    }
    let is_empty = matches!(
        error.get(clap::error::ContextKind::InvalidValue),
        Some(clap::error::ContextValue::String(value)) if value.is_empty()
    );
    if !is_empty {
        return None;
    }
    match error.get(clap::error::ContextKind::InvalidArg) {
        Some(clap::error::ContextValue::String(argument)) => Some(argument.as_str()),
        _ => None,
    }
}

/// Writes help or version, treating a failed write as an internal failure.
fn display(text: &str, stdout: &mut dyn Write) -> RunOutcome {
    if stdout.write_all(text.as_bytes()).is_err() || stdout.flush().is_err() {
        return RunOutcome::InternalFailure;
    }
    RunOutcome::Success
}

/// Resolves configuration, calls the pipeline once, and reports the outcome.
fn validate_and_report(
    args: &crate::cli::args::ValidateArgs,
    context: &mut RunContext<'_>,
    localizer: &dyn ortho_config::Localizer,
) -> RunOutcome {
    let sources = Sources {
        env: context.env,
        scan: context.env,
    };
    let resolved = match config::resolve(args, &sources) {
        Ok(resolved) => resolved,
        Err(error) => {
            write_diagnostic(&mut *context.streams.stderr, &error, localizer).ok();
            return RunOutcome::InvalidInvocation;
        }
    };
    let outcome = pipeline_outcome(context.pipeline, &resolved);
    report(outcome, &resolved.report, context, localizer)
}

/// Calls the pipeline and maps its result to an outcome.
fn pipeline_outcome(pipeline: &dyn ValidationPipeline, resolved: &config::Resolved) -> RunOutcome {
    match pipeline.validate(&resolved.input) {
        Ok(crate::app::pipeline::Verdict::Valid) => RunOutcome::Success,
        Ok(crate::app::pipeline::Verdict::Invalid) => RunOutcome::ValidationFailed,
        Err(failure) => failure.outcome(),
    }
}

/// The single reporting point for a pipeline outcome.
///
/// The resolved [`crate::app::settings::ReportOptions`] are passed here so
/// later roadmap items (2.1.2, 2.2.1, 2.2.2) can render diagnostics, honour
/// `--quiet`, `--fail-fast`, and `--max-errors`, and emit the JSON envelope.
/// Today the placeholder failure is reported regardless of those options.
fn report(
    outcome: RunOutcome,
    _report_options: &crate::app::settings::ReportOptions,
    context: &mut RunContext<'_>,
    localizer: &dyn ortho_config::Localizer,
) -> RunOutcome {
    if outcome == RunOutcome::InternalFailure {
        let message = render(localizer, MessageId::ValidationUnavailable);
        let text = format!("{}\n", diagnostic_line(localizer, &message));
        context.streams.stderr.write_all(text.as_bytes()).ok();
        context.streams.stderr.flush().ok();
    }
    outcome
}

/// Writes one invocation error to standard error.
fn write_diagnostic(
    stderr: &mut dyn Write,
    error: &InvocationError,
    localizer: &dyn ortho_config::Localizer,
) -> std::io::Result<()> {
    let text = diagnostic(error, localizer);
    stderr.write_all(text.as_bytes())?;
    stderr.flush()
}

/// Renders an invocation error as either `clap`'s localized text or a
/// catalogue message, inside the catalogue's diagnostic prefix.
fn diagnostic(error: &InvocationError, localizer: &dyn ortho_config::Localizer) -> String {
    let message = diagnostic_message(error, localizer);
    format!("{}\n", diagnostic_line(localizer, &message))
}

/// Renders the inner message of an invocation error without its diagnostic
/// prefix, so the localized text can be checked separately from the wrapper.
fn diagnostic_message(error: &InvocationError, localizer: &dyn ortho_config::Localizer) -> String {
    error.usage_error().map_or_else(
        || {
            error.message().map_or_else(String::new, |message| {
                render_with_arguments(localizer, message, &error.arguments())
            })
        },
        |usage| render_error_tail(usage, localizer),
    )
}

/// Wraps one localized message in the catalogue's diagnostic prefix.
fn diagnostic_line(localizer: &dyn ortho_config::Localizer, message: &str) -> String {
    render_with(localizer, MessageId::Diagnostic, &[("message", message)])
}

/// Renders a catalogue message with owned interpolation values.
///
/// The argument names are static literals, as `LocalizationArgs` requires, and
/// the values stay borrowed here because `render_with` copies them.
fn render_with_arguments(
    localizer: &dyn ortho_config::Localizer,
    message: MessageId,
    arguments: &[(&'static str, String)],
) -> String {
    let borrowed: Vec<(&'static str, &str)> = arguments
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    render_with(localizer, message, &borrowed)
}
