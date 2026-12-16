# Localization glossary

This glossary records the terminology `mdast-check` uses across its catalogues,
so a translator can trace each per-locale choice to a source decision. The
authoritative source locale is English (en-GB Oxford spelling) in
`locales/en/messages.ftl`; the shipped Japanese catalogue is
`locales/ja/messages.ftl`. Writing rules live in the
[localization style guide](localization-styleguide.md), and catalogue mechanics
and validation live in the [translator's guide](translators-guide.md).

Terms are grouped by the product's real domains. Invariant interface names are
recorded once, with the scope of the invariant stated.

## Source and interface names

These are interface, not prose. They keep their exact spelling in every
catalogue, including Japanese:

| title               | preferred         | allowed | forbidden                          |
| ------------------- | ----------------- | ------- | ---------------------------------- |
| Product name        | `mdast-check`     | —       | MDAST Check; Mdast-Check           |
| Validate subcommand | `validate`        | —       | check; verify                      |
| Document flag       | `--document`      | —       | --doc; --file                      |
| Schema flag         | `--schema`        | —       | --schema-file                      |
| Schema format flag  | `--schema-format` | —       | --format-schema                    |
| Config flag         | `--config`        | —       | --configuration                    |
| Format flag         | `--format`        | —       | --output; --output-format          |
| Fail-fast flag      | `--fail-fast`     | —       | --failfast; --fail_fast            |
| Max errors flag     | `--max-errors`    | —       | --maxerrors; --max_errors          |
| Quiet flag          | `--quiet`         | —       | --silent                           |
| Stdin marker        | `-`               | —       | stdin; standard input (as a value) |

_Table 1: Invariant product and interface names._

The standard-input convention is prose, but its literal value `-` is interface:
a message may explain that `-` means standard input, but never replaces `-`
with a word.

## Domain concepts

The next table covers the concepts a message explains. Unlike interface names,
these translate; the preferred English form is the source spelling.

| title                | preferred               | allowed                         | forbidden                     |
| -------------------- | ----------------------- | ------------------------------- | ----------------------------- |
| Markdown document    | Markdown document       | document                        | markdown; MD file             |
| Schema document      | schema, schema document | JSON Schema document            | schema file (as a value)      |
| Syntax tree          | syntax tree             | abstract syntax tree (MDAST)    | parse tree                    |
| Validation           | validation              | check (only as the user's verb) | verification                  |
| Validation failure   | validation failure      | validation error                | fault                         |
| Invocation           | invocation              | command line                    | call                          |
| Configuration file   | configuration file      | config file                     | settings file                 |
| Environment variable | environment variable    | variable                        | env var                       |
| Exit status          | exit status             | exit code                       | return code                   |
| Value                | value                   | —                               | argument (for a flag's value) |

_Table 2: Domain concept terminology in the source locale._

The distinction between _validation_ and _verification_ is deliberate: the
product validates a document against a schema, and _verification_ describes how
the product itself is tested. Do not use "verification" for a schema mismatch.

The distinction between _invocation_ and _command line_ is also deliberate:
_invocation_ names the error category (exit `2`), and a message may refer to
the command line when it tells the reader where a value came from.

## Localizability notes

Several terms are hard to translate because of polysemy or false friends.

- **Value.** In this product, _value_ always means the text a flag, variable, or
  key holds, never a moral or numeric "value" in the abstract. A value error
  names both the key and the offending value.
- **Schema.** A schema is a JSON Schema document. In Japanese, prefer a
  transliteration of "schema" (スキーマ) rather than a native word for
  "format", because the schema is a specific artefact the user supplies.
- **Validation.** Japanese has several words for checking. _検証_ is the
  preferred term for the product's action, matching the source's technical
  register, rather than a casual word for "checking".
- **Exit status.** The number a process returns. Distinguish it from a
  validation failure's meaning: the exit status is nonzero for a failure, but
  the two concepts are not synonyms.
- **Standard input.** The stream, not a file. The literal `-` selects it. A
  message may name the stream in prose but never changes the literal.

## Japanese (`ja-JP`)

Japanese ships in this release. The terminology and register below are a
working translation and are marked **unreviewed** until a fluent reviewer
approves them; identifiers do not change when wording does.

### Register and address form

Plain polite (です・ます) for explanatory help and status; a direct, neutral
instruction form for a remedy line. Messages do not use honorifics (敬語)
toward the reader, because the reader is a developer running a command. They do
not use casual forms either.

### Transliteration and loans

Technical terms are commonly rendered in katakana. The preferred loans are:

| title                      | preferred    | allowed                    | forbidden          |
| -------------------------- | ------------ | -------------------------- | ------------------ |
| Markdown                   | Markdown     | マークダウン               | MD                 |
| JSON Schema (as a concept) | スキーマ     | JSON Schema; JSON スキーマ | 形式; フォーマット |
| Validation (the action)    | 検証         | チェック                   | 確認               |
| Environment variable       | 環境変数     | —                          | 環境設定           |
| Configuration file         | 構成ファイル | 設定ファイル               | コンフィグ         |

_Table 3: Japanese terminology (**unreviewed**; pending a fluent reviewer)._

### Hazards

- Do not translate the literal tokens in Table 1. A Japanese message keeps
  `--document`, `MDAST_CHECK_CMDS_VALIDATE_SCHEMA`, and every accepted value in
  ASCII exactly as the source spells them.
- Keep a space between Japanese text and an embedded ASCII literal or number,
  which reads better in a terminal and matches the surrounding punctuation.
- Japanese has no grammatical plural, so a message that the source writes in
  the plural needs no count agreement; state the count from `{ $value }`
  unchanged.
- Preserve the sentence order the source uses for value errors: the condition,
  then the accepted choice, then the rejected value. Reordering is permitted
  where Japanese reads more naturally, provided every placeable remains.

### Provenance

The working translation was produced for this release without an external
reviewer. Its status is **unreviewed**; the
[translator's guide](translators-guide.md) records how a reviewer approves or
amends it.

## Maintenance

A terminology change is accepted by updating this glossary first, then the
affected catalogue entries, then the messages that use them, and finally the
localized-output tests that assert Japanese text. Do not rewrite a catalogue
under a documentation-only request. Record the reviewer and date of an approval
in the locale section's provenance paragraph, and move a term from the
unreviewed note into the normative table only when its translation is approved.
