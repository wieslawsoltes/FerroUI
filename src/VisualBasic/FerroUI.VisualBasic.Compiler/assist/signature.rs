//! The parameters of the call around a place.

use super::meaning::{text_of_usual, Declaration, Kind, Thing, View};
use super::Line;
use crate::Compilation;
use ferroui_visualbasic_runtime::{CallKind, Symbol, TypeInfo};
use ferroui_visualbasic_syntax::{
    is_same_name, parse, Keyword, Parameter, ParseOptions, ProcedureKind, Symbol as S, TokenKind, TypeName,
};
use std::ops::Range;
use std::rc::Rc;

/// The parameters of a call, and which of them is written.
#[derive(Clone, Debug, PartialEq)]
pub struct SignatureHelp {
    /// `Mid(String, Start As Long, [Length])`
    pub text: String,
    /// The places of the parameters in the text.
    pub parameters: Vec<Range<usize>>,
    /// The parameter at the place.
    pub active: Option<usize>,
    /// Where the name of the procedure begins in the source.
    pub start: u32,
}

/// Something that can be called.
pub(super) struct Callable<'a> {
    pub text: String,
    pub parameters: Vec<(Rc<str>, Range<usize>, Kind<'a>)>,
    has_list: bool,
}

impl<'a> Callable<'a> {
    fn new(name: &str, parameters: Vec<(Rc<str>, String, Kind<'a>)>, result: Option<String>, has_list: bool) -> Self {
        let mut text = name.to_owned();
        let mut places = Vec::with_capacity(parameters.len());
        if !parameters.is_empty() || result.is_some() {
            text.push('(');
        }
        for (at, (name, own, kind)) in parameters.into_iter().enumerate() {
            if at > 0 {
                text.push_str(", ");
            }
            let start = text.len();
            text.push_str(&own);
            places.push((name, start..text.len(), kind));
        }
        if text.len() > name.len() {
            text.push(')');
        }
        if let Some(result) = result {
            text.push_str(" As ");
            text.push_str(&result);
        }
        Self { text, parameters: places, has_list }
    }

    /// The parameter that an argument is for.
    fn parameter(&self, argument: usize, name: Option<&str>) -> Option<usize> {
        if let Some(name) = name {
            return self.parameters.iter().position(|(own, ..)| is_same_name(own, name));
        }
        let last = self.parameters.len().checked_sub(1)?;
        (argument <= last || self.has_list).then(|| argument.min(last))
    }
}

/// A call that is not complete: what is called, and the argument at the place.
struct Open {
    /// The pieces with the procedure.
    of: Range<usize>,
    argument: usize,
    /// The piece that the argument begins with.
    start: usize,
}

/// The call around a place of a line.
fn call_around(line: &Line<'_>, place: u32) -> Option<Open> {
    let end = line.before(place);
    // The open parentheses, with the arguments and the start of the last one.
    let mut open: Vec<(usize, usize, usize)> = Vec::new();
    let mut statement = 0;
    let mut commas = (0, 0);
    for (at, token) in line.tokens[..end].iter().enumerate() {
        match token.kind {
            TokenKind::Symbol(S::Open) => open.push((at, 0, at + 1)),
            TokenKind::Symbol(S::Close) => {
                open.pop();
            }
            TokenKind::Symbol(S::Comma) => match open.last_mut() {
                Some((_, argument, start)) => (*argument, *start) = (*argument + 1, at + 1),
                None => commas = (commas.0 + 1, at + 1),
            },
            TokenKind::Symbol(S::Colon) | TokenKind::Word(Some(Keyword::Then | Keyword::Else | Keyword::Call))
                if open.is_empty() =>
            {
                statement = at + 1;
                commas = (0, 0);
            }
            _ => {}
        }
    }
    for (at, argument, start) in open.iter().rev() {
        if let Some(first) = line.expression_before(*at).filter(|first| first < at) {
            // `If (a` is no call.
            let is_word = matches!(line.tokens[at - 1].kind, TokenKind::Word(Some(word)) if !word.is_value() && !word.is_name());
            if !is_word {
                return Some(Open { of: first..*at, argument: *argument, start: *start });
            }
        }
    }
    if !open.is_empty() {
        return None;
    }
    // `MsgBox "text", vbYesNo`: the name goes to the first piece that is apart.
    let mut name = statement;
    let mut depth = 0;
    while name < end {
        let token = &line.tokens[name];
        let goes_on = depth > 0 || name == statement || !token.is_apart && !token.is(S::Equal) && !token.is(S::Comma);
        if !goes_on {
            break;
        }
        depth += i32::from(token.is(S::Open)) - i32::from(token.is(S::Close));
        name += 1;
    }
    let is_apart = name < end || line.start + line.tokens.get(name.checked_sub(1)?)?.span.end < place;
    let is_word = matches!(line.tokens[statement].kind, TokenKind::Word(Some(word)) if !word.is_value() && !word.is_name());
    let is_change = line.tokens.get(name).is_some_and(|token| token.is(S::Equal) || token.is(S::Colon));
    if name == statement || !is_apart || is_word && !line.tokens[statement].is(S::Dot) || is_change {
        return None;
    }
    Some(Open { of: statement..name, argument: commas.0, start: commas.1.max(name) })
}

impl<'a> View<'a> {
    fn text_of_type(&self, of: Option<&TypeName>) -> Option<String> {
        let of = of?;
        let name = self.name_of(&self.kind_named(of));
        Some(if of.is_array { format!("{name}()") } else { name })
    }

