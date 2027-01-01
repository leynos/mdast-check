# Developers' guide

This guide records development practices specific to maintaining mdast-check.
Follow the project-wide guidance in `AGENTS.md` first.

## Spelling policy

Run `make spelling` to enforce en-GB-oxendict prose spelling. The gate
regenerates `typos.toml` from the live shared dictionary and the
`typos.local.toml` overlay on every run, so `typos.toml` is never drift checked
in continuous integration (CI). Put narrow repository-specific exceptions in
`typos.local.toml`; never edit generated entries by hand.

`TYPOS_CONFIG_BUILDER_VERSION` in the `Makefile` pins the
`typos-config-builder` release the gate runs (currently `v0.1.3`). Raise it
together with the regenerated `typos.toml`, never on its own. The builder
requires Python 3.14 or newer, so the target passes `--python 3.14` and `uv`
fetches that interpreter when the host lacks one.

## Coverage ownership

The trunk owns both persistent coverage outputs. On a push to `main`,
`.github/workflows/coverage-main.yml` measures coverage, writes the ratchet
baseline, and uploads the report to CodeScene. Pull-request CI measures the
same selection only to compare it with that baseline: it archives no report,
never calls CodeScene, and never receives `CS_ACCESS_TOKEN`. The call is what
moves to the trunk, not the archive: the uploader pins the `cs-coverage`
archive by digest, but the client refuses to run whenever CodeScene's API
changes shape, and on the trunk such a change no longer fails every pull
request.

The publisher never binds the token in an `env` block, because the uploader is
a composite action that would pass a step's environment on to its nested steps.
A check step writes whether the secret is set, the upload runs only when it is
and only for `refs/heads/main`, and the token reaches the uploader solely as its
`access-token` input. Runs share one concurrency group per ref and are never
cancelled, so triggered runs (a push or a dispatch) upload in commit order. A
manual re-run of an older run is an operator action: it republishes that
commit's coverage and baseline until the next push supersedes it.

Two gaps are known and accepted. Merges made by the Dependabot automerge
workflow with `GITHUB_TOKEN` fire no push, so they reach the publisher only
through a dispatch or the next ordinary push. A dispatch that replaces a
pending push uploads the same or a newer commit, but the shared action writes
the baseline only on a push, so the baseline stays one push behind until the
next one.

`make workflow-contracts`, which pull-request CI runs, holds this shape by
running `cv005-contracts check`, the shared contract library in
`leynos/shared-actions` (`packages/cv005-contracts`), from a full commit named
by `CV005_CONTRACTS_REF` in the Makefile. A fix to the rules is therefore a pin
bump. The target needs `uv`, which fetches the Python 3.13 the library runs
under. The repository's parameters are in `.github/cv005.toml`: its
`repository` name and the `[selection]` inputs the baseline measures, which the
publisher's generator must carry and every pull-request lane must match. The
library's own suite proves each rule refuses the shape it exists to refuse, so
this repository keeps no copy of the readers or the refusal cases. It reads
every workflow strictly (a repeated key is an error) and follows local
reusable-workflow calls transitively, so a called workflow cannot reach
CodeScene on a pull request's behalf.

## The build standard

Development, test, lint, and typecheck builds use the parallel `rustc` frontend
(`-Zthreads=8`) and, on Linux, the `mold` linker (`-Clink-arg=-fuse-ld=mold`).
These are defaults in `.cargo/config.toml`, which Cargo discovers on its own,
so a bare `cargo build` gets them. `mold` ships for Linux only, so the linker
flag lives in a Linux-only table and macOS and Windows keep their platform
linker. Cargo selects one `rustflags` source rather than merging them, so every
source repeats the same flags apart from the linker.

