//! What an editor asks while a user writes: the names that can come next, the parameters of a
//! call, what a name is and where it is declared, and the events that code can handle.
//!
//! The text of the module may be newer than the compiled one. Only the procedure with the place
//! is read from it; what other procedures and modules declare comes from the compiled project.

mod complete;
mod events;
mod meaning;
mod signature;

pub use complete::{Completion, Suggestion, SuggestionKind};
pub use events::{EventSource, Handler};
pub use signature::SignatureHelp;

use crate::Compilation;
use ferroui_visualbasic_runtime::Symbol;
use ferroui_visualbasic_syntax::{fold, parse, tokens, Item, ParseOptions, Span, StatementKind, Token, TokenKind};
use meaning::{Declaration, Thing, View};
use rustc_hash::FxHashMap;
use std::rc::Rc;

/// Where a name is declared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Definition {
    Source {
        module: usize,
        span: Span,
    },
    /// A class, a module or an enumeration of a library, with one of its members.
    Library {
        library: usize,
        group: Rc<str>,
        member: Option<Rc<str>>,
    },
}

/// Something that a module declares, for lists of what there is.
#[derive(Clone, Debug, PartialEq)]
pub struct OutlineItem {
    pub name: Rc<str>,
    pub kind: SuggestionKind,
    /// The declaration as one line.
    pub text: String,
    pub span: Span,
    pub is_public: bool,
    /// The members of a type or an enumeration.
    pub members: Vec<OutlineItem>,
}

/// The line of a place with those that it goes on from and to, and its pieces.
struct Line<'a> {
    text: &'a str,
    start: u32,
    tokens: Vec<Token>,
}

impl<'a> Line<'a> {
    fn around(source: &'a str, place: u32) -> Self {
        let place = (place as usize).min(source.len());
        let goes_on = |line: &str| {
            let line = line.trim_end_matches(['\r', '\n']);
            line.strip_suffix('_').is_some_and(|before| before.is_empty() || before.ends_with([' ', '\t']))
        };
        let start_of = |at: usize| source.as_bytes()[..at].iter().rposition(|byte| *byte == b'\n').map_or(0, |at| at + 1);
        let end_of =
            |at: usize| source.as_bytes()[at..].iter().position(|byte| *byte == b'\n').map_or(source.len(), |found| at + found);
        let mut start = start_of(place);
        while start > 0 {
            let previous = start_of(start - 1);
            if !goes_on(&source[previous..start]) {
                break;
            }
            start = previous;
        }
        let mut end = end_of(place);
        while end < source.len() && goes_on(&source[start_of(end)..end]) {
            end = end_of(end + 1);
        }
        let text = &source[start..end];
        Self { text, start: start as u32, tokens: tokens(text) }
    }

