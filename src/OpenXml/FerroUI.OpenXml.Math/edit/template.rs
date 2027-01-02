//! New objects, around what is selected.

use super::{control_with, Position, Selection};
use crate::model::*;
use crate::operators::is_integral;

/// An object to insert.
#[derive(Clone, Debug, PartialEq)]
pub enum Template {
    Fraction(FractionKind),
    Superscript,
    Subscript,
    SubSuperscript,
    /// Scripts in front of a base.
    PreScript,
    /// A root. Without a degree it is a square root.
    Radical {
        has_degree: bool,
    },
    /// A sum, an integral or another large operator. `limits` is where they are when it is not
    /// the usual place.
    Nary {
        sign: char,
        has_lower: bool,
        has_upper: bool,
        limits: Option<LimitPlace>,
    },
    /// Brackets, each of which may be absent, around one or more parts.
    Delimiter {
        open: Option<char>,
        close: Option<char>,
        parts: usize,
    },
    /// A matrix in brackets, or without them.
    Matrix {
        rows: usize,
        columns: usize,
        open: Option<char>,
        close: Option<char>,
    },
    /// Equations under each other, which are aligned at the signs `&` in them.
    EquationArray {
        rows: usize,
    },
    /// Equations under each other behind a brace.
    Cases {
        rows: usize,
    },
    /// The combining character of the accent.
    Accent(char),
    Bar(Side),
    /// A stretched character over or under the base.
    GroupCharacter {
        sign: char,
        side: Side,
    },
    /// The same with text at it.
    GroupWithLimit {
        sign: char,
        side: Side,
    },
    /// An arrow as long as its text, which is on this side of it.
    Arrow {
        sign: char,
        side: Side,
    },
    /// A function with this name, or with a place for it when it is empty.
    Function(String),
    /// A function with a limit under its name, such as `lim`.
    FunctionWithLimit(String),
    LowerLimit,
    UpperLimit,
    Box,
    BorderBox(BorderBoxProperties),
    Phantom(PhantomProperties),
}

