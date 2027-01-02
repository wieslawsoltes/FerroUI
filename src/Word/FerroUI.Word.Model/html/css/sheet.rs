//! Style sheets: rules, and the declarations in them and in `style` attributes.

use super::select::{Index, Selector};
use super::value::{split, unquoted, words};
use crate::html::tokens::small;
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use std::rc::Rc;

/// A property with its value.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::html) struct Declaration<'a> {
    /// In small letters.
    pub name: Cow<'a, str>,
    pub value: Cow<'a, str>,
    pub important: bool,
}

#[derive(Debug)]
pub(in crate::html) struct Rule<'a> {
    pub selector: Selector<'a>,
    pub specificity: u32,
    pub block: Rc<[Declaration<'a>]>,
}

/// The level of a list in the style sheets of Word.
#[derive(Debug)]
pub(in crate::html) struct ListRule<'a> {
    /// The name of the list, such as `l0`.
    pub list: &'a str,
    /// From 1; nothing for the list itself.
    pub level: Option<u8>,
    /// The name of a list that only changes another (`lfo1`).
    pub over: Option<&'a str>,
    pub block: Vec<Declaration<'a>>,
}

/// All style sheets of a page.
#[derive(Debug, Default)]
pub(in crate::html) struct Sheet<'a> {
    pub rules: Vec<Rule<'a>>,
    pub index: Index<'a>,
    /// The names and the rules of pages.
    pub pages: Vec<(&'a str, Vec<Declaration<'a>>)>,
    /// By the names of the lists.
    pub lists: Vec<ListRule<'a>>,
    /// The names that Word gives to its classes, by the tag and the class.
    pub styles: FxHashMap<&'a str, StyleClass<'a>>,
    variables: FxHashMap<String, String>,
}

/// A class that stands for a style.
#[derive(Clone, Debug)]
pub(in crate::html) struct StyleClass<'a> {
    pub name: Cow<'a, str>,
    pub parent: Option<Cow<'a, str>>,
    pub next: Option<Cow<'a, str>>,
    pub is_character: bool,
    pub is_table: bool,
}

/// Rules in rules are read to this depth.
const MAX_DEPTH: usize = 8;
const MAX_RULES: usize = 100_000;

/// The text of a style sheet without comments.
pub(in crate::html) fn clean(text: &str) -> Cow<'_, str> {
    if !text.contains("/*") && !text.contains("<!--") && !text.contains("-->") {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        out.push(' ');
        rest = rest[start + 2..]
            .find("*/")
            .map_or("", |end| &rest[start + 2 + end + 2..]);
    }
    out.push_str(rest);
    Cow::Owned(out.replace("<!--", " ").replace("-->", " "))
}

impl<'a> Sheet<'a> {
    /// Reads style sheets without comments.
    pub(in crate::html) fn new(texts: impl Iterator<Item = &'a str>) -> Self {
        let mut sheet = Self::default();
        for text in texts {
            sheet.rules(text, 0);
        }
        sheet.replace_variables();
        sheet.index = Index::new(&sheet.rules);
        sheet.lists.sort_by_key(|rule| rule.list);
        sheet
    }

    /// The levels of a list of Word, in their order.
    pub(in crate::html) fn list(&self, name: &str) -> &[ListRule<'a>] {
        let start = self.lists.partition_point(|rule| rule.list < name);
        let count = self.lists[start..].partition_point(|rule| rule.list == name);
        &self.lists[start..start + count]
    }

    fn rules(&mut self, text: &'a str, depth: usize) {
        let mut rest = text;
        loop {
            rest = rest.trim_start_matches(|char: char| {
                char.is_ascii_whitespace() || matches!(char, ';' | '}')
            });
            if rest.is_empty() || self.rules.len() > MAX_RULES {
                return;
            }
            let Some(head_end) = end_of(rest, &['{', ';']) else {
                return;
            };
            let head = rest[..head_end].trim();
            if rest[head_end..].starts_with(';') {
                rest = &rest[head_end + 1..];
                continue;
            }
            let content = &rest[head_end + 1..];
            let end = end_of(content, &['}']).unwrap_or(content.len());
            let block = &content[..end];
            rest = content.get(end + 1..).unwrap_or("");
            if let Some(head) = head.strip_prefix('@') {
                self.at_rule(head, block, depth);
            } else {
                self.rule(head, block);
            }
        }
    }

