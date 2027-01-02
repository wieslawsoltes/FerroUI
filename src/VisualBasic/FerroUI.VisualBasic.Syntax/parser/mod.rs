//! The parser.

mod declarations;
mod drawing;
mod expressions;
mod statements;

use crate::conditional::{self, ConstantValue};
use crate::{tokens, BasicType, Expression, Keyword, Module, Name, Span, Statement, Symbol, SyntaxError, Token, TokenKind};
use std::rc::Rc;

/// What a source is parsed for.
#[derive(Clone, Debug)]
pub struct ParseOptions {
    /// The constants of `#If`, beside those that a module makes with `#Const`.
    pub constants: Vec<(Rc<str>, ConstantValue)>,
}

impl Default for ParseOptions {
    /// Those of Visual Basic for Applications 7 on a 64-bit system.
    fn default() -> Self {
        let known = [("VBA6", true), ("VBA7", true), ("Win16", false), ("Win32", true), ("Win64", true), ("Mac", false)];
        Self { constants: known.into_iter().map(|(name, value)| (name.into(), ConstantValue::Boolean(value))).collect() }
    }
}

/// A statement or an expression was given up. Its mistake is in the list.
pub(crate) struct Failed;

type Parsed<T> = Result<T, Failed>;

/// How deep blocks and expressions can be inside of each other, and how many operators one
/// expression has.
const MOST_LEVELS: u32 = 75;
const MOST_OPERATORS: u32 = 400;

pub(crate) struct Parser<'a> {
    source: &'a str,
    tokens: Vec<Token>,
    at: usize,
    errors: Vec<SyntaxError>,
    levels: u32,
    /// `Next a, b` ended an inner loop, and its next name is for the one around it.
    goes_on_next: bool,
}

/// Parses a module.
pub fn parse(source: &str, options: &ParseOptions) -> Module {
    let mut errors = Vec::new();
    let pieces = conditional::apply(source, tokens(source), &options.constants, &mut errors);
    let mut parser = Parser::new(source, pieces);
    let mut module = parser.module();
    module.errors = errors;
    module.errors.append(&mut parser.errors);
    module.errors.sort_by_key(|error| error.span.start);
    module
}

/// Parses statements that are in no procedure, such as those of the window for immediate results.
pub fn parse_statements(source: &str, options: &ParseOptions) -> (Vec<Statement>, Vec<SyntaxError>) {
    let mut errors = Vec::new();
    let pieces = conditional::apply(source, tokens(source), &options.constants, &mut errors);
    let mut parser = Parser::new(source, pieces);
    let statements = parser.outer_block(|_| false);
    errors.append(&mut parser.errors);
    (statements, errors)
}

/// Parses one expression, such as that of a watch.
pub fn parse_expression(source: &str) -> Result<Expression, SyntaxError> {
    let (expression, mut errors) = Parser::new(source, tokens(source)).whole_expression();
    if errors.is_empty() {
        Ok(expression)
    } else {
        Err(errors.remove(0))
    }
}

impl<'a> Parser<'a> {
    pub fn new(source: &'a str, mut tokens: Vec<Token>) -> Self {
        tokens.retain(|token| token.kind != TokenKind::Comment);
        Self { source, tokens, at: 0, errors: Vec::new(), levels: 0, goes_on_next: false }
    }

    /// The only expression of the source.
    pub fn whole_expression(mut self) -> (Expression, Vec<SyntaxError>) {
        let expression = self.expression();
        if expression.is_ok() && self.tokens[self.at..].iter().any(|token| token.kind != TokenKind::Line) {
            let _ = self.fail::<()>("Expected: end of statement");
        }
        let mistake = Expression { span: Span::default(), kind: crate::ExpressionKind::Mistake };
        (expression.unwrap_or(mistake), self.errors)
    }

    fn token(&self) -> Option<Token> {
        self.tokens.get(self.at).copied()
    }

    fn behind(&self, count: usize) -> Option<Token> {
        self.tokens.get(self.at + count).copied()
    }

    fn keyword(&self) -> Option<Keyword> {
        self.token()?.keyword()
    }

    fn is(&self, symbol: Symbol) -> bool {
        self.token().is_some_and(|token| token.is(symbol))
    }