impl Template {
    /// The object with a content, and the way to the argument where that is.
    fn build(&self, content: Argument) -> (MathObject, Vec<usize>) {
        let empty = Argument::default;
        let object = MathObject::new;
        let named = |name: &str| {
            if name.is_empty() {
                empty()
            } else {
                Item::from(Run::upright(name)).into()
            }
        };
        let bracketed =
            |inner: MathObject, open: Option<char>, close: Option<char>, place: usize| {
                if open.is_none() && close.is_none() {
                    return (inner, vec![place]);
                }
                let brackets = DelimiterProperties::new(open, close);
                (
                    object(Kind::Delimiter(brackets), vec![Item::from(inner).into()]),
                    vec![0, place],
                )
            };
        let group = |sign: char, side: Side| {
            // The base stays on the baseline.
            let baseline = if side == Side::Top {
                Side::Bottom
            } else {
                Side::Top
            };
            Kind::GroupCharacter(GroupCharacterProperties {
                character: Some(sign.into()),
                side: Some(side),
                baseline: Some(baseline),
            })
        };
        // More than this is no help to anyone who has to fill it in.
        let count = |count: usize| count.clamp(1, 64);
        let rows = |rows: usize| {
            let mut all = vec![content.clone()];
            all.resize_with(count(rows), empty);
            object(Kind::EquationArray(EquationArrayProperties::default()), all)
        };
        match self {
            Template::Fraction(kind) => {
                let kind = Some(*kind).filter(|kind| *kind != FractionKind::Bar);
                (
                    object(Kind::Fraction(FractionProperties { kind }), vec![content]),
                    vec![0],
                )
            }
            Template::Superscript => (object(Kind::Superscript, vec![content]), vec![0]),
            Template::Subscript => (object(Kind::Subscript, vec![content]), vec![0]),
            Template::SubSuperscript => (
                object(Kind::SubSuperscript(Default::default()), vec![content]),
                vec![0],
            ),
            Template::PreScript => (
                object(Kind::PreScript, vec![empty(), empty(), content]),
                vec![2],
            ),
            Template::Radical { has_degree } => {
                let hide_degree = (!has_degree).then_some(true);
                (
                    object(
                        Kind::Radical(RadicalProperties { hide_degree }),
                        vec![empty(), content],
                    ),
                    vec![1],
                )
            }
            Template::Nary {
                sign,
                has_lower,
                has_upper,
                limits,
            } => {
                let usual = if is_integral(*sign) {
                    LimitPlace::SubSuperscript
                } else {
                    LimitPlace::UnderOver
                };
                let properties = NaryProperties {
                    character: Some(Sign::from(*sign)),
                    limits: Some(limits.unwrap_or(usual)),
                    grow: None,
                    hide_lower: (!has_lower).then_some(true),
                    hide_upper: (!has_upper).then_some(true),
                };
                (
                    object(Kind::Nary(properties), vec![empty(), empty(), content]),
                    vec![2],
                )
            }
            Template::Delimiter { open, close, parts } => {
                let mut all = vec![content];
                all.resize_with(count(*parts), empty);
                (
                    object(
                        Kind::Delimiter(DelimiterProperties::new(*open, *close)),
                        all,
                    ),
                    vec![0],
                )
            }
            Template::Matrix {
                rows,
                columns,
                open,
                close,
            } => {
                let matrix = Matrix::new(count(*rows), count(*columns));
                bracketed(
                    object(Kind::Matrix(matrix), vec![content]),
                    *open,
                    *close,
                    0,
                )
            }
            Template::EquationArray { rows: count } => (rows(*count), vec![0]),
            Template::Cases { rows: count } => bracketed(rows(*count), Some('{'), None, 0),
            Template::Accent(sign) => {
                let character = Some(Sign::from(*sign));
                (
                    object(Kind::Accent(AccentProperties { character }), vec![content]),
                    vec![0],
                )
            }
            Template::Bar(side) => (
                object(
                    Kind::Bar(BarProperties { side: Some(*side) }),
                    vec![content],
                ),
                vec![0],
            ),
            Template::GroupCharacter { sign, side } => {
                (object(group(*sign, *side), vec![content]), vec![0])
            }
            Template::GroupWithLimit { sign, side } => {
                let inner = object(group(*sign, *side), vec![content]);
                let kind = if *side == Side::Top {
                    Kind::UpperLimit
                } else {
                    Kind::LowerLimit
                };
                (object(kind, vec![Item::from(inner).into()]), vec![0, 0])
            }
            Template::Arrow { sign, side } => {
                let other = if *side == Side::Top {
                    Side::Bottom
                } else {
                    Side::Top
                };
                let properties = GroupCharacterProperties {
                    character: Some(Sign::from(*sign)),
                    side: Some(other),
                    baseline: Some(other),
                };
                let inner = object(Kind::GroupCharacter(properties), vec![content]);
                let properties = BoxProperties {
                    operator: Some(true),
                    ..Default::default()
                };
                (
                    object(Kind::Box(properties), vec![Item::from(inner).into()]),
                    vec![0, 0],
                )
            }
            Template::Function(name) => {
                (object(Kind::Function, vec![named(name), content]), vec![1])
            }
            Template::FunctionWithLimit(name) => {
                let limit = object(Kind::LowerLimit, vec![named(name)]);
                (
                    object(Kind::Function, vec![Item::from(limit).into(), content]),
                    vec![1],
                )
            }
            Template::LowerLimit => (object(Kind::LowerLimit, vec![content]), vec![0]),
            Template::UpperLimit => (object(Kind::UpperLimit, vec![content]), vec![0]),
            Template::Box => (
                object(Kind::Box(Default::default()), vec![content]),
                vec![0],
            ),
            Template::BorderBox(properties) => (
                object(Kind::BorderBox(properties.clone()), vec![content]),
                vec![0],
            ),
            Template::Phantom(properties) => (
                object(Kind::Phantom(properties.clone()), vec![content]),
                vec![0],
            ),
        }
    }
}

impl Math {
    /// Puts an object in the place of a selection, with what was selected as its base. The caret
    /// is in its first empty argument then.
    pub fn insert_template(&mut self, selection: &Selection, template: &Template) -> Position {
        let content = self.copy(selection);
        let has_content = !content.is_empty();
        let start = self.nearest(&selection.range().start);
        let (mut object, place) = template.build(content);
        if start.path.len() + Argument::from(Item::from(object.clone())).depth() > MAX_DEPTH {
            return self.nearest(&selection.focus);
        }
        if let Some(format) = self.look_at(&start).format {
            set_control(&mut object, &format, place.len());
        }
        let behind = self.insert_items(selection, vec![object.into()]);
        let whole = behind.at(behind.offset.saturating_sub(1));
        // The caret goes to the first empty place that is not in what was selected.
        let content = place
            .iter()
            .fold(whole.clone(), |at, argument| at.inside(*argument, 0))
            .path;
        let mut at = self.next(&whole);
        while let Some(inner) = at.filter(|inner| *inner < behind) {
            let is_selected = has_content && inner.path.starts_with(&content);
            if !is_selected && self.argument(&inner).is_some_and(Argument::is_empty) {
                return inner;
            }
            at = self.next(&inner);
        }
        behind
    }
}

/// Gives a new object the formatting of the text around it.
fn set_control(object: &mut MathObject, format: &ferroui_openxml::Element, levels: usize) {
    object.control = Some(control_with(format));
    if levels > 1 {
        for item in object
            .arguments
            .iter_mut()
            .flat_map(|argument| &mut argument.items)
        {
            if let Item::Object(inner) = item {
                set_control(inner, format, levels - 1);
            }
        }
    }
}
