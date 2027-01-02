//! The names that can come at a place.

use super::meaning::{Declaration, Kind, Thing, View, BASIC};
use super::Line;
use crate::{walk, Compilation};
use ferroui_visualbasic_runtime::{CallKind, Library, Type};
use ferroui_visualbasic_syntax::{
    fold, parse, BasicType, Keyword, ParseOptions, ProcedureKind, Span, StatementKind, Symbol as S, Target, TokenKind,
};
use rustc_hash::FxHashSet;
use std::rc::Rc;

/// What the picture beside a name shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SuggestionKind {
    Method,
    Property,
    Event,
    Variable,
    Constant,
    Enumeration,
    Type,
    Class,
    Module,
    Library,
    Keyword,
    /// The name of a parameter, which `:=` comes behind.
    Argument,
    Label,
}

/// A name that can come next.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub name: Rc<str>,
    pub kind: SuggestionKind,
    /// It is one of the values that fit here best, such as `xlUp` for a direction.
    pub is_expected: bool,
}

/// The names that can come at a place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Completion {
    /// What is written of the name already.
    pub word: Span,
    /// In the order of their names, with the expected ones first.
    pub list: Vec<Suggestion>,
    /// Whether an editor shows the list by itself, as behind a point.
    pub shows_itself: bool,
}

impl Completion {
    /// The names that go on from what is written.
    pub fn fitting(&self, text: &str) -> Vec<&Suggestion> {
        let written = fold(self.word.of(text));
        self.list.iter().filter(|own| fold(&own.name).starts_with(&written)).collect()
    }
}

/// Words that a statement can begin with.
const STATEMENTS: [&str; 46] = [
    "Call",
    "Close",
    "Const",
    "Dim",
    "Do",
    "Else",
    "ElseIf",
    "End",
    "End Function",
    "End If",
    "End Property",
    "End Select",
    "End Sub",
    "End With",
    "Erase",
    "Error",
    "Exit Do",
    "Exit For",
    "Exit Function",
    "Exit Property",
    "Exit Sub",
    "For",
    "For Each",
    "Get",
    "GoSub",
    "GoTo",
    "If",
    "Input",
    "Let",
    "Line Input",
    "Loop",
    "LSet",
    "Next",
    "On Error",
    "Open",
    "Print",
    "Put",
    "RaiseEvent",
    "ReDim",
    "Resume",
    "Return",
    "RSet",
    "Select Case",
    "Set",
    "While",
    "With",
];
/// Words that are values, or that stand between them.
const VALUES: [&str; 16] = [
    "AddressOf",
    "And",
    "Empty",
    "False",
    "Is",
    "Like",
    "Me",
    "Mod",
    "New",
    "Not",
    "Nothing",
    "Null",
    "Or",
    "True",
    "TypeOf",
    "Xor",
];
/// Words outside of procedures.
const DECLARATIONS: [&str; 20] = [
    "Const",
    "Declare",
    "Dim",
    "Enum",
    "Event",
    "Friend",
    "Function",
    "Global",
    "Implements",
    "Option Base 1",
    "Option Compare Text",
    "Option Explicit",
    "Option Private Module",
    "Private",
    "Property",
    "Public",
    "Static",
    "Sub",
    "Type",
    "WithEvents",
];

/// Where the name of a type begins, if a piece of a line is a part of one: behind `As`, `New` or
/// `Implements`, and behind the `Is` of `TypeOf`.
pub(super) fn type_before(line: &Line<'_>, word: usize) -> Option<usize> {
    let mut at = word;
    while at >= 2
        && line.tokens[at - 1].is(S::Dot)
        && matches!(line.tokens[at - 2].kind, TokenKind::Word(_) | TokenKind::Bracketed)
    {
        at -= 2;
    }
    let keyword = |back: usize| at.checked_sub(back).and_then(|own| line.tokens[own].keyword());
    let has_type_of = || line.tokens[..at].iter().any(|token| token.keyword() == Some(Keyword::TypeOf));
    match keyword(1)? {
        Keyword::As | Keyword::New | Keyword::Implements => Some(at),
        Keyword::Is if has_type_of() => Some(at),
        _ => None,
    }
}

struct List(Vec<Suggestion>, FxHashSet<String>);

impl List {
    fn add(&mut self, name: &Rc<str>, kind: SuggestionKind) {
        if !name.is_empty() && self.1.insert(fold(name)) {
            self.0.push(Suggestion { name: name.clone(), kind, is_expected: false });
        }
    }

