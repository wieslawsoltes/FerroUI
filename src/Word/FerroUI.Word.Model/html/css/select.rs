//! Selectors, and the rules that are for an element.

use super::sheet::{end_of, Rule};
use super::value::{split, unquoted};
use crate::html::tokens::small;
use crate::html::tree::{Kind, NodeId, Tree, NONE, ROOT};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The parts of a selector from the last to the first, each with what joins it to the one before
/// it in this order.
#[derive(Debug)]
pub(in crate::html) struct Selector<'a>(Vec<(Join, Compound<'a>)>);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Join {
    /// Anywhere around.
    Around,
    Parent,
    Before,
    JustBefore,
}

/// What one element has to have.
#[derive(Debug, Default)]
struct Compound<'a> {
    tag: Option<Cow<'a, str>>,
    id: Option<Cow<'a, str>>,
    classes: Vec<Cow<'a, str>>,
    attributes: Vec<(Cow<'a, str>, Match, Cow<'a, str>)>,
    states: Vec<State<'a>>,
}

#[derive(Clone, Copy, Debug)]
enum Match {
    Any,
    Equal,
    Word,
    /// The value or the value and a hyphen.
    Language,
    Start,
    End,
    Part,
}

#[derive(Debug)]
enum State<'a> {
    Root,
    Link,
    Empty,
    /// The place among the siblings: from the end, of the same type, and the numbers of
    /// `an + b`.
    Place(bool, bool, i32, i32),
    Is(Vec<Compound<'a>>),
    Not(Vec<Compound<'a>>),
}

impl<'a> Selector<'a> {
    /// Nothing for selectors that are never true in a document.
    pub(in crate::html) fn parse(text: &'a str) -> Option<Self> {
        let mut parts = Vec::new();
        let mut rest = text;
        let mut join = Join::Around;
        loop {
            let (compound, behind) = Compound::parse(rest, 0)?;
            parts.push((join, compound));
            let next = behind.trim_start();
            if next.is_empty() {
                break;
            }
            let sign = match next.as_bytes()[0] {
                b'>' => Some(Join::Parent),
                b'+' => Some(Join::JustBefore),
                b'~' => Some(Join::Before),
                _ if next.len() < behind.len() => None,
                _ => return None,
            };
            join = sign.unwrap_or(Join::Around);
            rest = if sign.is_some() {
                next[1..].trim_start()
            } else {
                next
            };
            if parts.len() > 20 {
                return None;
            }
        }
        // From the first to the last each part knows what joins it to the one before.
        parts.reverse();
        Some(Self(parts))
    }

    fn last(&self) -> &Compound<'a> {
        &self.0[0].1
    }

    pub(in crate::html) fn specificity(&self) -> u32 {
        self.0
            .iter()
            .map(|(_, compound)| compound.specificity())
            .sum()
    }

    /// Whether the selector is for the whole page.
    pub(in crate::html) fn is_page(&self) -> bool {
        let compound = self.last();
        let is_root = |state: &State<'_>| matches!(state, State::Root);
        self.0.len() == 1
            && compound.classes.is_empty()
            && compound.id.is_none()
            && (compound.states.iter().any(is_root)
                || matches!(compound.tag.as_deref(), Some("html" | "body")))
    }

    /// The tag and the class of a selector that has nothing else.
    pub(in crate::html) fn tag_and_class(&self) -> Option<(&str, &'a str)> {
        let compound = self.last();
        let [Cow::Borrowed(class)] = compound.classes.as_slice() else {
            return None;
        };
        (self.0.len() == 1).then(|| (compound.tag.as_deref().unwrap_or(""), *class))
    }

    /// Only the tag and the classes of the element count.
    fn is_simple(&self) -> bool {
        let compound = self.last();
        self.0.len() == 1
            && compound.id.is_none()
            && compound.attributes.is_empty()
            && compound.states.is_empty()
    }

    fn is_for(&self, tree: &Tree<'_>, node: NodeId, steps: &mut usize) -> bool {
        self.last().is_for(tree, node, steps) && self.is_from(tree, node, 0, steps)
    }

    /// Whether the elements before one fit the parts behind the one at `index`.
    fn is_from(&self, tree: &Tree<'_>, node: NodeId, index: usize, steps: &mut usize) -> bool {
        let Some((_, compound)) = self.0.get(index + 1) else {
            return true;
        };
        let join = self.0[index].0;
        let mut at = node;
        loop {
            *steps += 1;
            at = match join {
                Join::Around | Join::Parent => tree.nodes[at as usize].parent,
                Join::Before | Join::JustBefore => element_before(tree, at),
            };
            if at == NONE || *steps > MAX_STEPS_PER_ELEMENT {
                return false;
            }
            if compound.is_for(tree, at, steps) && self.is_from(tree, at, index + 1, steps) {
                return true;
            }
            if matches!(join, Join::Parent | Join::JustBefore) {
                return false;
            }
        }
    }
}

