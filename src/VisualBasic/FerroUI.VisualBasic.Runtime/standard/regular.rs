//! The library `VBScript_RegExp_55`: patterns for texts.

use crate::operators::is_same_unit;
use crate::text::{lower, upper};
use crate::{Call, Fault, HostObject, Library, Object, Outcome, Text, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// How many steps a search can take before it is given up.
const MOST_STEPS: usize = 20_000_000;
/// How long a compiled pattern can be.
const MOST_CODE: usize = 100_000;

#[derive(Clone, Debug)]
enum Node {
    Unit(u16),
    Any,
    Set(Rc<Set>),
    Start,
    End,
    /// The edge of a word, or none.
    Edge(bool),
    Group(Box<Node>, Option<usize>),
    Back(usize),
    /// What must follow, or must not.
    Ahead(Box<Node>, bool),
    List(Vec<Node>),
    Either(Vec<Node>),
    Repeat {
        node: Box<Node>,
        least: u32,
        most: Option<u32>,
        is_lazy: bool,
    },
}

#[derive(Debug, Default)]
struct Set {
    ranges: Vec<(u16, u16)>,
    is_not: bool,
}

impl Set {
    fn has(&self, unit: u16, ignores_case: bool) -> bool {
        let has = |unit: u16| self.ranges.iter().any(|(first, last)| (*first..=*last).contains(&unit));
        (has(unit) || ignores_case && (has(lower(unit)) || has(upper(unit)))) != self.is_not
    }
}

const DIGITS: &[(u16, u16)] = &[(48, 57)];
const WORDS: &[(u16, u16)] = &[(48, 57), (65, 90), (95, 95), (97, 122)];
const BLANKS: &[(u16, u16)] = &[(9, 13), (32, 32), (160, 160), (0x2028, 0x2029), (0xFEFF, 0xFEFF)];

/// The ranges that are not in a list.
fn others(ranges: &[(u16, u16)]) -> Vec<(u16, u16)> {
    let mut next = 0_u32;
    let mut rest = Vec::new();
    for (first, last) in ranges {
        if next < u32::from(*first) {
            rest.push((next as u16, first - 1));
        }
        next = u32::from(*last) + 1;
    }
    if next <= 0xFFFF {
        rest.push((next as u16, 0xFFFF));
    }
    rest
}

struct Reader<'a> {
    units: &'a [u16],
    at: usize,
    groups: usize,
    levels: u32,
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.units.get(self.at).map(|unit| char::from_u32(u32::from(*unit)).unwrap_or('\u{fffd}'))
    }

    fn take(&mut self, wanted: char) -> bool {
        let is_it = self.peek() == Some(wanted);
        self.at += usize::from(is_it);
        is_it
    }

    fn wrong<T>() -> Outcome<T> {
        Err(Fault::described(5017, "Syntax error in regular expression"))
    }

    fn either(&mut self) -> Outcome<Node> {
        self.levels += 1;
        if self.levels > 200 {
            return Self::wrong();
        }
        let mut choices = vec![self.list()?];
        while self.take('|') {
            choices.push(self.list()?);
        }
        self.levels -= 1;
        Ok(if choices.len() == 1 { choices.remove(0) } else { Node::Either(choices) })
    }

    fn list(&mut self) -> Outcome<Node> {
        let mut nodes = Vec::new();
        while self.peek().is_some_and(|next| next != '|' && next != ')') {
            let node = self.atom()?;
            nodes.push(self.repeated(node)?);
        }
        Ok(Node::List(nodes))
    }

    fn number(&mut self) -> Option<u32> {
        let start = self.at;
        let mut value = 0_u32;
        while let Some(digit) = self.peek().and_then(|next| next.to_digit(10)) {
            value = value.saturating_mul(10).saturating_add(digit);
            self.at += 1;
        }
        (self.at > start).then_some(value)
    }

    fn repeated(&mut self, node: Node) -> Outcome<Node> {
        let (least, most) = match self.peek() {
            Some('*') => (0, None),
            Some('+') => (1, None),
            Some('?') => (0, Some(1)),
            Some('{') => {
                let start = self.at;
                self.at += 1;
                let least = self.number();
                let most = if self.take(',') { self.number() } else { least };
                match least {
                    Some(least) if self.peek() == Some('}') => (least, most),
                    // It stands for itself.
                    _ => {
                        self.at = start;
                        return Ok(node);
                    }
                }
            }
            _ => return Ok(node),
        };
        self.at += 1;
        if most.is_some_and(|most| most < least) {
            return Self::wrong();
        }
        let is_lazy = self.take('?');
        let is_empty = matches!(node, Node::Start | Node::End | Node::Edge(_));
        if is_empty {
            return Self::wrong();
        }
        Ok(Node::Repeat { node: Box::new(node), least, most, is_lazy })
    }

    fn hex(&mut self, count: usize) -> Option<u16> {
        let digits = self.units.get(self.at..self.at + count)?;
        let text = String::from_utf16_lossy(digits);
        let value = u16::from_str_radix(&text, 16).ok()?;
        self.at += count;
        Some(value)
    }

    /// What follows a `\`: one unit, or a list of them.
    fn escaped(&mut self) -> Outcome<Result<u16, Vec<(u16, u16)>>> {
        let Some(unit) = self.units.get(self.at).copied() else { return Self::wrong() };
        self.at += 1;
        Ok(match char::from_u32(u32::from(unit)) {
            Some('d') => Err(DIGITS.to_vec()),
            Some('D') => Err(others(DIGITS)),
            Some('w') => Err(WORDS.to_vec()),
            Some('W') => Err(others(WORDS)),
            Some('s') => Err(BLANKS.to_vec()),
            Some('S') => Err(others(BLANKS)),
            Some('n') => Ok(10),
            Some('r') => Ok(13),
            Some('t') => Ok(9),
            Some('f') => Ok(12),
            Some('v') => Ok(11),
            Some('0') => Ok(0),
            Some('x') => Ok(self.hex(2).unwrap_or(unit)),
            Some('u') => Ok(self.hex(4).unwrap_or(unit)),
            Some('c') => {
                let letter = self.units.get(self.at).copied().unwrap_or(0);
                self.at += 1;
                Ok(letter % 32)
            }
            _ => Ok(unit),
        })
    }

    fn set(&mut self) -> Outcome<Node> {
        let is_not = self.take('^');
        let mut ranges = Vec::new();
        loop {
            let Some(unit) = self.units.get(self.at).copied() else { return Self::wrong() };
            self.at += 1;
            let first = match unit {
                93 => break,
                // `\b` is a unit here.
                92 if self.take('b') => 8,
                92 => match self.escaped()? {
                    Ok(unit) => unit,
                    Err(mut list) => {
                        ranges.append(&mut list);
                        continue;
                    }
                },
                unit => unit,
            };
            let is_range = self.peek() == Some('-') && self.units.get(self.at + 1).is_some_and(|next| *next != 93);
            if !is_range {
                ranges.push((first, first));
                continue;
            }
            self.at += 1;
            let unit = self.units[self.at];
            self.at += 1;
            let last = if unit == 92 {
                match self.escaped()? {
                    Ok(unit) => unit,
                    Err(mut list) => {
                        ranges.extend([(first, first), (45, 45)]);
                        ranges.append(&mut list);
                        continue;
                    }
                }
            } else {
                unit
            };
            if last < first {
                return Self::wrong();
            }
            ranges.push((first, last));
        }
        Ok(Node::Set(Rc::new(Set { ranges, is_not })))
    }

    fn atom(&mut self) -> Outcome<Node> {
        let Some(unit) = self.units.get(self.at).copied() else { return Self::wrong() };
        self.at += 1;
        Ok(match char::from_u32(u32::from(unit)) {
            Some('.') => Node::Any,
            Some('^') => Node::Start,
            Some('$') => Node::End,
            Some('*' | '+' | '?') => return Self::wrong(),
            Some('[') => self.set()?,
            Some('(') => {
                let (is_ahead, is_not, is_plain) = if self.take('?') {
                    match self.peek() {
                        Some(':') => (false, false, true),
                        Some('=') => (true, false, false),
                        Some('!') => (true, true, false),
                        _ => return Self::wrong(),
                    }
                } else {
                    (false, false, false)
                };
                self.at += usize::from(is_ahead || is_plain);
                let number = if is_ahead || is_plain {
                    None
                } else {
                    self.groups += 1;
                    Some(self.groups)
                };
                let inner = Box::new(self.either()?);
                if !self.take(')') {
                    return Self::wrong();
                }
                if is_ahead {
                    Node::Ahead(inner, is_not)
                } else {
                    Node::Group(inner, number)
                }
            }
            Some('\\') => match self.peek() {
                Some('b') => {
                    self.at += 1;
                    Node::Edge(true)
                }
                Some('B') => {
                    self.at += 1;
                    Node::Edge(false)
                }
                Some('1'..='9') => Node::Back(self.number().unwrap_or(1) as usize),
                _ => match self.escaped()? {
                    Ok(unit) => Node::Unit(unit),
                    Err(ranges) => Node::Set(Rc::new(Set { ranges, is_not: false })),
                },
            },
            _ => Node::Unit(unit),
        })
    }
}