    /// Adds a name that fits best; it may be in the list already.
    fn expect(&mut self, name: &Rc<str>, kind: SuggestionKind) {
        if !self.1.insert(fold(name)) {
            self.0.retain(|own| !ferroui_visualbasic_syntax::is_same_name(&own.name, name));
        }
        self.0.push(Suggestion { name: name.clone(), kind, is_expected: true });
    }

    fn words(&mut self, words: &[&str]) {
        words.iter().for_each(|word| self.add(&(*word).into(), SuggestionKind::Keyword));
    }

    fn finish(mut self, word: Span, shows_itself: bool) -> Completion {
        self.0.sort_by_cached_key(|own| (!own.is_expected, fold(&own.name)));
        Completion { word, list: self.0, shows_itself }
    }
}

impl<'a> View<'a> {
    fn members_of_class(&self, library: usize, class: usize, list: &mut List) {
        let own = &self.world.libraries[library].classes[class];
        for member in own.members.iter().filter(|member| !member.is_hidden) {
            let kind = if member.kind == CallKind::Method { SuggestionKind::Method } else { SuggestionKind::Property };
            list.add(&member.name, kind);
        }
    }

    /// The members of an object, a record or an enumeration.
    fn members_of(&self, kind: &Kind<'a>, list: &mut List) {
        match kind {
            Kind::Module(at) => {
                let source = &self.world.sources[*at];
                let tree = if *at == self.module { self.tree } else { &source.module };
                let members = tree.items.iter().flat_map(Declaration::all_of);
                let is_member = |own: &Declaration<'_>| {
                    own.is_public() && matches!(own, Declaration::Variable(..) | Declaration::Procedure(_))
                };
                members.filter(is_member).for_each(|own| list.add(&own.name().text, own.kind(true)));
                source.parts.iter().for_each(|part| list.add(&part.name, SuggestionKind::Property));
                if let Some((library, class)) = self.world.units[*at].host {
                    self.members_of_class(library, class, list);
                }
            }
            Kind::Class(library, class) => self.members_of_class(*library, *class, list),
            Kind::Record(_, own) => own.members.iter().for_each(|member| list.add(&member.name.text, SuggestionKind::Property)),
            _ => {}
        }
    }

    /// The names behind something and a point.
    fn names_behind(&self, thing: &Thing<'a>, list: &mut List) {
        let libraries = &self.world.libraries;
        match thing {
            Thing::Module(at) if !self.world.sources[*at].is_class() => self.names_of_module(*at, *at != self.module, list),
            Thing::Project => self.names_of_project(list),
            Thing::Library(at) => names_of_library(&libraries[*at], list),
            Thing::Declared(_, Declaration::Enumeration(own)) => {
                own.members.iter().for_each(|(name, _)| list.add(&name.text, SuggestionKind::Constant));
            }
            Thing::Symbol(library, ferroui_visualbasic_runtime::Symbol::Enumeration(at)) => {
                libraries[*library].enumerations[*at]
                    .members
                    .iter()
                    .for_each(|(name, _)| list.add(name, SuggestionKind::Constant));
            }
            Thing::Symbol(library, ferroui_visualbasic_runtime::Symbol::Class(class)) => {
                self.members_of_class(*library, *class, list)
            }
            _ => self.members_of(&self.kind_of(thing), list),
        }
    }

    fn names_of_module(&self, module: usize, needs_public: bool, list: &mut List) {
        let source = &self.world.sources[module];
        let tree = if module == self.module { self.tree } else { &source.module };
        for own in tree.items.iter().flat_map(Declaration::all_of) {
            let is_shown = match own {
                Declaration::Event(_) | Declaration::Type(_) => false,
                Declaration::Constant(..) | Declaration::Enumeration(_) | Declaration::Number(..) => true,
                // What a class has needs its object.
                _ => module == self.module || !source.is_class(),
            };
            if is_shown && (!needs_public || own.is_public()) {
                list.add(&own.name().text, own.kind(source.is_class()));
            }
        }
    }

    fn names_of_project(&self, list: &mut List) {
        for (at, source) in self.world.sources.iter().enumerate() {
            let is_class = source.is_class();
            if !is_class || source.is_predeclared {
                list.add(&source.name, if is_class { SuggestionKind::Class } else { SuggestionKind::Module });
            }
            self.names_of_module(at, at != self.module, list);
        }
    }

    /// The names that can be used without anything before them.
    fn names(&self, list: &mut List) {
        self.locals.values().for_each(|own| list.add(&own.name().text, own.kind(false)));
        self.names_of_module(self.module, false, list);
        if let Some(unit) = self.world.units.get(self.module) {
            self.world.sources[self.module].parts.iter().for_each(|part| list.add(&part.name, SuggestionKind::Property));
            if let Some((library, class)) = unit.host {
                self.members_of_class(library, class, list);
            }
        }
        self.names_of_project(list);
        list.add(&self.world.name, SuggestionKind::Module);
        for library in &self.world.libraries {
            names_of_library(library, list);
            list.add(&library.name, SuggestionKind::Library);
        }
    }

    fn types(&self, qualifier: Option<&str>, makes_objects: bool, list: &mut List) {
        let world = self.world;
        let module = qualifier.and_then(|name| world.sources.iter().position(|own| fold(&own.name) == fold(name)));
        let library = qualifier.and_then(|name| world.libraries.iter().position(|own| fold(&own.name) == fold(name)));
        let is_project = qualifier.is_none_or(|name| fold(name) == fold(&world.name));
        if qualifier.is_none() && !makes_objects {
            let basic = BASIC.iter().filter(|of| **of != BasicType::Any);
            basic.for_each(|of| list.add(&of.name().into(), SuggestionKind::Keyword));
        }
        for (at, source) in world.sources.iter().enumerate() {
            if is_project && source.is_class() && !source.name.is_empty() {
                list.add(&source.name, SuggestionKind::Class);
            }
            if makes_objects || !(is_project || module == Some(at)) {
                continue;
            }
            let tree = if at == self.module { self.tree } else { &source.module };
            for own in tree.items.iter().flat_map(Declaration::all_of) {
                let is_type = matches!(own, Declaration::Type(_) | Declaration::Enumeration(_));
                if is_type && (at == self.module || own.is_public()) {
                    list.add(&own.name().text, own.kind(false));
                }
            }
        }
        for (at, own) in world.libraries.iter().enumerate() {
            if !(qualifier.is_none() || library == Some(at)) || module.is_some() {
                continue;
            }
            let classes = own.classes.iter().filter(|class| !class.is_module && (!makes_objects || class.create.is_some()));
            classes.filter(|class| !class.name.starts_with('_')).for_each(|class| list.add(&class.name, SuggestionKind::Class));
            if !makes_objects {
                own.enumerations.iter().for_each(|own| list.add(&own.name, SuggestionKind::Enumeration));
            }
            if qualifier.is_none() {
                list.add(&own.name, SuggestionKind::Library);
            }
        }
    }

    /// The values that a type has names for.
    fn expect(&self, kind: &Kind<'a>, list: &mut List) -> bool {
        match kind {
            Kind::Enumeration(own) => own.members.iter().for_each(|(name, _)| list.expect(&name.text, SuggestionKind::Constant)),
            Kind::Numbers(library, at) => {
                let members = &self.world.libraries[*library].enumerations[*at].members;
                members.iter().for_each(|(name, _)| list.expect(name, SuggestionKind::Constant));
            }
            Kind::Basic(Type::Boolean) => {
                ["False", "True"].iter().for_each(|name| list.expect(&(*name).into(), SuggestionKind::Keyword));
            }
            _ => return false,
        }
        true
    }

    /// The type of the value that is written at a piece of a line: what is assigned to, or the
    /// parameter of a call.
    fn expected(&self, line: &Line<'_>, word: usize, place: u32) -> Option<Kind<'a>> {
        let last = line.tokens[..word].last()?;
        if last.is(S::Equal) {
            let start = line.expression_before(word - 1)?;
            // `Set`, `Let`, `Const` and `If` can be before it.
            let thing = self.meaning_of(line.text_of(start, word - 1))?;
            return Some(self.kind_of(&thing));
        }
        let is_argument =
            last.is(S::Open) || last.is(S::Comma) || last.is(S::Assign) || line.tokens.get(word).is_none_or(|own| own.is_apart);
        if !is_argument {
            return None;
        }
        self.parameter_at(line, place)
    }
}

