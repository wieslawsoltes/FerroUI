//! The looks of slicers.

use super::gallery::{Choice, Gallery};
use crate::editor::SpreadsheetEditor;
use crate::util::brush;
use ferroui_base::media::DrawingContext;
use ferroui_base::Rect;
use ferroui_spreadsheet_core::drawing::DrawingContent;
use ferroui_spreadsheet_rendering::{slicer_styles, SlicerColors};
use std::sync::Arc;

/// The style of a slicer that names none.
const USUAL: &str = "SlicerStyleLight1";

/// A slicer in small: its header, and buttons of which two are not chosen.
fn draw(colors: &SlicerColors, context: &mut DrawingContext, area: Rect) {
    let mut fill = |color: u32, area: Rect| {
        context.draw_rectangle(Some(&brush(color)), None, area, 0.0, 0.0, &Default::default());
    };
    let area = area.inflate(-2.0);
    fill(colors.line, area);
    let inside = area.inflate(-1.0);
    fill(colors.ground, inside);
    let header = (inside.height * 0.2).round();
    if let Some(color) = colors.header {
        fill(color, Rect { height: header, ..inside });
    }
    if let Some(color) = colors.header_line {
        fill(color, Rect::new(inside.x + 2.0, inside.y + header - 1.0, inside.width - 4.0, 1.0));
    }
    fill(colors.header_text, Rect::new(inside.x + 4.0, inside.y + header / 2.0 - 1.0, inside.width * 0.45, 1.5));
    let chosen = [(true, true), (true, true), (false, true), (true, false), (false, false)];
    let pitch = (inside.height - header - 3.0) / chosen.len() as f64;
    for (row, (is_selected, has_data)) in chosen.into_iter().enumerate() {
        let button = colors.buttons[usize::from(is_selected)][usize::from(has_data)];
        let top = inside.y + header + 2.0 + row as f64 * pitch;
        let place = Rect::new(inside.x + 3.0, top, inside.width - 6.0, pitch - 1.5);
        fill(button.line, place);
        fill(button.ground, place.inflate(-0.75));
        fill(button.text, Rect::new(place.x + 3.0, place.y + place.height / 2.0 - 0.75, place.width * 0.4, 1.5));
    }
}

pub(super) fn style_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let (session, status) = (editor.session()?, editor.status()?);
    if !status.has_slicer {
        return None;
    }
    let now = status.slicer.map(|slicer| slicer.style.unwrap_or_else(|| USUAL.into()));
    let ids = Arc::new(status.drawings);
    let mut gallery = Gallery::new("Slicer Style", (62.0, 74.0), 6);
    let names: Vec<String> = slicer_styles().collect();
    gallery = gallery.selected(names.iter().position(|name| now.as_deref() == Some(name)));
    let mut names = names.into_iter().peekable();
    for (title, kind) in [("Light", "Light"), ("Dark", "Dark"), ("Other", "Other")] {
        let mut choices = Vec::new();
        while let Some(name) = names.next_if(|name| name["SlicerStyle".len()..].starts_with(kind)) {
            let colors = session.read_workbook(|workbook| SlicerColors::of(workbook, Some(&name)));
            let (ids, style): (_, Arc<str>) = (ids.clone(), name.as_str().into());
            let tile = std::rc::Rc::new(move |context: &mut DrawingContext, area: Rect| draw(&colors, context, area));
            choices.push(Choice::new(name, tile, move |workbook, sheet, _| {
                workbook.change_drawings(sheet, &ids, |drawing| {
                    if let DrawingContent::Slicer(slicer) = &mut drawing.content {
                        Arc::make_mut(slicer).style = Some(style.clone());
                    }
                })
            }));
        }
        gallery = gallery.part(title, choices);
    }
    Some(gallery)
}