fn element_before(tree: &Tree<'_>, node: NodeId) -> NodeId {
    let mut at = tree.nodes[node as usize].previous;
    while at != NONE && tree.element(at).is_none() {
        at = tree.nodes[at as usize].previous;
    }
    at
}

fn element_after(tree: &Tree<'_>, node: NodeId) -> NodeId {
    let mut at = tree.nodes[node as usize].next;
    while at != NONE && tree.element(at).is_none() {
        at = tree.nodes[at as usize].next;
    }
    at
}

/// The length of the name at the start of a text.
fn name_length(text: &str) -> usize {
    let mut end = 0;
    let mut chars = text.char_indices();
    while let Some((index, char)) = chars.next() {
        if char == '\\' {
            let Some((next, char)) = chars.next() else {
                return text.len();
            };
            end = next + char.len_utf8();
        } else if char.is_alphanumeric() || matches!(char, '-' | '_') || !char.is_ascii() {
            end = index + char.len_utf8();
        } else {
            break;
        }
    }
    end
}

impl<'a> Compound<'a> {
    /// The compound at the start of a text and what is behind it.
    fn parse(text: &'a str, depth: usize) -> Option<(Self, &'a str)> {
        let mut compound = Self::default();
        let mut rest = text;
        let mut is_first = true;
        while let Some(sign) = rest.chars().next() {
            match sign {
                '*' => rest = &rest[1..],
                '.' | '#' => {
                    let length = name_length(&rest[1..]);
                    if length == 0 {
                        return None;
                    }
                    let name = super::value::unescaped(&rest[1..1 + length]);
                    if sign == '.' {
                        compound.classes.push(name);
                    } else {
                        compound.id = Some(name);
                    }
                    rest = &rest[1 + length..];
                }
                '[' => {
                    let end = rest.find(']')?;
                    compound.attributes.push(attribute(&rest[1..end])?);
                    rest = &rest[end + 1..];
                }
                ':' => {
                    let name = rest[1..].trim_start_matches(':');
                    let is_part = rest.starts_with("::");
                    let length = name_length(name);
                    let mut behind = &name[length..];
                    let mut argument = "";
                    if let Some(content) = behind.strip_prefix('(') {
                        let end = end_of(content, &[')'])?;
                        argument = &content[..end];
                        behind = content.get(end + 1..)?;
                    }
                    if is_part {
                        return None;
                    }
                    if let Some(state) = State::parse(&name[..length], argument, depth)? {
                        compound.states.push(state);
                    }
                    rest = behind;
                }
                _ if is_first => {
                    let length = name_length(rest);
                    if length == 0 {
                        return None;
                    }
                    compound.tag = Some(match super::value::unescaped(&rest[..length]) {
                        Cow::Borrowed(name) => small(name),
                        Cow::Owned(name) => Cow::Owned(name.to_ascii_lowercase()),
                    });
                    rest = &rest[length..];
                }
                _ => break,
            }
            is_first = false;
        }
        (!is_first).then_some((compound, rest))
    }

