//! What LaTeX has beside each other. A sum or a function has its operand in the model, so it
//! takes in what is behind it when all of a row is known.

use crate::model::*;
use crate::operators::{class_of, is_integral, Class};
use std::collections::VecDeque;

/// How many sums, functions and scripts of scripts are in each other at most. Another one has no
/// operand.
pub(super) const MAX_NESTED: usize = 12;
/// How far the end of an operand or a bracket is looked for.
const MAX_LOOK: usize = 512;

/// What a piece of a row is for the others.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Role {
    /// Anything that stands for itself, with the class it has for its neighbours.
    Plain(Class),
    /// What was in braces. It is an operand as a whole.
    Group,
    /// Brackets that grow, with what is in them.
    Brackets,
    /// Braces without content, which scripts are written at that belong to what is next.
    Nothing,
    Scripts([Option<Argument>; 2]),
    Nary {
        sign: char,
        limits: Option<LimitPlace>,
        scripts: [Option<Argument>; 2],
    },
    /// The name is in the items.
    Function {
        has_limits: bool,
    },
}

#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub items: Vec<Item>,
    pub role: Role,
    /// How many operands and bases are in each other in it.
    pub nested: usize,
}

impl Piece {
    pub fn new(items: Vec<Item>, role: Role) -> Self {
        Self {
            items,
            role,
            nested: 0,
        }
    }

    pub fn object(kind: Kind, arguments: Vec<Argument>) -> Self {
        Self::new(
            vec![MathObject::new(kind, arguments).into()],
            Role::Plain(Class::Ordinary),
        )
    }

    pub fn run(run: Run) -> Self {
        let mut characters = run.text.chars();
        let class = match (characters.next(), characters.next()) {
            (Some('!' | '?'), None) => Class::Ordinary,
            (Some(character), None) => class_of(character),
            _ => Class::Ordinary,
        };
        Self::new(vec![Item::Run(run)], Role::Plain(class))
    }

    fn class(&self) -> Class {
        match self.role {
            Role::Plain(class) => class,
            Role::Nary { .. } | Role::Function { .. } => Class::Operator,
            _ => Class::Ordinary,
        }
    }

    fn is_letter_d(&self) -> bool {
        matches!(self.items.as_slice(), [Item::Run(run)] if matches!(run.text.as_str(), "d" | "ⅆ"))
    }
}

/// The count of pieces that an operator takes as its operand.
fn operand_length(rest: &VecDeque<Piece>, sign: Option<char>) -> usize {
    match rest.front().map(|first| &first.role) {
        None => return 0,
        Some(Role::Group) => return 1,
        Some(Role::Brackets) if sign.is_none() => return 1,
        _ => {}
    }
    if sign.is_none() && rest[0].class() == Class::Open {
        let mut depth = 0;
        for (index, piece) in rest.iter().enumerate().take(MAX_LOOK) {
            match piece.class() {
                Class::Open => depth += 1,
                Class::Close => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return index + 1;
            }
        }
    }
    if sign.is_some_and(is_integral) {
        // An integral goes up to its differential.
        for (index, piece) in rest.iter().enumerate().take(MAX_LOOK) {
            if piece.class() == Class::Relation {
                break;
            }
            let is_end = piece.is_letter_d()
                && rest
                    .get(index + 1)
                    .is_some_and(|next| next.class() == Class::Ordinary);
            if is_end {
                return index + 2;
            }
        }
    }
    let mut depth = 0;
    for (index, piece) in rest.iter().enumerate().take(MAX_LOOK) {
        match piece.class() {
            Class::Open => depth += 1,
            Class::Close if depth == 0 => return index,
            Class::Close => depth -= 1,
            _ if depth > 0 => {}
            // A sign may be at the start.
            Class::Binary if index > 0 => return index,
            Class::Relation | Class::Punctuation => return index,
            Class::Operator if sign.is_none() && index > 0 => return index,
            _ => {}
        }
        if piece.nested >= MAX_NESTED {
            return 0;
        }
    }
    rest.len().min(MAX_LOOK)
}