enum Code {
    Unit(u16),
    Any,
    Set(Rc<Set>),
    Start,
    End,
    Edge(bool),
    Back(usize),
    /// Goes on at the first place, and at the second one when that fails.
    Split(usize, usize),
    Jump(usize),
    Save(usize),
    /// Another pattern that must follow, or must not.
    Ahead(Rc<Vec<Code>>, bool),
    /// Remembers where a turn of a loop begins, and fails when the turn took nothing.
    Mark(usize),
    Moved(usize),
    Done,
}

struct Compiler {
    code: Vec<Code>,
    marks: usize,
}

impl Compiler {
    fn add(&mut self, node: &Node) -> Outcome<()> {
        if self.code.len() > MOST_CODE {
            return Err(Fault::error(7));
        }
        match node {
            Node::Unit(unit) => self.code.push(Code::Unit(*unit)),
            Node::Any => self.code.push(Code::Any),
            Node::Set(set) => self.code.push(Code::Set(set.clone())),
            Node::Start => self.code.push(Code::Start),
            Node::End => self.code.push(Code::End),
            Node::Edge(is_edge) => self.code.push(Code::Edge(*is_edge)),
            Node::Back(group) => self.code.push(Code::Back(*group)),
            Node::Group(inner, None) => self.add(inner)?,
            Node::Group(inner, Some(group)) => {
                self.code.push(Code::Save(group * 2));
                self.add(inner)?;
                self.code.push(Code::Save(group * 2 + 1));
            }
            Node::Ahead(inner, is_not) => {
                let mut own = Self { code: Vec::new(), marks: self.marks };
                own.add(inner)?;
                own.code.push(Code::Done);
                self.marks = own.marks;
                self.code.push(Code::Ahead(Rc::new(own.code), *is_not));
            }
            Node::List(nodes) => {
                for node in nodes {
                    self.add(node)?;
                }
            }
            Node::Either(choices) => {
                let mut ends = Vec::new();
                for (at, choice) in choices.iter().enumerate() {
                    if at + 1 == choices.len() {
                        self.add(choice)?;
                        break;
                    }
                    let split = self.code.len();
                    self.code.push(Code::Done);
                    self.add(choice)?;
                    ends.push(self.code.len());
                    self.code.push(Code::Done);
                    self.code[split] = Code::Split(split + 1, self.code.len());
                }
                let end = self.code.len();
                for at in ends {
                    self.code[at] = Code::Jump(end);
                }
            }
            Node::Repeat { node, least, most, is_lazy } => {
                for _ in 0..*least {
                    self.add(node)?;
                }
                let split = |one: usize, two: usize| if *is_lazy { Code::Split(two, one) } else { Code::Split(one, two) };
                match most {
                    None => {
                        let start = self.code.len();
                        let mark = self.marks;
                        self.marks += 1;
                        self.code.push(Code::Done);
                        self.code.push(Code::Mark(mark));
                        self.add(node)?;
                        self.code.push(Code::Moved(mark));
                        self.code.push(Code::Jump(start));
                        self.code[start] = split(start + 1, self.code.len());
                    }
                    Some(most) => {
                        let mut splits = Vec::new();
                        for _ in *least..*most {
                            splits.push(self.code.len());
                            self.code.push(Code::Done);
                            self.add(node)?;
                        }
                        let end = self.code.len();
                        for at in splits {
                            self.code[at] = split(at + 1, end);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

struct Compiled {
    code: Vec<Code>,
    groups: usize,
    marks: usize,
}

struct Search<'a> {
    units: &'a [u16],
    ignores_case: bool,
    has_lines: bool,
    steps: usize,
}

type Places = Vec<usize>;
const NONE: usize = usize::MAX;

impl Search<'_> {
    fn is_word(&self, at: Option<usize>) -> bool {
        at.and_then(|at| self.units.get(at)).is_some_and(|unit| WORDS.iter().any(|(first, last)| (*first..=*last).contains(unit)))
    }

    /// Runs the pattern at one place. What failed goes on with the last choice that is left.
    fn run(&mut self, code: &[Code], start: usize, saved: &mut Places, marks: &mut Places) -> Outcome<Option<usize>> {
        let mut choices: Vec<(usize, usize, Places, Places)> = Vec::new();
        let (mut step, mut at) = (0, start);
        loop {
            self.steps += 1;
            if self.steps > MOST_STEPS || choices.len() > 200_000 {
                return Err(Fault::error(28));
            }
            let unit = self.units.get(at).copied();
            let fits = match &code[step] {
                Code::Done => return Ok(Some(at)),
                Code::Unit(own) => unit.is_some_and(|unit| is_same_unit(*own, unit, self.ignores_case)).then_some(1),
                Code::Any => unit.is_some_and(|unit| !matches!(unit, 10 | 13 | 0x2028 | 0x2029)).then_some(1),
                Code::Set(set) => unit.is_some_and(|unit| set.has(unit, self.ignores_case)).then_some(1),
                Code::Start => {
                    let is_start = at == 0 || self.has_lines && matches!(self.units[at - 1], 10 | 13);
                    is_start.then_some(0)
                }
                Code::End => (at == self.units.len() || self.has_lines && matches!(self.units[at], 10 | 13)).then_some(0),
                Code::Edge(is_edge) => {
                    let edge = self.is_word(at.checked_sub(1)) != self.is_word(Some(at));
                    (edge == *is_edge).then_some(0)
                }
                Code::Back(group) => {
                    let (from, to) =
                        (saved.get(group * 2).copied().unwrap_or(NONE), saved.get(group * 2 + 1).copied().unwrap_or(NONE));
                    if from == NONE || to == NONE {
                        Some(0)
                    } else {
                        let length = to - from;
                        let is_same = at + length <= self.units.len()
                            && (0..length).all(|by| is_same_unit(self.units[from + by], self.units[at + by], self.ignores_case));
                        is_same.then_some(length)
                    }
                }
                Code::Split(first, second) => {
                    choices.push((*second, at, saved.clone(), marks.clone()));
                    step = *first;
                    continue;
                }
                Code::Jump(target) => {
                    step = *target;
                    continue;
                }
                Code::Save(place) => {
                    if let Some(own) = saved.get_mut(*place) {
                        *own = at;
                    }
                    Some(0)
                }
                Code::Mark(mark) => {
                    marks[*mark] = at;
                    Some(0)
                }
                Code::Moved(mark) => (marks[*mark] != at).then_some(0),
                Code::Ahead(inner, is_not) => {
                    let mut own = saved.clone();
                    let found = self.run(inner, at, &mut own, marks)?;
                    if found.is_some() && !is_not {
                        *saved = own;
                    }
                    (found.is_some() != *is_not).then_some(0)
                }
            };
            if let Some(length) = fits {
                at += length;
                step += 1;
                continue;
            }
            let Some((next, place, own, own_marks)) = choices.pop() else { return Ok(None) };
            (step, at, *saved, *marks) = (next, place, own, own_marks);
        }
    }
}

/// A place where a pattern fits, with the places of its groups.
struct Found {
    places: Places,
}

impl Found {
    fn text(&self, units: &[u16], group: usize) -> Option<Text> {
        let (from, to) = (self.places[group * 2], self.places[group * 2 + 1]);
        (from != NONE && to != NONE && from <= to).then(|| Text::new(units[from..to].to_vec()))
    }
}

/// `VBScript.RegExp`
#[derive(Default)]
struct RegExp {
    pattern: RefCell<Text>,
    compiled: RefCell<Option<Rc<Compiled>>>,
    is_global: Cell<bool>,
    ignores_case: Cell<bool>,
    has_lines: Cell<bool>,
}

impl RegExp {
    fn compiled(&self) -> Outcome<Rc<Compiled>> {
        if let Some(compiled) = &*self.compiled.borrow() {
            return Ok(compiled.clone());
        }
        let pattern = self.pattern.borrow();
        let mut reader = Reader { units: pattern.units(), at: 0, groups: 0, levels: 0 };
        let node = reader.either()?;
        if reader.at < reader.units.len() {
            return Reader::wrong();
        }
        let mut compiler = Compiler { code: Vec::new(), marks: 0 };
        compiler.add(&node)?;
        compiler.code.push(Code::Done);
        let compiled = Rc::new(Compiled { code: compiler.code, groups: reader.groups, marks: compiler.marks });
        *self.compiled.borrow_mut() = Some(compiled.clone());
        Ok(compiled)
    }

    fn find(&self, units: &[u16], is_global: bool) -> Outcome<Vec<Found>> {
        let compiled = self.compiled()?;
        let mut search = Search { units, ignores_case: self.ignores_case.get(), has_lines: self.has_lines.get(), steps: 0 };
        let mut found = Vec::new();
        let mut from = 0;
        while from <= units.len() {
            let mut places = vec![NONE; (compiled.groups + 1) * 2];
            let mut marks = vec![NONE; compiled.marks];
            match search.run(&compiled.code, from, &mut places, &mut marks)? {
                Some(end) => {
                    (places[0], places[1]) = (from, end);
                    found.push(Found { places });
                    if !is_global {
                        break;
                    }
                    from = if end == from { from + 1 } else { end };
                }
                None => from += 1,
            }
        }
        Ok(found)
    }

    /// Puts what a pattern took into a new text: `$1`, `$&` and the others.
    fn replaced(units: &[u16], found: &Found, new: &[u16], result: &mut Vec<u16>) {
        let mut at = 0;
        while let Some(unit) = new.get(at) {
            at += 1;
            if *unit != 36 {
                result.push(*unit);
                continue;
            }
            match new.get(at) {
                Some(36) => result.push(36),
                Some(38) => result.extend_from_slice(&units[found.places[0]..found.places[1]]),
                Some(96) => result.extend_from_slice(&units[..found.places[0]]),
                Some(39) => result.extend_from_slice(&units[found.places[1]..]),
                Some(digit @ 48..=57) => {
                    let groups = found.places.len() / 2;
                    let one = usize::from(digit - 48);
                    let two =
                        new.get(at + 1).filter(|next| (48..=57).contains(*next)).map(|next| one * 10 + usize::from(next - 48));
                    let (group, length) = match two.filter(|two| (1..groups).contains(two)) {
                        Some(two) => (two, 2),
                        None => (one, 1),
                    };
                    if !(1..groups).contains(&group) {
                        result.push(36);
                        continue;
                    }
                    if let Some(text) = found.text(units, group) {
                        result.extend_from_slice(text.units());
                    }
                    at += length;
                    continue;
                }
                _ => {
                    result.push(36);
                    continue;
                }
            }
            at += 1;
        }
    }
}

impl HostObject for RegExp {
    fn class(&self) -> (&'static str, &'static str) {
        (NAME, "RegExp")
    }
}

const NAME: &str = "VBScript_RegExp_55";

struct Match {
    value: Text,
    first: usize,
    groups: Vec<Option<Text>>,
}

/// What `Execute` found.
struct Matches(Vec<Rc<Match>>);

struct OneMatch(Rc<Match>);

struct SubMatches(Rc<Match>);

impl HostObject for Matches {
    fn class(&self) -> (&'static str, &'static str) {
        (NAME, "MatchCollection")
    }
}

impl HostObject for OneMatch {
    fn class(&self) -> (&'static str, &'static str) {
        (NAME, "Match")
    }
}

impl HostObject for SubMatches {
    fn class(&self) -> (&'static str, &'static str) {
        (NAME, "SubMatches")
    }
}

fn place(call: &mut Call<'_>, count: usize) -> Outcome<usize> {
    usize::try_from(call.long(0)?).ok().filter(|at| *at < count).ok_or_else(Fault::argument)
}

fn group(text: Option<&Option<Text>>) -> Value {
    text.cloned().flatten().map_or(Value::Empty, Value::String)
}

pub(super) fn library() -> Library {
    let mut library = Library::new(NAME, "Microsoft VBScript Regular Expressions 5.5");
    library.class::<RegExp>("RegExp", |class| {
        class
            .create(|_| Ok(Object::new(RegExp::default())))
            .get("Pattern As String", |_, this| Ok(Value::String(this.pattern.borrow().clone())))
            .set("Pattern(Value As String)", |call, this| {
                *this.pattern.borrow_mut() = call.text(0)?;
                *this.compiled.borrow_mut() = None;
                Ok(())
            })
            .get("Global As Boolean", |_, this| Ok(Value::Boolean(this.is_global.get())))
            .set("Global(Value As Boolean)", |call, this| {
                this.is_global.set(call.flag(0)?);
                Ok(())
            })
            .get("IgnoreCase As Boolean", |_, this| Ok(Value::Boolean(this.ignores_case.get())))
            .set("IgnoreCase(Value As Boolean)", |call, this| {
                this.ignores_case.set(call.flag(0)?);
                Ok(())
            })
            .get("MultiLine As Boolean", |_, this| Ok(Value::Boolean(this.has_lines.get())))
            .set("MultiLine(Value As Boolean)", |call, this| {
                this.has_lines.set(call.flag(0)?);
                Ok(())
            })
            .function("Test(SourceString As String) As Boolean", |call, this| {
                let text = call.text(0)?;
                Ok(Value::Boolean(!this.find(text.units(), false)?.is_empty()))
            })
            .function("Execute(SourceString As String) As MatchCollection", |call, this| {
                let text = call.text(0)?;
                let units = text.units();
                let found = this.find(units, this.is_global.get())?;
                let of = |found: &Found| {
                    Rc::new(Match {
                        value: found.text(units, 0).unwrap_or_default(),
                        first: found.places[0],
                        groups: (1..found.places.len() / 2).map(|group| found.text(units, group)).collect(),
                    })
                };
                Ok(Object::new(Matches(found.iter().map(of).collect())).into())
            })
            .function("Replace(SourceString As String, ReplaceVar) As String", |call, this| {
                let (text, new) = (call.text(0)?, call.text(1)?);
                let units = text.units();
                let (mut result, mut from) = (Vec::new(), 0);
                for found in this.find(units, this.is_global.get())? {
                    result.extend_from_slice(&units[from..found.places[0]]);
                    RegExp::replaced(units, &found, new.units(), &mut result);
                    from = found.places[1];
                }
                result.extend_from_slice(&units[from..]);
                Ok(Value::String(Text::new(result)))
            });
    });
    library.class::<Matches>("MatchCollection", |class| {
        class
            .get("Item(Index As Long) As Match", |call, this| {
                let at = place(call, this.0.len())?;
                Ok(Object::new(OneMatch(this.0[at].clone())).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.0.len() as i32)))
            .items(|_, this| {
                let mut all = this.0.clone().into_iter();
                Ok(Box::new(move |_| Ok(all.next().map(|one| Object::new(OneMatch(one)).into()))))
            });
    });
    library.class::<OneMatch>("Match", |class| {
        class
            .get("Value As String", |_, this| Ok(Value::String(this.0.value.clone())))
            .is_default()
            .get("FirstIndex As Long", |_, this| Ok(Value::Long(this.0.first as i32)))
            .get("Length As Long", |_, this| Ok(Value::Long(this.0.value.len() as i32)))
            .get("SubMatches As SubMatches", |_, this| Ok(Object::new(SubMatches(this.0.clone())).into()));
    });
    library.class::<SubMatches>("SubMatches", |class| {
        class
            .get("Item(Index As Long)", |call, this| {
                let at = place(call, this.0.groups.len())?;
                Ok(group(this.0.groups.get(at)))
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.0.groups.len() as i32)))
            .items(|_, this| {
                let mut all = this.0.groups.clone().into_iter();
                Ok(Box::new(move |_| Ok(all.next().map(|one| group(Some(&one))))))
            });
    });
    library
}
