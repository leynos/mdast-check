# Translator's guide

This guide explains how `mdast-check`'s messages are stored, selected, and
validated, so a translator can add or update a language with confidence.
Writing rules are in the [localization style guide](localization-styleguide.md)
and terminology is in the [localization glossary](localization-glossary.md);
read both before editing a catalogue.

## 1. Introduction

`mdast-check` uses Fluent (`.ftl`) catalogues and the localization support of
`ortho-config` v0.11.0. The source locale is English (`en`, en-GB Oxford
spelling); Japanese (`ja-JP`) also ships in this release. The surfaces are the
command-line help, the version line, argument-parsing errors, configuration and
value errors, and the placeholder message.

There is one initialization stage: [`cli::run`](../src/cli/run/mod.rs) resolves
the locale and builds the localizer before it parses anything, so help and
errors use the same language.

## 2. The locale registry

The registry is `Catalogues` in
[`src/cli/l10n/catalogue.rs`](../src/cli/l10n/catalogue.rs).
`Catalogues::shipped()` embeds the catalogues with `include_str!` from
`locales/<language>/messages.ftl`. That method is the only place a shipped
language is registered; adding one is a change there, not a second list
elsewhere.

Resolution, in [`src/cli/l10n/locale.rs`](../src/cli/l10n/locale.rs), is
gettext-style:

1. the first non-empty of `LC_ALL`, `LC_MESSAGES`, `LANG` is the effective
   locale;
2. a C or POSIX effective locale selects English and ignores `LANGUAGE`;
3. otherwise the colon-separated `LANGUAGE` entries are tried first, then the
   effective locale;
4. each candidate is normalized (`ja_JP.UTF-8@euro` becomes `ja-JP`), and the
   first whose language has a catalogue wins;
5. otherwise English.

Locales are compared by their bare language subtag, so `en-GB` and `en-US` both
select English, and `ja-JP` and `ja` both select Japanese. There is no separate
per-message fallback chain. A missing application message renders its
identifier, while a missing parser-error translation falls back to `clap`'s own
English text; the tests treat either as a defect.

## 3. File structure

Source and translation resources live at:

- `locales/en/messages.ftl` (authoritative source);
- `locales/ja/messages.ftl` (shipped translation).

Both files are plain Fluent. They contain comments at the top explaining the
identifier scheme. Translators edit only the value after `=`; identifiers,
comments, and placeables are preserved.

`ortho-config`'s bundled default catalogues are disabled, so this crate owns
every `clap-error-*` text as well as its own messages. A Fluent resource is
normalized by the library before parsing: a dotted identifier becomes
hyphenated. This crate's identifiers already use hyphens, so no normalization
changes them.

## 4. Message key conventions

Identifiers follow `ortho-config`'s scheme:

| Family                                       | Purpose                          |
| -------------------------------------------- | -------------------------------- |
| `mdast-check-about`                          | Root command about text          |
| `mdast-check-validate-about`                 | `validate` subcommand about text |
| `mdast-check-validate-args-<arg>-help`       | Argument help text               |
| `mdast-check-validate-args-<arg>-value_name` | Argument value placeholder       |
| `mdast-check-msg-*`                          | Messages the crate renders       |
| `clap-error-<kind>`                          | Argument-parsing errors          |

_Table 1: Message identifier families._

The subcommand names `msg` and `error` are reserved so a derived identifier
cannot collide with a crate message. Do not define `*-usage`, `*-version`, or
`*-long_version`: those identifiers replace the parser's generated usage line
and the package version with fixed text.

## 5. Variable usage

Placeables use Fluent syntax, `{ $name }`. The names are fixed by the call site
and must match exactly; a message renders with its identifier as the fallback
text if a placeable is missing. The variables in this release are:

| Variable                 | Meaning                                           |
| ------------------------ | ------------------------------------------------- |
| `{ $key }`               | The flag, key, or variable that holds a bad value |
| `{ $value }`             | The offending value, verbatim                     |
| `{ $path }`              | A configuration-file path, verbatim               |
| `{ $chain }`             | An `extends` cycle chain, verbatim                |
| `{ $variable }`          | An environment-variable name, verbatim            |
| `{ $argument }`          | A command-line argument, verbatim (parser text)   |
| `{ $valid_subcommands }` | The accepted subcommands                          |
| `{ $subcommand }`        | An unrecognized subcommand                        |
| `{ $message }`           | A rendered diagnostic message, verbatim           |

_Table 2: Placeable variables._

Preserve every placeable the source message uses, with the same name. Move a
placeable within the sentence to suit natural grammar. Do not add a placeable
the source does not use, and do not remove one.

Values are inserted verbatim: no isolating marks, no number formatting. A path
or flag name therefore appears exactly as the user wrote it. Parser error text
is not a placeable: each failure has its own message identifier so translators
can render the condition in their own language.

## 6. Plural forms

No message in this release selects on a plural category. The only numeric value
is a count in `{ $value }`, rendered as supplied. If a later message needs
plurals, this section must record the runtime's plural engine and the required
default variant before that message is translated; do not assume English
categories apply.

## 7. Adding or updating a locale

To add a language:

1. Create `locales/<language>/messages.ftl` with every identifier the English
   catalogue defines. Copy `locales/en/messages.ftl` as a scaffold, then
   translate every value; a copied source catalogue is not a translation.
2. Translate all the `clap-error-*` texts as well as the `mdast-check-msg-*`
   messages, because the bundled defaults are disabled.
3. Apply the terminology and register notes from the
   [glossary](localization-glossary.md), adding a locale section if the
   language is new. Mark decisions that a fluent reviewer has not approved.
4. Register the language in `Catalogues::shipped()` with `include_str!`.
5. Run the gates. The catalogue-parity test
   (`japanese_catalogue_covers_every_identifier` generalizes to each shipped
   language), the localized-output test, and the pseudo-locale leaked-English
   test must all pass:

   ```sh
   make test
   make lint
   ```

6. Update the users' guide's language section and this guide's registry list.

To update an existing locale, edit only the values whose English source
changed, keep the identifier set in step with English, and rerun the same
gates. Do not re-register a language that already ships.

## 8. Review and approval

A language ships unreviewed until a fluent reviewer approves it. The Japanese
catalogue is marked unreviewed in the
[glossary](localization-glossary.md#japanese-ja-jp). A reviewer approves by
confirming meaning, terminology, register, placeables, and literal tokens
against this guide and the style guide, then recording the reviewer and date in
the glossary's provenance paragraph. After approval, move the language out of
the unreviewed note and into the normative terminology.

## Known runtime limitations

- Fluent isolation is disabled; interpolated values are not wrapped for bidi
  context. No right-to-left language ships. Adding one must revisit this.
- There is no `--locale` flag; the locale comes from the environment only.
- Windows locale APIs are not consulted; Windows users set `LANG` or `LANGUAGE`
  explicitly.
- A missing application message renders its identifier, and a missing
  parser-error translation falls back to `clap`'s English, rather than to
  another language.
