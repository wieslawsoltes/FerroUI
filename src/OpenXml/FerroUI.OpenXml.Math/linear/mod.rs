//! The linear format of equations, in which Word has them typed in: `a/b`, `x^2`, `√(a+b)`,
//! `∑_(i=1)^n▒i`. It is described in the Unicode Technical Note 28.
//!
//! What the format has no notation for is left out when an equation is written: the alignment of
//! the columns of a matrix, the distances of rows, separators of brackets that are not `|`.

mod parse;
mod tokens;
mod write;

use crate::model::{
    Argument, EquationArrayProperties, Item, Kind, Math, MathObject, Run, MAX_DEPTH,
};
use parse::Parser;
use tokens::Tokens;

impl Argument {
    /// Reads the linear format. Every text has a meaning: what can not be built up is text.
    pub fn from_linear(text: &str) -> Self {
        let parser = Parser::new(Tokens::read(text), false);
        let has_number = parser.has_number();
        let mut argument = Argument::from(parser.all());
        if has_number {
            // The number of an equation is at the margin, for which the equation is an array.
            let properties = EquationArrayProperties {
                full_width: Some(true),
                ..Default::default()
            };
            argument = Item::from(MathObject::new(
                Kind::EquationArray(properties),
                vec![argument],
            ))
            .into();
        }
        if argument.depth() > MAX_DEPTH {
            return Item::from(Run::new(text)).into();
        }
        argument
    }

    /// The argument in the linear format.
    pub fn to_linear(&self) -> String {
        write::write(self)
    }

    /// How deep arguments are in each other. One with text only has a depth of 1.
    pub fn depth(&self) -> usize {
        let inner = self
            .items
            .iter()
            .filter_map(Item::object)
            .flat_map(|object| &object.arguments);
        1 + inner.map(Argument::depth).max().unwrap_or(0)
    }
}

impl Math {
    /// Reads the linear format, with an equation in each line.
    pub fn from_linear(text: &str, is_display: bool) -> Self {
        let equations = text.lines().map(Argument::from_linear).collect::<Vec<_>>();
        let mut math = Math::new(Argument::default(), is_display);
        if !equations.is_empty() {
            math.equations = equations;
        }
        math
    }

    /// The equations in the linear format, each on a line.
    pub fn to_linear(&self) -> String {
        self.equations
            .iter()
            .map(Argument::to_linear)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Builds up what was typed. `is_space` is set when a space ends it, which also builds an
/// operator or a function that has no operand yet. `None` when there is nothing to build.
pub(crate) fn build_up(items: &[Item], is_space: bool) -> Option<Vec<Item>> {
    let built = Parser::new(Tokens::of_items(items), is_space).all();
    let count = |items: &[Item]| {
        items
            .iter()
            .filter(|item| matches!(item, Item::Object(_)))
            .count()
    };
    // An object that took others in leaves fewer of them, so the lengths are compared as well.
    let length = |items: &[Item]| items.iter().map(Item::length).sum::<usize>();
    (count(&built) != count(items) || length(&built) != length(items)).then_some(built)
}
