//! A generated pseudo-locale for localization completeness tests.
//!
//! The pseudo-locale is derived mechanically from the English catalogue, so it
//! cannot drift from it: every English message id gets a pseudo value, and a
//! message added to English but not pseudo is impossible by construction. Each
//! value is wrapped in `⟦`/`⟧` markers and its letters are replaced with
//! accented look-alikes, while placeables (`{ $name }`) and literal tokens keep
//! their spelling. A test that asserts every output line is either marked or
//! literal therefore fails on any English `clap` left in the output.
//!
//! This module is `cfg(test)` only; the integration and BDD tests carry their
//! own copy in `tests/support/pseudo_locale.rs` so both sides of the public
//! boundary can use it.
//!
//! # Examples
//!
//! ```rust
//! # #[cfg(test)]
//! # {
//! use mdast_check::cli::l10n::pseudo::pseudo_locale_source;
//!
//! let source = pseudo_locale_source("msg-id = Hello { $name }.");
//! assert!(source.contains("⟦"));
//! assert!(source.contains("{ $name }"));
//! # }
//! ```

/// The private-use language subtag the pseudo-locale uses.
pub(crate) const LANGUAGE: &str = "qaa";

/// Generates pseudo-locale Fluent source from English Fluent source.
///
/// Message ids, comments, and blank lines are preserved so the pseudo catalogue
/// covers exactly the English identifier set.
///
/// # Examples
///
/// ```rust
/// # #[cfg(test)]
/// # {
/// use mdast_check::cli::l10n::pseudo::pseudo_locale_source;
///
/// let source = pseudo_locale_source("a = One\nb = Two\n");
/// assert!(source.contains("a = ⟦"));
/// assert!(source.contains("b = ⟦"));
/// # }
/// ```
#[must_use]
pub(crate) fn pseudo_locale_source(english: &str) -> String {
    english
        .lines()
        .map(pseudo_line)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Transforms one line, leaving ids and comments untouched.
fn pseudo_line(line: &str) -> String {
    let trimmed = line.trim_start();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return line.to_owned();
    }
    let Some((left, right)) = line.split_once('=') else {
        return line.to_owned();
    };
    if left.starts_with(char::is_whitespace) {
        return line.to_owned();
    }
    format!("{left}= {}", pseudo_value(right.trim()))
}

/// Wraps and accents a message value, preserving placeables.
fn pseudo_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('⟦');
    let mut rest = value;
    while let Some(start) = rest.find('{') {
        let (plain, placeholder) = rest.split_at(start);
        out.push_str(&accent(plain));
        match placeholder.find('}') {
            Some(end) => {
                let (placeable, after) = placeholder.split_at(end + 1);
                out.push_str(placeable);
                rest = after;
            }
            None => {
                out.push_str(&accent(placeholder));
                rest = "";
            }
        }
    }
    out.push_str(&accent(rest));
    out.push('⟧');
    out
}

/// Replaces ASCII letters with accented look-alikes.
fn accent(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            'a' => 'á',
            'b' => 'ƀ',
            'c' => 'ç',
            'd' => 'ð',
            'e' => 'é',
            'f' => 'ƒ',
            'g' => 'ĝ',
            'h' => 'ĥ',
            'i' => 'í',
            'j' => 'ĵ',
            'k' => 'ķ',
            'l' => 'ļ',
            'm' => 'ɱ',
            'n' => 'ñ',
            'o' => 'ó',
            'p' => 'þ',
            'q' => 'ǫ',
            'r' => 'ŕ',
            's' => 'š',
            't' => 'ţ',
            'u' => 'ú',
            'v' => 'ṽ',
            'w' => 'ŵ',
            'x' => 'ẋ',
            'y' => 'ý',
            'z' => 'ž',
            'A' => 'Á',
            'B' => 'Ɓ',
            'C' => 'Ç',
            'D' => 'Ð',
            'E' => 'É',
            'F' => 'Ƒ',
            'G' => 'Ĝ',
            'H' => 'Ĥ',
            'I' => 'Í',
            'J' => 'Ĵ',
            'K' => 'Ķ',
            'L' => 'Ļ',
            'M' => 'Ṁ',
            'N' => 'Ñ',
            'O' => 'Ó',
            'P' => 'Þ',
            'Q' => 'Ǫ',
            'R' => 'Ŕ',
            'S' => 'Š',
            'T' => 'Ţ',
            'U' => 'Ú',
            'V' => 'Ṽ',
            'W' => 'Ŵ',
            'X' => 'Ẋ',
            'Y' => 'Ý',
            'Z' => 'Ž',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    //! Pseudo-locale generator tests.

    use super::pseudo_locale_source;

    /// Ids, comments, and blank lines survive; values are marked.
    #[test]
    fn ids_and_comments_are_preserved() {
        let source = pseudo_locale_source("# comment\n\na = Hello\n");
        assert!(source.contains("# comment"), "comments are preserved");
        assert!(source.contains("a = ⟦"), "the value is wrapped");
    }

    /// Placeables are copied verbatim.
    #[test]
    fn placeables_are_preserved() {
        let source = pseudo_locale_source("a = Missing { $argument }.\n");
        assert!(
            source.contains("{ $argument }"),
            "a placeable keeps its spelling, got {source}"
        );
    }

    /// The accented value contains no ASCII letters from the English text.
    #[test]
    fn english_letters_are_accented() {
        let source = pseudo_locale_source("a = Hello\n");
        assert!(
            !source.contains("Hello"),
            "the English value must not survive, got {source}"
        );
    }
}
