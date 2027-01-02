//! Equations.

use super::{Level, Reader};
use crate::content::{Equation, Object};
use crate::html::math::{from_mathml, from_office};
use crate::html::tree::NodeId;
use std::sync::Arc;

impl Reader<'_> {
    /// Adds an equation in MathML. Says whether there is one.
    pub(super) fn add_math(&mut self, node: NodeId, level: &Level) -> bool {
        let Some(element) = from_mathml(self.tree, node) else {
            return false;
        };
        let equation = Equation {
            element: Arc::new(element),
        };
        let is_display = equation.is_display();
        if is_display {
            self.end_paragraph();
        }
        self.add_object(Object::Equation(equation), &level.look.run, level);
        if is_display {
            self.end_paragraph();
        }
        true
    }

    /// Adds an equation that Word wrote.
    pub(super) fn add_office_math(&mut self, node: NodeId, level: &Level) {
        if let Some(element) = from_office(self.tree, node) {
            let equation = Equation {
                element: Arc::new(element),
            };
            self.add_object(Object::Equation(equation), &level.look.run, level);
        }
    }
}