    fn is_word(&self, keyword: Keyword) -> bool {
        self.keyword() == Some(keyword)
    }

    /// The place of the next token; behind the last one it is empty.
    fn here(&self) -> Span {
        match self.token() {
            Some(token) if token.kind != TokenKind::Line => token.span,
            Some(token) => Span::new(token.span.start, token.span.start),
            None => Span::new(self.source.len() as u32, self.source.len() as u32),
        }
    }

    /// The place of the token before.
    fn before(&self) -> Span {
        self.at.checked_sub(1).and_then(|at| self.tokens.get(at)).map(|token| token.span).unwrap_or_default()
    }

    fn take(&mut self) -> Option<Token> {
        let token = self.token();
        self.at += usize::from(token.is_some());
        token
    }

    fn take_if(&mut self, symbol: Symbol) -> bool {
        let is_it = self.is(symbol);
        self.at += usize::from(is_it);
        is_it
    }

    fn take_word(&mut self, keyword: Keyword) -> bool {
        let is_it = self.is_word(keyword);
        self.at += usize::from(is_it);
        is_it
    }

    fn fail_at<T>(&mut self, span: Span, message: impl Into<String>) -> Parsed<T> {
        // One mistake of a line is enough.
        let message = message.into();
        if self.errors.last().is_none_or(|last| last.span != span) {
            self.errors.push(SyntaxError { span, message });
        }
        Err(Failed)
    }

    fn fail<T>(&mut self, message: impl Into<String>) -> Parsed<T> {
        self.fail_at(self.here(), message)
    }

    fn expect(&mut self, symbol: Symbol, text: &str) -> Parsed<()> {
        if self.take_if(symbol) {
            return Ok(());
        }
        self.fail(format!("Expected: {text}"))
    }

    fn expect_word(&mut self, keyword: Keyword) -> Parsed<()> {
        if self.take_word(keyword) {
            return Ok(());
        }
        self.fail(format!("Expected: {}", keyword.text()))
    }

    /// Whether the statement ends here. An `Else` ends one in a line with `If`.
    fn is_end(&self) -> bool {
        self.token().is_none_or(|token| token.kind == TokenKind::Line || token.is(Symbol::Colon)) || self.is_word(Keyword::Else)
    }

    fn expect_end(&mut self) -> Parsed<()> {
        if self.is_end() {
            return Ok(());
        }
        self.fail("Expected: end of statement")
    }

    fn skip_line(&mut self) {
        while self.token().is_some_and(|token| token.kind != TokenKind::Line) {
            self.at += 1;
        }
    }

    /// Goes one level deeper, as long as there are not too many.
    fn deeper<T>(&mut self, parse: impl FnOnce(&mut Self) -> Parsed<T>) -> Parsed<T> {
        if self.levels >= MOST_LEVELS {
            return self.fail("Procedure too complex");
        }
        self.levels += 1;
        let parsed = parse(self);
        self.levels -= 1;
        parsed
    }

    fn name_of(&self, token: Token) -> Name {
        let text = token.span.of(self.source);
        if token.kind == TokenKind::Bracketed {
            return Name { text: text.trim_matches(['[', ']']).into(), span: token.span, sign: None };
        }
        let sign = text.chars().last().and_then(BasicType::of_sign);
        let text = if sign.is_some() { &text[..text.len() - 1] } else { text };
        Name { text: text.into(), span: token.span, sign }
    }

    fn is_name(&self) -> bool {
        self.token().is_some_and(|token| match token.kind {
            TokenKind::Word(keyword) => keyword.is_none_or(Keyword::is_name),
            TokenKind::Bracketed => true,
            _ => false,
        })
    }

    /// A name that the source gives to something.
    fn name(&mut self) -> Parsed<Name> {
        if !self.is_name() {
            return self.fail("Expected: identifier");
        }
        let token = self.take().ok_or(Failed)?;
        Ok(self.name_of(token))
    }

    /// The name of a member, which can be any word.
    fn member_name(&mut self) -> Parsed<Name> {
        let is_word = self.token().is_some_and(|token| matches!(token.kind, TokenKind::Word(_) | TokenKind::Bracketed));
        if !is_word {
            return self.fail("Expected: identifier");
        }
        let token = self.take().ok_or(Failed)?;
        Ok(self.name_of(token))
    }
}
