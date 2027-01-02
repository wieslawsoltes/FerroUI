//! Copying and pasting: shapes, cells, text and slides, in one presentation and between two.

use super::diagram::take_pictures;
use super::{Editor, Selection, TextPlace, TextSelection};
use crate::model::{PasteLook, Presentation, Shape, ShapeContent, SheetRef};
use ferroui_drawingml::table::Table;
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::transform::Transform2D;
use ferroui_openxml::Result;
use std::sync::Arc;

/// What a [`Clip`] holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClipKind {
    Shapes,
    Cells,
    Text,
    Slides,
}

impl ClipKind {
    pub const ALL: [Self; 4] = [Self::Slides, Self::Shapes, Self::Cells, Self::Text];

    /// The name of the format on the clipboard of the system. What is saved there is a small
    /// presentation. The name has only letters and hyphens, which every system takes.
    pub fn format(self) -> &'static str {
        match self {
            ClipKind::Shapes => "ferroui-presentation-shapes",
            ClipKind::Cells => "ferroui-presentation-cells",
            ClipKind::Text => "ferroui-presentation-text",
            ClipKind::Slides => "ferroui-presentation-slides",
        }
    }
}

/// Something that was copied.
#[derive(Clone, Debug)]
pub struct Clip {
    kind: ClipKind,
    /// The document it is from, in the state it had.
    document: Presentation,
    from: SheetRef,
    shapes: Vec<Arc<Shape>>,
    slides: Vec<usize>,
}

impl Clip {
    /// A text from another program.
    pub fn of_text(text: &str) -> Self {
        let shape = Shape::text_box(TextBody::new(text), Default::default());
        Self {
            kind: ClipKind::Text,
            document: Presentation::new(),
            from: SheetRef::Slide(0),
            shapes: vec![Arc::new(shape)],
            slides: Vec::new(),
        }
    }

    /// Slides of a presentation.
    pub fn of_slides(document: &Presentation, slides: &[usize]) -> Self {
        Self {
            kind: ClipKind::Slides,
            document: document.clone(),
            from: SheetRef::Slide(0),
            shapes: Vec::new(),
            slides: slides.to_vec(),
        }
    }

    pub fn kind(&self) -> ClipKind {
        self.kind
    }

    /// The slides that were copied, as places in the document they are from.
    pub fn slides(&self) -> Option<(&Presentation, &[usize])> {
        (!self.slides.is_empty()).then_some((&self.document, &self.slides[..]))
    }

    /// What was copied, for programs that take nothing but text.
    pub fn text(&self) -> String {
        match self.kind {
            ClipKind::Slides => {
                let titles = self.slides.iter().filter_map(|index| self.document.slide(*index).title());
                titles.collect::<Vec<_>>().join("\n")
            }
            _ => {
                let mut texts = Vec::new();
                for shape in &self.shapes {
                    shape.visit(&mut |shape| match (&shape.content, &shape.text) {
                        (ShapeContent::Table(table), _) => texts.push(table.text()),
                        (_, Some(text)) if !text.is_empty() => texts.push(text.text()),
                        _ => {}
                    });
                }
                texts.join("\n")
            }
        }
    }

    /// The document it is from.
    pub fn document(&self) -> &Presentation {
        &self.document
    }

    /// The shapes that were copied, where they are on their sheet.
    pub fn shapes(&self) -> &[Arc<Shape>] {
        &self.shapes
    }

    /// The form of it for the clipboard of the system.
    pub fn save(&self) -> Result<Vec<u8>> {
        let mut document = self.document.clone();
        // Whoever can copy has given the password already.
        document.set_password(None);
        if self.kind == ClipKind::Slides {
            let others: Vec<usize> = (0..document.slide_count()).filter(|index| !self.slides.contains(index)).collect();
            document.delete_slides(&others);
            return document.save();
        }
        // The shapes of any sheet get a slide of their own, with the master they belong to.
        let (from, slide) = match self.from {
            SheetRef::Slide(index) => (self.from, index),
            _ => {
                let at = document.slide_count();
                let (master, layout) = match self.from {
                    SheetRef::Layout(master, layout) => (master, layout),
                    SheetRef::Master(master) => (master, 0),
                    _ => (0, 0),
                };
                document.insert_slide(at, master, layout);
                document.change_slide(at, |sheet| sheet.shapes.clear());
                (self.from, at)
            }
        };
        if from == SheetRef::Slide(slide) {
            document.change_slide(slide, |sheet| {
                sheet.shapes.clone_from(&self.shapes);
                super::shapes::clean_up(sheet);
            });
        } else {
            document.import_shapes(&self.document, from, &self.shapes, SheetRef::Slide(slide), PasteLook::Destination);
        }
        let others: Vec<usize> = (0..document.slide_count()).filter(|index| *index != slide).collect();
        document.delete_slides(&others);
        document.save()
    }