    fn rule(&mut self, head: &'a str, block: &'a str) {
        let block: Rc<[Declaration<'a>]> = declarations(block).collect();
        if block.is_empty() {
            return;
        }
        for selector in split(head, |char| char == ',') {
            let Some(selector) = Selector::parse(selector.trim()) else {
                continue;
            };
            if selector.is_page() {
                for declaration in &*block {
                    if declaration.name.starts_with("--") {
                        self.variables
                            .insert(declaration.name.to_string(), declaration.value.to_string());
                    }
                }
            }
            let find = |name: &str| {
                block
                    .iter()
                    .find(|declaration| declaration.name == name)
                    .map(|declaration| match &declaration.value {
                        Cow::Borrowed(value) => unquoted(value),
                        Cow::Owned(value) => Cow::Owned(unquoted(value).into_owned()),
                    })
            };
            if let (Some((tag, class)), Some(name)) = (
                selector.tag_and_class(),
                find("mso-style-name").filter(|name| !name.is_empty()),
            ) {
                let is_character =
                    tag == "span" || find("mso-style-type").as_deref() == Some("character");
                let is_table = tag == "table";
                let parent = find("mso-style-parent").filter(|parent| !parent.is_empty());
                let next = find("mso-style-next");
                self.styles.entry(class).or_insert(StyleClass {
                    name,
                    parent,
                    next,
                    is_character,
                    is_table,
                });
            }
            self.rules.push(Rule {
                specificity: selector.specificity(),
                selector,
                block: block.clone(),
            });
        }
    }

    fn at_rule(&mut self, head: &'a str, block: &'a str, depth: usize) {
        let (name, rest) = head
            .split_once(|char: char| char.is_ascii_whitespace() || char == '(')
            .unwrap_or((head, ""));
        match &*name.to_ascii_lowercase() {
            "media" if depth < MAX_DEPTH => {
                if split(&head[name.len()..], |char| char == ',').any(is_our_screen) {
                    self.rules(block, depth + 1);
                }
            }
            "supports" if depth < MAX_DEPTH => {
                if !rest.trim_start().starts_with("not") {
                    self.rules(block, depth + 1);
                }
            }
            "layer" if depth < MAX_DEPTH => self.rules(block, depth + 1),
            // Not the rules for first, left and right pages.
            "page" if !rest.contains(':') => {
                self.pages
                    .push((rest.trim(), declarations(block).collect()));
            }
            "list" => {
                let mut words = words(rest);
                let Some(list) = words.next() else {
                    return;
                };
                let (list, level) = match list.split_once(':') {
                    Some((list, level)) => (list, level.strip_prefix("level")),
                    None => (list, None),
                };
                // `@list l0:level1 lfo2` says how one of the lists differs.
                let over = words.next();
                self.lists.push(ListRule {
                    list,
                    level: level.and_then(|level| level.parse().ok()),
                    over,
                    block: declarations(block).collect(),
                });
            }
            _ => {}
        }
    }

    /// Puts the values of custom properties where they are named. Only those of the whole page
    /// count.
    fn replace_variables(&mut self) {
        let variables = std::mem::take(&mut self.variables);
        let mut rules = std::mem::take(&mut self.rules);
        // The block that was replaced last: selectors of one rule share theirs.
        let mut last: Option<[Rc<[Declaration<'a>]>; 2]> = None;
        for rule in &mut rules {
            let uses = |declaration: &Declaration<'_>| declaration.value.contains("var(");
            if !rule.block.iter().any(uses) {
                continue;
            }
            if let Some([old, new]) = &last {
                if Rc::ptr_eq(old, &rule.block) {
                    rule.block = new.clone();
                    continue;
                }
            }
            let block: Rc<[Declaration<'a>]> = rule
                .block
                .iter()
                .map(|declaration| Declaration {
                    value: match with_variables(&declaration.value, &variables, 0) {
                        Some(value) => Cow::Owned(value),
                        None => declaration.value.clone(),
                    },
                    ..declaration.clone()
                })
                .collect();
            let old = std::mem::replace(&mut rule.block, block.clone());
            last = Some([old, block]);
        }
        self.rules = rules;
        self.variables = variables;
    }

    /// The value with those of the custom properties in it.
    pub(in crate::html) fn resolved<'v>(&self, value: &'v str) -> Cow<'v, str> {
        if value.contains("var(") {
            if let Some(value) = with_variables(value, &self.variables, 0) {
                return Cow::Owned(value);
            }
        }
        Cow::Borrowed(value)
    }
}

/// A value with custom properties; nothing when it has none or becomes too long.
fn with_variables(
    value: &str,
    variables: &FxHashMap<String, String>,
    depth: usize,
) -> Option<String> {
    if depth > 8 {
        return None;
    }
    let mut out = String::new();
    let mut rest = value;
    while let Some(start) = rest.find("var(") {
        out.push_str(&rest[..start]);
        let content = &rest[start + 4..];
        let end = end_of(content, &[')'])?;
        let (name, other) = match content[..end].split_once(',') {
            Some((name, other)) => (name.trim(), Some(other)),
            None => (content[..end].trim(), None),
        };
        let found = variables
            .get(name)
            .map(String::as_str)
            .or(other)
            .unwrap_or("");
        match with_variables(found, variables, depth + 1) {
            Some(value) => out.push_str(&value),
            None if found.contains("var(") => return None,
            None => out.push_str(found),
        }
        if out.len() > 10_000 {
            return None;
        }
        rest = &content[end + 1..];
    }
    if out.is_empty() && rest.len() == value.len() {
        return None;
    }
    out.push_str(rest);
    Some(out)
}

/// Whether a query of media is for a screen of usual size.
fn is_our_screen(query: &str) -> bool {
    /// Pixels.
    const WIDTH: f64 = 1000.0;
    let query = query.trim().to_ascii_lowercase();
    query.split(" and ").all(|part| {
        let part = part.trim();
        let Some(feature) = part.strip_prefix('(') else {
            return matches!(
                part,
                "" | "all" | "screen" | "only screen" | "only all" | "not print"
            );
        };
        let feature = feature.trim_end_matches(')');
        let (name, value) = feature.split_once(':').unwrap_or((feature, ""));
        let pixels = || {
            let units = super::value::Units {
                em: 12.0,
                root: 12.0,
                whole: 0.0,
            };
            super::value::length(value, units).map(|points| points / 0.75)
        };
        match name.trim() {
            "min-width" => pixels().is_some_and(|width| width <= WIDTH),
            "max-width" => pixels().is_some_and(|width| width >= WIDTH),
            "prefers-color-scheme" => value.trim() == "light",
            "orientation" => value.trim() == "landscape",
            "hover" | "pointer" => !matches!(value.trim(), "none" | "coarse"),
            _ => false,
        }
    })
}

/// Where the first of some signs is that is not in brackets or quotes.
pub(super) fn end_of(text: &str, ends: &[char]) -> Option<usize> {
    let mut depth = 0usize;
    let mut quote = None;
    let mut chars = text.char_indices();
    while let Some((index, char)) = chars.next() {
        match char {
            '\\' => {
                chars.next();
            }
            '"' | '\'' if quote.is_none() => quote = Some(char),
            '\n' => quote = None,
            _ if quote.is_some() => {
                if quote == Some(char) {
                    quote = None;
                }
            }
            char if depth == 0 && ends.contains(&char) => return Some(index),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

/// The declarations of a block or of an attribute.
pub(in crate::html) fn declarations(text: &str) -> impl Iterator<Item = Declaration<'_>> {
    split(text, |char| char == ';').filter_map(|text| {
        let (name, value) = text.split_once(':')?;
        let name = name.trim();
        // A rule in this one.
        if name.contains(['{', '}', '&']) || name.is_empty() {
            return None;
        }
        let mut value = value.trim();
        let mut important = false;
        if let Some((before, last)) = value.rsplit_once('!') {
            if last.trim().eq_ignore_ascii_case("important") {
                value = before.trim_end();
                important = true;
            }
        }
        Some(Declaration {
            name: if name.starts_with("--") {
                Cow::Borrowed(name)
            } else {
                small(name)
            },
            value: Cow::Borrowed(value),
            important,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheets_give_rules_pages_and_lists() {
        let text = r#"<!-- /* a { } */
            p.MsoNormal, li.MsoNormal {mso-style-name:"Body \"x\""; margin:0in; color:RED !important}
            @font-face {font-family:x; src:url(a;b)}
            @import url("x.css");
            @page WordSection1 {size:8.5in 11.0in;}
            @list l0:level2 {mso-level-text:"%2\)";}
            @media print { b {color:blue} }
            @media screen and (max-width: 400px) { b {color:blue} }
            @media screen, print { i { color:green; & u {color:red} } }
            :root { --main: #123; --other: var(--main) } u { color: var(--other, red) } -->"#;
        let text = clean(text);
        let sheet = Sheet::new([&*text].into_iter());
        let blocks: Vec<String> = sheet
            .rules
            .iter()
            .map(|rule| {
                rule.block
                    .iter()
                    .map(|one| format!("{}={};", one.name, one.value))
                    .collect()
            })
            .collect();
        assert_eq!(blocks.len(), 5, "{blocks:?}");
        assert!(blocks[0].ends_with("margin=0in;color=RED;"));
        assert!(sheet.rules[1].block[2].important);
        assert!(blocks[2].starts_with("color=green;"));
        assert_eq!(blocks[4], "color= #123;".replace("= ", "="));
        assert_eq!(sheet.pages[0].0, "WordSection1");
        assert_eq!((sheet.lists[0].list, sheet.lists[0].level), ("l0", Some(2)));
        assert_eq!(sheet.styles["MsoNormal"].name, "Body \"x\"");
    }

    #[test]
    fn broken_sheets_end() {
        for text in [
            "{",
            "}",
            "a{",
            "a{b",
            "a{b:",
            "@",
            "@media",
            "@media{",
            "a{b:\"",
            "a{}}}}b{c:d}",
            "a{{{{b:c",
            "\\",
            "@list",
            ",,,{a:b}",
        ] {
            Sheet::new([text].into_iter());
        }
        let text = ":root{--a:var(--b)var(--b);--b:var(--a)var(--a)}p{color:var(--a)}";
        Sheet::new([text].into_iter());
        let text = "a{".repeat(100_000);
        Sheet::new([&*text].into_iter());
        let text = "@media screen{".repeat(50_000);
        Sheet::new([&*text].into_iter());
    }
}
