Feature: Validate command invocation
  The validate command parses its flags, merges configuration, localizes its
  messages, and reports a stable exit code for every outcome.

  Scenario Outline: Pipeline outcomes map to stable exit codes
    Given a validation pipeline that reports <outcome>
    When the user runs "validate --document article.md --schema article.json"
    Then the exit code is <code>
    And the pipeline was called once

    Examples:
      | outcome                  | code |
      | the document valid       | 0    |
      | the document invalid     | 1    |
      | a schema failure         | 3    |
      | a Markdown parse failure | 4    |
      | an internal failure      | 5    |

  Scenario: Standard input is selected with a dash
    Given a validation pipeline that reports the document valid
    When the user runs "validate --document - --schema article.json"
    Then the pipeline received the document from standard input

  Scenario: A missing schema is an invalid invocation
    Given a validation pipeline that reports the document valid
    When the user runs "validate --document article.md"
    Then the exit code is 2
    And the pipeline was not called

  Scenario: An unknown flag is an invalid invocation
    Given a validation pipeline that reports the document valid
    When the user runs "validate --document article.md --colour"
    Then the exit code is 2
    And standard error names the argument
    And the pipeline was not called

  Scenario: Help is printed on standard output
    Given a validation pipeline that reports the document valid
    When the user runs "validate --help"
    Then the exit code is 0
    And standard output lists every flag
    And standard error is empty
    And the pipeline was not called

  Scenario: The configuration file supplies the schema
    Given the tested configuration example "config-file" is installed as "mdast-check.toml"
    And a validation pipeline that reports the document valid
    When the user runs "validate --document docs/article.md --config mdast-check.toml"
    Then the exit code is 0
    And the pipeline received a schema path ending in "schemas/article.json"

  Scenario: The environment overrides the configuration file
    Given a validation pipeline that reports the document valid
    And a configuration file "mdast-check.toml" with schema "/abs/from-file.json"
    And the environment variable "MDAST_CHECK_CMDS_VALIDATE_SCHEMA" is "/abs/from-env.json"
    When the user runs "validate --document a.md --config mdast-check.toml"
    Then the exit code is 0
    And the pipeline received a schema path ending in "/abs/from-env.json"

  Scenario: The command line overrides the environment
    Given a validation pipeline that reports the document valid
    And the environment variable "MDAST_CHECK_CMDS_VALIDATE_SCHEMA" is "/abs/from-env.json"
    When the user runs "validate --document a.md --schema /abs/from-cli.json"
    Then the exit code is 0
    And the pipeline received a schema path ending in "/abs/from-cli.json"

  Scenario: A configured boolean can be switched off for one run
    Given a validation pipeline that reports the document valid
    And a configuration file "mdast-check.toml" with fail_fast true
    When the user runs "validate --document a.md --schema /abs/s.json --config mdast-check.toml --fail-fast=false"
    Then the exit code is 0
    And the pipeline received fail-fast disabled

  Scenario: A missing configuration file is an invalid invocation
    Given a validation pipeline that reports the document valid
    When the user runs "validate --document a.md --schema /abs/s.json --config missing.toml"
    Then the exit code is 2
    And standard error is not empty
    And the pipeline was not called

  Scenario: A misspelt environment variable is rejected
    Given a validation pipeline that reports the document valid
    And the environment variable "MDAST_CHECK_CMDS_VALIDATE_FAILFAST" is "true"
    When the user runs "validate --document a.md --schema /abs/s.json"
    Then the exit code is 2
    And standard error is not empty

  Scenario: Help follows the user's locale
    Given the pseudo-locale catalogue is installed
    And the environment variable "LANG" is "qaa"
    When the user runs "validate --help"
    Then every line of standard output is localized or literal

  Scenario: Errors follow the user's locale without changing the exit code
    Given the pseudo-locale catalogue is installed
    And the environment variable "LANG" is "qaa"
    When the user runs "validate --document a.md --colour"
    Then the exit code is 2
    And every line of standard error is localized or literal

  Scenario: An unknown locale falls back to English
    Given the environment variable "LANG" is "zz_ZZ.UTF-8"
    When the user runs "validate --help"
    Then standard output contains the English help "--schema" and "JSON Schema document to validate against."
