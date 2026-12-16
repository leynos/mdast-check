//! `mdast-check` application entry point.
//!
//! This is the composition root: the one place allowed to read the process. It
//! constructs the process environment, locks the standard streams, reads the
//! argument vector, selects the placeholder pipeline and the shipped
//! catalogues, and hands them to [`mdast_check::cli::run`]. Every other module
//! receives what it needs through [`RunContext`].
//!
//! [`RunContext`]: mdast_check::cli::RunContext

use std::io;
use std::process::ExitCode;

use mdast_check::cli::{Catalogues, RunContext, Streams, run};
use mdast_check::pipeline::PendingPipeline;
use ortho_config::ProcessEnv;

/// Reads the process arguments, which is the composition root's job.
///
/// This is the crate's only ambient read. Everything downstream takes the
/// argument vector as a parameter, so tests never touch the process.
// This is the approved single expectation at the composition root: reading
// `argv` is exactly what `main` exists to do. `run` takes an explicit iterator
// precisely so this call site stays here.
#[expect(
    clippy::disallowed_methods,
    reason = "composition root: the binary is the only place the process argument vector is read; `cli::run` takes it as a parameter"
)]
fn process_args() -> impl Iterator<Item = std::ffi::OsString> + Clone {
    std::env::args_os()
}

/// Runs one invocation and returns its exit code.
fn main() -> ExitCode {
    let env = ProcessEnv;
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    let pipeline = PendingPipeline;
    let catalogues = Catalogues::shipped();
    let mut context = RunContext {
        env: &env,
        streams: Streams {
            stdout: &mut stdout,
            stderr: &mut stderr,
        },
        pipeline: &pipeline,
        catalogues: &catalogues,
    };
    ExitCode::from(run(process_args(), &mut context))
}
