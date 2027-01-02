//! Statements.

use super::expressions::comparison;
use super::{Failed, Parsed, Parser};
use crate::{
    Access, Argument, Attribute, Block, Branch, Case, CaseTest, Do, Expression, ExpressionKind as E, FileMode, For, ForEach, If,
    Keyword as K, OnError, Open, PrintTarget, Printed, Resume, Select, Span, Statement, StatementKind as Kind, Symbol as S,
    Target, TokenKind,
};

/// A word that ends a block, with the one that should have begun it.
fn stray(word: K, behind: Option<K>) -> Option<&'static str> {
    Some(match (word, behind) {
        (K::End, Some(K::If)) | (K::EndIf, _) => "End If without block If",
        (K::End, Some(K::Select)) => "End Select without Select Case",
        (K::End, Some(K::With)) => "End With without With",
        (K::Else | K::ElseIf, _) => "Else without If",
        (K::Case, _) => "Case without Select Case",
        (K::Next, _) => "Next without For",
        (K::Loop, _) => "Loop without Do",
        (K::Wend, _) => "Wend without While",
        _ => return None,
    })
}

impl Parser<'_> {
    fn behind_word(&self) -> Option<K> {
        self.behind(1).and_then(|token| token.keyword())
    }

    /// Whether the next statement ends a block.
    fn is_closing(&self) -> bool {
        self.keyword().is_some_and(|word| {
            stray(word, self.behind_word()).is_some()
                || word == K::End && matches!(self.behind_word(), Some(K::Sub | K::Function | K::Property | K::Type | K::Enum))
        })
    }

    /// Whether a procedure begins here, so that the one before it lacks its end.
    fn is_procedure(&self) -> bool {
        let mut at = 0;
        loop {
            match self.behind(at).and_then(|token| token.keyword()) {
                Some(K::Public | K::Private | K::Friend | K::Static) => at += 1,
                Some(K::Sub | K::Function) => return true,
                Some(K::Property) => {
                    return matches!(self.behind(at + 1).and_then(|token| token.keyword()), Some(K::Get | K::Let | K::Set))
                }
                _ => return false,
            }
        }
    }

    pub(super) fn procedure_body(&mut self, is_over: impl Fn(&Self) -> bool, attributes: &mut Vec<Attribute>) -> Vec<Statement> {
        // Attributes come first.
        loop {
            while self.token().is_some_and(|token| token.kind == TokenKind::Line) {
                self.at += 1;
            }
            if !self.is_word(K::Attribute) || self.behind(1).is_none_or(|token| !matches!(token.kind, TokenKind::Word(_))) {
                break;
            }
            match self.attribute() {
                Ok(attribute) => attributes.push(attribute),
                Err(Failed) => self.skip_line(),
            }
        }
        self.outer_block(is_over)
    }

    /// The statements that are in no other one. What ends a block that did not begin is a mistake.
    pub(super) fn outer_block(&mut self, is_over: impl Fn(&Self) -> bool) -> Vec<Statement> {
        let mut statements = Vec::new();
        loop {
            self.block(&mut statements);
            self.goes_on_next = false;
            if self.token().is_none() || is_over(self) || self.is_procedure() {
                return statements;
            }
            let word = self.keyword().unwrap_or(K::End);
            let message = stray(word, self.behind_word()).unwrap_or("Expected: end of statement");
            let _ = self.fail::<()>(message);
            self.skip_line();
        }
    }

    /// Statements up to one that ends a block.
    fn block(&mut self, statements: &mut Vec<Statement>) {
        let mut begins_line = self.at == 0 || self.tokens[self.at - 1].kind == TokenKind::Line;
        loop {
            while let Some(token) = self.token() {
                match token.kind {
                    TokenKind::Line => begins_line = true,
                    TokenKind::Symbol(S::Colon) => {}
                    _ => break,
                }
                self.at += 1;
            }
            if self.token().is_none() || self.goes_on_next || self.is_closing() || self.is_procedure() {
                return;
            }
            if begins_line {
                self.label(statements);
                begins_line = false;
                if self.is_end() || self.is_closing() {
                    continue;
                }
            }
            self.statement_or_mistake(statements);
        }
    }

    fn body(&mut self) -> Vec<Statement> {
        let mut statements = Vec::new();
        let parsed = self.deeper(|parser| {
            parser.block(&mut statements);
            Ok(())
        });
        if parsed.is_err() {
            self.at = self.tokens.len();
        }
        statements
    }

    fn statement_or_mistake(&mut self, statements: &mut Vec<Statement>) {
        let start = self.here();
        let parsed = self.statement().and_then(|statement| {
            // `Next a, b` leaves `b` for the loop around this one.
            if !self.goes_on_next {
                self.expect_end()?;
            }
            Ok(statement)
        });
        match parsed {
            Ok(statement) => statements.push(statement),
            Err(Failed) => {
                self.skip_line();
                statements.push(Statement { span: start.to(self.before()), kind: Kind::Mistake });
            }
        }
    }

    /// A label or the number of a line, where one is there.
    fn label(&mut self, statements: &mut Vec<Statement>) {
        let Some(token) = self.token() else { return };
        let target = match token.kind {
            TokenKind::Number => {
                let Ok(number) = token.span.of(self.source).parse() else { return };
                self.at += 1;
                Target::Line(number, token.span)
            }
            TokenKind::Word(word) if word.is_none_or(K::is_name) => {
                if !self.behind(1).is_some_and(|next| next.is(S::Colon)) {
                    return;
                }
                self.at += 2;
                Target::Label(self.name_of(token))
            }
            _ => return,
        };
        statements.push(Statement { span: token.span, kind: Kind::Label(target) });
    }

    fn target(&mut self) -> Parsed<Target> {
        let Some(token) = self.token() else { return self.fail("Expected: label") };
        if token.kind == TokenKind::Number {
            if let Ok(number) = token.span.of(self.source).parse() {
                self.at += 1;
                return Ok(Target::Line(number, token.span));
            }
        }
        if !self.is_name() {
            return self.fail("Expected: line number or label");
        }
        self.name().map(Target::Label)
    }

    /// Makes a statement with the line from its start to here.
    fn made(&self, start: Span, kind: Kind) -> Parsed<Statement> {
        Ok(Statement { span: start.to(self.before()), kind })
    }

    pub(super) fn statement(&mut self) -> Parsed<Statement> {
        let start = self.here();
        let Some(token) = self.token() else { return self.fail("Expected: statement") };
        if token.is(S::Question) {
            self.at += 1;
            let list = self.printed()?;
            return self.made(start, Kind::Print { to: PrintTarget::Debug, list });
        }
        let Some(word) = token.keyword() else { return self.simple(start) };
        let next = self.behind(1);
        let is_before = |symbol: S| next.is_some_and(|next| next.is(symbol));
        // These words are names as well.
        let is_used = is_before(S::Equal) || is_before(S::Dot) || is_before(S::Bang);
        let is_alone = next.is_none_or(|next| next.kind == TokenKind::Line || next.is(S::Colon));
        let kind = match word {
            K::Dim => {
                self.at += 1;
                Kind::Variables(self.variables(Access::Unstated, false, start)?)
            }
            K::Static => {
                self.at += 1;
                Kind::Variables(self.variables(Access::Unstated, true, start)?)
            }
            K::Const => Kind::Constants(self.constants(Access::Unstated, start)?),
            K::Let => {
                self.at += 1;
                let target = self.postfix(false)?;
                self.expect(S::Equal, "=")?;
                self.assignment(target)?
            }
            K::Set => {
                self.at += 1;
                let target = self.postfix(false)?;
                self.expect(S::Equal, "=")?;
                Kind::Set { target, value: self.expression()? }
            }
            K::LSet | K::RSet => {
                self.at += 1;
                let target = self.postfix(false)?;
                self.expect(S::Equal, "=")?;
                Kind::Align { target, value: self.expression()?, is_right: word == K::RSet }
            }
            K::Call => {
                self.at += 1;
                Kind::Call(self.postfix(false)?)
            }
            K::ReDim => self.re_dim()?,
            K::Erase => {
                self.at += 1;
                Kind::Erase(self.list(|parser| parser.postfix(false))?)
            }
            K::If => return self.condition(start),
            K::Select => return self.select(start),
            K::For => return self.for_loop(start),
            K::Do => return self.do_loop(start),
            K::While => return self.while_loop(start),
            K::With => return self.with(start),
            K::GoTo => {
                self.at += 1;
                Kind::GoTo(self.target()?)
            }
            K::GoSub => {
                self.at += 1;
                Kind::GoSub(self.target()?)
            }
            K::Return => {
                self.at += 1;
                Kind::Return
            }
            K::On => self.on()?,
            K::Resume => {
                self.at += 1;
                Kind::Resume(if self.is_end() {
                    Resume::Again
                } else if self.take_word(K::Next) {
                    Resume::Next
                } else {
                    match self.target()? {
                        Target::Line(0, _) => Resume::Again,
                        target => Resume::At(target),
                    }
                })
            }
            K::Exit => {
                self.at += 1;
                let block = match self.keyword() {
                    Some(K::Do) => Block::Do,
                    Some(K::For) => Block::For,
                    Some(K::Sub) => Block::Sub,
                    Some(K::Function) => Block::Function,
                    Some(K::Property) => Block::Property,
                    _ => return self.fail("Expected: Do or For or Function or Property or Sub"),
                };
                self.at += 1;
                Kind::Exit(block)
            }
            K::End => {
                self.at += 1;
                Kind::End
            }
            K::Stop => {
                self.at += 1;
                Kind::Stop
            }
            K::Error if !is_used => {
                self.at += 1;
                Kind::Error(self.expression()?)
            }
            K::RaiseEvent => {
                self.at += 1;
                let name = self.name()?;
                let arguments = if self.take_if(S::Open) {
                    let arguments = self.arguments(true)?;
                    self.expect(S::Close, ")")?;
                    arguments
                } else {
                    Vec::new()
                };
                Kind::RaiseEvent { name, arguments }
            }
            K::Print => {
                self.at += 1;
                let to = if self.is(S::Hash) {
                    let file = self.file()?;
                    self.expect(S::Comma, ",")?;
                    PrintTarget::File(file)
                } else {
                    PrintTarget::Object(None)
                };
                Kind::Print { to, list: self.printed()? }
            }
            K::Write => {
                self.at += 1;
                let file = self.file()?;
                self.expect(S::Comma, ",")?;
                let mut list = Vec::new();
                while !self.is_end() {
                    list.push(self.expression()?);
                    if !self.take_if(S::Comma) && !self.take_if(S::Semicolon) {
                        break;
                    }
                }
                Kind::Write { file, list }
            }
            K::Open => self.open()?,
            K::Close => {
                self.at += 1;
                Kind::Close(if self.is_end() { Vec::new() } else { self.list(Self::file)? })
            }
            K::Reset if is_alone => {
                self.at += 1;
                Kind::Reset
            }
            K::Input if is_before(S::Hash) => {
                self.at += 1;
                let file = self.file()?;
                self.expect(S::Comma, ",")?;
                Kind::Input { file, targets: self.list(|parser| parser.postfix(false))? }
            }
            K::Line if self.behind_word() == Some(K::Input) => {
                self.at += 2;
                let file = self.file()?;
                self.expect(S::Comma, ",")?;
                Kind::LineInput { file, target: self.postfix(false)? }
            }
            K::Get | K::Put => {
                self.at += 1;
                let file = self.file()?;
                self.expect(S::Comma, ",")?;
                let record = if self.is(S::Comma) { None } else { Some(self.expression()?) };
                self.expect(S::Comma, ",")?;
                if word == K::Get {
                    Kind::Get { file, record, target: self.postfix(false)? }
                } else {
                    Kind::Put { file, record, value: self.expression()? }
                }
            }
            K::Seek => {
                self.at += 1;
                let file = self.file()?;
                self.expect(S::Comma, ",")?;
                Kind::Seek { file, place: self.expression()? }
            }
            K::Lock | K::Unlock => {
                self.at += 1;
                let file = self.file()?;
                let range = if self.take_if(S::Comma) { Some(self.bound()?) } else { None };
                Kind::Lock { file, range, is_unlock: word == K::Unlock }
            }
            K::Width if is_before(S::Hash) => {
                self.at += 1;
                let file = self.file()?;
                self.expect(S::Comma, ",")?;
                Kind::Width { file, width: self.expression()? }
            }
            K::Name if !is_used && !is_alone && !is_before(S::Open) => {
                self.at += 1;
                let from = self.expression()?;
                self.expect_word(K::As)?;
                Kind::Rename { from, to: self.expression()? }
            }
            _ => return self.simple(start),
        };
        self.made(start, kind)
    }

    /// A call or something that gets a value.
    fn simple(&mut self, start: Span) -> Parsed<Statement> {
        let begin = self.at;
        let mut callee = self.postfix(true)?;
        let drawing = match &callee.kind {
            E::Name(name) | E::Member(_, name) => self.drawing(&name.text),
            _ => None,
        };
        if let Some(drawing) = drawing {
            let call = self.draw(callee, drawing)?;
            return self.made(start, Kind::Call(call));
        }
        if let E::Member(object, name) = &callee.kind {
            if name.text.eq_ignore_ascii_case("Print") && !self.is(S::Equal) {
                let to = match object {
                    Some(object) if matches!(&object.kind, E::Name(name) if name.text.eq_ignore_ascii_case("Debug")) => {
                        PrintTarget::Debug
                    }
                    object => PrintTarget::Object(object.as_deref().cloned()),
                };
                let list = self.printed()?;
                return self.made(start, Kind::Print { to, list });
            }
        }
        if self.take_if(S::Equal) {
            let kind = self.assignment(callee)?;
            return self.made(start, kind);
        }
        if !self.is_end() {
            // What is behind the name are arguments. An argument can begin with a parenthesis:
            // `show (a + b) * 2, c`.
            let begins_again = matches!(callee.kind, E::Call(..))
                && self.token().is_some_and(|token| match token.kind {
                    TokenKind::Symbol(symbol) => !matches!(symbol, S::Open | S::Hash | S::Question),
                    TokenKind::Word(word) => {
                        matches!(word, Some(K::And | K::Or | K::Xor | K::Mod | K::Like | K::Is | K::Eqv | K::Imp))
                    }
                    _ => false,
                });
            if let (true, E::Call(name, _)) = (begins_again, &callee.kind) {
                let end = name.span.end;
                self.at = begin;
                while self.token().is_some_and(|token| token.span.start < end) {
                    self.at += 1;
                }
                callee = Expression::clone(name);
            }
            let arguments = self.arguments(false)?;
            let span = callee.span.to(self.before());
            callee = Expression { span, kind: E::Call(Box::new(callee), arguments) };
        } else if let E::Call(_, arguments) = &mut callee.kind {
            // `show (a)` gives the value of `a`, and not its place.
            match &mut arguments[..] {
                [] => {}
                [Argument { name: None, value: Some(value), .. }] => {
                    let inner = std::mem::replace(value, Expression { span: value.span, kind: E::Mistake });
                    *value = Expression { span: inner.span, kind: E::Group(Box::new(inner)) };
                }
                _ => return self.fail("Expected: ="),
            }
        }
        self.made(start, Kind::Call(callee))
    }

    /// What is behind the `=` of an assignment.
    fn assignment(&mut self, target: Expression) -> Parsed<Kind> {
        let value = self.expression()?;
        if let E::Call(callee, arguments) = &target.kind {
            let word = match &callee.kind {
                E::Name(name) => K::of(&name.text),
                _ => None,
            };
            if matches!(word, Some(K::Mid | K::MidB)) {
                let mut values = arguments.iter().map(|argument| argument.value.clone());
                let (Some(Some(target)), Some(Some(start)), length, None) =
                    (values.next(), values.next(), values.next().flatten(), values.next())
                else {
                    return self.fail("Argument not optional");
                };
                return Ok(Kind::Mid { target, start, length, value, is_bytes: word == Some(K::MidB) });
            }
        }
        if !target.is_place() {
            return self.fail_at(target.span, "Syntax error");
        }
        Ok(Kind::Let { target, value })
    }

    fn list<T>(&mut self, mut parse: impl FnMut(&mut Self) -> Parsed<T>) -> Parsed<Vec<T>> {
        let mut list = vec![parse(self)?];
        while self.take_if(S::Comma) {
            list.push(parse(self)?);
        }
        Ok(list)
    }

    /// The number of a file, with or without `#`.
    fn file(&mut self) -> Parsed<Expression> {
        self.take_if(S::Hash);
        self.expression()
    }

    fn printed(&mut self) -> Parsed<Vec<Printed>> {
        let mut list = Vec::new();
        while !self.is_end() {
            let is_open = self.behind(1).is_some_and(|token| token.is(S::Open));
            list.push(match self.keyword() {
                _ if self.take_if(S::Semicolon) => Printed::Join,
                _ if self.take_if(S::Comma) => Printed::Zone,
                Some(K::Spc) if is_open => {
                    self.at += 2;
                    let count = self.expression()?;
                    self.expect(S::Close, ")")?;
                    Printed::Spaces(count)
                }
                Some(K::Tab) => {
                    self.at += 1;
                    if self.take_if(S::Open) {
                        let column = self.expression()?;
                        self.expect(S::Close, ")")?;
                        Printed::Tab(Some(column))
                    } else {
                        Printed::Tab(None)
                    }
                }
                _ => Printed::Value(self.expression()?),
            });
        }
        Ok(list)
    }

    fn re_dim(&mut self) -> Parsed<Kind> {
        self.at += 1;
        let preserves = self.take_word(K::Preserve);
        let list = self.list(|parser| {
            let start = parser.here();
            let target = parser.resized()?;
            let bounds = parser.bounds()?;
            let of = parser.as_type()?;
            Ok(crate::Resized { target, bounds, of, span: start.to(parser.before()) })
        })?;
        Ok(Kind::ReDim { preserves, list })
    }

    fn on(&mut self) -> Parsed<Kind> {
        self.at += 1;
        if self.is_word(K::Error) {
            self.at += 1;
            if self.take_word(K::Resume) {
                self.expect_word(K::Next)?;
                return Ok(Kind::OnError(OnError::ResumeNext));
            }
            if !self.take_word(K::GoTo) {
                return self.fail("Expected: GoTo or Resume");
            }
            if self.is(S::Minus) {
                self.at += 1;
                self.expression()?;
                return Ok(Kind::OnError(OnError::Forget));
            }
            return Ok(Kind::OnError(match self.target()? {
                Target::Line(0, _) => OnError::Off,
                target => OnError::GoTo(target),
            }));
        }
        let number = self.expression()?;
        let is_gosub = self.is_word(K::GoSub);
        if !is_gosub && !self.is_word(K::GoTo) {
            return self.fail("Expected: GoTo or GoSub");
        }
        self.at += 1;
        let targets = self.list(Self::target)?;
        Ok(Kind::OnNumber { number, targets, is_gosub })
    }

    fn open(&mut self) -> Parsed<Kind> {
        self.at += 1;
        let path = self.expression()?;
        let mode = if self.take_word(K::For) {
            let mode = match self.keyword() {
                Some(K::Append) => FileMode::Append,
                Some(K::Binary) => FileMode::Binary,
                Some(K::Input) => FileMode::Input,
                Some(K::Output) => FileMode::Output,
                Some(K::Random) => FileMode::Random,
                _ => return self.fail("Expected: Append or Binary or Input or Output or Random"),
            };
            self.at += 1;
            mode
        } else {
            FileMode::Random
        };
        let (can_read, can_write);
        if self.take_word(K::Access) {
            can_read = self.take_word(K::Read);
            can_write = self.take_word(K::Write);
            if !can_read && !can_write {
                return self.fail("Expected: Read or Write");
            }
        } else {
            can_read = !matches!(mode, FileMode::Output | FileMode::Append);
            can_write = mode != FileMode::Input;
        }
        // Who else can use the file is for the system.
        while matches!(self.keyword(), Some(K::Shared | K::Lock | K::Read | K::Write)) {
            self.at += 1;
        }
        self.expect_word(K::As)?;
        let file = self.file()?;
        let length = if self.take_word(K::Len) {
            self.expect(S::Equal, "=")?;
            Some(self.expression()?)
        } else {
            None
        };
        Ok(Kind::Open(Box::new(Open { path, mode, can_read, can_write, file, length })))
    }

    fn condition(&mut self, start: Span) -> Parsed<Statement> {
        self.at += 1;
        let parsed = self.expression().and_then(|condition| {
            if self.is_word(K::GoTo) {
                return Ok(condition);
            }
            if !self.take_word(K::Then) {
                return self.fail("Expected: Then or GoTo");
            }
            Ok(condition)
        });
        let condition = parsed.unwrap_or_else(|Failed| {
            // What follows is taken for its block, so that its end is no second mistake.
            self.skip_line();
            Expression { span: start, kind: E::Mistake }
        });
        let span = start.to(self.before());
        if !self.is_end() || self.is_word(K::Else) || self.is(S::Colon) {
            return self.condition_in_line(span, condition);
        }
        let mut branches = vec![Branch { span, condition, body: self.body() }];
        let mut otherwise = None;
        loop {
            let here = self.here();
            if self.is_word(K::ElseIf) && otherwise.is_none() {
                self.at += 1;
                let parsed = self.expression().and_then(|condition| self.expect_word(K::Then).map(|()| condition));
                let condition = parsed.unwrap_or_else(|Failed| {
                    self.skip_line();
                    Expression { span: here, kind: E::Mistake }
                });
                branches.push(Branch { span: here.to(self.before()), condition, body: self.body() });
            } else if self.is_word(K::Else) && otherwise.is_none() {
                self.at += 1;
                otherwise = Some((here, self.body()));
            } else if self.is_word(K::EndIf) || self.is_word(K::End) && self.behind_word() == Some(K::If) {
                self.at += if self.is_word(K::EndIf) { 1 } else { 2 };
                let end = Some(here.to(self.before()));
                return Ok(Statement { span, kind: Kind::If(If { branches, otherwise, end }) });
            } else {
                let _ = self.fail_at::<()>(span, "Block If without End If");
                return self.unclosed(span, Kind::If(If { branches, otherwise, end: None }));
            }
        }
    }

    /// A block whose end is missing. What is there ends another one and is left for it.
    fn unclosed(&mut self, span: Span, kind: Kind) -> Parsed<Statement> {
        // Nothing else of this line is a mistake.
        while self.at > 0 && self.token().is_some_and(|token| token.kind != TokenKind::Line) {
            self.at -= 1;
            if self.token().is_some_and(|token| token.kind == TokenKind::Line || token.is(S::Colon)) {
                break;
            }
        }
        Ok(Statement { span, kind })
    }

    fn condition_in_line(&mut self, span: Span, condition: Expression) -> Parsed<Statement> {
        let mut body = Vec::new();
        self.line(&mut body)?;
        let otherwise = if self.is_word(K::Else) {
            let here = self.here();
            self.at += 1;
            let mut body = Vec::new();
            self.line(&mut body)?;
            Some((here, body))
        } else {
            None
        };
        let branches = vec![Branch { span, condition, body }];
        Ok(Statement { span: span.to(self.before()), kind: Kind::If(If { branches, otherwise, end: None }) })
    }

    /// The statements of a line up to its end or to `Else`. A number alone is a line to go to.
    fn line(&mut self, statements: &mut Vec<Statement>) -> Parsed<()> {
        if let Some(token) = self.token().filter(|token| token.kind == TokenKind::Number) {
            let target = self.target()?;
            statements.push(Statement { span: token.span, kind: Kind::GoTo(target) });
        }
        loop {
            while self.take_if(S::Colon) {}
            if self.token().is_none_or(|token| token.kind == TokenKind::Line) || self.is_word(K::Else) {
                return Ok(());
            }
            // `If a Then For Each b In c: d: Next`
            if self.is_closing() {
                return Ok(());
            }
            let statement = self.deeper(Self::statement)?;
            self.expect_end()?;
            statements.push(statement);
        }
    }

    fn select(&mut self, start: Span) -> Parsed<Statement> {
        self.at += 1;
        self.expect_word(K::Case)?;
        let value = self.expression()?;
        self.expect_end()?;
        let span = start.to(self.before());
        let mut cases = Vec::new();
        let mut otherwise = None;
        let before = self.body();
        if let Some(first) = before.first() {
            let _ = self.fail_at::<()>(first.span, "Statements and labels invalid between Select Case and first Case");
        }
        loop {
            let here = self.here();
            if self.is_word(K::Case) && otherwise.is_none() {
                self.at += 1;
                if self.take_word(K::Else) {
                    otherwise = Some((here.to(self.before()), self.body()));
                    continue;
                }
                let tests = match self.list(Self::case_test) {
                    Ok(tests) => tests,
                    Err(Failed) => {
                        self.skip_line();
                        Vec::new()
                    }
                };
                cases.push(Case { span: here.to(self.before()), tests, body: self.body() });
            } else if self.is_word(K::End) && self.behind_word() == Some(K::Select) {
                self.at += 2;
                let end = here.to(self.before());
                return Ok(Statement { span, kind: Kind::Select(Select { value, cases, otherwise, end }) });
            } else {
                let _ = self.fail_at::<()>(span, "Select Case without End Select");
                return self.unclosed(span, Kind::Select(Select { value, cases, otherwise, end: here }));
            }
        }
    }

    fn case_test(&mut self) -> Parsed<CaseTest> {
        let has_is = self.take_word(K::Is);
        let operator = self.token().and_then(|token| match token.kind {
            TokenKind::Symbol(symbol) => comparison(symbol),
            _ => None,
        });
        if let Some(operator) = operator {
            self.at += 1;
            return Ok(CaseTest::Is(operator, self.expression()?));
        }
        if has_is {
            return self.fail("Expected: > or = or <");
        }
        let first = self.expression()?;
        Ok(if self.take_word(K::To) { CaseTest::Range(first, self.expression()?) } else { CaseTest::Value(first) })
    }

    fn for_loop(&mut self, start: Span) -> Parsed<Statement> {
        self.at += 1;
        if self.take_word(K::Each) {
            let header = self.postfix(false).and_then(|variable| {
                self.expect_word(K::In)?;
                let group = self.expression()?;
                self.expect_end()?;
                Ok((variable, group))
            });
            let (span, header) = self.header(start, header);
            let body = self.body();
            let (end, is_closed) = self.next(span);
            let Some((variable, group)) = header else { return Ok(Statement { span, kind: Kind::Mistake }) };
            let kind = Kind::ForEach(Box::new(ForEach { variable, group, body, end }));
            return if is_closed { Ok(Statement { span, kind }) } else { self.unclosed(span, kind) };
        }
        let header = self.postfix(false).and_then(|variable| {
            self.expect(S::Equal, "=")?;
            let from = self.expression()?;
            self.expect_word(K::To)?;
            let to = self.expression()?;
            let step = if self.take_word(K::Step) { Some(self.expression()?) } else { None };
            self.expect_end()?;
            Ok((variable, from, to, step))
        });
        let (span, header) = self.header(start, header);
        let body = self.body();
        let (end, is_closed) = self.next(span);
        let Some((variable, from, to, step)) = header else { return Ok(Statement { span, kind: Kind::Mistake }) };
        let kind = Kind::For(Box::new(For { variable, from, to, step, body, end }));
        if is_closed {
            Ok(Statement { span, kind })
        } else {
            self.unclosed(span, kind)
        }
    }

    /// The first line of a block. Its body is read also where the line has a mistake.
    fn header<T>(&mut self, start: Span, parsed: Parsed<T>) -> (Span, Option<T>) {
        if parsed.is_err() {
            self.skip_line();
        }
        (start.to(self.before()), parsed.ok())
    }

    /// The end of a loop with `For`, and whether it is there.
    fn next(&mut self, span: Span) -> (Span, bool) {
        let here = self.here();
        let was_going_on = std::mem::take(&mut self.goes_on_next);
        if !was_going_on && !self.take_word(K::Next) {
            let _ = self.fail_at::<()>(span, "For without Next");
            return (here, false);
        }
        if !self.is_end() && self.postfix(false).is_ok() && self.take_if(S::Comma) {
            self.goes_on_next = true;
        }
        (here.to(self.before()), true)
    }

    fn do_loop(&mut self, start: Span) -> Parsed<Statement> {
        self.at += 1;
        let test = |parser: &mut Self| -> Parsed<Option<(Expression, bool)>> {
            let is_until = parser.is_word(K::Until);
            if !is_until && !parser.is_word(K::While) {
                return Ok(None);
            }
            parser.at += 1;
            Ok(Some((parser.expression()?, is_until)))
        };
        let header = test(self).and_then(|first| self.expect_end().map(|()| first));
        let (span, header) = self.header(start, header);
        let first = header.flatten();
        let body = self.body();
        let here = self.here();
        if !self.take_word(K::Loop) {
            let _ = self.fail_at::<()>(span, "Do without Loop");
            let (condition, is_until) = first.map_or((None, false), |(condition, is_until)| (Some(condition), is_until));
            return self.unclosed(span, Kind::Do(Do { condition, is_until, is_last: false, is_while: false, body, end: here }));
        }
        let last = if first.is_none() { test(self)? } else { None };
        let is_last = last.is_some();
        let (condition, is_until) = first.or(last).map_or((None, false), |(condition, is_until)| (Some(condition), is_until));
        let end = here.to(self.before());
        Ok(Statement { span, kind: Kind::Do(Do { condition, is_until, is_last, is_while: false, body, end }) })
    }

    fn while_loop(&mut self, start: Span) -> Parsed<Statement> {
        self.at += 1;
        let header = self.expression().and_then(|condition| self.expect_end().map(|()| condition));
        let (span, condition) = self.header(start, header);
        let body = self.body();
        let here = self.here();
        let is_closed = self.take_word(K::Wend);
        let kind = Kind::Do(Do { condition, is_until: false, is_last: false, is_while: true, body, end: here });
        if is_closed {
            return Ok(Statement { span, kind });
        }
        let _ = self.fail_at::<()>(span, "While without Wend");
        self.unclosed(span, kind)
    }

    fn with(&mut self, start: Span) -> Parsed<Statement> {
        self.at += 1;
        let header = self.expression().and_then(|object| self.expect_end().map(|()| object));
        let (span, object) = self.header(start, header);
        let object = object.unwrap_or(Expression { span, kind: E::Mistake });
        let body = self.body();
        let here = self.here();
        if self.is_word(K::End) && self.behind_word() == Some(K::With) {
            self.at += 2;
            let end = here.to(self.before());
            return Ok(Statement { span, kind: Kind::With { object, body, end } });
        }
        let _ = self.fail_at::<()>(span, "With without End With");
        self.unclosed(span, Kind::With { object, body, end: here })
    }
}
