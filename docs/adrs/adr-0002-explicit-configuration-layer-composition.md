# Architectural decision record (ADR) 002: Compose configuration layers explicitly with ortho-config

## Status

Accepted on 16 December 2026. Configuration is composed explicitly from
defaults, an optional `--config` file chain, environment variables, and the
command line, using `ortho-config` v0.11.0's declarative merge API, with every
layer checked before it is merged.

Amended on 20 December 2026 (clarification of the configuration-key checklist);
see [Amendments](#amendments).

## Date

2026-12-16.

## Context and problem statement

`mdast-check` must resolve eight settings across four sources with a fixed
precedence, and it must report a mistake against the source that contains it.
`ortho-config` v0.11.0 offers three ways to load a subcommand's configuration,
and none of them fits without cost:

1. The subcommand `_with_env` loaders discover files from a base directory, the
   home directory, and the XDG directories. They take no explicit file path, so
   `--config` cannot be honoured through them.
2. The root derived loader honours a renamed `--config` flag, but it flattens
   the subcommand and its `[cmds.validate]` file shape, so the same key would
   be spelled differently from a file and from a flag.
3. `ConfigFilePolicy` can name a file, but with no explicit path it falls
   through to system, user, and project discovery, and its builder reads the
   process environment and working directory unless told otherwise.

The repository also requires testable, process-free behaviour: a test must not
change the process environment or working directory, and Clippy forbids the
`std::env` reads that ambient discovery performs.

## Decision drivers

- One spelling per setting across every source.
- A relative `--config` resolved against an injected working directory.
- No file read unless `--config` names one.
- Every rejection attributed to the file or variable that holds the bad value.
- Deterministic tests that run concurrently and never touch process state.

## Options considered

| Option                         | Explicit file | Ambient reads | Per-source errors | Testable |
| ------------------------------ | ------------- | ------------- | ----------------- | -------- |
| Subcommand `_with_env` loaders | No            | Yes           | No                | Partly   |
| Root derived loader            | Yes           | Yes           | No                | Partly   |
| `ConfigFilePolicy`             | Partly        | Yes           | No                | No       |
| Declarative `MergeComposer`    | Yes           | No            | Yes               | Yes      |

_Table 1: Configuration-loading options against the required properties._

## Decision outcome

Compose the layers explicitly. The CLI adapter parses arguments with
`LocalizedParse::try_parse_localized_with_matches`, then builds a
`MergeComposer` with, in order:

1. a defaults layer (`format = human`, `fail_fast = false`, `quiet = false`);
2. when `--config` is given, one file layer per element of
   `load_config_file_as_chain(path)`, root ancestor first, each reduced to its
   `[cmds.validate]` table and checked;
3. an environment layer built from a direct, exact-prefix scan of the injected
   `ScanEnvSource` over `MDAST_CHECK_CMDS_VALIDATE_*`;
4. a command-line layer produced by `ortho_config::sanitize_value` over the
   parsed arguments, which drops `None` fields.

`ValidateConfig::merge_from_layers` performs the merge. A relative `--config`
is resolved against the injected environment's `current_dir`; `Ok(None)` from
the chain loader becomes a missing-file invocation error.

Each layer is checked on its own, because the merge reports a type error only
after merging and cannot say which source held the value. A file layer is
deserialized into `#[serde(deny_unknown_fields)]` structs (root: only `cmds`;
`cmds`: only `validate`; `validate`: only the six keys, each `Option`), then
each present value passes the shared value checks. The environment layer
rejects a variable with the exact prefix but an unknown suffix, a non-UTF-8
value, or a value that fails the checks. The failures are invocation errors
naming the file or variable.

Value checks live in `cli::values`, shared by every source, rather than in
`clap` parsers, so every source accepts the same spellings and every rejection
has a catalogue message:

| Key             | Accepted                              |
| --------------- | ------------------------------------- |
| `schema`        | A non-empty UTF-8 path other than `-` |
| `schema_format` | `json` or `markdoc`                   |
| `format`        | `human` or `json`                     |
| `fail_fast`     | `true` or `false`                     |
| `max_errors`    | A positive integer (`0` is rejected)  |
| `quiet`         | `true` or `false`                     |

_Table 2: Accepted value spellings for each configuration key._

Booleans accept only `true` and `false`; environment `1` and `0` are rejected
with a message listing the accepted spellings. On the command line the booleans
follow `ortho_config`'s `--flag[=BOOL]` convention: a bare flag sets `true`,
`--quiet=false` overrides a configured `true`, and `--quiet false` is rejected
because the value must be attached with `=`.

A relative `schema` read from a file is resolved against that file's canonical
directory; a relative `schema` from the environment or the command line stays
relative to the working directory. An empty `schema` is an invocation error, and
`schema = "-"` is rejected so that `-` only ever means the document comes from
standard input; a file literally named `-` remains reachable as `./-`.

### Reserved names and deferred discovery

Implicit configuration-file discovery is not implemented. A file is read only
when `--config` names it. The name `.mdast-check.toml` is reserved for the
discovery a later roadmap item adds, at which point an explicit `--config`
disables discovery. No configuration-path environment variable is defined.

### Strictness and version skew

An unknown key in a file and an unknown variable with the exact prefix are both
errors rather than warnings. This catches a misspelling at once, but it means
an older binary meeting a variable for a key added in a later release reports
an error; the users' guide states this, and the message lists the accepted
names.

## Consequences

- The CLI adapter owns layer construction; `ortho_config` owns merge
  semantics, so `merge_value`'s "later scalar wins, absent leaves it, `null`
  replaces it" rule governs precedence.
- `--document` is command-line only and is never a configuration key, so a run
  cannot take its document from a file or the environment.
- Every value rejection names its source, which informal merge attempts on the
  stale branch failed to do.
- New keys must be added in every place listed under
  [Add or change a configuration key](../developers-guide.md#add-or-change-a-configuration-key);
  see [Amendments](#amendments).

## Known risks and limitations

- `ortho_config`'s file loading canonicalizes paths and converts a non-UTF-8
  directory lossily; the rebasing above therefore uses the canonical directory.
- Strict environment checking breaks a CI job that sets an unknown
  `MDAST_CHECK_CMDS_VALIDATE_*` variable. The users' guide documents the
  accepted names, and the error lists them.
- The environment layer is built by hand rather than with `CsvEnv`, which
  matches prefixes case-insensitively, splits values on commas, types scalars
  through Figment, converts non-UTF-8 values lossily, and loses the variable
  name.

## Revisit trigger

Re-evaluate this decision when `ortho-config` gains explicit-file support for
subcommands, or when it offers per-source error attribution after a merge.

## Amendments

### 20 December 2026: configuration-key checklist

The original consequence stated that new keys "must be added in four places:
the strict file struct, the merged struct, `cli::values`, and the catalogue".
The implementation also requires the `cli::args::ValidateArgs` flag, the
environment suffix in `cli::config::env::SUFFIXES`, the file-error type table,
the tests, and the users' guide key tables. The authoritative checklist is
[Add or change a configuration key](../developers-guide.md#add-or-change-a-configuration-key).
