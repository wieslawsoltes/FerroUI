//! The names of languages.

/// Languages that text can be in: as files have them, and by their names.
pub(crate) const LANGUAGES: [(&str, &str); 88] = [
    ("af-ZA", "Afrikaans"),
    ("sq-AL", "Albanian"),
    ("ar-EG", "Arabic (Egypt)"),
    ("ar-SA", "Arabic (Saudi Arabia)"),
    ("hy-AM", "Armenian"),
    ("eu-ES", "Basque"),
    ("be-BY", "Belarusian"),
    ("bn-IN", "Bengali (India)"),
    ("bs-Latn-BA", "Bosnian (Latin)"),
    ("bg-BG", "Bulgarian"),
    ("ca-ES", "Catalan"),
    ("zh-CN", "Chinese (Simplified)"),
    ("zh-TW", "Chinese (Traditional)"),
    ("hr-HR", "Croatian"),
    ("cs-CZ", "Czech"),
    ("da-DK", "Danish"),
    ("nl-BE", "Dutch (Belgium)"),
    ("nl-NL", "Dutch (Netherlands)"),
    ("en-AU", "English (Australia)"),
    ("en-CA", "English (Canada)"),
    ("en-IN", "English (India)"),
    ("en-IE", "English (Ireland)"),
    ("en-NZ", "English (New Zealand)"),
    ("en-ZA", "English (South Africa)"),
    ("en-GB", "English (United Kingdom)"),
    ("en-US", "English (United States)"),
    ("eo-001", "Esperanto"),
    ("et-EE", "Estonian"),
    ("fo-FO", "Faroese"),
    ("fil-PH", "Filipino"),
    ("fi-FI", "Finnish"),
    ("fr-BE", "French (Belgium)"),
    ("fr-CA", "French (Canada)"),
    ("fr-FR", "French (France)"),
    ("fr-CH", "French (Switzerland)"),
    ("gl-ES", "Galician"),
    ("ka-GE", "Georgian"),
    ("de-AT", "German (Austria)"),
    ("de-DE", "German (Germany)"),
    ("de-CH", "German (Switzerland)"),
    ("el-GR", "Greek"),
    ("gu-IN", "Gujarati"),
    ("he-IL", "Hebrew"),
    ("hi-IN", "Hindi"),
    ("hu-HU", "Hungarian"),
    ("is-IS", "Icelandic"),
    ("id-ID", "Indonesian"),
    ("ga-IE", "Irish"),
    ("it-IT", "Italian (Italy)"),
    ("it-CH", "Italian (Switzerland)"),
    ("ja-JP", "Japanese"),
    ("kn-IN", "Kannada"),
    ("kk-KZ", "Kazakh"),
    ("ko-KR", "Korean"),
    ("la-VA", "Latin"),
    ("lv-LV", "Latvian"),
    ("lt-LT", "Lithuanian"),
    ("lb-LU", "Luxembourgish"),
    ("mk-MK", "Macedonian"),
    ("ms-MY", "Malay"),
    ("ml-IN", "Malayalam"),
    ("mt-MT", "Maltese"),
    ("mr-IN", "Marathi"),
    ("nb-NO", "Norwegian (Bokm\u{E5}l)"),
    ("nn-NO", "Norwegian (Nynorsk)"),
    ("fa-IR", "Persian"),
    ("pl-PL", "Polish"),
    ("pt-BR", "Portuguese (Brazil)"),
    ("pt-PT", "Portuguese (Portugal)"),
    ("pa-IN", "Punjabi"),
    ("ro-RO", "Romanian"),
    ("ru-RU", "Russian"),
    ("sr-Cyrl-RS", "Serbian (Cyrillic)"),
    ("sr-Latn-RS", "Serbian (Latin)"),
    ("sk-SK", "Slovak"),
    ("sl-SI", "Slovenian"),
    ("es-AR", "Spanish (Argentina)"),
    ("es-MX", "Spanish (Mexico)"),
    ("es-ES", "Spanish (Spain)"),
    ("sw-KE", "Swahili"),
    ("sv-SE", "Swedish"),
    ("ta-IN", "Tamil"),
    ("te-IN", "Telugu"),
    ("th-TH", "Thai"),
    ("tr-TR", "Turkish"),
    ("uk-UA", "Ukrainian"),
    ("vi-VN", "Vietnamese"),
    ("cy-GB", "Welsh"),
];

/// The name of a language. Of one that is not known here, it is the one that the file has.
pub fn language_name(tag: &str) -> &str {
    let known = LANGUAGES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(tag));
    known.map_or(tag, |(_, name)| name)
}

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
