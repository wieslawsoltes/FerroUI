//! Small pictures of what a choice would look like: documents as the pages show them.

use crate::canvas::{brush, pen};
use crate::session::WordSession;
use ferroui_base::media::DrawingContext;
use ferroui_base::{Matrix, Rect, Size};
use ferroui_controls_office::{DrawTile, SceneTarget, Tile};
use ferroui_document_text::TextContext;
use ferroui_word_layout::{Layout, Options, PaintOptions, Scene};
use ferroui_word_model::edit::{Editor, SectionScope, Selection};
use ferroui_word_model::{
    Color, Document, PageMargins, PageSize, ParagraphProps, Path, Position, RunProps, StoryId,
};
use std::cell::OnceCell;
use std::rc::Rc;

/// A tile with the first page of a document, which is made when the tile is first seen: for a
/// gallery of templates.
pub fn document_tile(
    session: &Rc<WordSession>,
    name: impl Into<String>,
    make: impl Fn() -> Document + 'static,
) -> Tile {
    let (session, known) = (
        Rc::clone(session),
        OnceCell::<Option<(Rc<Scene>, Size)>>::new(),
    );
    let draw: DrawTile = Rc::new(move |context: &mut DrawingContext, area: Rect| {
        let page = known.get_or_init(|| {
            let text = Rc::clone(&TextContext::current());
            let mut layout = Layout::new(text, &make(), Options::default());
            layout.ensure_page(0);
            let (width, height) = layout.page_size(0);
            let options = PaintOptions {
                scale: 0.0,
                ..PaintOptions::default()
            };
            let scene = session.layout(|_, painter| layout.paint(0, painter, options))?;
            Some((scene, Size::new(width, height)))
        });
        let Some((scene, size)) = page else { return };
        let scale = (area.width / size.width).min(area.height / size.height);
        let (width, height) = (size.width * scale, size.height * scale);
        let (x, y) = (
            area.x + (area.width - width) / 2.0,
            area.y + (area.height - height) / 2.0,
        );
        let place = Rect::new(x, y, width, height);
        paper(context, place, true);
        let clip = context.push_clip(place.inflate(-1.0));
        let matrix = Matrix::create_scale(scale, scale) * Matrix::create_translation(x, y);
        let state = context.push_transform(matrix);
        scene.draw(&mut SceneTarget::new(context));
        context.pop(state);
        context.pop(clip);
    });
    Tile {
        name: name.into(),
        draw,
    }
}

/// How large a sample is drawn, and what is around it.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    /// The size of the page in DIP.
    pub page: (f64, f64),
    /// Its margins: left and right, and at the top.
    pub margins: (f64, f64),
    /// It is drawn as paper, with a line around it.
    pub is_paper: bool,
}

impl Frame {
    /// A page that is as large as its tile.
    pub fn of(width: f64, height: f64) -> Self {
        Self {
            page: (width, height),
            margins: (4.0, 4.0),
            is_paper: false,
        }
    }

    pub fn paper(width: f64, height: f64) -> Self {
        Self {
            is_paper: true,
            ..Self::of(width, height)
        }
    }

    pub fn margins(self, sides: f64, top: f64) -> Self {
        Self {
            margins: (sides, top),
            ..self
        }
    }
}

/// An empty document with the styles of the one that is edited, which the samples are made of.
#[derive(Clone)]
pub(super) struct Samples {
    session: Rc<WordSession>,
    base: Document,
}

impl Samples {
    pub fn new(session: &Rc<WordSession>) -> Self {
        Self {
            session: session.clone(),
            base: session.read(|editor| editor.document().empty_like()),
        }
    }

    /// The first page of a document that `make` fills when the tile is first seen.
    pub fn tile(&self, frame: Frame, make: impl Fn(&mut Editor) + 'static) -> DrawTile {
        let (this, known) = (self.clone(), OnceCell::<Option<Rc<Scene>>>::new());
        Rc::new(move |context: &mut DrawingContext, area: Rect| {
            let scene = known.get_or_init(|| this.scene(frame, &make));
            let (width, height) = frame.page;
            let scale = (area.width / width).min(area.height / height);
            let place = Rect::new(
                area.x + (area.width - width * scale) / 2.0,
                area.y + (area.height - height * scale) / 2.0,
                width * scale,
                height * scale,
            );
            paper(context, place, frame.is_paper);
            let Some(scene) = scene else { return };
            let clip = context.push_clip(place.inflate(-1.0));
            let matrix =
                Matrix::create_scale(scale, scale) * Matrix::create_translation(place.x, place.y);
            let state = context.push_transform(matrix);
            scene.draw(&mut SceneTarget::new(context));
            context.pop(state);
            context.pop(clip);
        })
    }