An assigned `RUSTFLAGS` replaces the configuration's flags, so the Makefile
recipes that set it compose the standard's flags onto any inherited value (CI's
`setup-rust` exports one). The `lint` recipe's Whitaker command is a deliberate
exception: Whitaker runs on its installer-managed toolchain, which must not
inherit the repository's development flags, so it assigns
`RUSTFLAGS="$(RUST_FLAGS)"` (`-D warnings`) alone, clears
`CARGO_ENCODED_RUSTFLAGS` (which Cargo reads in preference to `RUSTFLAGS`) with
`env -u`, keeps none of the caller's flags and takes neither `-Zthreads=8` nor
`mold`, while Clippy in the same recipe keeps the standard's flags. Two builds
are also deliberately excluded: coverage assigns `RUSTFLAGS` without the fast
flags, because a measurement should not depend on them, and the release recipe
and workflow keep the platform linker, because they assign `RUSTFLAGS` (even an
empty value displaces the configuration). Cargo has no per-profile `rustflags`,
so a direct `cargo build --release` takes the configuration's flags unless
`RUSTFLAGS` is assigned too.

On Linux, install `mold` before building: the configuration names it, so a
build without it fails at link time. CI installs it through `setup-rust`'s
`install-mold` input. `tests/build_standard_contract.rs` holds the standard. It
reads the configuration sources, the commands `make -n` prints for each
development target on a Linux host and a macOS host (each keeping the caller's
own `RUSTFLAGS`) and for the release target (the coverage exclusion is checked
in the workflow steps) on a Linux host, and the `setup-rust` steps of the CI
workflows (each must pass `install-mold`), so a flag lost through a recipe or
workflow edit fails there. The contract exempts a direct Whitaker command from
the standard's flags; the Concordat rule checks its isolation. The decision is
recorded in [ADR 001](adrs/adr-0001-rust-build-standard.md). The contract runs
`make -n`, so a direct `cargo test` needs GNU make on the `PATH`. It fails when
`make` is missing instead of skipping, so a missing tool cannot read as a pass.

### Cranelift

Exception: Cranelift is not the development-profile backend, because the
repository has no test suite to measure it with. The estate adopts the backend
only where the full suite passes under it, and a build alone proves nothing
about miscompilation or unwinding (recorded 2026-09-29, on the pinned
`nightly-2026-03-05`). Re-measured on `nightly-2026-11-05` on 2026-11-06 with
`CARGO_PROFILE_DEV_CODEGEN_BACKEND=cranelift make test`: all 103 tests pass.
The only tests are the build-standard contract, which reads the Makefile, the
configuration and the workflows and runs none of the tool's own code, so the
pass says nothing about miscompilation or unwinding and the exception stands.
The repository now has tests of its own behaviour (the run boundary, the
configuration layers, the localization, and the end-to-end CLI). Re-measure the
whole suite under the backend before adopting Cranelift; the earlier exception
was that the only tests were the build-standard contract, and that is no longer
true.

## Cognitive complexity

Cognitive complexity is not gated by Clippy. Clippy's `cognitive_complexity`
scores code after macro expansion, so it counts branching a macro generated,
and neither `Cargo.toml` nor `clippy.toml` enables it. Whitaker's experimental
`macro_aware_cognitive_complexity` gates it at `max_complexity = 9`,
CodeScene's ceiling. `dylint.toml` opts in with
`[whitaker] experimental = ["macro_aware_cognitive_complexity"]`. Fix a finding
by extracting named helpers, never by raising the threshold.

## Development build footprint

