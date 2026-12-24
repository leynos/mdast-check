# MDAST schema validation CLI design

## Document status

- Status: Accepted on 20 December 2026
- Date: 2026-12-20
- Target audience: Implementing engineers

## Overview

`mdast-check` is a Rust command-line interface (CLI) tool that validates the
Markdown Abstract Syntax Tree (MDAST) for a Markdown document against a JSON
Schema document. The tool must report validation failures in a way that is
useful to authors editing the original Markdown source, not only to engineers
reading serialized tree data.

The primary user journey is:

1. Read a Markdown document from a file or standard input.
2. Parse the Markdown into MDAST using the `markdown` crate.
3. Serialize the MDAST into a JSON value suitable for schema validation.
4. Validate that JSON value against a JSON Schema using
   `json-schema-validator-core`.
5. Re-map validation failures back onto Markdown source spans where possible.
6. Print friendly diagnostics using `miette`, with stable machine-readable exit
   codes and optional JSON output for automation.

The stretch goal is a Markdown-native schema authoring mode where schema
documents are written as Markdown annotated with
[Markdoc tag syntax](https://markdoc.dev/docs/syntax) and compiled into the
same internal JSON Schema representation.

## Related references

The following repository documents should be treated as implementation
references alongside this design:

- [OrthoConfig user's guide](./ortho-config-users-guide.md) for layered CLI,
  environment, and configuration-file loading behaviour.
- [`rstest-bdd` user's guide](./rstest-bdd-users-guide.md) for feature-file
  layout, fixture injection, and end-to-end behavioural test structure.

## Goals

- Validate MDAST documents against user-provided JSON Schema documents.
- Report schema validation failures with source excerpts from the original
  Markdown file.
- Provide deterministic CLI behaviour suitable for local use, Continuous
  Integration (CI), and editor integration.
- Keep schema validation and diagnostic mapping separate so the validation core
  remains testable without terminal concerns.
- Support snapshot-friendly output for both human-readable and machine-readable
  modes.
- Establish a design that can grow into Markdown-native schemata without
  reworking the core validation pipeline.

## Non-goals

- Markdown content linting independent of a schema contract.
- Automatic schema inference from Markdown documents.
- Live editor protocol integration in the first release.
- Support for every future Markdown extension before it is required by an
  explicit schema use case.
- Automatic fixing of invalid Markdown documents.

## Design drivers

- Diagnostics must refer back to the Markdown source, not only to JSON
  Pointer-like locations within the serialized MDAST.
- The first release must use `markdown` for parsing and
  `json-schema-validator-core` for schema validation.
- Testing must combine unit tests, snapshot tests, and Behaviour-Driven
  Development (BDD) scenarios using `rstest` and `rstest-bdd`.
- Configuration and CLI parsing must use `ortho-config` v0.11.0 so the tool can
  evolve without inventing a parallel configuration model, and so command help
  and argument-parsing errors can be localized through the same library. Follow
  the layering, composition, and localization guidance in
  [OrthoConfig user's guide](./ortho-config-users-guide.md).
- The repository commits `Cargo.lock` (decision D11) and removes it from
  `.gitignore`, so contributors and CI resolve the same dependency versions and
  the lockfile is reviewed with each manifest change.
- Large fixture documents should live in `.fixture` files and be loaded with
  `include_str!` to keep tests legible and diffable.
- Friendly errors are a product requirement, not cosmetic polish.

## User-facing contract

### Command surface

The initial CLI should expose a single validation command through the root
invocation:

```plaintext
mdast-check validate --document docs/example.md --schema schema/article.json
```

The root command may also treat `validate` as the default subcommand later, but
the first release should keep the explicit verb for clarity.

### Proposed flags

| Flag                       | Purpose                                                                                        |
| -------------------------- | ---------------------------------------------------------------------------------------------- |
| `--document <PATH>`        | Path to the Markdown document. Use `-` to read from standard input.                            |
| `--schema <PATH>`          | Path to the JSON Schema document.                                                              |
| `--schema-format <FORMAT>` | Force schema parsing mode. Supported values: `json` and `markdoc`. Defaults by file extension. |
| `--config <PATH>`          | Optional `ortho-config` file.                                                                  |
| `--format <OUTPUT>`        | Diagnostic output format. Supported values: `human` and `json`.                                |
| `--fail-fast`              | Stop after the first validation failure that can be rendered.                                  |
| `--max-errors <N>`         | Cap reported validation failures while keeping exit status non-zero.                           |
| `--quiet`                  | Suppress success output.                                                                       |

_Table 1: Proposed initial `mdast-check` CLI flags._

The two booleans take an optional value after `=`, following `ortho-config`'s
convention: a bare `--fail-fast` or `--quiet` sets `true`, and `--quiet=false`
turns it off even when a file or the environment set it. The value must be
attached with `=`, so `--quiet false` is rejected. `--schema -` is rejected so
that `-` only ever means the document comes from standard input; a file
literally named `-` remains reachable as `./-`.

### Exit codes

Use stable process exit codes so CI can distinguish failures:

- `0`: validation succeeded
- `1`: validation failed because the Markdown document does not satisfy the
  schema
- `2`: invalid invocation or configuration
- `3`: schema document is invalid or unsupported
- `4`: Markdown parsing failed
- `5`: unexpected internal failure

Until the validation pipeline exists (roadmap items 1.2.1 to 1.3.2), a
well-formed `validate` invocation reaches a placeholder pipeline and exits `5`
with "Document validation is not implemented yet." This is deliberate: exit `0`
would report an unchecked document as valid, and exit `2` would blame a correct
invocation. The placeholder is removed by roadmap item 1.3.2, and codes `1`,
`3`, and `4` become reachable as those items land.

## Architecture overview

The implementation should be split into six modules with narrow
responsibilities.

For screen readers: The following flowchart shows the document, schema,
validation, and diagnostic pipeline.

```mermaid
flowchart LR
    A[CLI and ortho-config] --> B[Document loader]
    A --> C[Schema loader]
    B --> D[Markdown parser and MDAST projector]
    C --> E[Schema compiler]
    D --> F[Validation engine]
    E --> F
    D --> G[Source map index]
    F --> H[Diagnostic mapper]
    G --> H
    H --> I[miette renderer or JSON reporter]
```

_Figure 1: Proposed validation pipeline for `mdast-check`._

### Module boundaries

The code follows a hexagonal boundary: an application core free of `clap`,
`ortho_config`, Fluent, terminal types, and filesystem I/O, a driving adapter
that is the command line, and a driven adapter that is the validation pipeline.
The core uses the approved `camino::Utf8PathBuf` path value type for input
paths, and core value types may derive `serde` for their data shape.
`ReportOptions` carries the approved reporting inputs that later presentation
stages consume, and `PipelineFailure::outcome` maps failures to `RunOutcome`
while process exit conversion stays at the binary boundary. Roadmap item 1.1.1
establishes this layout with the modules below; the pipeline stages are
placeholders until later items fill them. `cli::config` reads configuration
files through the injected `ConfigFileSource` port, with `FileSystemSource` as
the production adapter and in-memory doubles in tests. `Streams` is the only
route to standard output and error, and `RunEnvironment` is the only route to
the environment; `src/main.rs` supplies their process-backed implementations.

| Module                  | Responsibility                                                                                                                                        |
| ----------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| `outcome`               | The stable exit-code table (`RunOutcome`), the single owner of process exit codes.                                                                    |
| `app`                   | Domain value types (`ValidationInput`, `ReportOptions`) and the `ValidationPipeline` port.                                                            |
| `cli`                   | Parse arguments, compose configuration layers, resolve the locale, render messages, map outcomes.                                                     |
| `cli::args`             | The `clap` command surface and its localized help template.                                                                                           |
| `cli::run`              | The in-process boundary: `RunContext`, `Streams`, `RunEnvironment`, orchestration, and reporting.                                                     |
| `cli::run::diagnostic`  | Localized diagnostic rendering and `clap` error rewriting.                                                                                            |
| `cli::error`            | Invocation errors, including retained error sources through `ErrorSource`.                                                                            |
| `cli::config`           | Declarative layer composition (`ortho_config`), strict per-source checks, path rebasing, and the injected `ConfigFileSource`/`FileSystemSource` edge. |
| `cli::values`           | Shared value checks, so every source accepts the same spellings.                                                                                      |
| `cli::l10n`             | Message identifiers, catalogues, locale resolution, and localizer construction.                                                                       |
| `pipeline`              | The driven adapter. Today a `PendingPipeline`; later the document, schema, and validation stages.                                                     |
| `document` (planned)    | Read Markdown input, preserve path identity, normalize line endings for diagnostics.                                                                  |
| `schema` (planned)      | Load JSON Schema or Markdoc-native schema documents and produce a compiled schema input.                                                              |
| `mdast_model` (planned) | Parse Markdown, serialize MDAST into `serde_json::Value`, and record source positions.                                                                |
| `validate` (planned)    | Call `json-schema-validator-core`, collect failures, normalize error paths.                                                                           |
| `diagnostics` (planned) | Map validation failures onto Markdown spans and render `miette` reports or JSON output.                                                               |

_Table 2: Module responsibilities, implemented and planned._

The name `validate` is reserved for the validator wrapper, so the application
core is `app` rather than `validate`, and a subcommand or adapter never takes
that name. `cli` is the driving adapter and depends on `app`'s contracts, but
`app` has no dependency on `cli` or on any other adapter.

### Composition root and argument reading (D18)

The composition root (`src/main.rs`) reads the process argument vector once and
passes it to `cli::run` as an iterator. Tests inject the argument vector and
never read the process. `std::env::args` and `std::env::args_os` are
deliberately omitted from `clippy.toml`'s `disallowed-methods` (decision D18):
the `OrthoConfig` derive emitted by `ortho_config` also calls `args_os`, so
listing it reports the macro expansion rather than a crate call site. Argument
discipline is held by the single composition-root read and the injected
iterator, not by a lint expectation or a process-wide lock.

## Data model and source mapping

### Why source mapping is explicit

Schema validators typically report violations against a logical JSON instance,
for example a JSON Pointer such as `/children/0/type`. That is necessary but
insufficient for authors working in Markdown. `mdast-check` therefore needs a
secondary index that maps serialized MDAST paths back to the original Markdown
source locations.

### Proposed internal structures

The implementation should introduce the following core types:

```rust
pub struct ParsedDocument {
    pub source_name: SourceName,
    pub markdown: String,
    pub mdast_json: serde_json::Value,
    pub source_index: SourceIndex,
}

pub struct SourceIndex {
    pub by_instance_path: BTreeMap<InstancePath, MarkdownSpan>,
}

pub struct MarkdownSpan {
    pub offset: usize,
    pub length: usize,
    pub line: usize,
    pub column: usize,
}
```

The exact type names may differ, but the separation should remain:

- the parsed document owns the original Markdown text,
- the validation engine sees serialized JSON plus a path index,
- the diagnostic renderer receives structured spans rather than reparsing the
  Markdown source.

### Path indexing strategy

When converting MDAST nodes into `serde_json::Value`, the serializer should
also emit stable instance paths into `SourceIndex`. Each node or field that may
produce a validation error should register the narrowest sensible span:

- node-level violations map to the full source range for the node,
- scalar property violations map to the token or text range that sourced the
  property when available,
- synthesized properties with no direct source range fall back to the nearest
  owning node span,
- document-level failures fall back to the file span.

This index should use the same logical path format that the validator returns.
If `json-schema-validator-core` returns a different path representation, add a
small adapter layer rather than leaking validator-specific path logic into the
diagnostic renderer.

## Markdown parsing and MDAST projection

### Parsing requirements

Use `markdown::to_mdast()` to parse the Markdown input into the crate’s MDAST
representation. Configure parse options explicitly rather than relying on
defaults hidden inside helper functions, so feature support is versioned in one
place.

The first implementation should support CommonMark plus the specific extensions
required by target schemata. Avoid enabling every extension up front, because
the schema surface becomes harder to reason about when nodes appear only under
rare parsing modes.

### JSON projection requirements

The MDAST must be converted into a JSON value that is intentionally designed
for schema validation:

- preserve node `type` values exactly,
- preserve arrays such as `children` in source order,
- serialize optional properties only when present,
- serialize positional metadata only if schemata need to match on it,
- exclude redundant data that would make the schema brittle without serving a
  user-visible need.

The first release should treat the projected JSON shape as an internal
contract. It should be documented in tests and snapshots, but not yet promised
as a public stable API. That gives room to adjust the projection if
`json-schema-validator-core` or `markdown` force a refinement.

## Schema handling

### JSON Schema mode

The baseline mode accepts a schema document written in JSON. The loader should:

1. Read the schema file into a string.
2. Parse it into `serde_json::Value`.
3. Validate the schema itself using `json-schema-validator-core`.
4. Compile or prepare the schema for repeated document validation.

Schema self-validation errors must be treated separately from document
validation errors. They should use `miette` diagnostics against the schema file
path when the failure has a schema location.

### Schema configuration

`ortho-config` v0.11.0 should own configuration loading for:

- default schema path,
- default output format,
- parser feature flags,
- diagnostic behaviour such as `fail_fast` and `max_errors`,
- future schema registry aliases.

The first release keeps precedence conventional, later sources winning:

1. CLI flags
2. environment variables
3. configuration file
4. built-in defaults

The implementation composes these layers explicitly with `ortho-config`'s
declarative API, because its subcommand loaders cannot honour an explicit
`--config` file and its discovery reads ambient process state. See
[ADR 002](adrs/adr-0002-explicit-configuration-layer-composition.md) for the
decision and its rationale.

The configuration keys, their environment variables, and their accepted value
spellings are:

| Key             | Environment variable                      | Accepted values                 |
| --------------- | ----------------------------------------- | ------------------------------- |
| `schema`        | `MDAST_CHECK_CMDS_VALIDATE_SCHEMA`        | A non-empty path other than `-` |
| `schema_format` | `MDAST_CHECK_CMDS_VALIDATE_SCHEMA_FORMAT` | `json` or `markdoc`             |
| `format`        | `MDAST_CHECK_CMDS_VALIDATE_FORMAT`        | `human` or `json`               |
| `fail_fast`     | `MDAST_CHECK_CMDS_VALIDATE_FAIL_FAST`     | `true` or `false`               |
| `max_errors`    | `MDAST_CHECK_CMDS_VALIDATE_MAX_ERRORS`    | A positive integer              |
| `quiet`         | `MDAST_CHECK_CMDS_VALIDATE_QUIET`         | `true` or `false`               |

_Table 3: Configuration keys, environment variables, and accepted values._

A file supplies the keys under `[cmds.validate]`; an unknown key, a key in the
wrong table, and an unknown environment variable with the exact prefix are all
errors that name the offending file or variable. Value checks are shared by
every source, so a spelling accepted on the command line is accepted
everywhere. Implicit file discovery is deferred; a file is read only when
`--config` names it, and the name `.mdast-check.toml` is reserved for discovery
when it arrives. `--document` is command-line only, and `.schema = "-"` is
rejected so `-` only ever means standard input.

### Stretch goal: Markdoc-native schema mode

The Markdown-native schema mode should compile a constrained subset of Markdoc
syntax into the same internal JSON Schema representation used by JSON files.
This keeps validation and diagnostics agnostic to how the schema was authored.

The first useful subset is:

- headings define schema sections or named definitions,
- fenced JSON blocks hold literal keyword payloads where raw JSON is still the
  least ambiguous notation,
- `{% schema %}` tags introduce schema nodes,
- `{% property name="children" %}` tags describe object properties,
- `{% rule keyword="minItems" value=1 /%}` style tags model scalar keywords,
- `{% ref target="definition-id" /%}` compiles to `$ref`.

This mode should be explicitly labelled experimental. It is a stretch goal
because two mappings must both remain readable:

- Markdown authoring syntax to internal schema nodes,
- compiled schema nodes back to author-facing schema diagnostics.

## Localization

User-facing text is localized through Fluent catalogues selected by the user's
locale. See
[ADR 003](adrs/adr-0003-locale-resolution-and-message-catalogues.md) for the
decision and its rationale.

The locale is resolved from `LC_ALL`, `LC_MESSAGES`, `LANG`, and `LANGUAGE`
using gettext conventions: the first non-empty of the three precedence
variables is the effective locale, a C or POSIX locale selects English and
ignores `LANGUAGE`, and otherwise `LANGUAGE` entries are tried first. A
language with no catalogue falls back to English. Resolution is total, never
fails, and never builds a file path from a locale value.

Catalogues live at `locales/<language>/messages.ftl` and are embedded at build
time. English and Japanese ship in the first release. The crate owns every
`clap-error-*` text, because `ortho-config`'s bundled defaults are disabled;
that keeps one source of truth per language and lets any language be selected.
Identifiers follow `ortho-config`'s scheme: `mdast-check-about`,
`mdast-check-validate-args-<arg>-help`, `clap-error-<kind>`, and
`mdast-check-msg-*`. The writing rules, terminology, and translation workflow
are in the localization documentation set:

- [localization style guide](localization-styleguide.md)
- [glossary](localization-glossary.md)
- [translator's guide](translators-guide.md)

## Validation pipeline

### Validation stages

Validation should run in four ordered stages:

1. CLI and configuration validation.
2. Schema loading and schema self-validation.
3. Markdown parsing and MDAST projection.
4. Document validation against the compiled schema.

Stopping early is correct for stages 1 through 3. For stage 4, the default
behaviour should collect multiple validation failures so the user can fix
several issues in one pass. `--fail-fast` overrides that default.

### Error normalization

Wrap validator failures into a crate-local error model before rendering them.
That model should capture:

- the instance path within the projected MDAST,
- the schema path or keyword, when available,
- a human-oriented summary,
- any machine-readable validator code,
- whether the failure has an exact Markdown source span, a parent span, or only
  a document-level fallback.

This keeps `miette` and JSON output stable even if the upstream validator
changes its raw error type layout.

## Diagnostics design

### Error categories

Use `thiserror` for structured domain errors and `miette` for rendered
diagnostics. The top-level categories should be:

- `CliUsageError`
- `ConfigLoadError`
- `SchemaLoadError`
- `SchemaValidationError`
- `MarkdownParseError`
- `DocumentValidationError`
- `InternalInvariantError`

`DocumentValidationError` should aggregate one or more normalized validation
failures while still rendering as a coherent report.

### Friendly message requirements

Friendly messages should answer three questions:

1. What part of the Markdown document is invalid?
2. What rule did the schema require?
3. What concrete change is likely to resolve the failure?

An example human-readable diagnostic shape is:

```plaintext
error: heading node does not satisfy schema
  --> docs/article.md:12:1
   |
12 | ## Release notes
   | ^^^^^^^^^^^^^^^^ expected depth <= 1 for top-level heading
   |
   = schema path: /properties/children/items/anyOf/1/properties/depth/maximum
   = instance path: /children/3/depth
```

The summary line should be authored by `mdast-check`, not copied verbatim from
the validator, so wording remains consistent and oriented towards Markdown
authors.

### JSON output mode

The machine-readable mode should emit a stable JSON envelope:

```json
{
  "document": "docs/article.md",
  "schema": "schema/article.json",
  "valid": false,
  "errors": [
    {
      "message": "heading depth exceeds schema maximum",
      "instance_path": "/children/3/depth",
      "schema_path": "/properties/children/items/anyOf/1/properties/depth/maximum",
      "line": 12,
      "column": 1,
      "length": 16
    }
  ]
}
```

This format should be snapshot-tested and treated as a compatibility contract
once released.

## Testing strategy

### Unit tests

Use `rstest` for parser, projection, schema, and diagnostic mapping tests.
Focus unit tests on narrow contracts:

- MDAST node projection into JSON shape,
- instance path registration in `SourceIndex`,
- validator error normalization,
- message wording and fallback span selection,
- configuration precedence using `ortho-config`.

### BDD tests

Use `rstest-bdd` to describe end-to-end validation behaviour in `.feature`
files. These tests should cover scenarios such as:

- validating a conforming document,
- reporting multiple failures from one document,
- mapping a nested node failure back to the correct source line,
- distinguishing invalid schema input from invalid Markdown input,
- validating Markdoc-native schemata in experimental mode.

Feature layout, fixture wiring, and step-definition behaviour should follow the
documented `rstest-bdd` patterns for feature files, `#[scenario]` bindings, and
fixture injection. See [`rstest-bdd` user's guide](./rstest-bdd-users-guide.md).

### Snapshot tests

Use `insta` and `assert-cmd` for output snapshots:

- command success and failure output,
- JSON output envelopes,
- `miette` human-readable reports,
- compiled Markdoc schema snapshots for the stretch goal.

### Fixture strategy

Large Markdown documents, schema documents, and feature inputs should live in
fixture files with extensions such as `.md.fixture`, `.json.fixture`, and
`.feature`. Load them using `include_str!` so tests remain deterministic and do
not rely on runtime filesystem state.

Suggested layout:

```plaintext
tests/
  fixtures/
    markdown/
      valid-article.md.fixture
      invalid-heading-depth.md.fixture
    schema/
      article-schema.json.fixture
      invalid-schema.json.fixture
    markdoc/
      article-schema.md.fixture
  features/
    validate_document.feature
```

## Observability and debugging

The first release does not need full tracing infrastructure, but it should
support predictable debugging:

- `RUST_LOG`-controlled debug logs around schema loading and validation stages,
- an `mdast_check_invocation` tracing span around the run boundary so parsing,
  configuration resolution, pipeline execution, and reporting share one
  invocation scope; it captures no arguments, environment values, or
  configuration contents,
- optional `--format json` output for editor or CI tooling,
- snapshot-friendly deterministic ordering of reported errors,
- no colour or terminal-width dependency in snapshot tests unless explicitly
  normalized.

The crate depends directly on `tracing = "0.1.45"` (D19) only for the field-free
`mdast_check_invocation` span, because `ortho_config` does not re-export it.

## Risks and mitigations

| Risk                                                            | Why it matters                                                     | Mitigation                                                                                         |
| --------------------------------------------------------------- | ------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------- |
| Validator paths do not align cleanly with projected JSON paths. | Diagnostics could point to the wrong Markdown span.                | Introduce a normalization layer and test it with nested-node fixtures.                             |
| MDAST projection exposes too much parser metadata.              | Schema authoring becomes brittle and difficult to read.            | Keep the projected shape intentionally small and add metadata only when a schema needs it.         |
| Markdoc-native schema syntax becomes too magical.               | Authors may not understand what schema is actually being enforced. | Keep the first subset explicit, compile to JSON Schema snapshots, and document the generated form. |
| Friendly diagnostics drift from validator semantics.            | Messages may become inaccurate or misleading.                      | Preserve schema path and instance path in every normalized failure and snapshot-test wording.      |

_Table 3: Initial implementation risks and mitigations._

## Implementation plan summary

The recommended implementation order is:

1. establish the CLI and configuration shell,
2. parse Markdown and project MDAST plus source paths,
3. integrate schema validation and normalized error mapping,
4. render friendly diagnostics with snapshot coverage,
5. add experimental Markdoc schema compilation on top of the existing core.

This order keeps the highest-risk technical seam, source-aware diagnostic
mapping, visible early while preventing the Markdoc stretch goal from blocking
the baseline deliverable.
