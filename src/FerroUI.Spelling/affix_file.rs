//! Reads the affix file (`.aff`) of a dictionary.
//!
//! The format is described in the manual page hunspell(5). A line that is not understood is left
//! out, as the files have lines for other programs as well.

use crate::affix::{Affixes, Conditions, NewRule, Side};
use crate::casing::Casing;
use crate::conversion::Conversions;
use crate::encoding::Charset;
use crate::flags::{Flag, FlagKind, FlagSets, SetId, Traits};
use crate::DictionaryError;
use std::collections::{HashMap, HashSet};

/// The most compound rules, as each is tried at each place of a word.
const MAX_COMPOUND_RULES: usize = 256;
/// The most flags of a compound rule: one bit each.
pub(crate) const MAX_COMPOUND_RULE: usize = 63;
/// The most break points.
const MAX_BREAKS: usize = 64;
/// The most groups of related characters.
const MAX_RELATED: usize = 1024;
/// The longest text of a line that is put into words, in bytes.
const MAX_TEXT: usize = 255;
/// The most characters in a list of them.
const MAX_CHARACTERS: usize = 1024;

/// A replacement to try first (`REP`).
#[derive(Debug)]
pub(crate) struct Replacement {
    pub from: Box<str>,
    pub to: Box<str>,
    pub at_start: bool,
    pub at_end: bool,
}

impl Replacement {
    pub fn new(from: &str, to: &str) -> Option<Self> {
        let (at_start, from) = match from.strip_prefix('^') {
            Some(rest) => (true, rest),
            None => (false, from),
        };
        let (at_end, from) = match from.strip_suffix('$') {
            Some(rest) => (true, rest),
            None => (false, from),
        };
        let fits = !from.is_empty() && from.len().max(to.len()) <= MAX_TEXT;
        fits.then(|| Self {
            from: from.replace('_', " ").into(),
            to: to.replace('_', " ").into(),
            at_start,
            at_end,
        })
    }

    /// The words that `word` becomes when one place in it is replaced.
    pub fn apply<'a>(&'a self, word: &'a str) -> impl Iterator<Item = String> + 'a {
        word.match_indices(&*self.from)
            .filter_map(move |(start, from)| {
                let end = start + from.len();
                ((!self.at_start || start == 0) && (!self.at_end || end == word.len()))
                    .then(|| [&word[..start], &self.to, &word[end..]].concat())
            })
    }
}

/// Where a word may be broken (`BREAK`).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Break {
    Start(Box<str>),
    End(Box<str>),
    Inside(Box<str>),
}

