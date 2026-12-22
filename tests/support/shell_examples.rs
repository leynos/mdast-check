//! Parsing for shell examples in user-facing documents.
//!
//! The runner executes no shell, so an example is split into leading
//! `NAME=value` assignments and command arguments only after unsupported shell
//! syntax has been rejected. A rejected example cannot silently turn into a
//! different invocation from the documented command.

/// The leading environment assignments and arguments of one shell example.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Invocation {
    /// `NAME=value` tokens preceding the command.
    pub(super) variables: Vec<(String, String)>,
    /// The program and its arguments.
    pub(super) arguments: Vec<String>,
}

/// Parses one example body into its environment assignments and arguments.
///
/// A user's guide example may set environment variables inline, as a shell
/// does; those reach the child through `Command::env`, not as arguments. Shell
/// metacharacters are rejected, because the runner executes no shell and must
/// not silently check a different invocation from the documented command.
pub(super) fn parse_invocation(identifier: &str, body: &str) -> Result<Invocation, String> {
    let command_line =
        shell_syntax_to_words(body).map_err(|reason| format!("example {identifier}: {reason}"))?;
    let mut variables = Vec::new();
    let mut arguments = Vec::new();
    for token in split_tokens(&command_line) {
        if arguments.is_empty()
            && let Some((name, value)) = assignment(token)
        {
            variables.push((name, value));
            continue;
        }
        arguments.push(token.to_owned());
    }
    Ok(Invocation {
        variables,
        arguments,
    })
}

/// Rejects unsupported shell syntax and removes `\\\n` continuations.
fn shell_syntax_to_words(body: &str) -> Result<String, String> {
    let mut normalized = String::with_capacity(body.len());
    let mut characters = body.chars().peekable();
    while let Some(character) = characters.next() {
        reject_unsupported_character(character)?;
        if character == '\\' {
            consume_continuation(&mut characters)?;
            continue;
        }
        normalized.push(character);
    }
    Ok(normalized)
}

/// Splits a command line into tokens on ASCII spaces and tabs only.
///
/// Other whitespace is rejected before tokenization. Splitting explicitly on
/// the two separators a shell treats as ordinary blanks prevents
/// `str::split_whitespace` from turning Unicode whitespace into a boundary.
fn split_tokens(command_line: &str) -> impl Iterator<Item = &str> {
    command_line
        .split([' ', '\t'])
        .filter(|token| !token.is_empty())
}

/// Consumes a backslash-newline continuation without adding whitespace.
fn consume_continuation(
    characters: &mut std::iter::Peekable<std::str::Chars<'_>>,
) -> Result<(), String> {
    if characters.peek() == Some(&'\n') {
        characters.next();
        return Ok(());
    }
    Err("a backslash is only supported in a line continuation".into())
}

/// Rejects characters a shell would interpret rather than pass verbatim.
///
/// Ordinary spaces and tabs are the only whitespace that may separate tokens;
/// other Unicode whitespace is rejected so it cannot create a boundary a shell
/// would not.
fn reject_unsupported_character(character: char) -> Result<(), String> {
    match character {
        '\n' => Err("a newline must be escaped with a backslash".into()),
        '$' | '`' | '\'' | '"' | '<' | '>' | '|' | '&' | ';' | '(' | ')' | '{' | '}' | '['
        | ']' | '*' | '?' | '!' | '~' | '#' | '\r' => {
            Err(format!("unsupported shell metacharacter {character:?}"))
        }
        _ if is_other_whitespace(character) => {
            Err(format!("unsupported whitespace character {character:?}"))
        }
        _ => Ok(()),
    }
}

/// Returns whether `character` is whitespace other than a space or tab.
fn is_other_whitespace(character: char) -> bool {
    character.is_whitespace() && character != ' ' && character != '\t'
}

/// Reads a leading `NAME=value` assignment, if `token` is one.
fn assignment(token: &str) -> Option<(String, String)> {
    let (name, value) = token.split_once('=')?;
    is_variable_name(name).then(|| (name.to_owned(), value.to_owned()))
}

/// Returns whether `name` is a POSIX-style environment variable name.
fn is_variable_name(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

#[cfg(test)]
mod tests {
    //! Shell syntax rejection and continuation tests.

    use super::parse_invocation;

    /// Unsupported shell metacharacters are rejected instead of passed through.
    #[test]
    fn rejects_shell_syntax() {
        for body in [
            "mdast-check --schema $HOME/s.json",
            "mdast-check --schema `pwd`/s.json",
            "mdast-check --schema 's.json'",
            "mdast-check --schema \"s.json\"",
            "mdast-check --schema s.json > out.txt",
            "mdast-check --schema s.json; true",
            "mdast-check --schema s.json | cat",
            "mdast-check --schema a\\b.json",
            "mdast-check --schema s.json\n--quiet",
            "mdast-check\u{00a0}validate --help",
            "mdast-check\u{2003}validate --help",
        ] {
            let error = parse_invocation("syntax", body)
                .expect_err("unsupported shell syntax must be rejected");
            assert!(
                error.contains("example syntax"),
                "unexpected error for {body:?}: {error}"
            );
        }
    }

    /// Leading assignments and line continuations remain supported.
    #[test]
    fn accepts_assignments_and_continuations() {
        let invocation = parse_invocation(
            "assignments",
            "LANG=ja_JP.UTF-8 \\\n    mdast-check validate --document - --schema s.json",
        )
        .expect("the example syntax is supported");
        assert_eq!(
            invocation.variables,
            vec![("LANG".to_owned(), "ja_JP.UTF-8".to_owned())],
            "the leading assignment must be passed through the environment"
        );
        let expected = [
            "mdast-check",
            "validate",
            "--document",
            "-",
            "--schema",
            "s.json",
        ];
        assert_eq!(
            invocation.arguments,
            expected.map(str::to_owned),
            "the continued command must be split into its arguments"
        );
    }

    /// Ordinary spaces and tabs separate tokens; other Unicode whitespace
    /// cannot create a shell token boundary.
    #[test]
    fn only_spaces_and_tabs_separate_tokens() {
        let invocation = parse_invocation("blanks", "mdast-check\tvalidate  --quiet")
            .expect("tabs and repeated spaces are ordinary shell separators");
        assert_eq!(
            invocation.arguments,
            ["mdast-check", "validate", "--quiet"].map(str::to_owned),
            "tabs and repeated spaces must split the command line"
        );
        let error = parse_invocation("nbsp", "mdast-check\u{00a0}validate --help")
            .expect_err("a non-breaking space must not split tokens");
        assert!(
            error.contains("unsupported whitespace character"),
            "unexpected error for a non-breaking space: {error}"
        );
    }

    /// Continuations join tokens without whitespace and preserve surrounding
    /// whitespace between tokens.
    #[test]
    fn continuations_remove_the_backslash_newline_pair() {
        let joined = parse_invocation("joined", "mdast-check validate --schema=foo\\\n--quiet")
            .expect("the continued token is supported");
        assert_eq!(
            joined.arguments,
            ["mdast-check", "validate", "--schema=foo--quiet"].map(str::to_owned),
            "a continuation inside a token must join it without whitespace"
        );
        let separated =
            parse_invocation("separated", "mdast-check validate \\\n    --schema s.json")
                .expect("the separated continuation is supported");
        assert_eq!(
            separated.arguments,
            ["mdast-check", "validate", "--schema", "s.json"].map(str::to_owned),
            "whitespace around a continuation must keep the token boundary"
        );
    }
}
