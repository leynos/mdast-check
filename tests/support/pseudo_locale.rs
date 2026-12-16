//! Shared pseudo-locale generator for integration and BDD tests.
//!
//! This mirrors `src/cli/l10n/pseudo.rs`, which is `cfg(test)` and therefore
//! invisible to integration tests. Both copies exist so the generator's
//! unit tests can live beside the production module and the integration tests
//! can still inject the pseudo-locale through the public `Catalogues` seam.

/// The private-use language subtag the pseudo-locale uses.
pub const LANGUAGE: &str = "qaa";

/// Generates pseudo-locale Fluent source from English Fluent source.
pub fn pseudo_locale_source(english: &str) -> String {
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
    let mut out = String::from("⟦");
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
