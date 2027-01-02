//! The galleries for equations: whole ones, signs, and the structures they are built of.

use super::gallery::{Choice, Gallery};
use super::EditorFlyout as F;
use crate::commands::EditorCommand as C;
use crate::editor::PresentationEditor;
use ferroui_base::media::{Color, SolidColorBrush};
use ferroui_controls::documents::TextElement;
use ferroui_controls_office::{equation_structures, equation_symbols, known_equations};
use ferroui_controls_office::{EquationContent, EquationGroup, EquationItem};
use ferroui_presentation::edit::Editor;
use std::rc::Rc;

/// The group of structures of a flyout.
fn structures(flyout: F) -> Option<&'static str> {
    Some(match flyout {
        F::EquationFractions => "Fractions",
        F::EquationScripts => "Scripts",
        F::EquationRadicals => "Roots",
        F::EquationIntegrals => "Integrals",
        F::EquationOperators => "Large operators",
        F::EquationBrackets => "Brackets",
        F::EquationFunctions => "Functions",
        F::EquationAccents => "Accents",
        F::EquationLimits => "Limits and logarithms",
        F::EquationArrows => "Operators",
        F::EquationMatrices => "Matrices",
        _ => return None,
    })
}

/// Puts an item at the caret of an equation. Outside of an equation it begins one.
fn insert(editor: &mut Editor, item: &EquationItem) -> bool {
    match &item.content {
        EquationContent::Template(template) => editor.insert_equation_template(template),
        EquationContent::Sign(sign) => editor.insert_equation_sign(sign),
        EquationContent::Ready(_) => editor.insert_equation(Some(item.math())),
    }
}

fn choices(editor: &PresentationEditor, group: EquationGroup) -> Vec<Choice> {
    let Some(renderer) = editor.session().map(|session| session.renderer()) else { return Vec::new() };
    let foreground = TextElement::get_foreground(editor);
    let brush = foreground.as_ref().and_then(|brush| brush.as_any().downcast_ref::<SolidColorBrush>());
    let color = brush.map_or(Color::from_rgb(0, 0, 0), |brush| brush.color());
    let choice = |item: EquationItem| {
        let renderer = Rc::clone(&renderer);
        let tile = item.tile(color, move |math, options| Some(renderer.math_context().lay_out(math, options)));
        Choice::new(tile.name, tile.draw, move |editor: &mut Editor| {
            insert(editor, &item);
        })
    };
    group.items.into_iter().map(choice).collect()
}

pub(super) fn gallery(editor: &PresentationEditor, flyout: F) -> Option<Gallery> {
    match flyout {
        F::Equations => {
            let known = known_equations();
            let gallery = Gallery::new((240.0, 52.0), 1).part("Built-In", choices(editor, known));
            Some(gallery.rows(&[C::InsertEquation]).without_preview())
        }
        F::EquationSymbols => {
            let mut gallery = Gallery::new((30.0, 30.0), 12).without_preview();
            gallery.spacing = 1.0;
            let groups = equation_symbols().into_iter();
            Some(groups.fold(gallery, |gallery, group| gallery.part(group.name, choices(editor, group))))
        }
        _ => {
            let name = structures(flyout)?;
            let group = equation_structures().into_iter().find(|group| group.name == name)?;
            Some(Gallery::new((62.0, 56.0), 4).part(name, choices(editor, group)).without_preview())
        }
    }
}
