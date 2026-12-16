//! Shared test support.
//!
//! `markdown_examples` loads the tested examples of the user-facing documents
//! so the tests run the shipped text. `pseudo_locale` generates the
//! pseudo-locale catalogue that proves every message is localizable.
//! Integration tests reach both here because the crate's own copies are
//! `cfg(test)` and therefore invisible outside the library.

pub mod markdown_examples;
pub mod pseudo_locale;