    pub fn open(kind: ClipKind, bytes: impl Into<Arc<[u8]>>) -> Result<Self> {
        let document = Presentation::open(bytes)?;
        let from = SheetRef::Slide(0);
        let shapes = if kind == ClipKind::Slides { Vec::new() } else { document.slide(0).shapes.clone() };
        let slides = (0..document.slide_count()).collect();
        Ok(Self { kind, document, from, shapes, slides })
    }
}

/// How far a copy is from its original on the same slide, in EMU.
const STEP: i64 = 152_400;

impl Editor {
    /// What is selected, to paste it somewhere else.
    pub fn copy(&self) -> Option<Clip> {
        let sheet = self.sheet();
        let document = std::cell::RefCell::new(self.document().clone());
        let clip = |kind, shapes| Clip {
            kind,
            document: document.borrow().clone(),
            from: self.view(),
            shapes,
            slides: Vec::new(),
        };
        if self.is_in_equation() {
            let shape = Shape::text_box(self.copy_in_equation()?, Default::default());
            return Some(clip(ClipKind::Text, vec![Arc::new(shape)]));
        }
        if let Some((_, selection, body)) = self.edited_text() {
            let range = selection.to_range();
            if range.is_empty() {
                return None;
            }
            let mut text = TextBody::new("");
            text.paragraphs = body.slice(range);
            return Some(clip(ClipKind::Text, vec![Arc::new(Shape::text_box(text, Default::default()))]));
        }
        if let Some((id, table, Some(cells))) = self.selected_table() {
            let mut shape = Shape::clone(sheet.shape(id)?);
            shape.content = ShapeContent::Table(Arc::new(table.slice(cells)));
            return Some(clip(ClipKind::Cells, vec![Arc::new(shape)]));
        }
        let mut selected = self.selected();
        if selected.is_empty() {
            return None;
        }
        // In the order they lie on each other, wherever the clicks were.
        let mut order = Vec::new();
        sheet.visit(&mut |shape| order.push(shape.id));
        selected.sort_by_key(|laid| order.iter().position(|id| *id == laid.shape.id));
        let shapes = selected.iter().map(|laid| {
            let mut shape = Shape::clone(&laid.shape);
            if sheet.path(shape.id).len() > 1 {
                // The place on the sheet, and not the one in the group.
                let bounds = laid.to_sheet();
                let center = laid.size() / 2.0;
                let center = ferroui_geometry::Point::new(center.width, center.height) * bounds;
                let mut place: Transform2D = laid.transform;
                place.bounds.x = ferroui_openxml::units::pixels_to_emu(center.x) - place.bounds.width / 2;
                place.bounds.y = ferroui_openxml::units::pixels_to_emu(center.y) - place.bounds.height / 2;
                let angle = bounds.m12.atan2(bounds.m11).to_degrees();
                let is_mirrored = bounds.m11 * bounds.m22 - bounds.m12 * bounds.m21 < 0.0;
                if !is_mirrored {
                    (place.flips_horizontally, place.flips_vertically) = (false, false);
                    place.set_rotation_degrees(angle);
                }
                place.children = shape.transform().and_then(|own| own.children);
                shape.set_transform(Some(place));
            }
            if let (Some(_), Some(frame)) = (shape.diagram_point(), sheet.path(shape.id).iter().rev().nth(1)) {
                // A shape of SmartArt is one of its own when it is copied.
                let images = frame.diagram().and_then(|frame| frame.images.clone());
                let package = self.document().package();
                shape = shape.out_of_diagram();
                document.borrow_mut().change_sheet(self.view(), |sheet| {
                    take_pictures(&mut shape, package, images.as_deref(), sheet);
                });
            }
            Arc::new(shape)
        });
        let shapes = shapes.collect();
        Some(clip(ClipKind::Shapes, shapes))
    }

