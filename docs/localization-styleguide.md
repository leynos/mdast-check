# Localization style guide

This guide sets the voice, tone, and mechanics for the messages `mdast-check`
prints. It applies to the English source catalogue at `locales/en/messages.ftl`
and to the shipped Japanese catalogue at `locales/ja/messages.ftl`. Terminology
decisions live in the [localization glossary](localization-glossary.md);
catalogue mechanics, locale resolution, and the validation workflow live in the
[translator's guide](translators-guide.md).
This document owns writing rules only and links to those owners rather than
restating them.

The product surfaces are the command line: help text, the `--version` line,
argument-parsing errors, configuration and value errors, and the placeholder
message that reports validation is unimplemented. There is no rendered page,
web form, or notification.

## Voice

The constant voice is calm, factual, and respectful. A message states what
happened, preserves the values the user needs (a flag name, a path, a variable
name), and offers only a remedy the release actually supports. It never blames
the user and never apologizes. Diagnostics carry no humour or marketing tone;
they are operational text, not product copy.

## Tone by content type

Each message family has its own shape. The catalogue keys below are the source
of truth; the examples are illustrative and non-normative.

### Help and about text

Neutral explanation in a complete sentence or a coherent noun phrase. Help for
an argument states what the argument does and, where relevant, the accepted
values, because accepted values are written into help rather than annotated by
the parser.

- `mdast-check-about`: "Validate a Markdown document's syntax tree against a
  JSON Schema."
- `mdast-check-validate-args-max_errors-help`: "Report at most this many
  validation failures; the exit status stays non-zero."

### Validation and invocation errors

A specific condition, the offending value, and the accepted choice, in that
order. Name the flag, variable, or key exactly as the user wrote it.

- `mdast-check-msg-value-invalid-format`: "{ $key } must be `human` or `json`,
  not `{ $value }`."
- `mdast-check-msg-missing-value`: "{ $argument } requires a value."
- `mdast-check-msg-env-unknown-variable`: names the variable and lists the
  accepted names.

### Configuration errors

The file or variable first, then what is wrong with it. Every failure is a
catalogue message: dependency parser text is never interpolated, so a
translated diagnostic contains only the target language and the literal tokens
the user supplied.

- `mdast-check-msg-config-unknown-key`: "{ $path }: unknown configuration key
  `{ $key }`; accepted keys are …"
- `mdast-check-msg-config-expected-boolean`: "Configuration file { $path }:
  `{ $key }` must be `true` or `false`."

### Hints and remedy lines

Every diagnostic line is wrapped by `mdast-check-msg-diagnostic`, whose value
carries the localized `error:` prefix around `{ $message }`. Translate the
prefix word, keep `{ $message }` unchanged, and leave the message it wraps to
that message's own entry.

One short instruction in the reader's natural imperative. The only hint line in
this release is `mdast-check-msg-try-help`, which replaces the parser's English
"for more information" tail:

- `mdast-check-msg-try-help`: "For more information, try '--help'."

### Status

`mdast-check-msg-validation-unavailable` reports an unimplemented feature
plainly: "Document validation is not implemented yet." It does not suggest a
workaround, because there is none.

## Formality and register

English is plain, direct, and impersonal, in en-GB Oxford spelling. Prefer the
active voice and the second person where a remedy is addressed to the reader,
and avoid contractions in diagnostics. Japanese register, address form, and
politeness are decided in the
[glossary](localization-glossary.md#japanese-ja-jp) and are not translated word
for word from the English.

Do not impose English grammatical shape on another language. A translator may
reorder a sentence and move a placeable to suit natural grammar, provided every
placeable the message needs is present.

## Usage rules

Do:

- Preserve the exact spelling of flags, environment variables, configuration
  keys, accepted values, paths, and message arguments. They are literal tokens,
  not prose.
- Keep a message family parallel: every "must be X or Y, not Z" value error
  reads the same way.
- State the factual condition and the supported remedy, and stop.
- Keep one sentence where one sentence is enough.

Do not:

- Invent advice, guarantees, prompts, or warnings the release does not support.
- Translate a flag name, an environment variable, a configuration key, an
  accepted value, or an exit code.
- Split a message into a heading and body; each message is one Fluent value.
- Carry meaning in punctuation alone, such as a leading glyph.

## Grammar and mechanics across locales

- Word order follows the target language. Placeables may move.
- Use the target language's own punctuation for prose. Preserve punctuation
  inside literal tokens: `` `--quiet=false` `` keeps its `=`, and `./-` keeps
  its characters.
- Numbers that name a count, such as `{ $value }` in a value error, are
  interpolated from user input and are not reformatted; preserve the value the
  user supplied.
- Fluent isolation marks are disabled for this application, so an interpolated
  value appears exactly as supplied, without Unicode bidi isolation. No
  right-to-left language ships yet; adding one must revisit this setting.
- Use the language's own script. Japanese messages use Japanese script with
  ASCII retained only for literal tokens.

## Locale integrity and machine-readable output

The catalogue is the only source of prose. Identifiers, exit codes, and the
flag names inside a message are interface, not prose, and stay identical in
every language. The source catalogue is authoritative for the identifier set;
see the [translator's guide](translators-guide.md#4-message-key-conventions).

## Quality checklist

Before submitting a catalogue change, confirm that:

- the meaning matches the source message and its message family;
- terminology follows the [glossary](localization-glossary.md);
- register and address form follow the locale notes;
- every placeable present in the source is present, with the same name;
- literal tokens, paths, values, and exit codes are unchanged;
- punctuation, spacing, and script suit the locale;
- no advice, guarantee, or remedy beyond what the release supports is added;
- `make lint` and `make test` pass, including the catalogue parity and
  localized-output tests the [translator's guide](translators-guide.md) names.

When context is ambiguous, inspect the call site and the message family and
raise the question rather than guessing.
