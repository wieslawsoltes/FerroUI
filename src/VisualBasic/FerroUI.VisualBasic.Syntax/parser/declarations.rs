//! What a module declares.

use super::{Parsed, Parser};
use crate::{
    Access, Attribute, BasicType, Bounds, Constant, Constants, Declare, DefaultTypes, Enumeration, Event, Expression,
    ExpressionKind, Item, Keyword as K, Literal, Module, Parameter, Procedure, ProcedureKind, Span, Symbol as S, TokenKind,
    TypeDeclaration, UnaryOperator, Variable, Variables,
};

impl Parser<'_> {
    pub fn module(&mut self) -> Module {
        let mut module = Module::default();
        loop {
            while self.token().is_some_and(|token| token.kind == TokenKind::Line || token.is(S::Colon)) {
                self.at += 1;
            }
            if self.token().is_none() {
                return module;
            }
            let start = self.at;
            let parsed = self.item(&mut module).and_then(|()| self.expect_end());
            if parsed.is_err() {
                self.skip_line();
            }
            // Nothing stops here.
            self.at = self.at.max(start + 1);
        }
    }

    fn item(&mut self, module: &mut Module) -> Parsed<()> {
        let start = self.here();
        match self.keyword() {
            Some(K::Attribute) => {
                let attribute = self.attribute()?;
                module.attributes.push(attribute);
                return Ok(());
            }
            Some(K::Option) => return self.option(module),
            Some(K::Implements) => {
                self.at += 1;
                let of = self.type_name()?;
                module.items.push(Item::Implements(of));
                return Ok(());
            }
            Some(word) => {
                if let Some(of) = default_type(word) {
                    self.at += 1;
                    let item = self.default_types(of, start)?;
                    module.items.push(item);
                    return Ok(());
                }
            }
            None => {}
        }
        let access = match self.keyword() {
            Some(K::Public | K::Global) => Access::Public,
            Some(K::Private) => Access::Private,
            Some(K::Friend) => Access::Friend,
            _ => Access::Unstated,
        };
        self.at += usize::from(access != Access::Unstated);
        let is_static = self.take_word(K::Static);
        let item = match self.keyword() {
            Some(K::Sub | K::Function) => self.procedure(access, is_static, start)?,
            Some(K::Property) if self.behind(1).and_then(|token| token.keyword()).is_some() => {
                self.procedure(access, is_static, start)?
            }
            Some(K::Const) => Item::Constants(self.constants(access, start)?),
            Some(K::Type) => self.type_declaration(access, start)?,
            Some(K::Enum) => self.enumeration(access, start)?,
            Some(K::Declare) => self.declare(access, start)?,
            Some(K::Event) => {
                self.at += 1;
                let name = self.name()?;
                let parameters = self.parameters()?;
                Item::Event(Event { access, name, parameters, span: start.to(self.before()) })
            }
            Some(K::Dim) if access == Access::Unstated => {
                self.at += 1;
                Item::Variables(self.variables(access, false, start)?)
            }
            _ if access != Access::Unstated => Item::Variables(self.variables(access, false, start)?),
            _ => return self.fail("Invalid outside procedure"),
        };
        module.items.push(item);
        Ok(())
    }

    /// `Attribute name = value, …`
    pub(super) fn attribute(&mut self) -> Parsed<Attribute> {
        self.at += 1;
        let first = self.member_name()?;
        let (mut of, mut name) = (None, first.text);
        while self.take_if(S::Dot) {
            let next = self.member_name()?.text;
            // `Macro1.VB_ProcData.VB_Invoke_Func`: only the first one is the member.
            (of, name) = match of {
                None => (Some(name), next),
                of => (of, format!("{name}.{next}").into()),
            };
        }
        self.expect(S::Equal, "=")?;
        let mut values = Vec::new();
        loop {
            match self.expression()?.kind {
                ExpressionKind::Literal(value) => values.push(value),
                ExpressionKind::Unary(UnaryOperator::Negate, inner) => match inner.kind {
                    ExpressionKind::Literal(Literal::Integer(value)) => values.push(Literal::Integer(value.wrapping_neg())),
                    ExpressionKind::Literal(Literal::Long(value)) => values.push(Literal::Long(value.wrapping_neg())),
                    _ => return self.fail("Expected: constant"),
                },
                _ => return self.fail("Expected: constant"),
            }
            if !self.take_if(S::Comma) {
                return Ok(Attribute { of, name, values });
            }
        }
    }

    fn option(&mut self, module: &mut Module) -> Parsed<()> {
        self.at += 1;
        match self.keyword() {
            Some(K::Explicit) => {
                self.at += 1;
                module.options.is_explicit = true;
            }
            Some(K::Base) => {
                self.at += 1;
                match self.expression()?.kind {
                    ExpressionKind::Literal(Literal::Integer(base @ (0 | 1))) => module.options.base = base as u8,
                    _ => return self.fail("Expected: 0 or 1"),
                }
            }
            Some(K::Compare) => {
                self.at += 1;
                match self.keyword() {
                    Some(K::Text | K::Database) => module.options.compares_text = true,
                    Some(K::Binary) => module.options.compares_text = false,
                    _ => return self.fail("Expected: Text or Binary"),
                }
                self.at += 1;
            }
            Some(K::Private) => {
                self.at += 1;
                self.expect_word(K::Module)?;
                module.options.is_private = true;
            }
            _ => return self.fail("Expected: Base or Compare or Explicit or Private"),
        }
        Ok(())
    }

    fn default_types(&mut self, of: BasicType, start: Span) -> Parsed<Item> {
        let mut letters = Vec::new();
        loop {
            let first = self.name()?.text.chars().next().unwrap_or('a').to_ascii_lowercase();
            let last =
                if self.take_if(S::Minus) { self.name()?.text.chars().next().unwrap_or('z').to_ascii_lowercase() } else { first };
            letters.push((first, last));
            if !self.take_if(S::Comma) {
                return Ok(Item::DefaultTypes(DefaultTypes { of, letters, span: start.to(self.before()) }));
            }
        }
    }

    /// The variables behind `Dim` and the other words.
    pub(super) fn variables(&mut self, access: Access, is_static: bool, start: Span) -> Parsed<Variables> {
        let mut list = Vec::new();
        loop {
            list.push(self.variable()?);
            if !self.take_if(S::Comma) {
                return Ok(Variables { access, is_static, list, span: start.to(self.before()) });
            }
        }
    }

    fn variable(&mut self) -> Parsed<Variable> {
        let start = self.here();
        let has_events = self.take_word(K::WithEvents);
        let name = self.name()?;
        let bounds = if self.is(S::Open) { Some(self.bounds()?) } else { None };
        let of = self.as_type()?;
        Ok(Variable { name, bounds, of, has_events, span: start.to(self.before()) })
    }

    /// `(1 To 5, 3)`
    pub(super) fn bounds(&mut self) -> Parsed<Vec<Bounds>> {
        self.expect(S::Open, "(")?;
        let mut bounds = Vec::new();
        if self.take_if(S::Close) {
            return Ok(bounds);
        }
        loop {
            bounds.push(self.bound()?);
            if !self.take_if(S::Comma) {
                break;
            }
        }
        if bounds.len() > 60 {
            return self.fail("Too many dimensions");
        }
        self.expect(S::Close, ")")?;
        Ok(bounds)
    }

    pub(super) fn bound(&mut self) -> Parsed<Bounds> {
        let first = self.expression()?;
        Ok(if self.take_word(K::To) {
            Bounds { lowest: Some(first), highest: self.expression()? }
        } else {
            Bounds { lowest: None, highest: first }
        })
    }

    pub(super) fn constants(&mut self, access: Access, start: Span) -> Parsed<Constants> {
        self.at += 1;
        let mut list = Vec::new();
        loop {
            let name = self.name()?;
            let of = self.as_type()?;
            self.expect(S::Equal, "=")?;
            list.push(Constant { name, of, value: self.expression()? });
            if !self.take_if(S::Comma) {
                return Ok(Constants { access, list, span: start.to(self.before()) });
            }
        }
    }

    /// The lines of a type or of an enumeration up to its end.
    fn members(&mut self, word: K, mut member: impl FnMut(&mut Self) -> Parsed<()>) -> Parsed<()> {
        self.expect_end()?;
        loop {
            while self.token().is_some_and(|token| token.kind == TokenKind::Line || token.is(S::Colon)) {
                self.at += 1;
            }
            if self.is_word(K::End) && self.behind(1).and_then(|token| token.keyword()) == Some(word) {
                self.at += 2;
                return Ok(());
            }
            let is_over = matches!(
                self.keyword(),
                Some(K::End | K::Public | K::Private | K::Sub | K::Function | K::Declare | K::Type | K::Enum | K::Dim)
            );
            if self.token().is_none() || is_over {
                return self.fail(format!("Expected: End {}", word.text()));
            }
            if member(self).and_then(|()| self.expect_end()).is_err() {
                self.skip_line();
            }
        }
    }

    fn type_declaration(&mut self, access: Access, start: Span) -> Parsed<Item> {
        self.at += 1;
        let name = self.name()?;
        let mut members = Vec::new();
        self.members(K::Type, |parser| {
            let start = parser.here();
            let name = parser.member_name()?;
            let bounds = if parser.is(S::Open) { Some(parser.bounds()?) } else { None };
            let of = parser.as_type()?;
            if of.is_none() && name.sign.is_none() {
                return parser.fail("Expected: As");
            }
            members.push(Variable { name, bounds, of, has_events: false, span: start.to(parser.before()) });
            Ok(())
        })?;
        Ok(Item::Type(TypeDeclaration { access, name, members, span: start.to(self.before()) }))
    }

    fn enumeration(&mut self, access: Access, start: Span) -> Parsed<Item> {
        self.at += 1;
        let name = self.name()?;
        let mut members = Vec::new();
        self.members(K::Enum, |parser| {
            let name = parser.name()?;
            let value: Option<Expression> = if parser.take_if(S::Equal) { Some(parser.expression()?) } else { None };
            members.push((name, value));
            Ok(())
        })?;
        Ok(Item::Enumeration(Enumeration { access, name, members, span: start.to(self.before()) }))
    }

    fn declare(&mut self, access: Access, start: Span) -> Parsed<Item> {
        self.at += 1;
        self.take_word(K::PtrSafe);
        let is_function = self.is_word(K::Function);
        if !is_function && !self.is_word(K::Sub) {
            return self.fail("Expected: Sub or Function");
        }
        self.at += 1;
        let name = self.name()?;
        self.take_word(K::CDecl);
        self.expect_word(K::Lib)?;
        let library = self.string()?;
        let alias = if self.take_word(K::Alias) { Some(self.string()?) } else { None };
        let parameters = self.parameters()?;
        let result = self.as_type()?;
        let span = start.to(self.before());
        Ok(Item::Declare(Box::new(Declare { access, is_function, name, library, alias, parameters, result, span })))
    }

    fn parameters(&mut self) -> Parsed<Vec<Parameter>> {
        let mut parameters = Vec::new();
        if !self.take_if(S::Open) || self.take_if(S::Close) {
            return Ok(parameters);
        }
        loop {
            let start = self.here();
            let (mut is_optional, mut is_list, mut is_by_value) = (false, false, false);
            loop {
                match self.keyword() {
                    Some(K::Optional) => is_optional = true,
                    Some(K::ParamArray) => is_list = true,
                    Some(K::ByVal) => is_by_value = true,
                    Some(K::ByRef) => {}
                    _ => break,
                }
                self.at += 1;
            }
            let name = self.name()?;
            let is_array = self.take_if(S::Open);
            if is_array {
                self.expect(S::Close, ")")?;
            }
            let of = self.as_type()?;
            let usual = if is_optional && self.take_if(S::Equal) { Some(self.expression()?) } else { None };
            let span = start.to(self.before());
            parameters.push(Parameter { name, is_by_value, is_optional, is_list, is_array, of, usual, span });
            if !self.take_if(S::Comma) {
                break;
            }
        }
        self.expect(S::Close, ")")?;
        Ok(parameters)
    }

    fn procedure(&mut self, access: Access, is_static: bool, start: Span) -> Parsed<Item> {
        let word = self.keyword();
        self.at += 1;
        let kind = match (word, self.keyword()) {
            (Some(K::Sub), _) => ProcedureKind::Sub,
            (Some(K::Function), _) => ProcedureKind::Function,
            (_, Some(K::Get)) => ProcedureKind::PropertyGet,
            (_, Some(K::Let)) => ProcedureKind::PropertyLet,
            (_, Some(K::Set)) => ProcedureKind::PropertySet,
            _ => return self.fail("Expected: Get or Let or Set"),
        };
        self.at += usize::from(word == Some(K::Property));
        let closing = word.unwrap_or(K::Sub);
        let errors = self.errors.len();
        // The body is read also where the first line has a mistake.
        let header = self.name().and_then(|name| {
            let parameters = self.parameters()?;
            let result = self.as_type()?;
            self.expect_end()?;
            Ok((name, parameters, result))
        });
        if header.is_err() {
            self.skip_line();
        }
        let header_span = start.to(self.before());
        let mut attributes = Vec::new();
        let is_closing =
            |parser: &Self| parser.is_word(K::End) && parser.behind(1).and_then(|token| token.keyword()) == Some(closing);
        let body = self.procedure_body(is_closing, &mut attributes);
        let end = self.here();
        if is_closing(self) {
            self.at += 2;
        } else {
            // The next procedure can still be read.
            let _ = self.fail::<()>(format!("Expected: End {}", closing.text()));
            let begins_line = self.at > 0 && self.tokens[self.at - 1].kind == TokenKind::Line;
            self.at -= usize::from(begins_line);
        }
        let end = end.to(self.before());
        let Ok((name, parameters, result)) = header else {
            debug_assert!(self.errors.len() > errors, "a mistake is in the list");
            return Err(super::Failed);
        };
        Ok(Item::Procedure(Box::new(Procedure {
            access,
            is_static,
            kind,
            name,
            parameters,
            result,
            attributes,
            body,
            span: start.to(end),
            header: header_span,
            end,
        })))
    }
}

fn default_type(word: K) -> Option<BasicType> {
    Some(match word {
        K::DefBool => BasicType::Boolean,
        K::DefByte => BasicType::Byte,
        K::DefCur => BasicType::Currency,
        K::DefDate => BasicType::Date,
        K::DefDbl => BasicType::Double,
        K::DefInt => BasicType::Integer,
        K::DefLng => BasicType::Long,
        K::DefLngLng => BasicType::LongLong,
        K::DefLngPtr => BasicType::LongPtr,
        K::DefObj => BasicType::Object,
        K::DefSng => BasicType::Single,
        K::DefStr => BasicType::String,
        K::DefVar => BasicType::Variant,
        _ => return None,
    })
}
