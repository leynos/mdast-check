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
/// argument vector as a parameter, so tests never touch the process. Reading
/// `argv` is exactly what `main` exists to do, and `run` takes an explicit
/// iterator precisely so this call site stays here. `std::env::args_os` is not
/// in `clippy.toml`'s `disallowed-methods` because the `OrthoConfig` derive
/// also calls it; the boundary is held by this being the only read site.
fn process_args() -> Vec<std::ffi::OsString> {
    std::env::args_os().collect()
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