    /// The text of a piece.
    fn of(&self, token: usize) -> &'a str {
        self.tokens[token].span.of(self.text)
    }

    /// How many pieces come before a place of the source.
    fn before(&self, place: u32) -> usize {
        let place = place - self.start;
        self.tokens.iter().take_while(|token| token.span.end <= place && token.kind != TokenKind::Line).count()
    }

    /// Whether a place is in a text or a comment.
    fn is_hidden(&self, place: u32) -> bool {
        let place = place - self.start;
        self.tokens.iter().any(|token| match token.kind {
            TokenKind::Comment => token.span.start < place && place <= token.span.end,
            TokenKind::String => {
                let is_open = token.span.end - token.span.start < 2 || !token.span.of(self.text).ends_with('"');
                token.span.start < place && (place < token.span.end || is_open && place <= token.span.end)
            }
            TokenKind::Date | TokenKind::Number => token.span.start < place && place <= token.span.end,
            _ => false,
        })
    }

    /// The name or the word that a place is at or behind.
    fn word_at(&self, place: u32) -> Option<usize> {
        let place = place.checked_sub(self.start)?;
        let is_word = |token: &Token| matches!(token.kind, TokenKind::Word(_) | TokenKind::Bracketed);
        self.tokens.iter().position(|token| is_word(token) && token.span.start <= place && place <= token.span.end)
    }

    /// Where the expression begins that ends before a piece: names, points and arguments. It is
    /// `None` if there is no expression.
    fn expression_before(&self, end: usize) -> Option<usize> {
        use ferroui_visualbasic_syntax::Symbol as S;
        let mut at = end;
        loop {
            // A value: a name, or parentheses with what is before them.
            let last = self.tokens.get(at.checked_sub(1)?)?;
            match last.kind {
                TokenKind::Symbol(S::Close) => {
                    let mut depth = 0;
                    let open = (0..at).rev().find(|own| {
                        depth += i32::from(self.tokens[*own].is(S::Close)) - i32::from(self.tokens[*own].is(S::Open));
                        depth == 0
                    })?;
                    at = open;
                    let before = open.checked_sub(1).map(|before| self.tokens[before]);
                    let is_call = !self.tokens[open].is_apart
                        && before.is_some_and(|before| match before.kind {
                            TokenKind::Word(None) | TokenKind::Bracketed => true,
                            TokenKind::Word(Some(word)) => word.is_value() || word.is_name(),
                            kind => kind == TokenKind::Symbol(S::Close),
                        });
                    if is_call {
                        continue;
                    }
                    return Some(at);
                }
                TokenKind::Word(_) | TokenKind::Bracketed | TokenKind::String => at -= 1,
                _ => return None,
            }
            let is_point = at > 0 && (self.tokens[at - 1].is(S::Dot) || self.tokens[at - 1].is(S::Bang));
            if !is_point {
                return Some(at);
            }
            // `.Name`, of the object of `With`.
            if at == 1 || self.tokens[at - 1].is_apart {
                return Some(at - 1);
            }
            at -= 1;
        }
    }

    /// The text of some pieces.
    fn text_of(&self, from: usize, to: usize) -> &'a str {
        match (self.tokens.get(from), to.checked_sub(1).and_then(|last| self.tokens.get(last))) {
            (Some(first), Some(last)) if from < to => first.span.to(last.span).of(self.text),
            _ => "",
        }
    }
}

impl Compilation {
    /// Whether the project has such a module, and the text is valid for it.
    fn has_module(&self, module: usize) -> bool {
        module + 1 < self.world.sources.len()
    }

    /// What is known about the name at a place: its declaration as one line.
    pub fn describe(&self, module: usize, text: &str, place: u32) -> Option<String> {
        self.at_name(module, text, place, |view, thing| view.text_of(&thing))
    }

    /// Where the name at a place is declared.
    pub fn definition(&self, module: usize, text: &str, place: u32) -> Option<Definition> {
        self.at_name(module, text, place, |_, thing| {
            let of_library = |library: usize, group: &Rc<str>, member: Option<&Rc<str>>| {
                Some(Definition::Library { library, group: group.clone(), member: member.cloned() })
            };
            let libraries = &self.world.libraries;
            match thing {
                Thing::Local(declaration) => Some(Definition::Source { module, span: declaration.name().span }),
                Thing::Declared(module, declaration) => Some(Definition::Source { module, span: declaration.name().span }),
                Thing::Module(module) => Some(Definition::Source { module, span: Span::default() }),
                Thing::Member(library, class, member) | Thing::Symbol(library, Symbol::Global(class, member)) => {
                    let class = &libraries[library].classes[class];
                    of_library(library, &class.name, Some(&class.members[member].name))
                }
                Thing::Symbol(library, Symbol::Class(class)) => {
                    of_library(library, &libraries[library].classes[class].name, None)
                }
                Thing::Symbol(library, Symbol::Enumeration(at)) => {
                    of_library(library, &libraries[library].enumerations[at].name, None)
                }
                Thing::Symbol(library, Symbol::EnumerationMember(at, member)) => {
                    let own = &libraries[library].enumerations[at];
                    of_library(library, &own.name, Some(&own.members[member].0))
                }
                Thing::Symbol(library, Symbol::Constant(at)) => {
                    of_library(library, &libraries[library].name, Some(&libraries[library].constants[at].0))
                }
                Thing::Value(_) | Thing::Project | Thing::Library(_) => None,
            }
        })
    }

