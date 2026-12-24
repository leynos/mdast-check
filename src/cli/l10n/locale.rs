//! Locale resolution from the injected environment.
//!
//! The rule is gettext-style and deliberate, because locale variables carry a
//! layered meaning that surprises people when simplified:
//!
//! 1. Take the first non-empty of `LC_ALL`, `LC_MESSAGES`, `LANG` as the
//!    effective locale.
//! 2. If it is `C` or `POSIX` (after stripping any `.codeset` and `@modifier`),
//!    use English and ignore `LANGUAGE`, matching gettext's suppression of
//!    `LANGUAGE` in the C locale.
//! 3. Otherwise consider the colon-separated entries of a non-empty `LANGUAGE`
//!    first, then the effective locale.
//! 4. Normalize each candidate (`ja_JP.UTF-8@euro` becomes `ja-JP`), ignore
//!    modifiers, and choose the first whose language has a catalogue.
//! 5. Fall back to English.
//!
//! Resolution never fails and never builds a file path from a locale value, so
//! an untrusted `LANG` cannot reach the filesystem.
//!
//! # Examples
//!
//! ```rust
//! use mdast_check::cli::l10n::{Catalogues, resolve_locale};
//! use ortho_config::MapEnv;
//!
//! let env = MapEnv::new().with_var("LANG", "ja_JP.UTF-8");
//! let locale = resolve_locale(&env, &Catalogues::shipped());
//! assert_eq!(
//!     locale.language.as_str(),
//!     "ja",
//!     "a Japanese locale must resolve to Japanese",
//! );
//! ```

use ortho_config::{EnvSource, LanguageIdentifier, langid};

use super::Catalogues;

/// The variables consulted, in order of precedence for the effective locale.
const LOCALE_VARIABLES: [&str; 3] = ["LC_ALL", "LC_MESSAGES", "LANG"];

/// Resolves the language whose catalogue should be used.
///
/// The result always names a language present in `catalogues`, because English
/// is guaranteed there and is the final fallback.
///
/// # Examples
///
/// ```rust
/// use mdast_check::cli::l10n::{Catalogues, resolve_locale};
/// use ortho_config::MapEnv;
///
/// let env = MapEnv::new()
///     .with_var("LANG", "de_DE.UTF-8")
///     .with_var("LANGUAGE", "ja:de");
/// let locale = resolve_locale(&env, &Catalogues::shipped());
/// assert_eq!(locale.language.as_str(), "ja", "LANGUAGE is consulted first");
/// ```
#[must_use]
pub fn resolve_locale(env: &dyn EnvSource, catalogues: &Catalogues) -> LanguageIdentifier {
    let effective = effective_locale(env);
    let candidates = candidates(env, effective.as_deref());
    candidates
        .into_iter()
        .filter_map(|candidate| normalize(&candidate))
        .find(|language| catalogues.source_for(language).is_some())
        .unwrap_or_else(|| langid!("en"))
}

/// Returns the first non-empty of `LC_ALL`, `LC_MESSAGES`, and `LANG`.
fn effective_locale(env: &dyn EnvSource) -> Option<String> {
    LOCALE_VARIABLES
        .iter()
        .filter_map(|name| env.get(name))
        .filter_map(|value| value.to_str().map(str::to_owned))
        .find(|value| !value.is_empty())
}

/// Builds the ordered candidate list: `LANGUAGE` first unless the effective
/// locale is the C or POSIX locale.
fn candidates(env: &dyn EnvSource, effective: Option<&str>) -> Vec<String> {
    let mut candidates = language_entries(env, effective);
    if let Some(effective_text) = effective {
        candidates.push(effective_text.to_owned());
    }
    candidates
}