    fn specificity(&self) -> u32 {
        let states: u32 = self
            .states
            .iter()
            .map(|state| match state {
                State::Is(all) | State::Not(all) => {
                    all.iter().map(Self::specificity).max().unwrap_or(0)
                }
                _ => 1 << 10,
            })
            .sum();
        let classes = self.classes.len() + self.attributes.len();
        let (ids, tags) = (self.id.is_some(), self.tag.is_some());
        (u32::from(ids) << 20) + ((classes as u32) << 10) + u32::from(tags) + states
    }

    fn is_for(&self, tree: &Tree<'_>, node: NodeId, steps: &mut usize) -> bool {
        *steps += 1;
        let Some(element) = tree.element(node) else {
            return false;
        };
        if self.tag.as_ref().is_some_and(|tag| *tag != element.name) {
            return false;
        }
        if let Some(id) = &self.id {
            if element.attr("id") != Some(id) {
                return false;
            }
        }
        if !self.classes.is_empty() {
            let own = element.attr("class").unwrap_or("");
            let has = |class: &Cow<'_, str>| own.split_ascii_whitespace().any(|own| own == *class);
            if !self.classes.iter().all(has) {
                return false;
            }
        }
        let has = |(name, kind, value): &(Cow<'_, str>, Match, Cow<'_, str>)| {
            let Some(own) = element.attr(name) else {
                return false;
            };
            match kind {
                Match::Any => true,
                Match::Equal => own == value,
                Match::Word => own.split_ascii_whitespace().any(|own| own == value),
                Match::Language => own
                    .strip_prefix(&**value)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('-')),
                Match::Start => !value.is_empty() && own.starts_with(&**value),
                Match::End => !value.is_empty() && own.ends_with(&**value),
                Match::Part => !value.is_empty() && own.contains(&**value),
            }
        };
        self.attributes.iter().all(has)
            && self.states.iter().all(|state| match state {
                State::Root => node == ROOT,
                State::Link => element.name == "a" && element.attr("href").is_some(),
                State::Empty => tree.nodes[node as usize].first == NONE,
                State::Is(all) => all.iter().any(|one| one.is_for(tree, node, steps)),
                State::Not(all) => !all.iter().any(|one| one.is_for(tree, node, steps)),
                State::Place(from_end, same_type, step, offset) => {
                    let mut place = 1;
                    let mut at = node;
                    loop {
                        at = if *from_end {
                            element_after(tree, at)
                        } else {
                            element_before(tree, at)
                        };
                        *steps += 1;
                        let Some(other) = tree.element(at) else {
                            break;
                        };
                        if !same_type || other.name == element.name {
                            place += 1;
                        }
                        // The first and the last are found at once.
                        if *step == 0 && place > *offset || *steps > MAX_STEPS_PER_ELEMENT {
                            return false;
                        }
                    }
                    let rest = place - offset;
                    if *step == 0 {
                        rest == 0
                    } else {
                        rest % step == 0 && rest / step >= 0
                    }
                }
            })
    }
}

fn attribute(text: &str) -> Option<(Cow<'_, str>, Match, Cow<'_, str>)> {
    let Some((name, value)) = text.split_once('=') else {
        return Some((small(text.trim()), Match::Any, Cow::Borrowed("")));
    };
    let (kind, length) = match name.as_bytes().last()? {
        b'~' => (Match::Word, 1),
        b'|' => (Match::Language, 1),
        b'^' => (Match::Start, 1),
        b'$' => (Match::End, 1),
        b'*' => (Match::Part, 1),
        _ => (Match::Equal, 0),
    };
    let value = value.trim();
    let value = value
        .strip_suffix(" i")
        .or_else(|| value.strip_suffix(" s"))
        .unwrap_or(value);
    Some((
        small(name[..name.len() - length].trim()),
        kind,
        unquoted(value),
    ))
}