    /// The selected slides, to paste them somewhere else.
    pub fn copy_slides(&self) -> Option<Clip> {
        let slides = self.selected_slides().to_vec();
        (!slides.is_empty()).then(|| Clip {
            kind: ClipKind::Slides,
            document: self.document().clone(),
            from: self.view(),
            shapes: Vec::new(),
            slides,
        })
    }

    pub fn cut(&mut self) -> Option<Clip> {
        let clip = self.copy()?;
        self.run("Cut", None, |editor| editor.delete()).then_some(clip)
    }

    pub fn cut_slides(&mut self) -> Option<Clip> {
        let clip = self.copy_slides()?;
        self.run("Cut", None, |editor| editor.delete_slides()).then_some(clip)
    }

    pub fn paste(&mut self, clip: &Clip, look: PasteLook) -> bool {
        self.run("Paste", None, |editor| match clip.kind {
            ClipKind::Slides => {
                let at = editor.selected_slides().last().map_or(0, |last| last + 1);
                editor.paste_slides(clip, at, look)
            }
            ClipKind::Text => editor.paste_body(clip, look),
            ClipKind::Cells if editor.selected_table().is_some() => editor.paste_cells(clip),
            ClipKind::Cells | ClipKind::Shapes => editor.paste_shapes(clip, look, None),
        })
    }

    /// Inserts copied slides in front of the one at `at`.
    pub fn paste_slides(&mut self, clip: &Clip, at: usize, look: PasteLook) -> bool {
        self.run("Paste", None, |editor| {
            let range = editor.state.document.import_slides(&clip.document, &clip.slides, at, look);
            editor.touch();
            let (slides, first) = (range.clone().collect::<Vec<_>>(), range.start);
            if slides.is_empty() {
                return false;
            }
            editor.state.view = SheetRef::Slide(first);
            editor.state.slides = slides;
            editor.state.selection = Selection::default();
            true
        })
    }

    /// Puts shapes on the sheet, by a distance from where they were.
    fn paste_shapes(&mut self, clip: &Clip, look: PasteLook, offset: Option<(i64, i64)>) -> bool {
        let view = self.view();
        let mut offset = offset.unwrap_or((0, 0));
        let places: Vec<Transform2D> = clip
            .shapes
            .iter()
            .filter_map(|shape| {
                let sheet = clip.document.sheet(clip.from)?;
                clip.document.context(&sheet).transform(shape)
            })
            .collect();
        // Next to what is there already, and not exactly on it.
        let sheet = self.sheet();
        let context = self.document().context(&sheet);
        let taken: Vec<Transform2D> = sheet.shapes.iter().filter_map(|shape| context.transform(shape)).collect();
        let is_taken = |offset: (i64, i64)| {
            places.iter().any(|place| {
                let mut bounds = place.bounds;
                (bounds.x, bounds.y) = (bounds.x + offset.0, bounds.y + offset.1);
                taken.iter().any(|taken| taken.bounds == bounds)
            })
        };
        while is_taken(offset) {
            (offset.0, offset.1) = (offset.0 + STEP, offset.1 + STEP);
        }
        let added = self.state.document.import_shapes(&clip.document, clip.from, &clip.shapes, view, look);
        self.touch();
        if offset != (0, 0) {
            let laid = self.laid();
            let moved = added.iter().filter_map(|id| {
                let mut place = laid.shape(*id)?.transform;
                (place.bounds.x, place.bounds.y) = (place.bounds.x + offset.0, place.bounds.y + offset.1);
                Some((*id, place))
            });
            let moved: Vec<_> = moved.collect();
            self.place_only(&moved);
        }
        let is_changed = !added.is_empty();
        self.state.selection = Selection::shapes(added);
        is_changed
    }