/// Two words that do not make a compound (`CHECKCOMPOUNDPATTERN`).
#[derive(Debug)]
pub(crate) struct CompoundPattern {
    /// The end of the first word. `None` is any word without an affix that changes it.
    pub end: Option<Box<str>>,
    pub end_flag: Flag,
    pub start: Box<str>,
    pub start_flag: Flag,
    /// What stands in the compound for the end of the first and the start of the second word.
    pub replacement: Option<Box<str>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Repeat {
    Once,
    Optional,
    Any,
}

/// The options for compounds.
#[derive(Debug)]
pub(crate) struct CompoundOptions {
    /// Whether some flag allows words in compounds.
    pub by_flags: bool,
    pub minimum: usize,
    pub maximum: Option<usize>,
    pub more_suffixes: bool,
    pub check_duplicates: bool,
    pub check_case: bool,
    pub check_replacements: bool,
    pub check_triple: bool,
    pub simplified_triple: bool,
    pub patterns: Vec<CompoundPattern>,
    pub rules: Vec<Vec<(Flag, Repeat)>>,
    pub max_syllables: usize,
    pub vowels: Vec<char>,
}

impl Default for CompoundOptions {
    fn default() -> Self {
        Self {
            by_flags: false,
            minimum: 3,
            maximum: None,
            more_suffixes: false,
            check_duplicates: false,
            check_case: false,
            check_replacements: false,
            check_triple: false,
            simplified_triple: false,
            patterns: Vec::new(),
            rules: Vec::new(),
            max_syllables: 0,
            vowels: Vec::new(),
        }
    }
}

/// The options for suggestions.
#[derive(Debug)]
pub(crate) struct SuggestionOptions {
    pub letters: Vec<char>,
    /// The rows of the keyboard, each after the other with `|` between them.
    pub keys: Vec<char>,
    pub replacements: Vec<Replacement>,
    /// The groups of related characters or texts.
    pub related: Vec<Vec<Box<str>>>,
    pub max_similar: usize,
    pub max_difference: usize,
    pub max_compounds: usize,
    pub no_split: bool,
}

impl Default for SuggestionOptions {
    fn default() -> Self {
        Self {
            letters: Vec::new(),
            keys: "qwertyuiop|asdfghjkl|zxcvbnm".chars().collect(),
            replacements: Vec::new(),
            related: Vec::new(),
            max_similar: 4,
            max_difference: 5,
            max_compounds: 3,
            no_split: false,
        }
    }
}

/// What an affix file says.
#[derive(Debug)]
pub(crate) struct AffixFile {
    pub charset: Charset,
    pub flag_kind: FlagKind,
    pub sets: FlagSets,
    pub aliases: Vec<SetId>,
    pub prefixes: Affixes,
    pub suffixes: Affixes,
    pub conditions: Conditions,
    pub language: String,
    pub casing: Casing,
    pub word_characters: String,
    pub ignored: Vec<char>,
    pub input: Conversions,
    pub output: Conversions,
    pub breaks: Vec<Break>,
    pub compounds: CompoundOptions,
    pub suggestions: SuggestionOptions,
    pub full_strip: bool,
    pub sharp_s: bool,
    pub two_prefixes: bool,
    pub forbid_warned: bool,
}

/// The flag field of a word or an affix.
pub(crate) fn parse_flags(
    text: &str,
    kind: FlagKind,
    aliases: &[SetId],
    sets: &mut FlagSets,
) -> SetId {
    if !aliases.is_empty() {
        if let Ok(number) = text.parse::<usize>() {
            return number
                .checked_sub(1)
                .and_then(|index| aliases.get(index))
                .copied()
                .unwrap_or_default();
        }
    }
    sets.add(text, kind)
}

/// Splits `text` at the first `/` that is not escaped, and takes the escapes away.
pub(crate) fn split_flags(text: &str) -> (std::borrow::Cow<'_, str>, &str) {
    let bytes = text.as_bytes();
    let mut escaped = false;
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'/' && index > 0 {
            if bytes[index - 1] == b'\\' {
                escaped = true;
                continue;
            }
            let word = &text[..index];
            let word = if escaped {
                word.replace("\\/", "/").into()
            } else {
                word.into()
            };
            return (word, &text[index + 1..]);
        }
    }
    if escaped {
        (text.replace("\\/", "/").into(), "")
    } else {
        (text.into(), "")
    }
}

pub(crate) fn without(text: &str, ignored: &[char]) -> String {
    text.chars().filter(|ch| !ignored.contains(ch)).collect()
}

/// Reads the tables with a line for their length, which is all that their first line has.
#[derive(Default)]
struct Tables<'a>(HashSet<&'a str>);

impl<'a> Tables<'a> {
    /// Whether the line is the first one of its table.
    fn is_header(&mut self, keyword: &'a str, value: &str) -> bool {
        self.0.insert(keyword) && value.parse::<u64>().is_ok()
    }
}

/// The lines of a class of affixes that are still to come.
struct Class {
    side: Side,
    flag: Flag,
    left: usize,
}

struct Reader<'a> {
    file: AffixFile,
    tables: Tables<'a>,
    new_prefixes: Vec<NewRule>,
    new_suffixes: Vec<NewRule>,
    cross: HashMap<(bool, Flag), bool>,
    class: Option<Class>,
}

