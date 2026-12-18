//! Precedence tests: the merge order against an independent oracle.

use ortho_config::MapEnv;
use ortho_config::declarative::MergeComposer;

use super::tests_fixtures::{parse_validate_args, temp_dir, write_config};
use super::{Sources, ValidateConfig, defaults_layer, resolve};
use crate::app::settings::{DocumentSource, OutputFormat};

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
fn precedence_matches_oracle() {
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
        let mut composer = MergeComposer::new();
        composer.push_defaults(defaults_layer());
        let file_layer = file_value.map_or_else(
            || ortho_config::serde_json::json!({}),
            |value| ortho_config::serde_json::json!({ "format": value }),
        );
        composer.push_file(file_layer, Some(camino::Utf8PathBuf::from("c.toml")));
        let env_layer = env_value.map_or_else(
            || ortho_config::serde_json::json!({}),
            |value| ortho_config::serde_json::json!({ "format": value }),
        );
        composer.push_environment(env_layer);
        let cli_layer = cli_value.map_or_else(
            || ortho_config::serde_json::json!({}),
            |value| ortho_config::serde_json::json!({ "format": value }),
        );
        composer.push_cli(cli_layer);

        let merged =
            ValidateConfig::merge_from_layers(composer.layers()).expect("the layers merge");
        let actual = merged
            .format
            .clone()
            .unwrap_or_else(|| String::from("human"));
        let file_pairs: Vec<(String, String)> = file_value.map_or_else(Vec::new, |value| {
            vec![(String::from("format"), value.to_owned())]
        });
        let env_pairs: Vec<(String, String)> = env_value.map_or_else(Vec::new, |value| {
            vec![(String::from("format"), value.to_owned())]
        });
        let cli_pairs: Vec<(String, String)> = cli_value.map_or_else(Vec::new, |value| {
            vec![(String::from("format"), value.to_owned())]
        });
        assert_eq!(
            actual,
            oracle(&file_pairs, &env_pairs, &cli_pairs),
            "merge must match the oracle for file={file_value:?} env={env_value:?} cli={cli_value:?}"
        );
    }
}

/// A file `true` survives when the environment and command line are silent.
#[test]
fn absent_layers_do_not_override_a_file_boolean() {
    let mut composer = MergeComposer::new();
    composer.push_defaults(defaults_layer());
    composer.push_file(
        ortho_config::serde_json::json!({ "quiet": true }),
        Some(camino::Utf8PathBuf::from("c.toml")),
    );
    composer.push_environment(ortho_config::serde_json::json!({}));
    composer.push_cli(ortho_config::serde_json::json!({}));
    let merged = ValidateConfig::merge_from_layers(composer.layers()).expect("the layers merge");
    assert_eq!(
        merged.quiet,
        Some(true),
        "an absent flag must not override a file's true"
    );
}

/// The merged value types through to the resolved settings.
#[test]
fn resolved_settings_are_typed() {
    let (_dir, root) = temp_dir();
    let config = write_config(
        &root,
        "c.toml",
        "[cmds.validate]\nschema = \"/abs/s.json\"\nformat = \"json\"\nmax_errors = 5\n",
    );
    let argv = vec![
        "mdast-check".to_owned(),
        "validate".to_owned(),
        "--document".to_owned(),
        "-".to_owned(),
        "--config".to_owned(),
        config.to_string(),
    ];
    let validate_args = parse_validate_args(argv);
    let env = MapEnv::new().with_current_dir(&root);
    let resolved = resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
        },
    )
    .expect("the configuration resolves");
    assert_eq!(
        resolved.report.format,
        OutputFormat::Json,
        "format must reach the report options"
    );
    assert_eq!(
        resolved.report.max_errors.map(std::num::NonZeroUsize::get),
        Some(5),
        "max_errors must reach the report options"
    );
    assert_eq!(
        resolved.input.schema_format, None,
        "schema_format stays unset so it can be inferred later"
    );
    assert_eq!(
        resolved.input.document,
        DocumentSource::Stdin,
        "a dash document selects standard input"
    );
}

/// A chain-order row: the child's value beats its parent's.
#[test]
fn chain_order_child_wins() {
    let (_dir, root) = temp_dir();
    write_config(
        &root,
        "parent.toml",
        "[cmds.validate]\nschema = \"/abs/s.json\"\nformat = \"json\"\n",
    );
    let child = write_config(
        &root,
        "child.toml",
        "extends = \"parent.toml\"\n[cmds.validate]\nformat = \"human\"\n",
    );
    let validate_args = parse_validate_args(vec![
        String::from("mdast-check"),
        String::from("validate"),
        String::from("--document"),
        String::from("a.md"),
        String::from("--config"),
        child.to_string(),
    ]);
    let env = MapEnv::new().with_current_dir(&root);
    let resolved = resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
        },
    )
    .expect("the chain resolves");
    assert_eq!(
        resolved.report.format,
        OutputFormat::Human,
        "the child's format must win over the parent's"
    );
}

/// A cross-source row: the environment beats the file.
#[test]
fn environment_beats_file() {
    let (_dir, root) = temp_dir();
    let config = write_config(
        &root,
        "c.toml",
        "[cmds.validate]\nschema = \"/abs/s.json\"\nformat = \"human\"\n",
    );
    let validate_args = parse_validate_args(vec![
        String::from("mdast-check"),
        String::from("validate"),
        String::from("--document"),
        String::from("a.md"),
        String::from("--config"),
        config.to_string(),
    ]);
    let env = MapEnv::new()
        .with_current_dir(&root)
        .with_var("MDAST_CHECK_CMDS_VALIDATE_FORMAT", "json");
    let resolved = resolve(
        &validate_args,
        &Sources {
            env: &env,
            scan: &env,
        },
    )
    .expect("the configuration resolves");
    assert_eq!(
        resolved.report.format,
        OutputFormat::Json,
        "the environment must win over the file"
    );
}
