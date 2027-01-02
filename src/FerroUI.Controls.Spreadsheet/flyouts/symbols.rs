//! Signs that keyboards lack.

use super::gallery::{Choice, Gallery};
use crate::editor::SpreadsheetEditor;
use crate::grid::CellEditMode;
use crate::util::brush;
use ferroui_base::media::{DrawingContext, FlowDirection, FontFamily, FormattedText, Typeface};
use ferroui_base::utilities::Locale;
use ferroui_base::{Point, Rect};
use ferroui_controls_office::DrawTile;
use std::rc::Rc;

const SIGNS: [(&str, &str); 6] = [
    ("Signs", "©®™°§¶†‡•…–—“”‘’«»¿¡·"),
    ("Currency", "€£¥¢₹₽₩₿"),
    ("Mathematics", "±×÷≈≠≤≥∞√∑∏∫∂∆∇∈∉∩∪⊂⊃∀∃∅"),
    ("Arrows", "←↑→↓↔↕⇐⇒⇔↩↪"),
    ("Greek", "αβγδεζηθικλμνξοπρστυφχψωΓΔΘΛΞΠΣΦΨΩ"),
    ("Shapes", "■□▪▫▲△▼▽◆◇○●◦★☆✓✔✗✘♠♣♥♦"),
];

fn sign_tile(sign: char) -> DrawTile {
    Rc::new(move |context: &mut DrawingContext, area: Rect| {
        context.draw_rectangle(Some(&brush(0xFFFF_FFFF)), None, area.inflate(-1.0), 2.0, 2.0, &Default::default());
        let family = Typeface::from(FontFamily::new("$Default"));
        let text = FormattedText::new(
            &sign.to_string(),
            Locale::UNKNOWN,
            FlowDirection::LeftToRight,
            family,
            16.0,
            Some(brush(0xFF26_2626)),
        );
        let at = Point::new(area.x + (area.width - text.width()) / 2.0, area.y + (area.height - text.height()) / 2.0);
        context.draw_text(&text, at);
    })
}

pub(super) fn gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    editor.session()?;
    let mut gallery = Gallery::new("Symbol", (30.0, 30.0), 12);
    gallery.spacing = 1.0;
    for (title, signs) in SIGNS {
        let choice = |sign: char| Choice::act(sign.to_string(), sign_tile(sign), move |editor| editor.type_sign(sign));
        gallery = gallery.part(title, signs.chars().map(choice).collect());
    }
    Some(gallery)
}

impl SpreadsheetEditor {
    /// Writes a sign at the caret, or begins a text with it.
    fn type_sign(&self, sign: char) {
        self.focus_cells();
        if self.grid().edit_mode().is_some() {
            // A box that cannot be written to keeps its text.
            let _ = self.grid().cell_box().insert_text(&sign.to_string());
        } else {
            self.grid().begin_edit(CellEditMode::Enter, Some(&sign.to_string()));
        }
    }
}