/// Returns the `LANGUAGE` entries, ignoring them when the C locale is active.
fn language_entries(env: &dyn EnvSource, effective: Option<&str>) -> Vec<String> {
    if effective.is_some_and(is_c_locale) {
        return Vec::new();
    }
    let Some(language_value) = env.get("LANGUAGE") else {
        return Vec::new();
    };
    let Some(language_text) = language_value.to_str() else {
        return Vec::new();
    };
    language_text
        .split(':')
        .filter(|entry| !entry.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Returns whether a locale is the C or POSIX locale, ignoring codeset and
/// modifier.
fn is_c_locale(locale: &str) -> bool {
    let base = strip_modifier(strip_codeset(locale));
    base == "C" || base == "POSIX"
}

/// Strips a `.codeset` suffix.
fn strip_codeset(locale: &str) -> &str {
    locale.split('.').next().unwrap_or(locale)
}

/// Strips an `@modifier` suffix.
fn strip_modifier(locale: &str) -> &str {
    locale.split('@').next().unwrap_or(locale)
}

/// Normalizes a locale to a `LanguageIdentifier`, ignoring codeset and
/// modifier, and returning `None` for anything that is not a language tag.
fn normalize(locale: &str) -> Option<LanguageIdentifier> {
    let base = strip_modifier(strip_codeset(locale));
    if is_c_locale(base) {
        return Some(langid!("en"));
    }
    let with_hyphens = base.replace('_', "-");
    with_hyphens.parse::<LanguageIdentifier>().ok()
}

#[cfg(test)]
mod tests {
    //! Locale-resolution table, totality, and precedence tests.

    use ortho_config::MapEnv;
    use proptest::prelude::*;
    use rstest::rstest;

    use super::resolve_locale;
    use crate::cli::l10n::Catalogues;

    /// Each documented input selects the expected language.
    #[rstest]
    #[case::lang_ja(&[("LANG", "ja_JP.UTF-8")], "ja")]
    #[case::lang_c(&[("LANG", "C")], "en")]
    #[case::lang_posix(&[("LANG", "POSIX")], "en")]
    #[case::lang_c_utf8(&[("LANG", "C.UTF-8")], "en")]
    #[case::lc_all_wins(&[("LC_ALL", "ja_JP.UTF-8"), ("LANG", "en_GB.UTF-8")], "ja")]
    #[case::lc_messages_wins(&[("LC_MESSAGES", "ja_JP.UTF-8"), ("LANG", "en_GB.UTF-8")], "ja")]
    #[case::empty_values_skipped(&[("LC_ALL", ""), ("LANG", "ja_JP.UTF-8")], "ja")]
    #[case::language_first(&[("LANGUAGE", "ja:en"), ("LANG", "de_DE.UTF-8")], "ja")]
    #[case::language_skipped_for_unknown(&[("LANGUAGE", "de:ja"), ("LANG", "en_GB.UTF-8")], "ja")]
    #[case::language_ignored_under_c(&[("LANGUAGE", "ja"), ("LANG", "C")], "en")]
    #[case::unknown_locale_falls_back(&[("LANG", "zz_ZZ.UTF-8")], "en")]
    #[case::modifier_ignored(&[("LANG", "ja_JP.eucJP@euro")], "ja")]
    #[case::nothing_set(&[], "en")]
    fn locale_resolution_table(#[case] variables: &[(&str, &str)], #[case] expected: &str) {
        let mut env = MapEnv::new();
        for (name, value) in variables {
            env.insert(*name, value);
        }
        let locale = resolve_locale(&env, &Catalogues::shipped());
        assert_eq!(
            locale.language.as_str(),
            expected,
            "variables {variables:?} must resolve to {expected}"
        );
    }

    proptest! {
        /// Resolution is total: any four values yield an injected language.
        #[test]
        fn locale_resolution_is_total(
            lc_all in prop::option::of(".{0,20}"),
            lc_messages in prop::option::of(".{0,20}"),
            lang in prop::option::of(".{0,20}"),
            language in prop::option::of(".{0,20}"),
        ) {
            let mut env = MapEnv::new();
            for (name, value) in [("LC_ALL", lc_all), ("LC_MESSAGES", lc_messages), ("LANG", lang), ("LANGUAGE", language)] {
                if let Some(text) = value {
                    env.insert(name, text);
                }
            }
            let catalogues = Catalogues::shipped();
            let locale = resolve_locale(&env, &catalogues);
            prop_assert!(
                catalogues.source_for(&locale).is_some(),
                "resolved language {} has no catalogue",
                locale
            );
        }
    }
}