    fn parameters(&self, module: usize, list: &'a [Parameter]) -> Vec<(Rc<str>, String, Kind<'a>)> {
        let describe = |own: &'a Parameter| {
            let way = match (own.is_list, own.is_by_value) {
                (true, _) => "ParamArray ",
                (_, true) => "ByVal ",
                _ => "",
            };
            let sides = if own.is_array || own.is_list { "()" } else { "" };
            let of = self.text_of_type(own.of.as_ref()).map(|of| format!(" As {of}")).unwrap_or_default();
            let usual = own.usual.as_ref().map(|usual| format!(" = {}", text_of_usual(usual))).unwrap_or_default();
            let text = format!("{way}{}{sides}{of}{usual}", own.name.text);
            let text = if own.is_optional { format!("[{text}]") } else { text };
            (own.name.text.clone(), text, self.kind_of_declaration(module, &Declaration::Parameter(own)))
        };
        list.iter().map(describe).collect()
    }

    /// The parameters and the result of something that can be called.
    pub(super) fn signature_of(&self, thing: &Thing<'a>) -> Option<Callable<'a>> {
        let (library, class, member) = match thing {
            Thing::Local(own) => return self.signature_of_declaration(self.module, own),
            Thing::Declared(module, own) => return self.signature_of_declaration(*module, own),
            Thing::Member(library, class, member) | Thing::Symbol(library, Symbol::Global(class, member)) => {
                (*library, *class, *member)
            }
            _ => return None,
        };
        let member = &self.world.libraries[library].classes[class].members[member];
        let signature = member.signature();
        let mut list = &signature.parameters[..];
        let mut result = signature.result.as_ref().map(|own| own.of.name());
        if let (CallKind::Let | CallKind::Set, Some((last, others))) = (member.kind, list.split_last()) {
            (list, result) = (others, Some(last.of.name()));
        }
        let parameters = list.iter().map(|own| {
            let of = match &own.of {
                TypeInfo::Basic(ferroui_visualbasic_runtime::Type::Variant) => String::new(),
                of => format!(" As {}", of.name().rsplit('.').next().unwrap_or_default()),
            };
            let text = format!("{}{}{of}", if own.is_list { "ParamArray " } else { "" }, own.name);
            let text = if own.is_optional && !own.is_list { format!("[{text}]") } else { text };
            (own.name.clone(), text, self.kind_of_info(library, &own.of))
        });
        let has_list = list.last().is_some_and(|last| last.is_list);
        Some(Callable::new(&member.name, parameters.collect(), result, has_list))
    }

    fn signature_of_declaration(&self, module: usize, own: &Declaration<'a>) -> Option<Callable<'a>> {
        let (list, result): (&'a [Parameter], _) = match own {
            Declaration::Procedure(own) => match own.kind {
                ProcedureKind::PropertyLet | ProcedureKind::PropertySet => {
                    let (last, others) = own.parameters.split_last()?;
                    (others, Some(self.text_of_type(last.of.as_ref()).unwrap_or_else(|| "Variant".to_owned())))
                }
                kind => (
                    &own.parameters,
                    kind.has_result().then(|| self.name_of(&self.kind_of_declaration(module, &Declaration::Procedure(own)))),
                ),
            },
            Declaration::Declare(own) => (
                &own.parameters,
                own.is_function.then(|| self.name_of(&self.kind_of_declaration(module, &Declaration::Declare(own)))),
            ),
            Declaration::Event(own) => (&own.parameters, None),
            _ => return None,
        };
        let has_list = list.last().is_some_and(|last| last.is_list);
        Some(Callable::new(&own.name().text, self.parameters(module, list), result, has_list))
    }

    fn call_at(&self, line: &Line<'_>, place: u32) -> Option<(Callable<'a>, Open, Option<usize>)> {
        let open = call_around(line, place)?;
        let thing = self.meaning_of(line.text_of(open.of.start, open.of.end))?;
        let callable = match self.signature_of(&thing) {
            Some(own) if !own.parameters.is_empty() => own,
            // `Cells(1, 2)` and `list(1)`: the arguments are for the member that stands for the object.
            _ => self.signature_of(&self.usual_member(&self.kind_of(&thing))?)?,
        };
        if callable.parameters.is_empty() {
            return None;
        }
        let name = match line.tokens.get(open.start + 1) {
            Some(token) if token.is(S::Assign) && line.start + token.span.end <= place => Some(line.of(open.start)),
            _ => None,
        };
        let active = callable.parameter(open.argument, name);
        Some((callable, open, active))
    }

    /// The member that stands for an object.
    fn usual_member(&self, kind: &Kind<'a>) -> Option<Thing<'a>> {
        let name = match kind {
            Kind::Class(library, class) => self.world.libraries[*library].classes[*class].default_name()?.to_owned(),
            Kind::Module(at) => self.world.units.get(*at)?.default.as_deref()?.to_owned(),
            _ => return None,
        };
        self.member_of_kind(kind, &ferroui_visualbasic_syntax::fold(&name))
    }

    /// The type of the parameter at a place.
    pub(super) fn parameter_at(&self, line: &Line<'_>, place: u32) -> Option<Kind<'a>> {
        let (callable, _, active) = self.call_at(line, place)?;
        callable.parameters.into_iter().nth(active?).map(|(_, _, kind)| kind)
    }

    /// The names of the parameters that an argument can name.
    pub(super) fn arguments_at(&self, line: &Line<'_>, place: u32) -> Vec<Rc<str>> {
        let found = self.call_at(line, place).filter(|(callable, ..)| !callable.has_list);
        found.map(|(callable, ..)| callable.parameters.into_iter().map(|(name, ..)| name).collect()).unwrap_or_default()
    }
}

impl Compilation {
    /// The parameters of the call around a place, as an editor shows them while it is written.
    pub fn signature(&self, module: usize, text: &str, place: u32) -> Option<SignatureHelp> {
        if !self.has_module(module) || place as usize > text.len() || !text.is_char_boundary(place as usize) {
            return None;
        }
        let line = Line::around(text, place);
        let tree = parse(text, &ParseOptions::default());
        let view = View::new(&self.world, module, text, &tree, place);
        view.procedure?;
        let (callable, open, active) = view.call_at(&line, place)?;
        let start = line.start + line.tokens[open.of.start].span.start;
        let parameters = callable.parameters.into_iter().map(|(_, place, _)| place).collect();
        Some(SignatureHelp { text: callable.text, parameters, active, start })
    }
}
