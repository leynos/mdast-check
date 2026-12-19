# English message catalogue for mdast-check (en-GB Oxford spelling).
#
# Every message the command can print is defined here. `ortho_config`'s bundled
# default catalogues are disabled (see src/cli/l10n/localizer.rs), so this file
# owns the `clap-error-*` texts and the help headings as well as the crate's own
# messages; a missing entry would surface as `clap`'s English rather than the
# selected language.
#
# Identifiers follow `ortho_config`'s scheme:
#   mdast-check-about                        root command about text
#   mdast-check-validate-about               validate subcommand about text
#   mdast-check-validate-args-<arg>-help     argument help text
#   mdast-check-validate-args-<arg>-value_name  argument value placeholder
#   mdast-check-msg-*                        messages this crate renders
#   clap-error-*                             argument-parsing errors
#
# Do not define `*-usage`, `*-version`, or `*-long_version`: those identifiers
# would replace `clap`'s generated usage line and the package version.

mdast-check-about = Validate a Markdown document's syntax tree against a JSON Schema.
mdast-check-validate-about = Validate one Markdown document against a schema.

mdast-check-args-help-help = Print help.
mdast-check-args-version-help = Print version.

mdast-check-validate-args-document-help = Markdown document to validate; use `-` for standard input.
mdast-check-validate-args-document-value_name = PATH
mdast-check-validate-args-schema-help = JSON Schema document to validate against.
mdast-check-validate-args-schema-value_name = PATH
mdast-check-validate-args-schema_format-help = Schema language: `json` or `markdoc`. Defaults by file extension.
mdast-check-validate-args-schema_format-value_name = FORMAT
mdast-check-validate-args-config-help = Configuration file to read settings from.
mdast-check-validate-args-config-value_name = PATH
mdast-check-validate-args-format-help = Diagnostic format: `human` or `json`.
mdast-check-validate-args-format-value_name = FORMAT
mdast-check-validate-args-fail_fast-help = Stop after the first renderable validation failure. Accepts `--fail-fast` or `--fail-fast=BOOL`.
mdast-check-validate-args-fail_fast-value_name = BOOL
mdast-check-validate-args-help-help = Print help.
mdast-check-validate-args-version-help = Print version.
mdast-check-validate-args-max_errors-help = Report at most this many validation failures; the exit status stays non-zero.
mdast-check-validate-args-max_errors-value_name = COUNT
mdast-check-validate-args-quiet-help = Suppress success output. Accepts `--quiet` or `--quiet=BOOL`.
mdast-check-validate-args-quiet-value_name = BOOL

mdast-check-msg-usage-heading = Usage
mdast-check-msg-options-heading = Options
mdast-check-msg-commands-heading = Commands
mdast-check-msg-try-help = For more information, try '--help'.

mdast-check-msg-value-empty = { $key } must not be empty.
mdast-check-msg-value-schema-dash-reserved = { $key } must not be `-`, which means standard input for the document; write `./-` for a file named `-`.
mdast-check-msg-value-invalid-format = { $key } must be `human` or `json`, not `{ $value }`.
mdast-check-msg-value-invalid-schema-format = { $key } must be `json` or `markdoc`, not `{ $value }`.
mdast-check-msg-value-invalid-boolean = { $key } must be `true` or `false`, not `{ $value }`.
mdast-check-msg-value-not-positive = { $key } must be a positive whole number, not `{ $value }`.
mdast-check-msg-missing-value = { $argument } requires a value.
mdast-check-msg-missing-document = No document given; pass `--document` with a path, or `-` for standard input.
mdast-check-msg-missing-schema = No schema given; pass `--schema`, set `MDAST_CHECK_CMDS_VALIDATE_SCHEMA`, or set `schema` under `[cmds.validate]` in a configuration file.
mdast-check-msg-config-file-missing = Cannot read configuration file { $path }: file not found.
mdast-check-msg-config-not-regular = Cannot read configuration file { $path }: not a regular file.
mdast-check-msg-config-malformed = Cannot read configuration file { $path }: the file is malformed or not valid TOML.
mdast-check-msg-config-unsupported-format = Cannot read configuration file { $path }: the file format is not supported; use TOML.
mdast-check-msg-config-unreadable = Cannot read configuration file { $path }: the file could not be read.
mdast-check-msg-config-expected-string = Configuration file { $path }: `{ $key }` must be a string.
mdast-check-msg-config-expected-boolean = Configuration file { $path }: `{ $key }` must be `true` or `false`.
mdast-check-msg-config-expected-integer = Configuration file { $path }: `{ $key }` must be a positive whole number.
mdast-check-msg-config-expected-table = Configuration file { $path }: `{ $key }` must be a table.
mdast-check-msg-config-path-unresolved = Cannot resolve configuration file { $path } against the working directory.
mdast-check-msg-config-working-directory-non-utf8 = Cannot resolve configuration file { $path } against the working directory: the working directory is not valid UTF-8.
mdast-check-msg-config-merge-failed = Cannot combine configuration values from the configured sources.
mdast-check-msg-config-unknown-key = { $path }: unknown configuration key `{ $key }`; accepted keys are schema, schema_format, format, fail_fast, max_errors, and quiet under [cmds.validate].
mdast-check-msg-config-extends-cycle = Configuration file { $path } extends itself in a cycle: { $chain }
mdast-check-msg-config-extends-non-empty = Configuration file { $path }: `extends` must be a non-empty string.
mdast-check-msg-env-unknown-variable = Unknown environment variable { $variable }; accepted names are MDAST_CHECK_CMDS_VALIDATE_SCHEMA, MDAST_CHECK_CMDS_VALIDATE_SCHEMA_FORMAT, MDAST_CHECK_CMDS_VALIDATE_FORMAT, MDAST_CHECK_CMDS_VALIDATE_FAIL_FAST, MDAST_CHECK_CMDS_VALIDATE_MAX_ERRORS, and MDAST_CHECK_CMDS_VALIDATE_QUIET.
mdast-check-msg-env-non-utf8 = Environment variable { $variable } is not valid UTF-8.
mdast-check-msg-validation-unavailable = Document validation is not implemented yet.
mdast-check-msg-diagnostic = error: { $message }

clap-error-missing-argument = Missing required argument: { $argument }
clap-error-unknown-argument = Unknown argument: { $argument }
clap-error-invalid-value = Invalid value for { $argument }: { $value }
clap-error-value-validation = Invalid value for { $argument }: { $value }
clap-error-missing-subcommand = Missing subcommand; expected one of: { $valid_subcommands }
clap-error-invalid-subcommand = Unrecognized subcommand: { $subcommand }
clap-error-argument-conflict = { $argument } was given more than once; supply it once.
clap-error-invalid-utf8 = The arguments are not valid UTF-8.
clap-error-no-equals = { $argument } must be written with `=` between the flag and its value.
clap-error-too-many-values = { $argument } was given too many values.
clap-error-too-few-values = { $argument } needs more values.
clap-error-unexpected-argument = Unexpected argument: { $argument }
clap-error-invalid-utf8-argument = An argument is not valid UTF-8.
