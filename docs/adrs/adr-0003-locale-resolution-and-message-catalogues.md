# Architectural decision record (ADR) 003: Resolve the locale at the boundary and own the message catalogues

## Status

Accepted on 16 December 2026. The application resolves the locale from the
injected environment against catalogues it owns, disables `ortho-config`'s
bundled default catalogues, and ships English and Japanese.

Amended on 20 December 2026 (clarification of missing-message fallbacks); see
[Amendments](#amendments).

## Date

2026-12-16.

## Context and problem statement

`mdast-check` must localize help text, argument-parsing errors, and every other
message it prints. `ortho-config` v0.11.0's localization support provides a
Fluent localizer and a localized parse, but it deliberately leaves two things
to the application:

- **Locale resolution.** No environment locale resolver is implemented; the
  upstream design marks one as proposed. The library expects the application to
  choose a locale.
- **Catalogue ownership.** `FluentLocalizer::try_build` fails with
  `UnsupportedLocale` for any language other than `en` or `ja` unless
  `disable_defaults()` is called. Its bundled defaults match by language
  subtag, so an `en-GB` user would receive `en-US` text, and its bundles wrap
  interpolated values in Unicode isolation marks.

The repository also requires tests that never touch process state, so locale
resolution cannot read `std::env` directly.

## Decision drivers

- One source of truth per language, including every `clap-error-*` text.
- Any language selectable, including a generated test pseudo-locale, without a
  code change.
- Locale resolution that is total, never fails, and never builds a file path
  from a locale value.
- The gettext conventions users already know, including `LANGUAGE`.
- No isolation marks in terminal diagnostics.

## Options considered

| Option                                 | Language coverage | Isolation marks | Testable seam | `en-GB` spelling |
| -------------------------------------- | ----------------- | --------------- | ------------- | ---------------- |
| Bundled defaults only                  | `en`, `ja`        | Yes             | No            | `en-US` only     |
| Defaults layered over consumer bundles | `en`, `ja` plus   | Yes             | Partly        | Mixed            |
| Consumer bundles, defaults disabled    | Any               | No              | Yes           | Owned            |

_Table 1: Localizer construction options against the required properties._

## Decision outcome

### Locale resolution

Resolution is gettext-style, from the injected environment:

1. Take the first non-empty of `LC_ALL`, `LC_MESSAGES`, `LANG` as the
   effective locale.
2. If it is `C` or `POSIX` (after stripping any `.codeset` and `@modifier`),
   use English and ignore `LANGUAGE`, matching gettext's suppression of
   `LANGUAGE` in the C locale.
3. Otherwise consider the colon-separated entries of a non-empty `LANGUAGE`
   first, then the effective locale.
4. Normalize each candidate: `ja_JP.UTF-8@euro` becomes `ja-JP`; modifiers are
   ignored.
5. Choose the first whose language has an injected catalogue; otherwise
   English.

Resolution is total and never fails. The set of catalogues is injected, so
resolution chooses among languages that are already parsed and never turns a
locale value into a filesystem path. English is always in the set and is the
final fallback.

### Localizer construction

Build a `FluentLocalizer` with
`FluentLocalizer::builder(locale).disable_defaults().with_consumer_bundle(bundle).try_build()`,
where the bundle is a `fluent_bundle::concurrent::FluentBundle` created with
`new_concurrent` and `set_use_isolating(false)` from the chosen catalogue. If
construction fails, use English the same way; if that fails, use
`NoOpLocalizer`, so messages render as their identifiers: a visible failure
rather than silent English.

### Catalogues and identifiers

Catalogues live at `locales/<language>/messages.ftl` and are embedded with
`include_str!`. English (`en`, en-GB Oxford spelling) and Japanese (`ja-JP`)
ship in this release. This crate's catalogues define every `clap-error-*` text
the run can reach, so no bundled `ortho_config` text is consulted.

Identifiers follow `ortho_config`'s scheme:

- `mdast-check-about` and `mdast-check-validate-about` for the two commands;
- `mdast-check-validate-args-<arg>-help` and `...-value_name` for arguments;
- `clap-error-<kind>` for argument-parsing errors;
- `mdast-check-msg-*` for messages this crate renders.

The subcommand names `msg` and `error` are reserved so a derived identifier
cannot collide with a crate message. Catalogues must not define `*-usage`,
`*-version`, or `*-long_version`, which would replace `clap`'s generated usage
line and the package version.

The Japanese catalogue defines exactly the identifier set the English catalogue
defines; a parity test enforces this, and a "not English" test rejects a
Japanese value copied from English.

### Keeping `clap`'s English out

`clap` contributes English that no localizer is asked for: help headings, the
generated `help` subcommand, `[possible values: ...]` annotations, and the "For
more information, try '--help'." tail. The decision therefore also:

- disables the help subcommand and writes accepted values into each argument's
  catalogue help, so no possible-values annotation appears;
- supplies explicit `help` and `version` arguments whose descriptions are
  catalogue messages;
- replaces `clap`'s error tail with a catalogue `mdast-check-msg-try-help`
  line;
- checks the result with a generated pseudo-locale whose every message is
  wrapped in `⟦`/`⟧` and whose letters are accented, so any English left in the
  output fails a test.

`ortho_config` drops empty context values before formatting a catalogue message.
`clap` reports a valued option given without a value as `InvalidValue` with an
empty value, and a numeric value parser reports an empty attached value as
`ValueValidation`, so the catalogues cannot interpolate `{ $value }` and the
upstream helper returns the English `clap` error unchanged.
`cli::run::usage_error_message` recognizes both shapes and renders
`mdast-check-msg-missing-value` with the argument name, so no English leaks
without changing `ortho_config`.

### Pseudo-locale

The pseudo-locale uses the private-use language tag `qaa` and is generated
mechanically from the English catalogue, so it cannot drift from it. It is
selected through the same `Catalogues` injection production uses, not a
test-only branch.

## Consequences

- Adding a language means adding one catalogue file with every identifier,
  updating the localization documentation set, and passing the parity and
  localized-output tests.
- A missing application message renders its message identifier, while a
  missing parser-error translation falls back to `clap`'s English; neither is
  blank, and the required-identifier and leaked-English tests catch both. See
  [Amendments](#amendments).
- `fluent-bundle` is a direct dependency, because `with_consumer_bundle` takes
  a `fluent_bundle::concurrent::FluentBundle` that `ortho_config` does not
  re-export.
- Windows users must set `LANG` or `LANGUAGE` explicitly, because the Windows
  locale APIs are not consulted; the users' guide states this.

## Known risks and limitations

- An `ortho_config` upgrade could rename an identifier, so a catalogue entry
  stops being requested and English returns. A required-identifier snapshot
  makes the change visible in review.
- Japanese terminology in the glossary is marked unreviewed until a fluent
  reviewer approves it; the working translation may change wording without
  changing identifiers.
- Fluent isolation is disabled deliberately, which means interpolated values
  are not wrapped for a right-to-left context. No right-to-left language ships
  yet; a future one must revisit this.

## Architectural rationale

Resolving the locale at the boundary keeps hexagonal architecture intact: the
core knows nothing of languages, the driving adapter resolves and renders, and
every message is a catalogue lookup. Disabling defaults gives one source of
truth per language and makes the pseudo-locale possible, which is what turns
"every message is localizable" from a claim into a test.

## Amendments

### 20 December 2026: missing-message fallbacks

The original consequence stated that a missing catalogue entry "falls back to
`clap`'s English rather than a blank". The two paths differ:

- Application messages are rendered by `cli::l10n::localizer::render_with`,
  which passes the message identifier as the fallback. A missing application
  message therefore renders its identifier rather than `clap`'s English, so a
  missing translation is visible in the output and the leaked-English test
  catches it.
- Parser errors are rendered through
  `ortho_config::localize_clap_error_with_command`, which passes `clap`'s
  English sentence as the fallback for the `clap-error-*` identifier. A missing
  parser-error translation therefore leaves `clap`'s English in place, which
  the mapped-error tests catch.