fn names_of_library(library: &Library, list: &mut List) {
    for class in &library.classes {
        if class.is_global {
            for member in class.members.iter().filter(|member| !member.is_hidden) {
                let kind = if member.kind == CallKind::Method { SuggestionKind::Method } else { SuggestionKind::Property };
                list.add(&member.name, kind);
            }
        }
        if class.is_module {
            list.add(&class.name, SuggestionKind::Module);
        }
    }
    for own in &library.enumerations {
        list.add(&own.name, SuggestionKind::Enumeration);
        own.members.iter().for_each(|(name, _)| list.add(name, SuggestionKind::Constant));
    }
    library.constants.iter().for_each(|(name, _)| list.add(name, SuggestionKind::Constant));
}

impl Compilation {
    /// The names that can come at a place of a module. The text may be newer than the compiled one.
    pub fn complete(&self, module: usize, text: &str, place: u32) -> Completion {
        let nothing = Completion { word: Span { start: place, end: place }, ..Completion::default() };
        if !self.has_module(module) || place as usize > text.len() || !text.is_char_boundary(place as usize) {
            return nothing;
        }
        let line = Line::around(text, place);
        if line.is_hidden(place) {
            return nothing;
        }
        let written = line.word_at(place).filter(|at| line.tokens[*at].span.start + line.start < place);
        let word = written.unwrap_or_else(|| line.before(place));
        let span = written.map_or(nothing.word, |at| Span { start: line.tokens[at].span.start + line.start, end: place });
        let tree = parse(text, &ParseOptions::default());
        let view = View::new(&self.world, module, text, &tree, place);
        let mut list = List(Vec::new(), FxHashSet::default());
        let keyword = |back: usize| word.checked_sub(back).and_then(|at| line.tokens[at].keyword());

        if let Some(start) = type_before(&line, word) {
            let names = line.text_of(start, word.saturating_sub(1).max(start));
            let qualifier = (start < word).then(|| names.rsplit('.').next().unwrap_or_default().trim());
            view.types(qualifier, line.tokens[start - 1].keyword() == Some(Keyword::New), &mut list);
            return list.finish(span, true);
        }
        let last = word.checked_sub(1).map(|at| line.tokens[at]);
        if last.is_some_and(|last| last.is(S::Dot)) {
            let at = word - 1;
            let has_object = at > 0 && !line.tokens[at].is_apart;
            let thing = match has_object.then(|| line.expression_before(at)).flatten() {
                Some(start) => view.meaning_of(line.text_of(start, at)),
                None => view.with_object().map(Thing::Value),
            };
            if let Some(thing) = thing {
                view.names_behind(&thing, &mut list);
            }
            return list.finish(span, true);
        }
        if last.is_some_and(|last| last.is(S::Bang)) {
            return nothing;
        }
        if let Some(Keyword::GoTo | Keyword::GoSub | Keyword::Resume) = keyword(1) {
            if let Some(procedure) = view.procedure {
                walk::statements(&procedure.body, &mut |statement| {
                    if let StatementKind::Label(Target::Label(name)) = &statement.kind {
                        list.add(&name.text, SuggestionKind::Label);
                    }
                });
            }
            match keyword(1) {
                Some(Keyword::Resume) => list.words(&["Next"]),
                Some(Keyword::GoTo) => list.words(&["0"]),
                _ => {}
            }
            return list.finish(span, true);
        }
        // The name of something new.
        let declares = [
            Keyword::Dim,
            Keyword::Const,
            Keyword::Sub,
            Keyword::Function,
            Keyword::Type,
            Keyword::Enum,
            Keyword::Event,
            Keyword::Static,
            Keyword::WithEvents,
            Keyword::Declare,
        ];
        let is_list = line.tokens.first().and_then(|first| first.keyword()).is_some_and(|first| declares[..2].contains(&first));
        if keyword(1).is_some_and(|last| declares.contains(&last)) || is_list && last.is_some_and(|last| last.is(S::Comma)) {
            return nothing;
        }
        let begins = last.is_none_or(|last| last.is(S::Colon) || matches!(last.keyword(), Some(Keyword::Then | Keyword::Else)));
        if view.procedure.is_none() {
            list.words(&DECLARATIONS);
            return list.finish(span, false);
        }
        view.names(&mut list);
        list.words(if begins { &STATEMENTS } else { &VALUES });
        let mut shows_itself = false;
        if !begins {
            list.words(&["To", "Step", "Then", "As", "ByVal"]);
            for name in view.arguments_at(&line, place) {
                list.add(&name, SuggestionKind::Argument);
            }
            if let Some(kind) = view.expected(&line, word, place) {
                shows_itself = view.expect(&kind, &mut list);
            }
        }
        list.finish(span, shows_itself)
    }

    /// The names of the procedures of a module, each once: what the list over the code has.
    pub fn procedures_of(&self, module: usize) -> Vec<(Rc<str>, ProcedureKind, Span)> {
        let Some(source) = self.world.sources.get(module) else { return Vec::new() };
        source.module.procedures().map(|own| (own.name.text.clone(), own.kind, own.span)).collect()
    }
}
