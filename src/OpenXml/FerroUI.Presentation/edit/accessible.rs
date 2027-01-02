//! What makes a presentation hard to use for those who do not see it, or not well.

use super::{Editor, Selection, TextPlace};
use crate::model::{Placeholder, PlaceholderKind, Shape, ShapeContent, SheetRef};
use crate::render::{LaidShape, LaidSheet};
use ferroui_drawingml::color::Rgba;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::Styled;
use ferroui_drawingml::text::TextBody;
use ferroui_geometry::Point;
use rustc_hash::FxHashMap;
use std::rc::Rc;

/// How much something is in the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IssueLevel {
    /// Someone cannot use it at all.
    Error,
    /// Someone finds it hard.
    Warning,
    /// It works, and could be better.
    Tip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IssueKind {
    /// A picture, a chart or a drawing that no text describes.
    NoDescription,
    /// A table whose first row is not marked as the names of its columns.
    NoHeaderRow,
    NoSlideTitle,
    /// Text whose color is close to the one behind it.
    LowContrast,
    /// A title that another slide before it has too.
    SameTitle,
}

impl IssueKind {
    pub fn level(self) -> IssueLevel {
        match self {
            Self::NoDescription | Self::NoHeaderRow | Self::NoSlideTitle => IssueLevel::Error,
            Self::LowContrast => IssueLevel::Warning,
            Self::SameTitle => IssueLevel::Tip,
        }
    }
}

/// Something that [`Editor::accessibility_issues`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessibilityIssue {
    pub kind: IssueKind,
    pub slide: usize,
    /// The shape on the slide that it is about.
    pub shape: Option<u32>,
    /// The name of the shape, or the title of the slide.
    pub name: String,
}

/// The contrast that text needs, and the one that is enough for large text (WCAG 2.1, 1.4.3).
const CONTRAST: f64 = 4.5;
const CONTRAST_LARGE: f64 = 3.0;
/// From which size on text is large, in hundredths of a point, and bold text.
const LARGE: i32 = 1_800;
const LARGE_BOLD: i32 = 1_400;

/// How much light a color gives (WCAG 2.1, relative luminance).
fn luminance(color: Rgba) -> f64 {
    let part = |value: f64| match value {
        value if value <= 0.039_28 => value / 12.92,
        value => ((value + 0.055) / 1.055).powf(2.4),
    };
    0.2126 * part(color.red) + 0.7152 * part(color.green) + 0.0722 * part(color.blue)
}

/// The contrast of two colors, from 1 for the same one to 21 for black on white.
pub fn contrast(one: Rgba, two: Rgba) -> f64 {
    let (one, two) = (luminance(one), luminance(two));
    (one.max(two) + 0.05) / (one.min(two) + 0.05)
}

/// What is behind a text.
enum Behind {
    Color(Rgba),
    /// A picture or colors that change: whether the text can be read is for people to say.
    Unknown,
    Nothing,
}

fn behind(fill: Option<&Styled<Fill>>, laid: &LaidSheet) -> Behind {
    match fill {
        None | Some(Styled { value: Fill::None, .. }) => Behind::Nothing,
        Some(Styled { value: Fill::Solid(color), placeholder }) => {
            let color = color.resolve(&laid.context.theme_context().colors(*placeholder));
            if color.alpha > 0.95 {
                Behind::Color(color)
            } else {
                Behind::Unknown
            }
        }
        _ => Behind::Unknown,
    }
}

/// Whether a shape has a fill at a point of the sheet, and which.
fn at_point(shape: &LaidShape, point: Point, laid: &LaidSheet) -> Behind {
    if shape.is_left_out || !shape.bounds().contains(point) {
        return Behind::Nothing;
    }
    match &shape.shape.content {
        ShapeContent::Shape => behind(shape.appearance.fill.as_ref(), laid),
        ShapeContent::Connector => Behind::Nothing,
        ShapeContent::Group(_) => {
            let mut children = shape.children.iter().rev().map(|child| at_point(child, point, laid));
            children.find(|one| !matches!(one, Behind::Nothing)).unwrap_or(Behind::Nothing)
        }
        _ => Behind::Unknown,
    }
}

/// The color behind the text of a shape, when it is one color.
fn color_behind(laid: &LaidSheet, shapes: &[&Rc<LaidShape>], index: usize) -> Option<Rgba> {
    let own = shapes[index];
    let middle = own.bounds().center();
    let own = behind(own.appearance.fill.as_ref(), laid);
    let others = shapes[..index].iter().rev().map(|shape| at_point(shape, middle, laid));
    let first = std::iter::once(own).chain(others).find(|one| !matches!(one, Behind::Nothing));
    match first.unwrap_or_else(|| behind(laid.context.background().as_ref(), laid)) {
        Behind::Color(color) => Some(color),
        _ => None,
    }
}

