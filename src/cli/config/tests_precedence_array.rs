//! The precedence covering array, property, and exhaustive enumeration.
//!
//! Configuration keys are merged independently by `ortho_config`'s merge, so a
//! precedence defect shows up in one key or in an interaction of two. A
//! strength-2 orthogonal array over `GF(8)` gives 64 rows in which every pair
//! of keys takes every pair of layer classes exactly once; a property samples
//! higher-order interactions, and an `#[ignore]`d test walks all
//! `8^6 = 262,144` class vectors when asked.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use ortho_config::MapEnv;
use proptest::prelude::*;
use proptest::test_runner::TestRunner;

use super::tests_fixtures::parse_validate_args;
use super::{FILE_SYSTEM, Sources, ValidateConfig, resolve_layers};
use crate::cli::values::{
    ParsedValue, check_boolean, check_format, check_positive, check_schema, check_schema_format,
};

/// The configuration keys, in the order the array uses.
const KEYS: [&str; 6] = [
    "schema",
    "schema_format",
    "format",
    "fail_fast",
    "max_errors",
    "quiet",
];

/// Which of the file, environment, and command-line layers define a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeyClass {
    /// The file layer defines the key.
    file: bool,
    /// The environment layer defines the key.
    env: bool,
    /// The command-line layer defines the key.
    cli: bool,
}

impl KeyClass {
    /// Decodes a class number from `0` to `7`.
    const fn from_number(number: u8) -> Self {
        Self {
            file: number & 1 != 0,
            env: number & 2 != 0,
            cli: number & 4 != 0,
        }
    }

    /// Encodes the class back to its number from `0` to `7`.
    const fn number(self) -> u8 {
        (if self.file { 1 } else { 0 })
            | (if self.env { 2 } else { 0 })
            | (if self.cli { 4 } else { 0 })
    }

    /// Returns whether the layer at `index` (`0` file, `1` env, `2` CLI) is
    /// present.
    fn has(self, index: usize) -> bool {
        match index {
            0 => self.file,
            1 => self.env,
            2 => self.cli,
            _ => false,
        }
    }
}

/// The class of every key for one row.
type Row = [KeyClass; 6];

/// Builds the 64-row strength-2 orthogonal array over `GF(8)`.
fn covering_array() -> Vec<Row> {
    let mut rows = Vec::with_capacity(64);
    for a in 0..8_u8 {
        for b in 0..8_u8 {
            let row = std::array::from_fn(|index| {
                let factor = u8::try_from(index + 1).expect("index fits in u8");
                KeyClass::from_number(gf8_add(a, gf8_mul(b, factor)))
            });
            rows.push(row);
        }
    }
    rows
}

/// Addition in `GF(8)` represented as 3-bit coefficients.
const fn gf8_add(a: u8, b: u8) -> u8 {
    a ^ b
}

/// Multiplication in `GF(8)` modulo `x^3 + x + 1` (`0b1011`).
const fn gf8_mul(a: u8, b: u8) -> u8 {
    let mut product = 0_u8;
    let mut multiplicand = a;
    let mut multiplier = b;
    let mut step = 0;
    while step < 3 {
        if multiplier & 1 != 0 {
            product ^= multiplicand;
        }
        let high = multiplicand & 0b100 != 0;
        multiplicand = (multiplicand << 1) & 0b111;
        if high {
            multiplicand ^= 0b011;
        }
        multiplier >>= 1;
        step += 1;
    }
    product
}

/// Returns the witness for one key in one present layer.
///
/// Layers are ordered file, environment, command line; the first present layer
/// takes the value distinct from the default and the values alternate after
/// that, so every adjacent pair of present layers is distinguishable.
fn layer_value(key: &str, class: KeyClass, layer: usize) -> Option<String> {
    if !class.has(layer) {
        return None;
    }
    let rank = (0..layer).filter(|&lower| class.has(lower)).count();
    let value = match key {
        "schema" => format!("/abs/schema{}.json", layer + 1),
        "schema_format" => alternate("markdoc", "json", rank),
        "format" => alternate("human", "json", rank),
        "fail_fast" | "quiet" => alternate("false", "true", rank),
        "max_errors" => (layer + 1).to_string(),
        other => panic!("unknown key {other}"),
    };
    Some(value)
}

