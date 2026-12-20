//! Injected configuration-file source tests: failure mapping and read-only
//! resolution through the `ConfigFileSource` seam.

use std::cell::{Cell, RefCell};

use camino::{Utf8Path, Utf8PathBuf};
use ortho_config::MapEnv;

use super::tests_fixtures::{parse_validate_args, temp_dir};
use super::{ConfigFileSource, ConfigFileSourceError, LoadedChain, Sources, resolve};
use super::{TestError, TestResult};
use crate::cli::args::ValidateArgs;
use crate::cli::error::InvocationError;
use crate::cli::l10n::MessageId;

/// Parses a validate invocation naming `config` as the configuration file.
fn validate_args_for(config: &str) -> Result<ValidateArgs, TestError> {
    parse_validate_args(vec![
        String::from("mdast-check"),
        String::from("validate"),
        String::from("--document"),
        String::from("a.md"),
        String::from("--config"),
        String::from(config),
    ])
}

/// A file source whose path resolution fails names the requested file.
#[test]
fn source_resolution_failure_names_the_file() -> TestResult {
    struct FailingSource;

    impl ConfigFileSource for FailingSource {
        fn load_chain(
            &self,
            _path: &Utf8Path,
        ) -> Result<Option<LoadedChain>, ConfigFileSourceError> {
            Err(ConfigFileSourceError::Resolve(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "denied",
            )))
        }
    }

    let (_dir, root) = temp_dir()?;
    let validate_args = validate_args_for("gone.toml")?;
    let env = MapEnv::new().with_current_dir(&root);
    let error = resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
            files: &FailingSource,
        },
    )
    .expect_err("a source resolution failure is rejected");
    let InvocationError::Config {
        path,
        message,
        chain,
        ..
    } = &error
    else {
        return Err(format!("expected a configuration error, got {error:?}").into());
    };
    ensure_eq!(
        *message,
        MessageId::ConfigFileUnreadable,
        "a non-NotFound resolution failure must report ConfigFileUnreadable"
    );
    ensure_eq!(
        path,
        "gone.toml",
        "the error must keep the requested configuration path"
    );
    ensure!(chain.is_none(), "this failure has no extends chain");
    ensure!(
        std::error::Error::source(&error).is_some(),
        "a resolution failure must retain its I/O source"
    );
    Ok(())
}

/// Resolving through an injected source performs no filesystem writes.
#[test]
fn injected_source_resolves_without_writing_files() -> TestResult {
    struct InMemorySource {
        calls: Cell<usize>,
        received: RefCell<Option<Utf8PathBuf>>,
    }

    impl ConfigFileSource for InMemorySource {
        fn load_chain(
            &self,
            path: &Utf8Path,
        ) -> Result<Option<LoadedChain>, ConfigFileSourceError> {
            self.calls.set(self.calls.get() + 1);
            *self.received.borrow_mut() = Some(path.to_owned());
            Ok(Some(LoadedChain {
                values: vec![(
                    ortho_config::serde_json::json!({
                        "cmds": { "validate": { "schema": "/abs/from-source.json" } }
                    }),
                    path.to_owned(),
                )],
            }))
        }
    }

    let (_dir, root) = temp_dir()?;
    let source = InMemorySource {
        calls: Cell::new(0),
        received: RefCell::new(None),
    };
    let validate_args = validate_args_for("virtual.toml")?;
    let env = MapEnv::new().with_current_dir(&root);
    let resolved = resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
            files: &source,
        },
    )
    .expect("the injected source resolves the configuration");
    ensure_eq!(
        resolved.input.schema.as_str(),
        "/abs/from-source.json",
        "the source value must reach the resolved input"
    );
    ensure_eq!(
        source.calls.get(),
        1,
        "resolution must read the source exactly once"
    );
    ensure_eq!(
        source.received.borrow().as_deref(),
        Some(root.join("virtual.toml").as_path()),
        "the source receives the path resolved against the working directory"
    );
    let fs = cap_std::fs_utf8::Dir::open_ambient_dir(&root, cap_std::ambient_authority())
        .expect("the temporary directory opens");
    let entries = fs.entries().expect("the temporary directory reads").count();
    ensure_eq!(
        entries,
        0,
        "resolution must not create files, found {entries} entries"
    );
    Ok(())
}