The repository follows the estate's `rust-dev-build-footprint` rule.
`.cargo/config.toml`'s default development profile sets `incremental = false`
and `debug = 0`, and the test profile inherits both, so builds keep no
incremental state and no debug information and write far fewer intermediate
artefacts. The trade-off is that a debugger sees no source-level debug
information or line tables in a default development build (linker symbols
remain, since `strip` is unset and Cargo's default is `none`) and every rebuild
recompiles whole crates. To debug, run with `CARGO_PROFILE_DEV_DEBUG=true`; to
rebuild incrementally, set `CARGO_INCREMENTAL=1`. The same file also sets
`[unstable] embed-metadata = false`, the native Cargo key for nightlies from
2026-07-31, so Cargo coordinates metadata output itself. No raw rustc metadata
flags are used, and the pin is not moved to suit the key. Whoever moves the pin
across a boundary of the rule must switch the key to match the new pin family.
Stable Cargo, which builds the release, ignores the `[unstable]` table. The
concordat rule `rust-dev-build-footprint` checks all three settings.

## YAML lint

`make lint` runs `make yamllint` and `make actionlint` as prerequisites.
`make yamllint` runs `yamllint --strict` over every tracked `.yml` and `.yaml`
file, reading `.yamllint.yml`, which extends the estate base
`.yamllint-estate.yml` (a verbatim copy of the concordat canon; do not edit
it). The base ignores Helm chart templates (`**/charts/**/templates/`), so a
tracked file there is passed to yamllint but not checked, and a local `ignore`
in `.yamllint.yml` replaces that entry rather than adding to it. Run it from
the repository root, because yamllint resolves `extends` against the current
directory. `make actionlint` checks the GitHub Actions workflows, accepting the
runner labels in `.github/actionlint.yaml`, and runs ShellCheck over their Bash
and `sh` `run:` scripts when it is on `PATH` (it skips PowerShell steps).

Install the tools locally at the versions CI uses:
`uv tool install yamllint==1.38.0`, and the `actionlint` 1.7.12 and
`shellcheck` 0.11.0 release binaries (a package manager's builds can differ and
change what the lint reports). CI installs the same pinned versions with the
`install-yaml-lint` action of `leynos/shared-actions` before it runs
`make lint`. The `YAMLLINT` and `ACTIONLINT` variables name the commands when
they are not on `PATH`.

## Dependencies and the lockfile

The crate commits `Cargo.lock` (decision D11), and `.gitignore` no longer
ignores it. Tracking the lockfile keeps dependency resolution reproducible
between contributors and CI and records the reviewed transitive set next to
`Cargo.toml`. Update it only through Cargo: use `cargo update -p <crate>` for
one dependency, or let a normal build or test update it after a manifest
change, and review the lockfile diff alongside the manifest change.

`tracing = "0.1.45"` is a direct runtime dependency (D19) for the field-free
`mdast_check_invocation` span, because `ortho_config` does not re-export it;
spans must not capture arguments, environment values, or configuration contents.

The binary target is named `mdast-check`: `Cargo.toml` declares `[[bin]]` with
`name = "mdast-check"`, `path = "src/main.rs"`, and `doc = false`, and the
Makefile's `TARGET` defaults to `mdast-check`. Builds produce
`target/debug/mdast-check` or `target/release/mdast-check`; `make build` and
`make release` use that name.

## Test layers

The suite mixes layers. `make test` runs all of them through
`cargo test --all-targets --all-features`; select a focused test with
`cargo test --test <name>` or `cargo test <module path>`.

- Unit tests use `rstest` fixtures and parameterized cases, with
  `googletest` matchers and `pretty_assertions` diffs in selected tests. They
  live beside the modules they cover, including `src/outcome.rs`, `src/app/`,
  and `src/cli/`.
- Behaviour scenarios live in `tests/features/validate_command.feature` and
  are wired through `rstest-bdd` and `rstest-bdd-macros` in
  `tests/validate_command_bdd.rs`; `tests/support/pseudo_locale.rs` supplies
  the test-only `qaa` pseudo-locale.
- `insta` snapshots cover stable localized output in
  `src/cli/l10n/snapshots/` from `snapshots_tests.rs`. Run `cargo insta review`
  after a snapshot failure to inspect `.snap.new` files, and accept only
  intended wording changes.
- Property tests use `proptest` in
  `src/cli/config/tests_precedence_array.rs` and
  `src/cli/run/tests_property.rs`. A failing case saves a regression file under
  `proptest-regressions/`; commit that file with the fix. Run the ignored
  exhaustive precedence check explicitly:

  ```sh
  cargo test --lib cli::config::tests_precedence_array::precedence_exhaustive \
    -- --ignored
  ```

- End-to-end tests drive the built binary with `assert_cmd` in
  `tests/validate_cli.rs` and `tests/users_guide_examples.rs`; they clear
  inherited environment variables and use `tempfile` and `cap_std` temporary
  directories. The build-standard contract lives in
  `tests/build_standard_contract.rs`.

## Module layout and the hexagonal boundary

The crate separates domain policy from I/O adapters:

- `outcome` owns the exit-code table. It is the only place a process exit code
  is defined; roadmap item 1.1.2 maps its taxonomy onto it.
- `app` is the application core: `settings` holds `ValidationInput` and
  `ReportOptions`, and `pipeline` holds the `ValidationPipeline` port,
  `Verdict`, and the provisional `PipelineFailure`. The core has no dependency
  on `clap`, `ortho_config`, Fluent, the terminal, or filesystem I/O. It uses
  the approved `camino::Utf8PathBuf` path value type for input paths, and core
  value types may derive `serde` for their data shape.
  `PipelineFailure::outcome` maps failures to `RunOutcome`; process exit
  conversion stays at the binary boundary. The name `validate` is reserved for
  the validator wrapper, so the core is `app`.
- `cli` is the driving adapter. `args` builds the `clap` surface and its
  localized help template, `values` holds the shared value checks, `config`
  composes the layers, `l10n` owns the catalogues and locale resolution,
  `error` carries invocation errors and retains underlying configuration causes
  through `ErrorSource`/`with_source`, and `run` is the in-process boundary.
  `run::diagnostic` owns localized diagnostic composition and `clap` error
  rewriting, leaving `run::run` to orchestrate parsing, resolution, the
  pipeline, and reporting. `run_with_config_files` enters an
  `mdast_check_invocation` tracing span with no captured fields, so an
  invocation's steps share one scope without logging arguments or configuration
  contents. `clap`, `ortho_config`, Fluent, and the catalogues appear only
  here. The configuration-file edge is injected too: `config::ConfigFileSource`
  owns path canonicalization and `extends` chain loading, with
  `config::file::FileSystemSource` as the production implementation and
  in-memory test doubles supplied through `Sources::files`.
- `pipeline` is the driven adapter. Today it holds `PendingPipeline`, which
  reports that validation is unimplemented; roadmap item 1.3.2 replaces it.

`ValidationPipeline` is the only boundary to the validation stages, and
`Streams` is the only route to standard output and error. Roadmap item 1.2.1
adds standard input to `Streams`; do not read the terminal elsewhere.

## Inject the environment

Every environment read goes through an injected object implementing
`ortho_config::EnvSource` and `ortho_config::ScanEnvSource`, combined as
`cli::run::RunEnvironment`. `src/main.rs` constructs `ortho_config::ProcessEnv`
and reads the process argument vector. `std::env::args_os` is deliberately
omitted from `clippy.toml` (D18) because the `OrthoConfig` derive also emits
it, so this single read site carries no lint expectation. Everything else takes
the environment and arguments as parameters, so tests pass
`ortho_config::MapEnv` and never mutate the process.

`clippy.toml` forbids `std::env::var`, `var_os`, `vars`, `vars_os`, and
`current_dir`, along with the earlier mutation entries, and
`ortho_config::LocalizedParse::try_parse_localized`, which reads the process
arguments. Use `try_parse_localized_with_matches` with an explicit iterator
instead. `std::env::args` and `args_os` are deliberately absent from the list:
the `#[derive(OrthoConfig)]` expansion calls `args_os` in the loaders it
generates, so listing it reports the macro rather than this crate. Argument
discipline is instead held by the composition root reading `argv` once in
`src/main.rs` and by `cli::run` taking the vector as a parameter. If a
genuinely new site needs an ambient read, it belongs at the composition root
with an expectation, not behind a process-wide lock.

## Add or change a configuration key

A key spans several places, and adding it to one without the others leaves a
silent gap. Change all of:

1. `cli::config::ValidateConfig` (the merged struct) and
   `cli::args::ValidateArgs` (the flag);
2. the strict file struct `cli::config::file::StrictValidate` and the
   expected-type table in `cli::config::file_error`, which names a wrongly
   typed key in localized diagnostics;
3. the environment suffix in `cli::config::env::SUFFIXES`;
4. the shared check in `cli::values`, if the key needs one;
5. the required-identifier and presence tests in `cli::config::tests_*`;
6. the catalogue entries in `locales/en/messages.ftl` and
   `locales/ja/messages.ftl`;
7. the users' guide's key table and accepted-value table.

### Configuration merge path

`cli::config::resolve_layers` is the single production merge path. It builds an
`ortho_config::declarative::MergeComposer` in order: the defaults layer, one
layer per `--config` file chain entry (root ancestor first), the exact-prefix
`MDAST_CHECK_CMDS_VALIDATE_` environment scan, and the sanitized command-line
layer. `resolve` loads the file chain through the injected `ConfigFileSource`
and delegates the merge to `resolve_layers`. The precedence tests in
`cli::config::tests_precedence_array` call `resolve_layers` with in-memory file
layers, so a precedence or layer-order change must go through that function.
`ValidateConfig` holds the checked typed values (`SchemaFormat`, `OutputFormat`,
`NonZeroUsize`) and deserializes them during the merge, so `Resolved` never
parses or silently defaults a merged value.

## Add or change a message

Add the catalogue entry first, in both languages, then the `MessageId` variant
and its `as_str`, then the call site. Identifiers follow `ortho-config`'s
scheme and the reserved subcommand names `msg` and `error`; see
[ADR 003](adrs/adr-0003-locale-resolution-and-message-catalogues.md). The
completeness test fails if either catalogue omits a `MessageId`, and the
pseudo-locale test fails on English left in the output. Review any snapshot
change against the intended wording before accepting it.

`ortho_config` drops empty context values before formatting a `clap` error, so
a valued option given without a value (`InvalidValue` with an empty value) or a
numeric value parser given an empty attached value (`ValueValidation`) cannot
interpolate `{ $value }` and would leave `clap`'s English sentence in place.
`cli::run::diagnostic::usage_error_message` recognizes both shapes and renders
`MessageId::MissingValue` (`mdast-check-msg-missing-value`) with the argument
name. A new `clap` error path with an empty value needs the same mapping; see
[ADR 003](adrs/adr-0003-locale-resolution-and-message-catalogues.md) for the
rationale.

## Before shipping a language

A new language needs a `locales/<language>/messages.ftl` with every identifier,
including every `clap-error-*` text (defaults are disabled), a fluent reviewer,
and an update to the localization documentation set
(`docs/localization-styleguide.md`, `docs/localization-glossary.md`, and
`docs/translators-guide.md`). The catalogue-parity and localized-output tests
enforce the identifier set; the reviewer enforces quality.

## Tested examples

Every fenced example in `docs/users-guide.md` and `README.md` is preceded by
`<!-- tested-example: <identifier> -->`. `tests/support/markdown_examples.rs`
loads them, and `tests/users_guide_examples.rs` runs each `sh` example against
the binary in a clean environment. A fence without a marker, an unknown
language, a duplicate identifier, or an unterminated fence fails the build, so
a documented example is a contract the implementation must satisfy.

## Mutation testing

`.github/workflows/mutation-testing.yml` runs cargo-mutants daily over what
changed, and over everything when started by hand, through the shared
`shared-actions` workflow. It is informational: a surviving mutant points at a
test gap and blocks nothing.

## Running uv through the helper

Every `uv` call in the Makefile goes through `scripts/uv_gate.py`, a copy of
the helper in
[shared-actions](https://github.com/leynos/shared-actions/tree/main/uv_gate),
with one exception, which does not use the helper: the spelling baseline
requires typos-config-builder at a release tag to be called directly. The
helper cleans the environment, uses the global uv cache, runs offline first,
and goes online at most once, only when uv proves a cache entry, a managed
Python or a Git source is missing. The copy is vendored byte for byte and is
never edited in place: the concordat `uv-gate-baseline` rule audits its digest,
so the repository's file-length and scripting-stack conventions do not apply to
it, and Ruff excludes it. A caller's `UV=/path/to/uv` is honoured by putting
that uv's directory on `PATH`, so the executable must be named `uv`. A
Git-sourced tool that is not cached yet needs uv 0.11.28 or newer; with an
older uv, running the tool once with `uvx` warms the cache.