impl<'a> State<'a> {
    /// The outer nothing stands for what is never true, the inner one for what always is.
    fn parse(name: &str, argument: &'a str, depth: usize) -> Option<Option<Self>> {
        let all = || -> Option<Vec<Compound<'a>>> {
            if depth > 2 {
                return None;
            }
            let all: Vec<_> = split(argument, |char| char == ',')
                .filter_map(|text| Compound::parse(text.trim(), depth + 1))
                .filter(|(_, rest)| rest.is_empty())
                .map(|(compound, _)| compound)
                .collect();
            Some(all)
        };
        Some(Some(match &*name.to_ascii_lowercase() {
            "root" => Self::Root,
            "link" | "any-link" => Self::Link,
            "empty" => Self::Empty,
            "first-child" => Self::Place(false, false, 0, 1),
            "last-child" => Self::Place(true, false, 0, 1),
            "first-of-type" => Self::Place(false, true, 0, 1),
            "last-of-type" => Self::Place(true, true, 0, 1),
            "nth-child" => Self::place(argument, false, false)?,
            "nth-last-child" => Self::place(argument, true, false)?,
            "nth-of-type" => Self::place(argument, false, true)?,
            "nth-last-of-type" => Self::place(argument, true, true)?,
            "is" | "where" | "matches" | "-webkit-any" => Self::Is(all()?),
            "not" => Self::Not(all()?),
            "enabled" | "read-write" | "defined" => return Some(None),
            _ => return None,
        }))
    }

    fn place(argument: &str, from_end: bool, same_type: bool) -> Option<Self> {
        let text: String = argument
            .to_ascii_lowercase()
            .split_ascii_whitespace()
            .collect();
        let (step, offset) = match &*text {
            "odd" => (2, 1),
            "even" => (2, 0),
            text => match text.split_once('n') {
                None => (0, text.parse().ok()?),
                Some((step, offset)) => {
                    let step = match step {
                        "" | "+" => 1,
                        "-" => -1,
                        step => step.parse().ok()?,
                    };
                    let offset = match offset {
                        "" => 0,
                        offset => offset.parse().ok()?,
                    };
                    (step, offset)
                }
            },
        };
        let is_usual = |number: i32| number.abs() < 1_000_000;
        (is_usual(step) && is_usual(offset))
            .then_some(Self::Place(from_end, same_type, step, offset))
    }
}

/// The places of rules in a style sheet, in the order they count.
pub(in crate::html) type Places = Rc<[u32]>;

/// The rules by what the last part of their selectors names.
#[derive(Debug, Default)]
pub(in crate::html) struct Index<'a> {
    by_id: FxHashMap<Cow<'a, str>, Vec<u32>>,
    by_class: FxHashMap<Cow<'a, str>, Vec<u32>>,
    by_tag: FxHashMap<Cow<'a, str>, Vec<u32>>,
    others: Vec<u32>,
    /// The rules for the tag and the classes of an element where nothing else counts.
    known: RefCell<FxHashMap<(String, String), Option<Places>>>,
    steps: Cell<usize>,
}

const MAX_STEPS_PER_ELEMENT: usize = 20_000;
/// Beyond this work style sheets do not count any more.
const MAX_STEPS: usize = 200_000_000;