/// Gives the operators of a row their operands.
pub(super) fn fold(pieces: Vec<Piece>) -> Argument {
    let mut rest: VecDeque<Piece> = VecDeque::with_capacity(pieces.len());
    for mut piece in pieces.into_iter().rev() {
        let sign = match &piece.role {
            Role::Nary { sign, .. } => Some(*sign),
            Role::Function { .. } => None,
            Role::Scripts(_) => {
                let can_nest = rest.front().is_some_and(|base| base.nested < MAX_NESTED);
                let base = if can_nest { rest.pop_front() } else { None };
                let Role::Scripts(scripts) = piece.role else {
                    continue;
                };
                let base = base.map(|base| (base.nested, Argument::from(base.items)));
                rest.push_front(pre_scripts(scripts, base));
                continue;
            }
            _ => {
                rest.push_front(piece);
                continue;
            }
        };
        let count = operand_length(&rest, sign);
        let nested = 1 + rest
            .iter()
            .take(count)
            .map(|piece| piece.nested)
            .max()
            .unwrap_or(0);
        let count = if nested > MAX_NESTED { 0 } else { count };
        let role = Role::Plain(Class::Operator);
        let operand: Vec<Item> = rest.drain(..count).flat_map(|piece| piece.items).collect();
        let has_operand = count > 0;
        let operand = Argument::from(operand);
        piece = match piece.role {
            Role::Nary {
                sign,
                limits,
                scripts: [lower, upper],
            } if has_operand || lower.is_some() || upper.is_some() => {
                let usual = if is_integral(sign) {
                    LimitPlace::SubSuperscript
                } else {
                    LimitPlace::UnderOver
                };
                let properties = NaryProperties {
                    character: (sign != '∫').then_some(Sign(Some(sign))),
                    limits: Some(limits.unwrap_or(usual)),
                    grow: None,
                    hide_lower: lower.is_none().then_some(true),
                    hide_upper: upper.is_none().then_some(true),
                };
                let arguments = vec![
                    lower.unwrap_or_default(),
                    upper.unwrap_or_default(),
                    operand,
                ];
                Piece {
                    nested,
                    role,
                    ..Piece::object(Kind::Nary(properties), arguments)
                }
            }
            Role::Nary { sign, .. } => Piece::run(Run::new(sign)),
            _ if has_operand => Piece {
                nested,
                role,
                ..Piece::object(Kind::Function, vec![piece.items.into(), operand])
            },
            _ => Piece::new(piece.items, Role::Plain(Class::Ordinary)),
        };
        rest.push_front(piece);
    }
    rest.into_iter()
        .flat_map(|piece| piece.items)
        .collect::<Vec<_>>()
        .into()
}

fn pre_scripts([sub, sup]: [Option<Argument>; 2], base: Option<(usize, Argument)>) -> Piece {
    match base {
        Some((nested, base)) => {
            let arguments = vec![sub.unwrap_or_default(), sup.unwrap_or_default(), base];
            Piece {
                nested: nested + 1,
                ..Piece::object(Kind::PreScript, arguments)
            }
        }
        None => scripted(Argument::default(), [sub, sup]),
    }
}

/// A base with its scripts.
pub(super) fn scripted(base: Argument, scripts: [Option<Argument>; 2]) -> Piece {
    match scripts {
        [Some(sub), Some(sup)] => Piece::object(
            Kind::SubSuperscript(Default::default()),
            vec![base, sub, sup],
        ),
        [Some(sub), None] => Piece::object(Kind::Subscript, vec![base, sub]),
        [None, Some(sup)] => Piece::object(Kind::Superscript, vec![base, sup]),
        [None, None] => Piece::new(base.items, Role::Plain(Class::Ordinary)),
    }
}

/// Takes the pieces of a bracket that ends with the last one, for scripts that are written at
/// its end.
pub(super) fn take_bracket(pieces: &mut Vec<Piece>) -> Option<Piece> {
    let last = pieces.pop()?;
    if last.class() != Class::Close || !matches!(last.role, Role::Plain(_)) {
        return Some(last);
    }
    let mut depth = 1;
    let first = pieces
        .iter()
        .enumerate()
        .rev()
        .take(MAX_LOOK)
        .find_map(|(index, piece)| {
            match piece.class() {
                Class::Close => depth += 1,
                Class::Open => depth -= 1,
                _ => {}
            }
            (depth == 0).then_some(index)
        });
    let Some(first) = first else {
        return Some(last);
    };
    let mut inner = pieces.split_off(first);
    inner.push(last);
    let nested = inner.iter().map(|piece| piece.nested).max().unwrap_or(0);
    Some(Piece {
        nested,
        ..Piece::new(fold(inner).items, Role::Plain(Class::Ordinary))
    })
}