impl AffixFile {
    pub fn read(bytes: &[u8]) -> Result<Self, DictionaryError> {
        let charset = find_charset(bytes)?;
        let (text, valid) = charset.decode(bytes);
        let mut reader = Reader {
            file: Self {
                charset,
                flag_kind: if valid {
                    FlagKind::Character
                } else {
                    FlagKind::Byte
                },
                sets: FlagSets::default(),
                aliases: Vec::new(),
                prefixes: Affixes::new(Side::Prefix, Vec::new(), &FlagSets::default()),
                suffixes: Affixes::new(Side::Suffix, Vec::new(), &FlagSets::default()),
                conditions: Conditions::default(),
                language: String::new(),
                casing: Casing::default(),
                word_characters: String::new(),
                ignored: Vec::new(),
                input: Conversions::default(),
                output: Conversions::default(),
                breaks: vec![
                    Break::Inside("-".into()),
                    Break::Start("-".into()),
                    Break::End("-".into()),
                ],
                compounds: CompoundOptions::default(),
                suggestions: SuggestionOptions::default(),
                full_strip: false,
                sharp_s: false,
                two_prefixes: false,
                forbid_warned: false,
            },
            tables: Tables::default(),
            new_prefixes: Vec::new(),
            new_suffixes: Vec::new(),
            cross: HashMap::new(),
            class: None,
        };
        // The other lines need the type of the flags, their aliases and the ignored characters.
        for line in text.lines() {
            reader.read_first(line);
        }
        for line in text.lines() {
            reader.read_line(line);
        }
        Ok(reader.finish())
    }
}

fn find_charset(bytes: &[u8]) -> Result<Charset, DictionaryError> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    for line in bytes.split(|byte| *byte == b'\n') {
        if let Some(name) = line.strip_prefix(b"SET") {
            if name.first().is_some_and(u8::is_ascii_whitespace) {
                let name = String::from_utf8_lossy(name);
                let name = name.split_whitespace().next().unwrap_or_default();
                return Charset::from_name(name)
                    .ok_or_else(|| DictionaryError::UnknownEncoding(name.into()));
            }
        }
    }
    Ok(Charset::default_of_format())
}

impl<'a> Reader<'a> {
    fn read_first(&mut self, line: &'a str) {
        let mut fields = line.split_whitespace();
        let (Some(keyword), Some(value)) = (fields.next(), fields.next()) else {
            return;
        };
        let file = &mut self.file;
        match keyword {
            "FLAG" => {
                file.flag_kind = match value.to_ascii_lowercase().as_str() {
                    "long" => FlagKind::Long,
                    "num" => FlagKind::Number,
                    "utf-8" | "utf8" => FlagKind::Character,
                    _ => return,
                }
            }
            "AF" if !self.tables.is_header(keyword, value) => {
                let set = file.sets.add(value, file.flag_kind);
                file.aliases.push(set);
            }
            "IGNORE" => file.ignored = value.chars().take(MAX_CHARACTERS).collect(),
            _ => {}
        }
    }