/// Whether a shape says nothing to those who do not see it.
fn lacks_description(shape: &Shape) -> bool {
    let has_text = || shape.text.as_ref().is_some_and(|text| !text.is_empty());
    let needs = match &shape.content {
        // A placeholder without text is not seen in the show.
        ShapeContent::Shape => shape.placeholder.is_none() && !has_text(),
        ShapeContent::Connector | ShapeContent::Table(_) => false,
        // A group is described as a whole, or by its parts.
        ShapeContent::Group(shapes) => shapes.iter().any(|shape| lacks_description(shape)),
        _ => true,
    };
    needs && shape.description.is_none() && shape.title.is_none() && !shape.is_decorative()
}

impl Editor {
    /// Everything in the slides that is hard to use for someone, by slides.
    pub fn accessibility_issues(&self) -> Vec<AccessibilityIssue> {
        let mut issues = Vec::new();
        let mut titles: FxHashMap<String, usize> = FxHashMap::default();
        for slide in 0..self.document().slide_count() {
            let sheet = self.document().slide(slide);
            if sheet.is_hidden() {
                continue;
            }
            let mut add = |kind, shape: Option<&Shape>, name: String| {
                issues.push(AccessibilityIssue { kind, slide, shape: shape.map(|shape| shape.id), name });
            };
            match sheet.title() {
                None => add(IssueKind::NoSlideTitle, sheet.title_shape().map(|shape| &**shape), String::new()),
                Some(title) => {
                    if titles.insert(title.to_lowercase(), slide).is_some() {
                        add(IssueKind::SameTitle, sheet.title_shape().map(|shape| &**shape), title);
                    }
                }
            }
            for shape in sheet.shapes.iter().filter(|shape| !shape.is_hidden) {
                if lacks_description(shape) {
                    add(IssueKind::NoDescription, Some(shape), shape.name.to_string());
                }
                if matches!(&shape.content, ShapeContent::Table(table) if !table.properties.first_row) {
                    add(IssueKind::NoHeaderRow, Some(shape), shape.name.to_string());
                }
            }
            if let Some(laid) = self.laid_at(SheetRef::Slide(slide)) {
                let shapes: Vec<&Rc<LaidShape>> =
                    laid.behind.iter().flat_map(|shapes| shapes.iter()).chain(&laid.shapes).collect();
                let first = shapes.len() - laid.shapes.len();
                for (index, shape) in shapes.iter().enumerate().skip(first) {
                    if self.is_hard_to_read(&laid, &shapes, index) {
                        add(IssueKind::LowContrast, Some(&shape.shape), shape.shape.name.to_string());
                    }
                }
            }
        }
        issues
    }

    fn is_hard_to_read(&self, laid: &LaidSheet, shapes: &[&Rc<LaidShape>], index: usize) -> bool {
        let shape = shapes[index];
        let Some(text) = shape.text.as_ref().filter(|text| !text.is_prompt && !shape.is_left_out) else { return false };
        // Shapes that are only in front of something: what is behind is looked for once.
        let mut back = None;
        text.layout.paragraphs.iter().flat_map(|paragraph| &paragraph.runs).any(|run| {
            let Some(Fill::Solid(color)) = &run.fill else { return false };
            let color = color.resolve(&shape.context().theme_context().colors(None));
            let Some(back) = *back.get_or_insert_with(|| color_behind(laid, shapes, index)) else { return false };
            let size = run.size.unwrap_or(LARGE);
            let is_large = size >= if run.bold == Some(true) { LARGE_BOLD } else { LARGE };
            contrast(color, back) < if is_large { CONTRAST_LARGE } else { CONTRAST }
        })
    }

    /// Goes to what an issue is about.
    pub fn show_issue(&mut self, issue: &AccessibilityIssue) {
        self.set_view(SheetRef::Slide(issue.slide));
        self.select(issue.shape.map(Selection::shape).unwrap_or_default());
    }

    /// Marks the selected shapes as ones that are only there to look nice, or not. Nobody is told
    /// about them.
    pub fn set_decorative(&mut self, is_decorative: bool) -> bool {
        let selected = self.state.selection.shapes.clone();
        self.change_these("Mark as Decorative", &selected, |shape, _| {
            shape.set_decorative(is_decorative);
            if is_decorative {
                shape.description = None;
            }
        })
    }