    /// Copies the selected shapes next to them. When the last copy was moved, the next one is as far
    /// from it again.
    pub fn duplicate(&mut self) -> bool {
        if self.diagram_node().is_some() {
            return self.duplicate_diagram_node();
        }
        let selected = self.state.selection.shapes.clone();
        if self.state.selection.text.is_some() && selected.len() == 1 {
            self.leave_text();
        }
        let Some(clip) = Editor::copy_shapes(self) else { return false };
        let laid = self.laid();
        let bounds = |id: u32| Some(laid.shape(id)?.bounds());
        let moved =
            self.duplicated.as_ref().filter(|(_, copies)| *copies == selected).and_then(|(originals, copies)| {
                let (one, two) = (bounds(*originals.first()?)?, bounds(*copies.first()?)?);
                let emu = ferroui_openxml::units::pixels_to_emu;
                Some((emu(two.x - one.x), emu(two.y - one.y)))
            });
        let offset = moved.filter(|moved| *moved != (0, 0)).unwrap_or((STEP, STEP));
        let is_changed =
            self.run("Duplicate", None, |editor| editor.paste_shapes(&clip, PasteLook::Destination, Some(offset)));
        if is_changed {
            self.duplicated = Some((selected, self.state.selection.shapes.clone()));
        }
        is_changed
    }

    fn copy_shapes(&self) -> Option<Clip> {
        self.copy().filter(|clip| clip.kind == ClipKind::Shapes)
    }

    /// Puts copied text at the caret, over the selection, or into a box of its own.
    fn paste_body(&mut self, clip: &Clip, look: PasteLook) -> bool {
        let Some(body) = clip.shapes.first().and_then(|shape| shape.text.clone()) else { return false };
        let body = self.state.document.import_text(&clip.document, clip.from, &body, self.view());
        self.touch();
        let _ = look;
        if self.is_in_equation() {
            return self.paste_in_equation(&body);
        }
        if self.state.selection.text.is_none() && !self.edit_selected(false) {
            return self.insert_box(body);
        }
        let Some((place, selection, _)) = self.edited_text() else { return false };
        let end = self.change_body(place, |text| {
            let at = text.delete(selection.to_range());
            text.insert_paragraphs(at, &body.paragraphs)
        });
        self.state.selection.text = end.map(TextSelection::caret);
        end.is_some()
    }

    /// A new box with a text, in the middle of the slide and as wide as half of it at most.
    fn insert_box(&mut self, body: TextBody) -> bool {
        let width = self.document().sheet_size(self.view()).0 / 2;
        let bounds = self.middle((width, 369_332));
        let mut shape = Shape::drawn_text_box(bounds, true);
        shape.text_mut().paragraphs.clone_from(&body.paragraphs);
        let Some(id) = self.insert_shape("Paste", shape, "TextBox") else { return false };
        self.fit(&[id]);
        true
    }

    /// Pastes text of another program. Lines are paragraphs; with cells selected, tabs divide it
    /// into cells.
    pub fn paste_text(&mut self, text: &str) -> bool {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let text: String =
            text.chars().filter(|one| !one.is_control() || matches!(one, '\n' | '\t' | '\u{B}')).collect();
        if text.is_empty() {
            return false;
        }
        self.run("Paste", None, |editor| {
            if editor.state.selection.text.is_some() {
                return editor.insert_text(&text);
            }
            if editor.selected_table().is_some_and(|(_, _, cells)| cells.is_some()) && text.contains('\t') {
                let lines: Vec<Vec<&str>> =
                    text.trim_end_matches('\n').split('\n').map(|line| line.split('\t').collect()).collect();
                let columns = lines.iter().map(Vec::len).max().unwrap_or(1);
                let mut table = Table::new(lines.len(), columns, 1, "");
                for (row, line) in lines.iter().enumerate() {
                    for (column, text) in line.iter().enumerate() {
                        if let Some(cell) = table.cell_mut(row, column) {
                            cell.text = Some(Arc::new(TextBody::new(text)));
                        }
                    }
                }
                return editor.put_cells(&table, true);
            }
            if editor.edit_selected(false) {
                return editor.insert_text(&text);
            }
            editor.insert_box(TextBody::new(text.trim_end_matches('\n')))
        })
    }

    fn paste_cells(&mut self, clip: &Clip) -> bool {
        let Some(ShapeContent::Table(cells)) = clip.shapes.first().map(|shape| shape.content.clone()) else {
            return false;
        };
        self.put_cells(&cells, false)
    }

