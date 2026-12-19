//! Behavioural tests binding `tests/features/validate_command.feature`.
//!
//! Every scenario drives `mdast_check::cli::run` in-process with a scripted
//! pipeline, a `MapEnv` whose working directory is a per-scenario temporary
//! directory, and catalogues that include the pseudo-locale. No scenario reads
//! or changes the process environment, so scenarios run concurrently. Steps
//! return `Result` and use `?` rather than panicking.

use std::cell::RefCell;
use std::convert::Infallible;
use std::str::FromStr;

use cap_std::ambient_authority;
use cap_std::fs_utf8::Dir;
use mdast_check::app::pipeline::{
    InternalFailureKind, PipelineFailure, ValidationPipeline, Verdict,
};
use mdast_check::app::settings::{DocumentSource, ValidationInput};
use mdast_check::cli::Catalogues;
use mdast_check::cli::{RunContext, Streams, run};
use mdast_check::outcome::RunOutcome;
use ortho_config::MapEnv;
use rstest::fixture;
use rstest_bdd_macros::{given, then, when};

#[path = "support/markdown_examples.rs"]
mod markdown_examples;
#[path = "support/pseudo_locale.rs"]
mod pseudo_locale;

use markdown_examples::load;
use pseudo_locale::pseudo_locale_source;

/// The user's guide whose tested configuration example the BDD step reuses.
const USERS_GUIDE: &str = include_str!("../docs/users-guide.md");

/// The error type a step reports.
type StepError = Box<dyn std::error::Error>;

/// A Gherkin step argument with its surrounding quotes removed.
#[derive(Debug)]
struct Quoted(String);

impl FromStr for Quoted {
    type Err = Infallible;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Ok(Self(unquote(raw).to_owned()))
    }
}

impl Quoted {
    /// Consumes the value and returns the unquoted argument text.
    fn into_inner(self) -> String {
        self.0
    }
}

/// The world one scenario accumulates state in.
#[derive(Default)]
struct World {
    /// The pipeline's configured result.
    result: Option<Result<Verdict, PipelineFailure>>,
    /// How many times the pipeline ran.
    calls: usize,
    /// The last run's outcome, or `None` when the run produced no outcome.
    outcome: Option<RunOutcome>,
    /// The last run's standard output.
    stdout: String,
    /// The last run's standard error.
    stderr: String,
    /// The schema path the pipeline last received.
    schema: Option<String>,
    /// Whether the document came from standard input.
    from_stdin: bool,
    /// Whether fail-fast was disabled.
    fail_fast_disabled: bool,
    /// Environment variables to inject.
    variables: Vec<(String, String)>,
    /// A configuration file to write, as `(path, contents)`.
    config_file: Option<(String, String)>,
    /// Whether the pseudo-locale is installed.
    pseudo_locale: bool,
}

/// The per-scenario world fixture.
#[fixture]
fn world() -> World {
    World::default()
}

/// A recording pipeline that captures the input it received.
struct ScriptedPipeline {
    /// The result to report.
    result: Result<Verdict, PipelineFailure>,
    /// The input the pipeline received, if it ran.
    seen: RefCell<Option<ValidationInput>>,
    /// How many times the pipeline ran.
    calls: RefCell<usize>,
}

impl ValidationPipeline for ScriptedPipeline {
    fn validate(&self, input: &ValidationInput) -> Result<Verdict, PipelineFailure> {
        *self.calls.borrow_mut() += 1;
        *self.seen.borrow_mut() = Some(input.clone());
        self.result
    }
}

/// The English catalogue text.
fn english_source() -> String {
    include_str!("../locales/en/messages.ftl").to_owned()
}

/// Maps a scenario-outline outcome name to a pipeline result.
fn result_for(outcome: &str) -> Result<Result<Verdict, PipelineFailure>, StepError> {
    let result = match outcome {
        "the document valid" => Ok(Verdict::Valid),
        "the document invalid" => Ok(Verdict::Invalid),
        "a schema failure" => Err(PipelineFailure::Schema),
        "a Markdown parse failure" => Err(PipelineFailure::MarkdownParse),
        "an internal failure" => Err(PipelineFailure::Internal(
            InternalFailureKind::ValidationUnavailable,
        )),
        other => return Err(format!("unknown outcome {other}").into()),
    };
    Ok(result)
}

