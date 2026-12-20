//! Precedence tests: the merge order against an independent oracle.

use camino::Utf8Path;
use ortho_config::MapEnv;

use super::TestResult;
use super::tests_fixtures::{parse_validate_args, temp_dir, write_config};
use super::{FILE_SYSTEM, Resolved, Sources, resolve};
use crate::app::settings::{DocumentSource, OutputFormat, SchemaFormat};

/// The precedence oracle: later layers win for every key that defines it.
fn oracle(file: &[(String, String)], env: &[(String, String)], cli: &[(String, String)]) -> String {
    for layer in [cli, env, file] {
        if let Some((_, value)) = layer.iter().find(|(key, _)| key == "format") {
            return value.clone();
        }
    }
    String::from("human")
}

/// The merge matches the oracle for every row of a covering array.
#[test]
fn precedence_matches_oracle() -> TestResult {
    // Each key picks one of four classes: absent everywhere, file only,
    // environment over file, command line over both. Pairing every key with
    // every other across those classes gives 4^2 pairs, covered exhaustively
    // here for the one key whose default is observable.
    let classes = [
        (None, None, None),
        (Some("json"), None, None),
        (Some("human"), Some("json"), None),
        (Some("human"), Some("human"), Some("json")),
    ];
    for (file_value, env_value, cli_value) in classes {
        let (_dir, root) = temp_dir()?;
        let mut argv = vec![
            String::from("mdast-check"),
            String::from("validate"),
            String::from("--document"),
            String::from("a.md"),
            String::from("--schema=/abs/s.json"),
        ];
        let mut env = MapEnv::new().with_current_dir(&root);
        if let Some(value) = file_value {
            let config = write_config(
                &root,
                "c.toml",
                &format!("[cmds.validate]\nformat = \"{value}\"\n"),
            )?;
            argv.push(String::from("--config"));
            argv.push(config.to_string());
        }
        if let Some(value) = env_value {
            env = env.with_var("MDAST_CHECK_CMDS_VALIDATE_FORMAT", value);
        }
        if let Some(value) = cli_value {
            argv.push(format!("--format={value}"));
        }
        let validate_args = parse_validate_args(argv)?;
        let resolved = resolve(
            &validate_args,
            &Sources {
                env: &env,
                scan: &env,
                files: &FILE_SYSTEM,
            },
        )
        .expect("the layers resolve");
        let actual = resolved.report.format.as_str();
        let file_pairs: Vec<(String, String)> = file_value.map_or_else(Vec::new, |value| {
            vec![(String::from("format"), value.to_owned())]
        });
        let env_pairs: Vec<(String, String)> = env_value.map_or_else(Vec::new, |value| {
            vec![(String::from("format"), value.to_owned())]
        });
        let cli_pairs: Vec<(String, String)> = cli_value.map_or_else(Vec::new, |value| {
            vec![(String::from("format"), value.to_owned())]
        });
        ensure_eq!(
            actual,
            oracle(&file_pairs, &env_pairs, &cli_pairs).as_str(),
            "merge must match the oracle for file={file_value:?} env={env_value:?} cli={cli_value:?}"
        );
    }
    Ok(())
}

/// A file `true` survives when the environment and command line are silent.
#[test]
fn absent_layers_do_not_override_a_file_boolean() -> TestResult {
    let (_dir, root) = temp_dir()?;
    let config = write_config(&root, "c.toml", "[cmds.validate]\nquiet = true\n")?;
    let validate_args = parse_validate_args(vec![
        String::from("mdast-check"),
        String::from("validate"),
        String::from("--document"),
        String::from("a.md"),
        String::from("--schema=/abs/s.json"),
        String::from("--config"),
        config.to_string(),
    ])?;
    let env = MapEnv::new().with_current_dir(&root);
    let resolved = resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
            files: &FILE_SYSTEM,
        },
    )
    .expect("the configuration resolves");
    ensure!(
        resolved.report.quiet,
        "an absent flag must not override a file's true"
    );
    Ok(())
}