    fn read_line(&mut self, line: &'a str) {
        let mut fields = line.split_whitespace();
        let Some(keyword) = fields.next() else { return };
        match keyword {
            "PFX" => return self.read_affix(Side::Prefix, fields),
            "SFX" => return self.read_affix(Side::Suffix, fields),
            "COMPLEXPREFIXES" => self.file.two_prefixes = true,
            "FULLSTRIP" => self.file.full_strip = true,
            "CHECKSHARPS" => self.file.sharp_s = true,
            "FORBIDWARN" => self.file.forbid_warned = true,
            "NOSPLITSUGS" => self.file.suggestions.no_split = true,
            "COMPOUNDMORESUFFIXES" => self.file.compounds.more_suffixes = true,
            "CHECKCOMPOUNDDUP" => self.file.compounds.check_duplicates = true,
            "CHECKCOMPOUNDCASE" => self.file.compounds.check_case = true,
            "CHECKCOMPOUNDREP" => self.file.compounds.check_replacements = true,
            "CHECKCOMPOUNDTRIPLE" => self.file.compounds.check_triple = true,
            "SIMPLIFIEDTRIPLE" => self.file.compounds.simplified_triple = true,
            _ => {}
        }
        let Some(value) = fields.next() else { return };
        if let Some((traits, compounds)) = special_flag(keyword) {
            if let Some(flag) = self.file.flag_kind.parse_one(value) {
                self.file.sets.add_special(flag, traits);
                self.file.compounds.by_flags |= compounds;
            }
            return;
        }
        let second = fields.next();
        let number = || value.parse::<usize>().ok();
        let file = &mut self.file;
        match keyword {
            "LANG" => {
                file.language = value.into();
                file.casing = Casing::of_language(value);
            }
            "WORDCHARS" => file.word_characters = value.into(),
            "TRY" => {
                let mut seen = HashSet::new();
                file.suggestions.letters = value.chars().filter(|ch| seen.insert(*ch)).collect();
            }
            "KEY" => file.suggestions.keys = value.chars().take(MAX_CHARACTERS).collect(),
            "MAXNGRAMSUGS" => {
                file.suggestions.max_similar = number().unwrap_or(4).min(32);
            }
            "MAXDIFF" => file.suggestions.max_difference = number().unwrap_or(5).min(10),
            "MAXCPDSUGS" => file.suggestions.max_compounds = number().unwrap_or(3),
            "COMPOUNDMIN" => file.compounds.minimum = number().unwrap_or(3).max(1),
            "COMPOUNDWORDMAX" => file.compounds.maximum = number().filter(|max| *max > 0),
            "COMPOUNDSYLLABLE" => {
                file.compounds.max_syllables = number().unwrap_or_default();
                file.compounds.vowels = second
                    .unwrap_or_default()
                    .chars()
                    .take(MAX_CHARACTERS)
                    .collect();
            }
            "REP" if !self.tables.is_header(keyword, value) => {
                file.suggestions
                    .replacements
                    .extend(Replacement::new(value, second.unwrap_or_default()));
            }
            "MAP" if !self.tables.is_header(keyword, value) && value.len() <= MAX_CHARACTERS => {
                if file.suggestions.related.len() < MAX_RELATED {
                    file.suggestions.related.push(parse_related(value));
                }
            }
            "ICONV" if !self.tables.is_header(keyword, value) => {
                file.input.add(value, second.unwrap_or_default());
            }
            "OCONV" if !self.tables.is_header(keyword, value) => {
                file.output.add(value, second.unwrap_or_default());
            }
            "BREAK" => {
                // The table takes the place of the default one.
                if !self.tables.0.contains(keyword) {
                    file.breaks.clear();
                }
                if !self.tables.is_header(keyword, value) && file.breaks.len() < MAX_BREAKS {
                    file.breaks.extend(parse_break(value));
                }
            }
            "COMPOUNDRULE" if !self.tables.is_header(keyword, value) => {
                if file.compounds.rules.len() < MAX_COMPOUND_RULES {
                    let rule = parse_compound_rule(value, file.flag_kind);
                    file.compounds.rules.extend(rule);
                }
            }
            "CHECKCOMPOUNDPATTERN" if !self.tables.is_header(keyword, value) => {
                let Some(second) = second.filter(|_| line.len() <= MAX_TEXT) else {
                    return;
                };
                let (end, end_flag) = split_flags(value);
                // `/Y` has no characters, only a flag.
                let (start, start_flag) = match second.strip_prefix('/') {
                    Some(flag) => ("".into(), flag),
                    None => split_flags(second),
                };
                let flag = |text: &str| file.flag_kind.parse_one(text).unwrap_or_default();
                file.compounds.patterns.push(CompoundPattern {
                    end: (end != "0").then(|| end.into()),
                    end_flag: flag(end_flag),
                    start: start.into(),
                    start_flag: flag(start_flag),
                    replacement: fields.next().map(Into::into),
                });
            }
            _ => {}
        }
    }