    fn at_name<T>(
        &self,
        module: usize,
        text: &str,
        place: u32,
        give: impl FnOnce(&View<'_>, Thing<'_>) -> Option<T>,
    ) -> Option<T> {
        if !self.has_module(module) || place as usize > text.len() {
            return None;
        }
        let line = Line::around(text, place);
        if line.is_hidden(place) {
            return None;
        }
        let word = line.word_at(place)?;
        let tree = parse(text, &ParseOptions::default());
        let view = View::new(&self.world, module, text, &tree, place);
        if let Some(own) = view.declared_at(place) {
            return give(&view, own);
        }
        // A type is no expression.
        if let Some(found) = complete::type_before(&line, word) {
            let names: Vec<&str> = line.text_of(found, word + 1).split('.').map(str::trim).collect();
            return give(&view, view.type_thing(&names)?);
        }
        let start = line.expression_before(word + 1)?;
        let thing = view.meaning_of(line.text_of(start, word + 1))?;
        give(&view, thing)
    }

    /// The way that a name is written where it is declared. Names of the project come before
    /// those of libraries.
    pub fn spelling(&self, name: &str) -> Option<Rc<str>> {
        self.spellings.get_or_init(|| self.all_spellings()).get(&fold(name)).cloned()
    }

    fn all_spellings(&self) -> FxHashMap<String, Rc<str>> {
        let mut all: FxHashMap<String, Rc<str>> = FxHashMap::default();
        let mut add = |name: &Rc<str>| {
            all.insert(fold(name), name.clone());
        };
        for library in self.world.libraries.iter().rev() {
            for class in library.classes.iter().rev() {
                class.members.iter().for_each(|member| add(&member.name));
                add(&class.name);
            }
            for own in &library.enumerations {
                own.members.iter().for_each(|(name, _)| add(name));
                add(&own.name);
            }
            library.constants.iter().for_each(|(name, _)| add(name));
            add(&library.name);
        }
        for source in &self.world.sources {
            add(&source.name);
            for item in &source.module.items {
                for declaration in Declaration::all_of(item) {
                    add(&declaration.name().text);
                }
                if let Item::Type(own) = item {
                    own.members.iter().for_each(|member| add(&member.name.text));
                }
                let Item::Procedure(procedure) = item else { continue };
                procedure.parameters.iter().for_each(|parameter| add(&parameter.name.text));
                crate::walk::statements(&procedure.body, &mut |statement| match &statement.kind {
                    StatementKind::Variables(own) => own.list.iter().for_each(|variable| add(&variable.name.text)),
                    StatementKind::Constants(own) => own.list.iter().for_each(|constant| add(&constant.name.text)),
                    _ => {}
                });
            }
        }
        all.remove("");
        all
    }

    /// What a module declares, in the order of its source.
    pub fn outline(&self, module: usize) -> Vec<OutlineItem> {
        if !self.has_module(module) {
            return Vec::new();
        }
        let source = &self.world.sources[module];
        let tree = &source.module;
        let view = View::new(&self.world, module, &source.text, tree, u32::MAX);
        let describe = |declaration: Declaration<'_>| OutlineItem {
            name: declaration.name().text.clone(),
            kind: declaration.kind(source.is_class()),
            text: view.text_of_declaration(module, declaration),
            span: declaration.name().span,
            is_public: declaration.is_public(),
            members: Vec::new(),
        };
        let mut list: Vec<OutlineItem> = Vec::new();
        for item in &tree.items {
            match item {
                Item::Enumeration(own) => {
                    let mut all = Declaration::all_of(item).map(describe);
                    let Some(mut first) = all.next() else { continue };
                    first.members = all.collect();
                    first.is_public = Declaration::Enumeration(own).is_public();
                    list.push(first);
                }
                Item::Type(own) => {
                    let mut first = describe(Declaration::Type(own));
                    first.members = own.members.iter().map(|member| describe(Declaration::Variable(member, true))).collect();
                    list.push(first);
                }
                _ => list.extend(Declaration::all_of(item).map(describe)),
            }
        }
        list
    }
}
