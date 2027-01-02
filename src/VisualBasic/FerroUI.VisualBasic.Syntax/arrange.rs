//! How the editor of Office writes a line: the words of the language in their own case, names as
//! they are declared, and one blank where one belongs.

use crate::{tokens, Keyword, Symbol as S, Token, TokenKind};
use std::rc::Rc;

/// Gives a name the case that it is declared with.
pub type Casing<'a> = &'a dyn Fn(&str) -> Option<Rc<str>>;

/// The tab stops of the editor.
const INDENT: usize = 4;

/// Whether a sign behind this is one before a value, such as that of `-1`.
fn is_before_value(last: Option<Token>) -> bool {
    last.is_none_or(|last| match last.kind {
        TokenKind::Word(Some(word)) => !word.is_value() && !matches!(word, Keyword::True | Keyword::False | Keyword::Nothing),
        TokenKind::Symbol(symbol) => symbol != S::Close,
        _ => false,
    })
}

/// The place of the `-` between the two places of `Line (0, 0)-(10, 10)`.
fn joint(pieces: &[Token], content: &str) -> Option<usize> {
    let is_method = |token: &Token| {
        let text = token.span.of(content);
        text.eq_ignore_ascii_case("Line") || text.eq_ignore_ascii_case("Scale")
    };
    let word = pieces.iter().position(is_method)?;
    let is_step = pieces.get(word + 1)?.keyword() == Some(Keyword::Step);
    let begin = word + 1 + usize::from(is_step);
    let mut depth = 0;
    for (at, token) in pieces.iter().enumerate().skip(begin) {
        depth += i32::from(token.is(S::Open)) - i32::from(token.is(S::Close));
        if depth == 0 {
            let next = pieces.get(at + 1)?;
            return (token.is(S::Close) && next.is(S::Minus)).then_some(at + 1);
        }
    }
    None
}

/// Writes a line of source in the usual way. What is in texts and comments stays as it is.
pub fn arrange_line(line: &str, casing: Casing<'_>) -> String {
    let content = line.trim_start_matches([' ', '\t']);
    let mut width = 0;
    for character in line[..line.len() - content.len()].chars() {
        width += if character == '\t' { INDENT - width % INDENT } else { 1 };
    }
    let mut text = " ".repeat(width);
    let content = content.trim_end();
    let pieces = tokens(content);
    let joint = joint(&pieces, content);
    let mut last: Option<Token> = None;
    let mut is_sign = false;
    let mut is_loop = false;
    for (at, token) in pieces.into_iter().enumerate() {
        let source = token.span.of(content);
        if token.kind == TokenKind::Comment {
            let begin = last.map_or(0, |last| last.span.end as usize);
            text += &content[begin..token.span.start as usize];
            text += source;
            break;
        }
        let was_sign = std::mem::take(&mut is_sign);
        // `Step` is a name as well, but not in a loop.
        is_loop |= token.keyword() == Some(Keyword::For);
        let begins_value = is_before_value(last) || is_loop && last.and_then(|last| last.keyword()) == Some(Keyword::Step);
        let is_joined = joint.is_some_and(|joint| at == joint || at == joint + 1);
        let has_room = match (last.map(|last| last.kind), token.kind) {
            (None, _) => false,
            _ if is_joined => false,
            (Some(TokenKind::Symbol(S::Open | S::Dot | S::Bang | S::Assign | S::Hash | S::At)), _) => false,
            // An argument that is left out keeps its place: `MsgBox text, , title`.
            (Some(TokenKind::Symbol(S::Comma)), TokenKind::Symbol(S::Comma)) => true,
            (_, TokenKind::Symbol(S::Close | S::Comma | S::Semicolon | S::Colon | S::Assign)) => false,
            (_, TokenKind::Symbol(S::Dot | S::Bang)) => token.is_apart,
            // `show (a)` is not `show(a)`.
            (Some(TokenKind::Word(None) | TokenKind::Bracketed | TokenKind::Symbol(S::Close)), TokenKind::Symbol(S::Open)) => {
                token.is_apart
            }
            (Some(TokenKind::Word(Some(word))), TokenKind::Symbol(S::Open)) => token.is_apart || !word.is_value(),
            _ => !was_sign,
        };
        if has_room {
            text.push(' ');
        }
        is_sign = begins_value && (token.is(S::Minus) || token.is(S::Plus));
        match token.kind {
            TokenKind::Word(keyword) => {
                let (name, sign) = match source.char_indices().last() {
                    Some((at, sign)) if !sign.is_alphanumeric() && sign != '_' => source.split_at(at),
                    _ => (source, ""),
                };
                let is_member = last.is_some_and(|last| last.is(S::Dot) || last.is(S::Bang));
                match (keyword, casing(name)) {
                    (Some(word), _) if !is_member && !word.is_name() => text += word.text(),
                    (_, Some(name)) => text += &name,
                    (Some(word), None) => text += word.text(),
                    (None, None) => text += name,
                }
                text += sign;
            }
            _ => text += source,
        }
        last = Some(token);
    }
    text
}