    fn read_affix(&mut self, side: Side, mut fields: std::str::SplitWhitespace<'a>) {
        let (Some(flag), Some(strip), Some(append)) = (fields.next(), fields.next(), fields.next())
        else {
            return;
        };
        let condition = fields.next().unwrap_or_default();
        let Some(flag) = self.file.flag_kind.parse_one(flag) else {
            return;
        };
        let is_suffix = side == Side::Suffix;
        let in_class = self
            .class
            .as_mut()
            .filter(|class| class.side == side && class.flag == flag && class.left > 0);
        match (in_class, append.parse::<usize>()) {
            (Some(class), _) => class.left -= 1,
            (None, Ok(left)) if matches!(strip, "Y" | "N") => {
                self.cross.insert((is_suffix, flag), strip == "Y");
                self.class = Some(Class { side, flag, left });
                return;
            }
            // A class with more rules than it says.
            _ => {}
        }
        let file = &mut self.file;
        let (append, next) = split_flags(append);
        let next = parse_flags(next, file.flag_kind, &file.aliases, &mut file.sets);
        let text = |text: &str| match text {
            "0" => String::new(),
            _ => without(text, &file.ignored),
        };
        let (append, strip) = (text(&append), text(strip));
        let Some(condition) = file.conditions.add(condition, &strip, side) else {
            return;
        };
        let rule = NewRule {
            append,
            strip,
            flag,
            next,
            condition,
            cross: self.cross.get(&(is_suffix, flag)).copied().unwrap_or(true),
        };
        match side {
            Side::Prefix => self.new_prefixes.push(rule),
            Side::Suffix => self.new_suffixes.push(rule),
        }
    }

    fn finish(self) -> AffixFile {
        let mut file = self.file;
        file.sets.finish_special();
        file.prefixes = Affixes::new(Side::Prefix, self.new_prefixes, &file.sets);
        file.suffixes = Affixes::new(Side::Suffix, self.new_suffixes, &file.sets);
        file.prefixes.shrink();
        file.suffixes.shrink();
        file.conditions.finish();
        file
    }
}

/// What the flag of an option means, and whether it allows words in compounds.
fn special_flag(keyword: &str) -> Option<(Traits, bool)> {
    Some(match keyword {
        "NEEDAFFIX" | "PSEUDOROOT" => (Traits::NEED_AFFIX, false),
        "FORBIDDENWORD" => (Traits::FORBIDDEN, false),
        "NOSUGGEST" | "SUBSTANDARD" => (Traits::NO_SUGGEST, false),
        "KEEPCASE" => (Traits::KEEP_CASE, false),
        "CIRCUMFIX" => (Traits::CIRCUMFIX, false),
        "WARN" => (Traits::WARN, false),
        "ONLYINCOMPOUND" => (Traits::ONLY_IN_COMPOUND, false),
        "COMPOUNDFLAG" => (Traits::COMPOUND, true),
        "COMPOUNDBEGIN" => (Traits::COMPOUND_BEGIN, true),
        "COMPOUNDMIDDLE" => (Traits::COMPOUND_MIDDLE, true),
        "COMPOUNDEND" | "COMPOUNDLAST" => (Traits::COMPOUND_END, true),
        "COMPOUNDPERMITFLAG" => (Traits::COMPOUND_PERMIT, false),
        "COMPOUNDFORBIDFLAG" => (Traits::COMPOUND_FORBID, false),
        "COMPOUNDROOT" => (Traits::COMPOUND_ROOT, false),
        "FORCEUCASE" => (Traits::FORCE_CAPITAL, false),
        _ => return None,
    })
}

fn parse_related(text: &str) -> Vec<Box<str>> {
    let mut group: Vec<Box<str>> = Vec::new();
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        let related: String = match ch {
            '(' => chars.by_ref().take_while(|ch| *ch != ')').collect(),
            _ => ch.into(),
        };
        if !related.is_empty() {
            group.push(related.into());
        }
    }
    group
}