/// Returns `first` for the first present layer and `second` after that.
fn alternate(first: &str, second: &str, rank: usize) -> String {
    if rank == 1 {
        first.to_owned()
    } else {
        second.to_owned()
    }
}

/// The value the highest present layer contributes for a key.
fn expected_value(key: &str, class: KeyClass) -> Option<String> {
    [2, 1, 0]
        .into_iter()
        .find(|&layer| class.has(layer))
        .and_then(|layer| layer_value(key, class, layer))
}

/// The default for one key, as the design states.
fn default_value(key: &str) -> Option<String> {
    match key {
        "format" => Some(String::from("human")),
        "fail_fast" | "quiet" => Some(String::from("false")),
        _ => None,
    }
}

/// Renders a witness as a TOML value for its key.
fn toml_literal(key: &str, value: &str) -> String {
    match key {
        "fail_fast" | "quiet" | "max_errors" => value.to_owned(),
        _ => format!("\"{value}\""),
    }
}

/// Returns the flag spelling for a key.
fn flag_name(key: &str) -> &'static str {
    match key {
        "schema" => "--schema",
        "schema_format" => "--schema-format",
        "format" => "--format",
        "fail_fast" => "--fail-fast",
        "max_errors" => "--max-errors",
        "quiet" => "--quiet",
        other => panic!("unknown key {other}"),
    }
}

/// The mutable inputs for one row's file, environment, and command-line layers.
struct RowInputs {
    /// The TOML body for the file layer.
    toml: String,
    /// The environment layer.
    env: MapEnv,
    /// The argument vector for the command line.
    argv: Vec<String>,
}

impl RowInputs {
    /// Creates the fixed prefix and empty layer inputs.
    fn new() -> Self {
        Self {
            toml: String::from("[cmds.validate]\n"),
            env: MapEnv::new(),
            argv: vec![
                String::from("mdast-check"),
                String::from("validate"),
                String::from("--document"),
                String::from("a.md"),
            ],
        }
    }

    /// Adds one key's value to each layer that defines it.
    fn add_key(&mut self, key: &str, class: KeyClass) {
        if let Some(value) = layer_value(key, class, 0) {
            writeln!(self.toml, "{key} = {}", toml_literal(key, &value))
                .expect("writing to a String cannot fail");
        }
        if let Some(value) = layer_value(key, class, 1) {
            self.env.insert(
                format!("MDAST_CHECK_CMDS_VALIDATE_{}", key.to_uppercase()),
                value,
            );
        }
        if let Some(value) = layer_value(key, class, 2) {
            self.argv.push(format!("{}={value}", flag_name(key)));
        }
    }
}

/// Returns the merged value of one key as text, or `None` when absent.
fn actual_value(merged: &ValidateConfig, key: &str) -> Option<String> {
    match key {
        "schema" => merged.schema.clone(),
        "schema_format" => merged.schema_format.map(|f| f.as_str().to_owned()),
        "format" => Some(merged.format.as_str().to_owned()),
        "fail_fast" => Some(merged.fail_fast.to_string()),
        "max_errors" => merged.max_errors.map(|count| count.get().to_string()),
        "quiet" => Some(merged.quiet.to_string()),
        other => panic!("unknown key {other}"),
    }
}

/// Checks one row against the oracle using production layer composition.
fn check_row(row: &Row) {
    let mut inputs = RowInputs::new();
    for (key, class) in KEYS.iter().zip(row.iter()) {
        inputs.add_key(key, *class);
    }
    let file_value: ortho_config::serde_json::Value =
        ortho_config::toml::from_str(&inputs.toml).expect("the in-memory TOML parses");
    let layer = super::file::check_file_in(
        &file_value,
        camino::Utf8PathBuf::from("c.toml"),
        camino::Utf8Path::new("."),
    )
    .expect("the file layer passes the real check");
    let validate_args = parse_validate_args(inputs.argv);
    let merged = resolve_layers(
        &validate_args,
        vec![layer],
        &Sources {
            env: &inputs.env,
            scan: &inputs.env,
            files: &FILE_SYSTEM,
        },
    )
    .expect("production composition merges the layers");
    for (key, class) in KEYS.iter().zip(row.iter()) {
        let expected = expected_value(key, *class).or_else(|| default_value(key));
        let actual = actual_value(&merged, key);
        assert_eq!(
            actual, expected,
            "key {key} in row {row:?} must resolve to {expected:?}"
        );
    }
    if merged.schema.is_some() {
        let resolved = super::Resolved::from_merged(merged, Some("a.md"))
            .expect("the resolved view builds when a schema is present");
        let actual = resolved.input.schema_format.map(|f| f.as_str().to_owned());
        let expected = expected_value("schema_format", row[1]);
        assert_eq!(actual, expected, "row {row:?} must pass schema_format");
    }
}

