//! What screen readers and other programs that help people find in slides: every shape with its
//! name and its text, and every slide of a list.

mod text;

use crate::canvas::SlideCanvas;
use crate::show::ShowSurface;
use crate::slide_list::SlideListPanel;
use ferroui_base::{Rect, Ref, WeakRef};
use ferroui_controls::automation::peers::{AutomationControlType, AutomationPeer};
use ferroui_controls::Control;
use ferroui_controls_office::{AutomationParts, AutomationText, PartChoice, PartState, PartsAutomationPeer};
use ferroui_drawingml::table::CellRange;
use ferroui_drawingml::text::{TextPosition, TextRange};
use ferroui_presentation::edit::{Editor, Selection, TextPlace, TextSelection};
use ferroui_presentation::model::{Shape, ShapeContent, SheetRef};
use ferroui_presentation::render::{LaidShape, LaidSheet};
use std::rc::Rc;

/// The key of a cell has the number of the cell, from one on, over the identifier of its table.
const CELL: u32 = 32;

/// How a sheet is called, such as "Slide 3: Plans".
pub(crate) fn sheet_name(editor: &Editor, view: SheetRef) -> String {
    let document = editor.document();
    let (kind, title) = match view {
        SheetRef::Slide(index) | SheetRef::Notes(index) => {
            let number = i64::from(document.first_number()) + index as i64;
            let kind = if matches!(view, SheetRef::Slide(_)) { "Slide" } else { "Notes of Slide" };
            let title = (index < document.slide_count()).then(|| document.slide(index).title()).flatten();
            (format!("{kind} {number}"), title)
        }
        SheetRef::Layout(..) => ("Layout".to_owned(), document.sheet(view).map(|sheet| sheet.name.clone())),
        SheetRef::Master(_) => ("Slide Master".to_owned(), None),
        SheetRef::NotesMaster => ("Notes Master".to_owned(), None),
        SheetRef::HandoutMaster => ("Handout Master".to_owned(), None),
    };
    match title.as_deref().map(one_line).filter(|title| !title.is_empty()) {
        Some(title) => format!("{kind}: {title}"),
        None => kind,
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_label(text: &Option<impl AsRef<str>>) -> Option<String> {
    text.as_ref().map(|text| text.as_ref().trim().to_owned()).filter(|text| !text.is_empty())
}

/// The shapes and cells of a part.
fn children(sheet: &LaidSheet, of: Option<u64>, is_show: bool) -> Vec<u64> {
    let of_shapes = |shapes: &[Rc<LaidShape>]| {
        let shapes = shapes.iter().filter(|laid| !is_show || !laid.is_left_out && is_told(laid));
        shapes.map(|laid| u64::from(laid.shape.id)).collect()
    };
    let Some(of) = of else { return of_shapes(&sheet.shapes) };
    let Some(laid) = (of >> CELL == 0).then(|| sheet.shape(of as u32)).flatten() else { return Vec::new() };
    match &laid.table {
        Some(table) => (1..=table.cells.len() as u64).map(|cell| cell << CELL | of).collect(),
        None if laid.shape.is_group() => of_shapes(&laid.children),
        None => Vec::new(),
    }
}

/// Whether a shape says something in a show: lines and areas are only there to be seen.
fn is_told(laid: &LaidShape) -> bool {
    let shape = &laid.shape;
    let has_text = shape.text.as_ref().is_some_and(|text| !text.text().trim().is_empty());
    let is_drawn = matches!(shape.content, ShapeContent::Shape | ShapeContent::Connector);
    has_text || !is_drawn || is_label(&shape.description).is_some()
}

fn kind_of(shape: &Shape, is_show: bool) -> AutomationControlType {
    match &shape.content {
        ShapeContent::Shape if is_show => AutomationControlType::Text,
        ShapeContent::Shape => AutomationControlType::Edit,
        ShapeContent::Connector => AutomationControlType::Separator,
        ShapeContent::Group(_) | ShapeContent::Diagram(_) => AutomationControlType::Group,
        ShapeContent::Table(_) => AutomationControlType::Table,
        _ => AutomationControlType::Image,
    }
}

fn state(sheet: &LaidSheet, part: u64, selection: Option<&Selection>) -> Option<PartState> {
    let id = part as u32;
    let laid = sheet.shape(id)?;
    let shape = &laid.shape;
    let single = selection.filter(|selection| selection.single() == Some(id));
    if part >> CELL > 0 {
        let cell = laid.table.as_ref()?.cells.get((part >> CELL) as usize - 1)?;
        let ShapeContent::Table(table) = &shape.content else { return None };
        let (row, column) = (cell.range.row, cell.range.column);
        let text = table.cell(row, column)?.text.as_ref().map(|text| text.text()).unwrap_or_default();
        let is_selected = single.and_then(|selection| selection.cells).is_some_and(|cells| cells.contains(row, column));
        return Some(PartState {
            kind: AutomationControlType::DataItem,
            name: match &*one_line(&text) {
                "" => format!("Row {}, Column {}", row + 1, column + 1),
                text => text.to_owned(),
            },
            description: Some(format!("Row {}, Column {}", row + 1, column + 1)),
            value: Some(text),
            bounds: bounds_of(sheet, part)?,
            is_selected: selection.map(|_| is_selected),
        });
    }
    let text = shape.text.as_ref().map(|text| text.text());
    let description = is_label(&shape.description);
    let name = match selection {
        // In a show nobody wants to know how the shape is called.
        None => text.as_deref().map(one_line).filter(|text| !text.is_empty()).or_else(|| description.clone()),
        Some(_) => None,
    };
    let kind = kind_of(shape, selection.is_none());
    Some(PartState {
        kind,
        name: name.or_else(|| is_label(&Some(&shape.name))).unwrap_or_else(|| "Shape".to_owned()),
        description,
        value: match kind {
            AutomationControlType::Edit => Some(text.unwrap_or_default()),
            _ => text,
        },
        bounds: laid.bounds(),
        is_selected: selection.map(|selection| selection.shapes.contains(&id)),
    })
}

/// Where a part is on the sheet.
fn bounds_of(sheet: &LaidSheet, part: u64) -> Option<Rect> {
    let laid = sheet.shape(part as u32)?;
    match part >> CELL {
        0 => Some(laid.bounds()),
        cell => Some(laid.table.as_ref()?.cells.get(cell as usize - 1)?.bounds.transform_to_aabb(laid.to_sheet())),
    }
}

struct CanvasParts {
    canvas: WeakRef<SlideCanvas>,
    reading: text::KeptReading,
}

/// The peer of a canvas: the sheet, with its shapes in the order in which they are read.
pub(crate) fn canvas_peer(canvas: &SlideCanvas) -> Ref<AutomationPeer> {
    let parts = CanvasParts::new(canvas);
    PartsAutomationPeer::new(canvas, AutomationControlType::Document, parts).upcast()
}

impl CanvasParts {
    fn new(canvas: &SlideCanvas) -> Rc<Self> {
        Rc::new(Self { canvas: canvas.to_ref().downgrade(), reading: Default::default() })
    }

    fn place(canvas: &SlideCanvas, part: u64) -> Option<TextPlace> {
        let shape = part as u32;
        let laid = canvas.laid()?;
        let laid = laid.shape(shape)?;
        let cell = match part >> CELL {
            0 => None,
            cell => {
                let range = laid.table.as_ref()?.cells.get(cell as usize - 1)?.range;
                Some((range.row, range.column))
            }
        };
        let has_text = cell.is_some() || matches!(laid.shape.content, ShapeContent::Shape);
        has_text.then_some(TextPlace { shape, cell })
    }
}

impl AutomationParts for CanvasParts {
    fn name(&self) -> Option<String> {
        let session = self.canvas.upgrade()?.session()?;
        Some(session.read(|editor| sheet_name(editor, editor.view())))
    }

    fn parts(&self, of: Option<u64>) -> Vec<u64> {
        let sheet = self.canvas.upgrade().and_then(|canvas| canvas.laid());
        sheet.map(|sheet| children(&sheet, of, false)).unwrap_or_default()
    }

    fn state(&self, part: u64) -> Option<PartState> {
        let canvas = self.canvas.upgrade()?;
        let (sheet, session) = (canvas.laid()?, canvas.session()?);
        let state = session.read(|editor| state(&sheet, part, Some(editor.selection())))?;
        Some(PartState { bounds: canvas.to_canvas_rect(state.bounds), ..state })
    }

    fn selects_several(&self) -> bool {
        true
    }

    fn choose(&self, part: u64, choice: PartChoice) -> bool {
        let Some((canvas, session)) =
            self.canvas.upgrade().and_then(|canvas| Some((canvas.clone(), canvas.session()?)))
        else {
            return false;
        };
        let (id, place) = (part as u32, Self::place(&canvas, part));
        session.edit(|editor| {
            let mut shapes = editor.selection().shapes.clone();
            let selection = match (choice, place) {
                (PartChoice::Only, Some(TextPlace { cell: Some((row, column)), .. })) => {
                    Selection::cells(id, CellRange::cell(row, column))
                }
                _ if part >> CELL > 0 => return false,
                (PartChoice::Only, _) => Selection::shape(id),
                (PartChoice::Add, _) => {
                    shapes.retain(|shape| *shape != id);
                    shapes.push(id);
                    Selection::shapes(shapes)
                }
                (PartChoice::Remove, _) => {
                    shapes.retain(|shape| *shape != id);
                    Selection::shapes(shapes)
                }
            };
            editor.select(selection);
            true
        })
    }

    fn can_set_value(&self, part: u64) -> bool {
        self.canvas.upgrade().is_some_and(|canvas| !canvas.is_read_only() && Self::place(&canvas, part).is_some())
    }

    fn set_value(&self, part: u64, value: &str) -> bool {
        let Some(canvas) = self.canvas.upgrade().filter(|canvas| !canvas.is_read_only()) else { return false };
        let (Some(session), Some(place)) = (canvas.session(), Self::place(&canvas, part)) else { return false };
        session.edit(|editor| {
            let before = editor.selection().clone();
            let end = editor.text_body(place).map_or_else(TextPosition::default, |body| body.end());
            let all = TextRange::new(TextPosition::default(), end);
            editor.select(Selection::text(place, TextSelection::range(all)));
            let is_done = match value.is_empty() {
                true => all.is_empty() || editor.delete_text(true, false),
                false => editor.insert_text(value),
            };
            editor.select(before);
            is_done
        })
    }

    fn bring_into_view(&self, part: u64) {
        if let (Some(canvas), Some(state)) = (self.canvas.upgrade(), self.state(part)) {
            canvas.bring_into_view_rect(state.bounds);
        }
    }

    fn text(&self) -> Option<Rc<dyn AutomationText>> {
        Some(Self::new(&*self.canvas.upgrade()?))
    }
}

struct ShowParts(WeakRef<ShowSurface>);

/// The peer of a slide in a show, with everything on it that says something.
pub(crate) fn show_peer(surface: &ShowSurface) -> Ref<AutomationPeer> {
    let parts = Rc::new(ShowParts(surface.to_ref().downgrade()));
    PartsAutomationPeer::new(surface, AutomationControlType::Document, parts).upcast()
}

impl AutomationParts for ShowParts {
    fn name(&self) -> Option<String> {
        let sheet = self.0.upgrade()?.sheet()?;
        let title = sheet.context.sheet.title().map(|title| one_line(&title)).filter(|title| !title.is_empty());
        Some(title.map_or_else(|| "Slide".to_owned(), |title| format!("Slide: {title}")))
    }

    fn parts(&self, of: Option<u64>) -> Vec<u64> {
        let sheet = self.0.upgrade().and_then(|surface| surface.sheet());
        sheet.map(|sheet| children(&sheet, of, true)).unwrap_or_default()
    }

    fn state(&self, part: u64) -> Option<PartState> {
        state(&*self.0.upgrade()?.sheet()?, part, None)
    }
}

struct ListParts(WeakRef<SlideListPanel>);

/// The peer of a list of slides. Every slide is in it, and not only those that have a control.
pub(crate) fn list_peer(panel: &SlideListPanel) -> Ref<AutomationPeer> {
    let parts = Rc::new(ListParts(panel.to_ref().downgrade()));
    PartsAutomationPeer::new(panel, AutomationControlType::List, parts).upcast()
}

impl AutomationParts for ListParts {
    fn name(&self) -> Option<String> {
        Some("Slides".to_owned())
    }

    fn parts(&self, of: Option<u64>) -> Vec<u64> {
        let panel = self.0.upgrade().filter(|_| of.is_none());
        panel.map(|panel| panel.places().into_iter().map(|(key, ..)| key).collect()).unwrap_or_default()
    }

    fn state(&self, part: u64) -> Option<PartState> {
        let panel = self.0.upgrade()?;
        let (_, view, bounds) = panel.places().into_iter().find(|(key, ..)| *key == part)?;
        let of_item = |name, description, is_selected| PartState {
            kind: AutomationControlType::ListItem,
            name,
            description,
            value: None,
            bounds,
            is_selected: Some(is_selected),
        };
        panel.session()?.read(|editor| {
            let document = editor.document();
            Some(match view {
                Ok(view @ (SheetRef::Slide(index) | SheetRef::Notes(index))) => {
                    let is_hidden = index < document.slide_count() && document.slide(index).is_hidden();
                    let description = is_hidden.then(|| "Hidden".to_owned());
                    of_item(sheet_name(editor, view), description, editor.selected_slides().contains(&index))
                }
                Ok(view) => of_item(sheet_name(editor, view), None, editor.view() == view),
                Err(number) => {
                    let sections = document.sections();
                    let section = sections.get(number)?;
                    let count = section.slides.len();
                    PartState {
                        kind: AutomationControlType::HeaderItem,
                        name: format!(
                            "Section {}, {count} {}",
                            section.name,
                            if count == 1 { "Slide" } else { "Slides" }
                        ),
                        is_selected: None,
                        ..of_item(String::new(), None, false)
                    }
                }
            })
        })
    }

    fn selects_several(&self) -> bool {
        true
    }

    fn choose(&self, part: u64, choice: PartChoice) -> bool {
        let Some(panel) = self.0.upgrade() else { return false };
        let Some((_, Ok(view), _)) = panel.places().into_iter().find(|(key, ..)| *key == part) else { return false };
        let Some(session) = panel.session() else { return false };
        session.edit(|editor| {
            let (SheetRef::Slide(index) | SheetRef::Notes(index)) = view else {
                editor.set_view(view);
                return choice == PartChoice::Only;
            };
            let mut slides = editor.selected_slides().to_vec();
            slides.retain(|slide| *slide != index);
            match choice {
                PartChoice::Only => slides = vec![index],
                PartChoice::Add => slides.push(index),
                PartChoice::Remove => {}
            }
            // One slide is always selected.
            let Some(current) = slides.last().copied() else { return false };
            editor.select_slides(&slides, current);
            true
        })
    }

    fn bring_into_view(&self, part: u64) {
        let Some(panel) = self.0.upgrade() else { return };
        if let Some((.., rect)) = panel.places().into_iter().find(|(key, ..)| *key == part) {
            panel.bring_into_view_rect(rect);
        }
    }
}

/// Tells the client that what a control shows is another now.
pub(crate) fn refresh(control: &Control) {
    PartsAutomationPeer::refresh(control);
}