fn parse_break(text: &str) -> Option<Break> {
    let (kind, text): (fn(Box<str>) -> Break, &str) = if let Some(rest) = text.strip_prefix('^') {
        (Break::Start, rest)
    } else if let Some(rest) = text.strip_suffix('$') {
        (Break::End, rest)
    } else {
        (Break::Inside, text)
    };
    (!text.is_empty()).then(|| kind(text.into()))
}

/// The flags of a compound rule and how often each may come. `None` if there are too many.
fn parse_compound_rule(text: &str, kind: FlagKind) -> Option<Vec<(Flag, Repeat)>> {
    let mut rule: Vec<(Flag, Repeat)> = Vec::new();
    let mut add = |text: &str| {
        rule.extend(
            kind.parse(text)
                .into_iter()
                .map(|flag| (flag, Repeat::Once)),
        );
        rule.len()
    };
    let mut repeats = Vec::new();
    let mut plain = String::new();
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '(' => {
                add(&std::mem::take(&mut plain));
                let flag: String = chars.by_ref().take_while(|ch| *ch != ')').collect();
                add(&flag);
            }
            '*' | '?' => {
                let length = add(&std::mem::take(&mut plain));
                let repeat = if ch == '*' {
                    Repeat::Any
                } else {
                    Repeat::Optional
                };
                repeats.extend(length.checked_sub(1).map(|index| (index, repeat)));
            }
            _ => plain.push(ch),
        }
    }
    add(&plain);
    for (index, repeat) in repeats {
        rule[index].1 = repeat;
    }
    (!rule.is_empty() && rule.len() <= MAX_COMPOUND_RULE).then_some(rule)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> AffixFile {
        AffixFile::read(text.as_bytes()).unwrap()
    }

    #[test]
    fn a_table_without_its_length_is_read() {
        let file = read("SET UTF-8\nREP a b\nREP ^alot$ a_lot\n");
        let replacements = &file.suggestions.replacements;
        assert_eq!(replacements.len(), 2);
        assert_eq!(&*replacements[1].to, "a lot");
        assert!(replacements[1].at_start && replacements[1].at_end);
    }

    #[test]
    fn breaks_take_the_place_of_the_default() {
        assert_eq!(read("").breaks.len(), 3);
        assert!(read("BREAK 0\n").breaks.is_empty());
        let file = read("SET UTF-8\nBREAK 2\nBREAK –\nBREAK ^-\n");
        assert_eq!(
            file.breaks,
            [Break::Inside("–".into()), Break::Start("-".into())]
        );
    }

    #[test]
    fn compound_rules_have_repeats_and_long_flags() {
        let flag = |ch: char| u32::from(ch);
        assert_eq!(
            parse_compound_rule("ab*c?", FlagKind::Character),
            Some(vec![
                (flag('a'), Repeat::Once),
                (flag('b'), Repeat::Any),
                (flag('c'), Repeat::Optional),
            ])
        );
        assert_eq!(
            parse_compound_rule("(1500)*(2000)?", FlagKind::Number),
            Some(vec![(1500, Repeat::Any), (2000, Repeat::Optional)])
        );
        assert_eq!(parse_compound_rule("*", FlagKind::Character), None);
        assert_eq!(
            parse_compound_rule(&"a".repeat(64), FlagKind::Character),
            None
        );
    }

    #[test]
    fn related_characters_may_be_texts() {
        assert_eq!(parse_related("ß(ss)"), ["ß".into(), "ss".into()]);
    }

    #[test]
    fn a_slash_in_a_word_is_escaped() {
        assert_eq!(split_flags("km\\/h/AB"), ("km/h".into(), "AB"));
        assert_eq!(split_flags("km\\/h"), ("km/h".into(), ""));
        assert_eq!(split_flags("/"), ("/".into(), ""));
        assert_eq!(split_flags("0/A"), ("0".into(), "A"));
    }

    #[test]
    fn an_unknown_encoding_is_an_error() {
        let error = AffixFile::read(b"SET KLINGON\n").unwrap_err();
        assert!(matches!(error, DictionaryError::UnknownEncoding(name) if name == "KLINGON"));
    }
}