/// Records the ordered class pair of `first` and `second` for one array row.
fn record_pair(pairs: &mut BTreeSet<(u8, u8)>, row: &Row, first: usize, second: usize) {
    let class_at = |index: usize| row.get(index).map(|class| class.number());
    if let (Some(first_class), Some(second_class)) = (class_at(first), class_at(second)) {
        pairs.insert((first_class, second_class));
    }
}

/// Every row of the 64-row covering array matches the oracle.
#[test]
fn precedence_matches_oracle() {
    let rows = covering_array();
    assert_eq!(rows.len(), 64, "the array must have 64 rows");
    for (first, first_key) in KEYS.iter().enumerate() {
        for (second, second_key) in KEYS.iter().enumerate().skip(first + 1) {
            let mut pairs = BTreeSet::new();
            for row in &rows {
                record_pair(&mut pairs, row, first, second);
            }
            assert_eq!(
                pairs.len(),
                64,
                "keys {first_key} and {second_key} must cover all 64 class pairs"
            );
        }
    }
    for row in &rows {
        check_row(row);
    }
}

/// A random class vector also matches the oracle.
#[test]
fn precedence_property() {
    // `source_file` persists a failing case under `proptest-regressions/`, so
    // a failure is reproducible from the committed file.
    let config = ProptestConfig {
        cases: 1024,
        ..ProptestConfig::with_source_file("src/cli/config/tests_precedence_array.rs")
    };
    let mut runner = TestRunner::new(config);
    let strategy = prop::array::uniform6(0..8_u8);
    runner
        .run(&strategy, |classes| {
            let row: Row = classes.map(KeyClass::from_number);
            check_row(&row);
            Ok(())
        })
        .expect("every sampled class vector matches the oracle");
}

/// Advances the base-8 counter, returning `false` after the last row.
fn advance(counter: &mut [u8; 6]) -> bool {
    for digit in counter.iter_mut() {
        *digit = digit.wrapping_add(1);
        if *digit < 8 {
            return true;
        }
        *digit = 0;
    }
    false
}

/// The full `8^6` class space matches the oracle when run explicitly.
#[test]
#[ignore = "exhaustive; run explicitly with --ignored precedence_exhaustive"]
fn precedence_exhaustive() {
    let mut counter = [0_u8; 6];
    let mut count = 0_u64;
    loop {
        let row: Row = counter.map(KeyClass::from_number);
        check_row(&row);
        count += 1;
        if !advance(&mut counter) {
            break;
        }
    }
    assert_eq!(count, 262_144, "the full space must be visited once");
}

/// Every witness the array uses passes the shared value checks.
#[test]
fn precedence_value_witnesses_are_valid() {
    for key in KEYS {
        for layer in 0..3_u8 {
            let class = KeyClass {
                file: layer == 0,
                env: layer == 1,
                cli: layer == 2,
            };
            let value = layer_value(key, class, usize::from(layer))
                .expect("the layer is present in its own class");
            match key {
                "schema" => assert!(
                    matches!(check_schema(&value), ParsedValue::Ok(_)),
                    "witness {value} must be a valid schema"
                ),
                "schema_format" => assert!(
                    matches!(check_schema_format(&value), ParsedValue::Ok(_)),
                    "witness {value} must be a valid schema format"
                ),
                "format" => assert!(
                    matches!(check_format(&value), ParsedValue::Ok(_)),
                    "witness {value} must be a valid format"
                ),
                "fail_fast" | "quiet" => assert!(
                    matches!(check_boolean(&value), ParsedValue::Ok(_)),
                    "witness {value} must be a valid boolean"
                ),
                "max_errors" => assert!(
                    matches!(check_positive(&value), ParsedValue::Ok(_)),
                    "witness {value} must be a positive count"
                ),
                other => panic!("unknown key {other}"),
            }
        }
    }
}
