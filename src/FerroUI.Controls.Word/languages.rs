//! The letters that languages are written with.

/// Which letters a language is for: those of Europe, of East Asia, or those of languages that are
/// written from right to left and the like. Files have a language for each of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Letters {
    Latin,
    EastAsian,
    Complex,
}

impl Letters {
    pub fn of(tag: &str) -> Self {
        match tag.split('-').next().unwrap_or_default() {
            "zh" | "ja" | "ko" => Self::EastAsian,
            "ar" | "bn" | "fa" | "gu" | "he" | "hi" | "kn" | "ml" | "mr" | "pa" | "ta" | "te"
            | "th" | "ur" => Self::Complex,
            _ => Self::Latin,
        }
    }
}