/// Builds the catalogues a scenario uses, including the pseudo-locale if asked.
fn catalogues_for(pseudo: bool) -> Result<Catalogues, StepError> {
    if !pseudo {
        return Ok(Catalogues::shipped());
    }
    let english = english_source();
    Catalogues::from_sources(vec![
        (ortho_config::langid!("en"), english.clone()),
        (ortho_config::langid!("qaa"), pseudo_locale_source(&english)),
    ])
    .map_err(Into::into)
}

/// Runs the argument string in-process and records the observations.
fn execute(world: &mut World, arguments: &str) -> Result<(), StepError> {
    let dir = tempfile::tempdir()?;
    if let Some((path, contents)) = &world.config_file {
        let root = camino::Utf8Path::from_path(dir.path())
            .ok_or("the temporary directory path is not UTF-8")?;
        let fs = Dir::open_ambient_dir(root, ambient_authority())?;
        if let Some(parent) = camino::Utf8Path::new(path).parent()
            && !parent.as_str().is_empty()
        {
            fs.create_dir_all(parent)?;
        }
        fs.write(path.as_str(), contents)?;
    }
    let mut env = MapEnv::new().with_current_dir(dir.path());
    for (name, value) in &world.variables {
        env.insert(name.as_str(), value.as_str());
    }
    let catalogues = catalogues_for(world.pseudo_locale)?;

    let result = world.result.unwrap_or(Ok(Verdict::Valid));
    let mut argv = vec!["mdast-check".to_owned()];
    argv.extend(arguments.split_whitespace().map(str::to_owned));
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let (outcome, calls, seen) = {
        let pipeline = ScriptedPipeline {
            result,
            seen: RefCell::new(None),
            calls: RefCell::new(0),
        };
        let mut context = RunContext {
            env: &env,
            streams: Streams {
                stdout: &mut stdout,
                stderr: &mut stderr,
            },
            pipeline: &pipeline,
            catalogues: &catalogues,
        };
        let outcome = run(argv, &mut context);
        let calls = *pipeline.calls.borrow();
        let seen = pipeline.seen.borrow().clone();
        (outcome, calls, seen)
    };
    world.outcome = Some(outcome);
    world.calls = calls;
    world.stdout = String::from_utf8_lossy(&stdout).into_owned();
    world.stderr = String::from_utf8_lossy(&stderr).into_owned();
    if let Some(seen_input) = seen {
        world.schema = Some(seen_input.schema.to_string());
        world.from_stdin = matches!(seen_input.document, DocumentSource::Stdin);
        world.fail_fast_disabled = !seen_input.fail_fast;
    }
    Ok(())
}

#[given("a validation pipeline that reports {outcome}")]
fn pipeline_reports(world: &mut World, outcome: Quoted) -> Result<(), StepError> {
    let outcome_text = outcome.into_inner();
    world.result = Some(result_for(&outcome_text)?);
    Ok(())
}

#[given("the tested configuration example {identifier} is installed as {path}")]
fn tested_configuration_example(
    world: &mut World,
    identifier: Quoted,
    path: Quoted,
) -> Result<(), StepError> {
    let name = identifier.into_inner();
    let examples = load(USERS_GUIDE)?;
    let example = examples
        .iter()
        .find(|example| example.language == "toml" && example.identifier == name)
        .ok_or_else(|| format!("no tested toml example named {name}"))?;
    world.config_file = Some((path.into_inner(), example.body.clone()));
    Ok(())
}

#[given("a configuration file {path} with schema {schema}")]
fn configuration_file_with_schema(world: &mut World, path: Quoted, schema: Quoted) {
    let path_text = path.into_inner();
    let schema_text = schema.into_inner();
    world.config_file = Some((
        path_text,
        format!("[cmds.validate]\nschema = \"{schema_text}\"\n"),
    ));
}

#[given("a configuration file {path} with fail_fast {value}")]
fn configuration_file_with_fail_fast(world: &mut World, path: Quoted, value: bool) {
    let path_text = path.into_inner();
    world.config_file = Some((path_text, format!("[cmds.validate]\nfail_fast = {value}\n")));
}

#[given("the environment variable {name} is {value}")]
fn environment_variable(world: &mut World, name: Quoted, value: Quoted) {
    world
        .variables
        .push((name.into_inner(), value.into_inner()));
}

#[given("the pseudo-locale catalogue is installed")]
fn pseudo_locale_installed(world: &mut World) {
    world.pseudo_locale = true;
}

/// Removes the quotes a Gherkin step uses to delimit its argument.
fn unquote(arguments: &str) -> &str {
    arguments
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(arguments)
}