    /// Gives a slide the title that it lacks, with the caret in it.
    pub fn add_slide_title(&mut self, slide: usize) -> bool {
        self.set_view(SheetRef::Slide(slide));
        self.run("Add Slide Title", None, |editor| {
            let known = editor.sheet().title_shape().map(|shape| shape.id);
            let id = known.or_else(|| {
                let document = editor.document();
                let layout = document.layout_of(&document.slide(slide));
                let layout = layout.and_then(|(master, layout)| document.layout(master, layout));
                let place = layout.as_ref().and_then(|layout| layout.title_shape()?.placeholder.clone());
                let place = place.unwrap_or_else(|| Placeholder::new(PlaceholderKind::Title, 0));
                let title = Shape::placeholder(place, TextBody::new(""));
                editor.change_sheet(|sheet| {
                    let id = sheet.add_shape(title, "Title");
                    // It is read before everything else.
                    if let Some(title) = sheet.shapes.pop() {
                        sheet.shapes.insert(0, title);
                    }
                    id
                })
            });
            let Some(shape) = id else { return false };
            editor.edit_shape(TextPlace { shape, cell: None }, false);
            known.is_none()
        }) || self.selection().text.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{check, editor, picture};
    use super::*;
    use crate::model::Shape;
    use ferroui_drawingml::properties::Geometry;
    use ferroui_drawingml::transform::EmuRect;
    use std::sync::Arc;

    fn kinds(editor: &Editor) -> Vec<IssueKind> {
        editor.accessibility_issues().iter().map(|issue| issue.kind).collect()
    }

    #[test]
    fn contrast_is_the_one_of_the_guidelines() {
        let gray = |value: f64| Rgba { red: value, green: value, blue: value, alpha: 1.0 };
        assert!((contrast(Rgba::BLACK, gray(1.0)) - 21.0).abs() < 1e-9);
        assert!((contrast(gray(1.0), gray(f64::from(0x76) / 255.0)) - 4.54).abs() < 0.01);
    }

    #[test]
    fn what_is_missing_is_found_and_mended() {
        let mut editor = editor();
        assert_eq!(kinds(&editor), [IssueKind::NoSlideTitle]);
        assert!(editor.add_slide_title(0));
        assert!(editor.insert_text("About"));
        assert_eq!(kinds(&editor), []);
        let id = editor.insert_picture(&picture(), "photo", None).unwrap();
        let place = EmuRect::new(1_000_000, 1_000_000, 2_000_000, 1_000_000);
        let table = editor.insert_table(2, 2, Some(place), "").unwrap();
        editor.change_sheet(|sheet| {
            sheet.change_shape(table, |shape| {
                let ShapeContent::Table(table) = &mut shape.content else { return };
                Arc::make_mut(table).properties.first_row = false;
            })
        });
        assert_eq!(kinds(&editor), [IssueKind::NoDescription, IssueKind::NoHeaderRow]);
        editor.select(Selection::shape(id));
        assert!(editor.set_decorative(true));
        assert_eq!(kinds(&editor), [IssueKind::NoHeaderRow]);
        let back = check(&editor);
        assert!(back.slide(0).shape(id).unwrap().is_decorative());
        editor.undo();
        editor.select(Selection::shape(id));
        assert!(editor.set_alt_text("A house"));
        assert_eq!(kinds(&editor), [IssueKind::NoHeaderRow]);
        editor.duplicate_slides();
        let found = editor.accessibility_issues();
        assert!(found.iter().any(|issue| issue.kind == IssueKind::SameTitle && issue.slide == 1), "{found:?}");
    }

    #[test]
    fn pale_text_is_found_on_what_is_behind_it() {
        let mut editor = editor();
        editor.add_slide_title(0);
        editor.insert_text("About");
        let gray = Fill::Solid(ferroui_drawingml::color::DrawingColor::rgb(0xC0_C0C0));
        let bounds = EmuRect::new(1_000_000, 3_000_000, 3_000_000, 1_000_000);
        let back = Shape::drawn(Geometry::of_name("rect"), bounds);
        let back = editor.insert_shape("Insert Shape", back, "Back").unwrap();
        editor.set_alt_text("Back");
        let text = editor.insert_shape("Text Box", Shape::drawn_text_box(bounds, true), "TextBox").unwrap();
        editor.edit_shape(TextPlace { shape: text, cell: None }, false);
        editor.insert_text("Pale");
        // Black text on blue is good enough, and gray on black; gray on white is not.
        assert_eq!(kinds(&editor), []);
        editor.select(Selection::shape(text));
        editor.change_characters("Font Color", |own, _| own.fill = Some(gray.clone()));
        editor.select(Selection::shape(back));
        editor.set_fill(&Fill::Solid(ferroui_drawingml::color::DrawingColor::rgb(0)));
        assert_eq!(kinds(&editor), []);
        editor.set_fill(&Fill::None);
        assert_eq!(kinds(&editor), [IssueKind::LowContrast]);
    }
}
