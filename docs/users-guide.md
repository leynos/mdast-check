# mdast-check user's guide

This guide is for people who run `mdast-check` to check a Markdown document
against a JSON Schema. It covers release 0.1.0, an early-adopter release whose
command-line interface, configuration keys, and message wording may change
before 1.0. Pin the version if you depend on them.

Two things are deliberately unfinished in this release, and this guide states
them plainly rather than burying them: the validation pipeline is not
implemented, so a correct invocation exits `5`, and several flags are parsed
and carried but have no effect until later roadmap items. Both are described
under [Interpret exit codes](#interpret-exit-codes) and
[Know what this release does not do](#know-what-this-release-does-not-do).

## Install and build

Build the binary from a checkout by running `cargo build`. The binary is
`target/debug/mdast-check`. On Linux, install `mold` first, because the
development build links with it.

## Check an invocation

Run the `validate` subcommand with a document and a schema:

<!-- tested-example: first-run -->
```sh
target/debug/mdast-check validate --document docs/article.md --schema schema/article.json
```

This release reports that validation is not implemented and exits `5`; see
[Interpret exit codes](#interpret-exit-codes) for why that is deliberate.

## Choose the document and schema

`--document` is required and names the Markdown document. Use `-` to read the
document from standard input:

<!-- tested-example: stdin -->
```sh
target/debug/mdast-check validate --document - --schema schema/article.json
```

`--schema` names the JSON Schema document. It is required in effect: if no
source supplies it, the run exits `2` and says so. The schema path must not be
`-`, which always means "the document comes from standard input"; to name a
file literally called `-`, write `./-`.

`--schema-format` forces the schema language, `json` or `markdoc`. When it is
omitted, the format is inferred in a later release; this release carries the
value unchanged.

## Configure defaults with a file

Pass `--config` to read settings from a TOML file:

<!-- tested-example: config-file -->
```toml
[cmds.validate]
schema = "schemas/article.json"
format = "json"
fail_fast = true
```

<!-- tested-example: config-run -->
```sh
target/debug/mdast-check validate --document docs/article.md --config mdast-check.toml
```

The `[cmds.validate]` table accepts exactly these keys: `schema`,
`schema_format`, `format`, `fail_fast`, `max_errors`, and `quiet`. An unknown
key is an error, not a warning, and the message names the key and the file. A
key in the wrong table, such as a top-level `schema` or a `[cmds.lint]` table,
is an error for the same reason. A key with the wrong TOML type, such as
`fail_fast = "yes"`, is also an error that names the key and the file.

A relative `schema` is resolved against the directory of the configuration file
that sets it, so the file above finds `schemas/article.json` beside itself.
Absolute paths and paths from the environment or command line are used as
written.

A configuration file may `extends` another file:

<!-- tested-example: config-extends -->
```toml
extends = "base.toml"

[cmds.validate]
format = "human"
```

The chain is applied from the outermost ancestor to the named file, so the file
named on the command line wins. A cycle, a missing parent, or a malformed file
is an error that names the file.

Only a file named by `--config` is read. `mdast-check` does not search the
working directory, your home directory, or XDG directories for configuration in
this release. The name `.mdast-check.toml` is reserved for that discovery when
it arrives.

## Set defaults with environment variables

Each configuration key has an environment variable. The prefix is exact and
case-sensitive:

| Key             | Environment variable                      |
| --------------- | ----------------------------------------- |
| `schema`        | `MDAST_CHECK_CMDS_VALIDATE_SCHEMA`        |
| `schema_format` | `MDAST_CHECK_CMDS_VALIDATE_SCHEMA_FORMAT` |
| `format`        | `MDAST_CHECK_CMDS_VALIDATE_FORMAT`        |
| `fail_fast`     | `MDAST_CHECK_CMDS_VALIDATE_FAIL_FAST`     |
| `max_errors`    | `MDAST_CHECK_CMDS_VALIDATE_MAX_ERRORS`    |
| `quiet`         | `MDAST_CHECK_CMDS_VALIDATE_QUIET`         |

_Table 1: Configuration keys and their environment variables._

<!-- tested-example: env -->
```sh
MDAST_CHECK_CMDS_VALIDATE_SCHEMA=schema/article.json target/debug/mdast-check validate --document docs/article.md
```

Accepted value spellings are the same as on the command line:

| Key             | Accepted values                 |
| --------------- | ------------------------------- |
| `schema`        | A non-empty path other than `-` |
| `schema_format` | `json` or `markdoc`             |
| `format`        | `human` or `json`               |
| `fail_fast`     | `true` or `false`               |
| `max_errors`    | A positive whole number         |
| `quiet`         | `true` or `false`               |

_Table 2: Accepted value spellings._

Booleans accept only `true` and `false`. `1` and `0` are rejected, and the
message lists the accepted spellings.

A variable with the exact prefix but an unknown suffix, such as
`MDAST_CHECK_CMDS_VALIDATE_FAILFAST`, is an error that names the variable and
lists the accepted names. A variable in this namespace whose name or value is
not valid UTF-8 is also rejected with a message naming the variable. This
catches a misspelling at once, at the cost of tolerating no version skew: an
older binary meeting a variable added in a later release reports an error. A
variable that does not carry the exact prefix, including a lower-case one, is
ignored.

## Override for one run

Sources layer, and a later source wins for every key it defines:

1. built-in defaults;
2. the `--config` file and each file it `extends`;
3. environment variables;
4. the command line.

<!-- tested-example: override -->
```sh
MDAST_CHECK_CMDS_VALIDATE_FORMAT=json \
    target/debug/mdast-check validate --document docs/article.md \
    --schema schema/article.json --format human
```

Here `--format human` beats the environment's `json`. A flag you do not supply
contributes nothing, so an unset `--format` does not mask the environment or a
file.

The two booleans take an optional value after `=`. A bare `--quiet` sets
`true`, and `--quiet=false` turns it off even when a file or the environment
set it to `true`:

<!-- tested-example: boolean-off -->
```sh
target/debug/mdast-check validate --document docs/article.md --schema schema/article.json --quiet=false
```

`--quiet false`, with a space, is rejected: the value must be attached with `=`.

## Choose the language of help and messages

Help text, argument-parsing errors, and every other message follow your locale.
Resolution reads, in this order, the first non-empty of `LC_ALL`,
`LC_MESSAGES`, and `LANG`. If that value is `C` or `POSIX`, English is used and
`LANGUAGE` is ignored. Otherwise the colon-separated entries of `LANGUAGE` are
tried first, then the effective locale. A language with no catalogue falls back
to English.

Codesets and modifiers are ignored: `ja_JP.UTF-8` and `ja_JP.eucJP@euro` both
select Japanese. English and Japanese ship in this release.

<!-- tested-example: locale-japanese -->
```sh
LANG=ja_JP.UTF-8 target/debug/mdast-check validate --help
```

An unknown language falls back to English rather than failing:

<!-- tested-example: locale-fallback -->
```sh
LANG=zz_ZZ.UTF-8 target/debug/mdast-check validate --help
```

On Windows, set `LANG` or `LANGUAGE` explicitly; the Windows locale APIs are
not consulted.

## Interpret exit codes

Every run exits with one of six stable codes:

| Code | Meaning                                       |
| ---- | --------------------------------------------- |
| `0`  | The document satisfied the schema             |
| `1`  | The document does not satisfy the schema      |
| `2`  | The invocation or configuration is invalid    |
| `3`  | The schema document is invalid or unsupported |
| `4`  | The Markdown document could not be parsed     |
| `5`  | An unexpected internal failure                |

_Table 3: Stable exit codes._

In this release the validation pipeline is not implemented, so a correct
invocation exits `5` with "Document validation is not implemented yet." on
standard error. This is deliberate: exit `0` would tell continuous integration
that an unchecked document is valid, and exit `2` would blame a correct
invocation. **`5` is not transient here**; retrying does not help until a later
release implements validation. Codes `1`, `3`, and `4`, and `0` for a validated
document, become reachable as roadmap items 1.2.1 to 1.3.2 land.

## Rely on the output streams

Help and version go to standard output and exit `0`. Every diagnostic,
including an invocation error, goes to standard error. This separation means
redirecting standard output captures the help text without the error, and
redirecting standard error captures the diagnostics without the help.

Output is plain text with no colour, and no meaning is carried by colour alone,
so it reads correctly when piped, redirected, or passed to a screen reader.

## Know what this release does not do

`--format`, `--fail-fast`, `--max-errors`, and `--quiet` are parsed, merged,
and carried in the resolved settings, but they have no effect yet. Output
rendering, quiet suppression, fail-fast behaviour, and error capping belong to
roadmap items 2.1.2, 2.2.1, and 2.2.2. The users' guide for a later release
describes their behaviour.

There is no `--locale` flag. The locale is read from the environment only.

There is no automatic configuration-file discovery. Only `--config` reads a
file.

There is no Markdown parsing, schema loading, or validation yet.