#[when("the user runs {arguments}")]
fn user_runs(world: &mut World, arguments: Quoted) -> Result<(), StepError> {
    let arguments_text = arguments.into_inner();
    execute(world, &arguments_text)
}

#[then("the exit code is {code}")]
fn exit_code(world: &World, code: u8) -> Result<(), StepError> {
    let outcome = world.outcome.ok_or("the scenario did not run a command")?;
    if outcome.exit_code() != code {
        return Err(format!("the run must exit {code}, got {}", outcome.exit_code()).into());
    }
    Ok(())
}

#[then("the pipeline was called once")]
fn pipeline_called_once(world: &World) -> Result<(), StepError> {
    if world.calls != 1 {
        return Err(format!("the pipeline must be called once, got {}", world.calls).into());
    }
    Ok(())
}

#[then("the pipeline was not called")]
fn pipeline_not_called(world: &World) -> Result<(), StepError> {
    if world.calls != 0 {
        return Err(format!("the pipeline must not be called, got {}", world.calls).into());
    }
    Ok(())
}

#[then("the pipeline received the document from standard input")]
fn document_from_stdin(world: &World) -> Result<(), StepError> {
    if !world.from_stdin {
        return Err("the document must come from standard input".into());
    }
    Ok(())
}

#[then("the pipeline received a schema path ending in {suffix}")]
fn schema_ends_with(world: &World, suffix: Quoted) -> Result<(), StepError> {
    let suffix_text = suffix.into_inner();
    let schema = world
        .schema
        .as_deref()
        .ok_or("the pipeline received no schema")?;
    if !schema.ends_with(&suffix_text) {
        return Err(format!("the schema {schema:?} must end with {suffix_text:?}").into());
    }
    Ok(())
}

#[then("the pipeline received fail-fast disabled")]
fn fail_fast_disabled(world: &World) -> Result<(), StepError> {
    if !world.fail_fast_disabled {
        return Err("fail-fast must be disabled".into());
    }
    Ok(())
}

#[then("standard output lists every flag")]
fn stdout_lists_flags(world: &World) -> Result<(), StepError> {
    for flag in ["--document", "--schema", "--max-errors", "--quiet"] {
        if !world.stdout.contains(flag) {
            return Err(format!("standard output must list {flag}").into());
        }
    }
    Ok(())
}

#[then("standard error is empty")]
fn stderr_empty(world: &World) -> Result<(), StepError> {
    if !world.stderr.is_empty() {
        return Err(format!("standard error must be empty, got {:?}", world.stderr).into());
    }
    Ok(())
}

#[then("standard error names the argument")]
fn stderr_names_argument(world: &World) -> Result<(), StepError> {
    if !world.stderr.contains("--colour") {
        return Err(format!(
            "standard error must name the argument, got {:?}",
            world.stderr
        )
        .into());
    }
    Ok(())
}

#[then("standard error is not empty")]
fn stderr_not_empty(world: &World) -> Result<(), StepError> {
    if world.stderr.is_empty() {
        return Err("standard error must explain the failure".into());
    }
    Ok(())
}

#[then("every line of standard output is localized or literal")]
fn stdout_localized(world: &World) -> Result<(), StepError> {
    every_line_is_localized(&world.stdout, "standard output")
}

#[then("every line of standard error is localized or literal")]
fn stderr_localized(world: &World) -> Result<(), StepError> {
    every_line_is_localized(&world.stderr, "standard error")
}

#[then("standard output contains the English help {flag} and {help}")]
fn stdout_english_help(world: &World, flag: Quoted, help: Quoted) -> Result<(), StepError> {
    for expected in [flag.into_inner(), help.into_inner()] {
        if !world.stdout.contains(&expected) {
            return Err(format!("missing {expected:?} in {:?}", world.stdout).into());
        }
    }
    Ok(())
}

/// Asserts every non-empty line carries a pseudo-locale marker or is literal.
fn every_line_is_localized(text: &str, stream: &str) -> Result<(), StepError> {
    let offending: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter(|line| !line.contains('⟦') && !is_literal_line(line))
        .collect();
    if !offending.is_empty() {
        return Err(format!(
            "every {stream} line must be localized or literal; left English: {offending:?}"
        )
        .into());
    }
    Ok(())
}

/// Whether a line consists only of flag names, values, and usage syntax.
fn is_literal_line(line: &str) -> bool {
    line.chars()
        .all(|character| character.is_whitespace() || "-<>[]=,`'.:".contains(character))
}

rstest_bdd_macros::scenarios!("tests/features", fixtures = [world: World]);