impl<'a> Index<'a> {
    pub(in crate::html) fn new(rules: &[Rule<'a>]) -> Self {
        let mut index = Self::default();
        for (place, rule) in rules.iter().enumerate() {
            let place = place as u32;
            let last = rule.selector.last();
            let list = if let Some(id) = &last.id {
                index.by_id.entry(id.clone()).or_default()
            } else if let Some(class) = last.classes.first() {
                index.by_class.entry(class.clone()).or_default()
            } else if let Some(tag) = &last.tag {
                index.by_tag.entry(tag.clone()).or_default()
            } else {
                &mut index.others
            };
            list.push(place);
        }
        index
    }

    /// The rules for an element, from the weakest to the strongest.
    pub(in crate::html) fn rules_for(
        &self,
        rules: &[Rule<'a>],
        tree: &Tree<'_>,
        node: NodeId,
    ) -> Places {
        let Kind::Element(element) = &tree.nodes[node as usize].kind else {
            return Rc::new([]);
        };
        if rules.is_empty() || self.steps.get() > MAX_STEPS {
            return Rc::new([]);
        }
        let class = element.attr("class").unwrap_or("");
        let id = element.attr("id").filter(|_| !self.by_id.is_empty());
        let key = (element.name.to_string(), class.to_string());
        let known = self.known.borrow().get(&key).cloned();
        if let (None, Some(Some(places))) = (id, &known) {
            return places.clone();
        }
        let mut steps = 0;
        let mut is_simple = true;
        let mut places: Vec<u32> = Vec::new();
        {
            let mut add = |list: Option<&Vec<u32>>| {
                for place in list.into_iter().flatten() {
                    let selector = &rules[*place as usize].selector;
                    is_simple &= selector.is_simple();
                    if selector.is_for(tree, node, &mut steps) {
                        places.push(*place);
                    }
                }
            };
            add(Some(&self.others));
            add(self.by_tag.get(&element.name));
            let mut classes: SmallVec<[&str; 8]> = SmallVec::new();
            for class in class.split_ascii_whitespace().take(50) {
                if !classes.contains(&class) {
                    classes.push(class);
                    add(self.by_class.get(class));
                }
            }
            if let Some(id) = id {
                add(self.by_id.get(id));
            }
        }
        self.steps.set(self.steps.get() + steps);
        places.sort_unstable_by_key(|place| (rules[*place as usize].specificity, *place));
        places.dedup();
        let places: Places = places.into();
        if known.is_none() && id.is_none() {
            self.known
                .borrow_mut()
                .insert(key, is_simple.then(|| places.clone()));
        }
        places
    }
}

#[cfg(test)]
mod tests {
    use super::super::sheet::Sheet;
    use super::*;
    use crate::html::tree::parse;

    /// The letters of the elements that a selector is for.
    fn found(selector: &str) -> String {
        let tree = parse(
            "<div id=a class='x y'><p id=b class=x>t<b id=c></b><i id=d lang=de-AT></i></p><p id=e></p><a id=f href='http://x/y.pdf'></a></div><p id=g>",
        );
        let text = format!("{selector}{{color:red}}");
        let sheet = Sheet::new([&*text].into_iter());
        tree.all_in(ROOT)
            .filter(|node| !sheet.index.rules_for(&sheet.rules, &tree, *node).is_empty())
            .filter_map(|node| tree.element(node)?.attr("id").map(String::from))
            .collect()
    }

    #[test]
    fn selectors_find_their_elements() {
        for (selector, expected) in [
            ("p", "beg"),
            ("P.x", "b"),
            (".x.y, #e", "ae"),
            ("div p", "be"),
            ("div > b", ""),
            ("div b", "c"),
            ("p + p", "e"),
            ("b ~ i", "d"),
            ("p:first-child", "b"),
            ("p:last-child", "g"),
            ("p:nth-child(2n)", "eg"),
            ("p:not(.x)", "eg"),
            (":is(b, i)", "cd"),
            ("[lang|=de]", "d"),
            ("a[href$='.pdf']", "f"),
            ("a:link", "f"),
            ("a:hover", ""),
            ("p::before", ""),
            ("div p > *", "cd"),
            ("html p b", "c"),
            ("p:empty", "eg"),
            ("*", "abcdefg"),
            ("p:", ""),
            ("p..x", ""),
            (">p", ""),
        ] {
            assert_eq!(found(selector), expected, "{selector}");
        }
    }

    #[test]
    fn stronger_selectors_come_last() {
        let tree = parse("<p class=x id=y>");
        let text = "#y{a:1} p.x{a:2} p{a:3} .x{a:4} .x{a:5} *{a:6}";
        let sheet = Sheet::new([text].into_iter());
        let node = tree.children(ROOT).next().unwrap();
        let rules = sheet.index.rules_for(&sheet.rules, &tree, node);
        let values: String = rules
            .iter()
            .map(|place| sheet.rules[*place as usize].block[0].value.to_string())
            .collect();
        assert_eq!(values, "634521");
    }
}