    /// Puts cells over those from the selected one on. With `only_text` they keep their look.
    fn put_cells(&mut self, cells: &Table, only_text: bool) -> bool {
        let Some((id, _, at)) = self.selected_table() else { return false };
        let at = at.unwrap_or(ferroui_drawingml::table::CellRange::cell(0, 0));
        let range = self.change_sheet(|sheet| {
            sheet.change_shape(id, |shape| {
                let ShapeContent::Table(table) = &mut shape.content else { return None };
                let table = Arc::make_mut(table);
                if !only_text {
                    return Some(table.paste(at.row, at.column, cells));
                }
                let (rows, columns) = (table.rows.len(), table.columns.len());
                for (row, line) in cells.rows.iter().enumerate().take(rows.saturating_sub(at.row)) {
                    for (column, cell) in line.cells.iter().enumerate().take(columns.saturating_sub(at.column)) {
                        let text = cell.text.as_ref().map(|text| text.text()).unwrap_or_default();
                        if let Some(own) = table.cell_mut(at.row + row, at.column + column) {
                            let own = own.text_mut();
                            let start = own.delete(own.all());
                            own.insert(start, &text, None);
                        }
                    }
                }
                Some(ferroui_drawingml::table::CellRange {
                    rows: cells.rows.len().min(rows - at.row),
                    columns: cells.columns.len().min(columns - at.column),
                    ..at
                })
            })
        });
        let Some(range) = range.flatten().flatten() else { return false };
        self.state.selection = Selection::cells(id, range);
        self.fit(&[id]);
        true
    }

    /// Takes the look of what is selected, to [give it](Self::paste_format) to something else.
    pub fn copy_format(&self) -> Option<CopiedFormat> {
        let format = self.text_format();
        if self.state.selection.text.is_some() {
            let (_, selection, _) = self.edited_text()?;
            let paragraph = (selection.is_caret() || selection.anchor.paragraph != selection.focus.paragraph)
                .then(|| format.paragraph.clone());
            return Some(CopiedFormat { shape: None, characters: format.characters, paragraph });
        }
        let laid = self.laid();
        let shape = laid.shape(*self.state.selection.shapes.first()?)?;
        let mut look = Shape::clone(&shape.shape);
        let seen = &shape.appearance;
        let own = |fill: &ferroui_drawingml::properties::Styled<ferroui_drawingml::fill::Fill>| fill.value.clone();
        if look.style.is_none() {
            let properties = look.properties_mut();
            properties.fill = properties.fill.clone().or(seen.fill.as_ref().map(own));
        }
        Some(CopiedFormat {
            shape: Some(Box::new(look)),
            characters: format.characters,
            paragraph: Some(format.paragraph),
        })
    }

    /// Gives what is selected the look of something else.
    pub fn paste_format(&mut self, format: &CopiedFormat) -> bool {
        self.run("Format Painter", None, |editor| {
            let is_text = editor.state.selection.text.is_some();
            if let (Some(look), false) = (&format.shape, is_text) {
                editor.change_shapes("Format Painter", |shape, _| {
                    if matches!(shape.content, ShapeContent::Table(_)) {
                        return;
                    }
                    shape.style.clone_from(&look.style);
                    let (own, look) = (shape.properties_mut(), &look.properties);
                    own.fill.clone_from(&look.fill);
                    own.line.clone_from(&look.line);
                    own.effects.clone_from(&look.effects);
                    (own.scene, own.shape) = (look.scene.clone(), look.shape.clone());
                });
            }
            let characters = editor.change_characters("Format Painter", |own, _| {
                let (click, hover) = (own.click.take(), own.hover.take());
                own.apply(&format.characters);
                (own.click, own.hover) = (click, hover);
            });
            if let Some(paragraph) = &format.paragraph {
                editor.change_paragraphs("Format Painter", |own, _| {
                    let level = own.level;
                    own.apply(paragraph);
                    own.level = level;
                });
            }
            characters || !is_text
        })
    }

    /// The place of the text with the caret, for a control that has to know where to drop text.
    pub fn text_place(&self) -> Option<TextPlace> {
        self.state.selection.text_place()
    }
}

/// The look of a shape or of a text, for the format painter.
#[derive(Clone, Debug)]
pub struct CopiedFormat {
    shape: Option<Box<Shape>>,
    characters: ferroui_drawingml::text::CharacterProperties,
    paragraph: Option<ferroui_drawingml::text::ParagraphProperties>,
}