    fn scene(&self, frame: Frame, make: &dyn Fn(&mut Editor)) -> Option<Rc<Scene>> {
        let mut editor = Editor::new(self.base.clone());
        let (width, height) = frame.page;
        let (sides, top) = frame.margins;
        let twips = |length: f64| (length * 15.0).round() as i32;
        editor.change_page(SectionScope::Document, &mut |section| {
            *section = Default::default();
            section.page_size = Some(PageSize {
                width: twips(width),
                height: twips(height),
                landscape: width > height,
                code: None,
            });
            section.margins = Some(PageMargins {
                top: twips(top),
                right: twips(sides),
                bottom: 0,
                left: twips(sides),
                header: twips(top.min(6.0)),
                footer: twips(6.0),
                gutter: 0,
            });
        });
        make(&mut editor);
        let text = Rc::clone(&TextContext::current());
        let mut layout = Layout::new(text, editor.document(), Options::default());
        layout.ensure_page(0);
        let options = PaintOptions {
            scale: 2.0,
            background: true,
            ..PaintOptions::default()
        };
        self.session
            .layout(|_, painter| layout.paint(0, painter, options))
    }
}

fn paper(context: &mut DrawingContext, area: Rect, edge: bool) {
    let line = edge.then(|| pen(0x6080_8080, 1.0));
    context.draw_rectangle(
        Some(&brush(0xFFFF_FFFF)),
        line.as_ref(),
        area.inflate(-0.5),
        0.0,
        0.0,
        &Default::default(),
    );
}

/// Draws lines on paper: each is a rectangle in parts of the paper, and a color.
pub(super) fn sketch(ratio: f64, parts: Vec<(Rect, u32)>) -> DrawTile {
    Rc::new(move |context: &mut DrawingContext, area: Rect| {
        let area = area.inflate(-3.0);
        let (width, height) = if area.width / area.height > ratio {
            (area.height * ratio, area.height)
        } else {
            (area.width, area.width / ratio)
        };
        let (left, top) = (
            area.x + (area.width - width) / 2.0,
            area.y + (area.height - height) / 2.0,
        );
        paper(context, Rect::new(left, top, width, height), true);
        for (part, color) in &parts {
            let place = Rect::new(
                left + part.x * width,
                top + part.y * height,
                part.width * width,
                part.height * height,
            );
            context.draw_rectangle(
                Some(&brush(*color)),
                None,
                place,
                0.0,
                0.0,
                &Default::default(),
            );
        }
    })
}

/// Lines of text in an area of a sketch.
pub(super) fn text_lines(area: Rect, count: usize, color: u32) -> Vec<(Rect, u32)> {
    let step = area.height / count as f64;
    let line = |index: usize| {
        let width = if index + 1 == count {
            area.width * 0.6
        } else {
            area.width
        };
        let y = area.y + index as f64 * step;
        (Rect::new(area.x, y, width, step * 0.45), color)
    };
    (0..count).map(line).collect()
}

/// Selects a paragraph of the text of a sample.
pub(super) fn select_paragraph(editor: &mut Editor, index: usize) {
    let start = Position::new(StoryId::BODY, Path::top(index), 0);
    let length = editor.document().paragraph(&start);
    let length = length.map_or(0, |paragraph| paragraph.text.len());
    let end = start.with_offset(length);
    editor.select(Selection::new(start, end));
}

pub(super) fn select_all(editor: &mut Editor) {
    let document = editor.document();
    let (start, end) = (
        document.start_of(StoryId::BODY),
        document.end_of(StoryId::BODY),
    );
    editor.select(Selection::new(start, end));
}

/// Takes the distances off paragraphs, which a small sample has no room for.
pub(super) fn close_up(editor: &mut Editor) {
    select_all(editor);
    editor.format_paragraphs(&ParagraphProps {
        before: Some(0),
        after: Some(0),
        line: Some(240),
        line_rule: Some(ferroui_word_model::LineRule::Auto),
        ..ParagraphProps::default()
    });
}

/// Makes the selected text pale.
pub(super) fn fade(editor: &mut Editor) {
    editor.format_text(&RunProps {
        color: Some(Color::Rgb([0xA8; 3])),
        ..RunProps::default()
    });
}
