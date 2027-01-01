//! A portable spell checker that reads dictionaries in the Hunspell format.
//!
//! [`Dictionary`] reads an affix file (`.aff`) and a file of words (`.dic`), checks words and
//! suggests others for them. [`words`] finds the words of running text. [`DictionaryChecker`] puts
//! both behind [`ISpellChecker`](ferroui_windowing_contracts::platform::ISpellChecker), for a
//! platform without a spell checker, or an application with dictionaries of its own.
//!
//! The crate has no dictionary: their licences differ, and they are large.
//!
//! ```
//! use ferroui_spelling::Dictionary;
//!
//! let affixes = b"SET UTF-8\nTRY esianrtolcdugmphbyfvkwz\nSFX S Y 1\nSFX S 0 s .\n";
//! let dictionary = Dictionary::from_bytes(affixes, b"2\nword/S\nspell/S\n").unwrap();
//! assert!(dictionary.check("Words"));
//! assert!(!dictionary.check("wrods"));
//! assert_eq!(dictionary.suggest("wrods"), ["words"]);
//! ```
//!
//! # What of the format is not supported
//!
//! The format is read as the manual page hunspell(5) describes it. The phonetic rules (`PHONE`),
//! `ONLYMAXDIFF`, `SUGSWITHDOTS` and the fields for morphological analysis are left out, except
//! `ph:`, which gives replacements for suggestions. Of the rules for Hungarian compounds only
//! `COMPOUNDSYLLABLE` has an effect, not `SYLLABLENUM`.

#![forbid(unsafe_code)]

mod affix;
mod affix_file;
mod casing;
mod checker;
mod compound;
mod conversion;
mod dictionary;
mod encoding;
mod flags;
mod folders;
mod lookup;
mod similar;
mod stems;
mod suggest;
mod words;

pub use checker::DictionaryChecker;
pub use dictionary::{Dictionary, DictionaryError};
pub use suggest::SuggestOptions;
pub use words::{words, words_with, WordOptions, Words};