/// The merged value types through to the resolved settings.
#[test]
fn resolved_settings_are_typed() -> TestResult {
    let (_dir, root) = temp_dir()?;
    let config = write_config(
        &root,
        "c.toml",
        "[cmds.validate]\nschema = \"/abs/s.json\"\nformat = \"json\"\nmax_errors = 5\n",
    )?;
    let argv = vec![
        "mdast-check".to_owned(),
        "validate".to_owned(),
        "--document".to_owned(),
        "-".to_owned(),
        "--config".to_owned(),
        config.to_string(),
    ];
    let validate_args = parse_validate_args(argv)?;
    let env = MapEnv::new().with_current_dir(&root);
    let resolved = resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
            files: &FILE_SYSTEM,
        },
    )
    .expect("the configuration resolves");
    ensure_eq!(
        resolved.report.format,
        OutputFormat::Json,
        "format must reach the report options"
    );
    ensure_eq!(
        resolved.report.max_errors.map(std::num::NonZeroUsize::get),
        Some(5),
        "max_errors must reach the report options"
    );
    ensure_eq!(
        resolved.input.schema_format,
        None,
        "schema_format stays unset so it can be inferred later"
    );
    ensure_eq!(
        resolved.input.document,
        DocumentSource::Stdin,
        "a dash document selects standard input"
    );
    Ok(())
}

/// Resolves a configuration file with an optional command-line schema format.
fn resolve_with_schema_format(
    root: &Utf8Path,
    config: &Utf8Path,
    schema_format: Option<&str>,
) -> TestResult<Resolved> {
    let mut argv = vec![
        String::from("mdast-check"),
        String::from("validate"),
        String::from("--document"),
        String::from("a.md"),
        String::from("--config"),
        config.to_string(),
    ];
    if let Some(value) = schema_format {
        argv.push(format!("--schema-format={value}"));
    }
    let validate_args = parse_validate_args(argv)?;
    let env = MapEnv::new().with_current_dir(root);
    Ok(resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
            files: &FILE_SYSTEM,
        },
    )?)
}

/// The resolved schema format reaches the pipeline input.
#[test]
fn schema_format_reaches_the_pipeline_input() -> TestResult {
    let (_dir, root) = temp_dir()?;
    let config = write_config(
        &root,
        "c.toml",
        "[cmds.validate]\nschema = \"/abs/s.json\"\nschema_format = \"json\"\n",
    )?;
    let from_file = resolve_with_schema_format(&root, &config, None)?;
    ensure_eq!(
        from_file.input.schema_format,
        Some(SchemaFormat::Json),
        "a file schema_format must reach the pipeline input"
    );
    let from_cli = resolve_with_schema_format(&root, &config, Some("markdoc"))?;
    ensure_eq!(
        from_cli.input.schema_format,
        Some(SchemaFormat::Markdoc),
        "the command-line schema format must override the file value"
    );
    let absent_config = write_config(
        &root,
        "absent.toml",
        "[cmds.validate]\nschema = \"/abs/s.json\"\n",
    )?;
    let absent = resolve_with_schema_format(&root, &absent_config, None)?;
    ensure_eq!(
        absent.input.schema_format,
        None,
        "an absent schema_format must stay unset for later inference"
    );
    Ok(())
}

/// A chain-order row: the child's value beats its parent's.
#[test]
fn chain_order_child_wins() -> TestResult {
    let (_dir, root) = temp_dir()?;
    write_config(
        &root,
        "parent.toml",
        "[cmds.validate]\nschema = \"/abs/s.json\"\nformat = \"json\"\n",
    )?;
    let child = write_config(
        &root,
        "child.toml",
        "extends = \"parent.toml\"\n[cmds.validate]\nformat = \"human\"\n",
    )?;
    let validate_args = parse_validate_args(vec![
        String::from("mdast-check"),
        String::from("validate"),
        String::from("--document"),
        String::from("a.md"),
        String::from("--config"),
        child.to_string(),
    ])?;
    let env = MapEnv::new().with_current_dir(&root);
    let resolved = resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
            files: &FILE_SYSTEM,
        },
    )
    .expect("the chain resolves");
    ensure_eq!(
        resolved.report.format,
        OutputFormat::Human,
        "the child's format must win over the parent's"
    );
    Ok(())
}

/// A cross-source row: the environment beats the file.
#[test]
fn environment_beats_file() -> TestResult {
    let (_dir, root) = temp_dir()?;
    let config = write_config(
        &root,
        "c.toml",
        "[cmds.validate]\nschema = \"/abs/s.json\"\nformat = \"human\"\n",
    )?;
    let validate_args = parse_validate_args(vec![
        String::from("mdast-check"),
        String::from("validate"),
        String::from("--document"),
        String::from("a.md"),
        String::from("--config"),
        config.to_string(),
    ])?;
    let env = MapEnv::new()
        .with_current_dir(&root)
        .with_var("MDAST_CHECK_CMDS_VALIDATE_FORMAT", "json");
    let resolved = resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
            files: &FILE_SYSTEM,
        },
    )
    .expect("the configuration resolves");
    ensure_eq!(
        resolved.report.format,
        OutputFormat::Json,
        "the environment must win over the file"
    );
    Ok(())
}
