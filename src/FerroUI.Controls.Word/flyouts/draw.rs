//! What the buttons for pens and the eraser open.

use super::gallery::{palette, Choice, Gallery};
use crate::canvas::{WordPen, WordTool};
use crate::colors::Colors;
use crate::menus::Entry;
use crate::session::WordSession;
use crate::word_editor::WordEditor;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::media::DrawingContext;
use ferroui_base::{Matrix, Rect, Ref};
use ferroui_controls::{Control, StackPanel};
use ferroui_controls_office::{DrawTile, PaletteColor, SceneTarget};
use ferroui_openxml::ink::{InkPoint, InkStroke};
use ferroui_word_layout::{draw_stroke, Scene};
use std::cell::OnceCell;
use std::rc::Rc;
use std::sync::Arc;

/// The widths of the eraser for parts of strokes, in thousandths of a centimeter.
const ERASERS: [(&str, Option<u32>); 4] = [
    ("Stroke Eraser", None),
    ("Small Eraser", Some(200)),
    ("Medium Eraser", Some(400)),
    ("Large Eraser", Some(800)),
];

/// A wave drawn with a pen.
fn wave(session: &Rc<WordSession>, pen: WordPen, is_taken: bool) -> DrawTile {
    let (session, known) = (Rc::clone(session), OnceCell::<Scene>::new());
    Rc::new(move |context: &mut DrawingContext, area: Rect| {
        let paper = area.inflate(-1.0);
        let line = is_taken.then(|| crate::canvas::pen(0xFF2B_7CD3, 1.5));
        let ground = crate::canvas::brush(0xFFFF_FFFF);
        let none = Default::default();
        context.draw_rectangle(Some(&ground), line.as_ref(), paper, 2.0, 2.0, &none);
        let scene = known.get_or_init(|| {
            let units = |length: f64| (length * 2_540.0 / 96.0).round() as i32;
            let width = area.width - 18.0;
            // A text marker is as broad as a line, and draws straight.
            let height = match pen.is_highlighter {
                true => 0.0,
                false => (area.height / 2.0 - 10.0).max(2.0),
            };
            let point = |step: u32| {
                let part = f64::from(step) / 24.0;
                let up = (part * std::f64::consts::TAU).sin() * height;
                InkPoint::new(units(part * width), units(-up))
            };
            let stroke = InkStroke {
                brush: Arc::new(pen.brush()),
                points: (0..=24).map(point).collect(),
            };
            let render = session.painter().render_interface().clone();
            let mut scene = Scene::new();
            draw_stroke(&mut scene, &stroke, &*render, true);
            scene
        });
        let clip = context.push_clip(paper.inflate(-1.0));
        let place = Matrix::create_translation(area.x + 9.0, area.center().y);
        let state = context.push_transform(place);
        scene.draw(&mut SceneTarget::new(context));
        context.pop(state);
        context.pop(clip);
    })
}

/// The widths and the colors of a pen or of a text marker.
pub(super) fn pen_flyout(
    editor: &WordEditor,
    session: &Rc<WordSession>,
    is_highlighter: bool,
    done: &Rc<dyn Fn()>,
) -> Ref<Control> {
    let pen = editor.canvas().pen(is_highlighter);
    let widths = pen.widths().map(|width| {
        let name = format!("{} mm", f64::from(width) / 100.0);
        let sample = wave(session, WordPen { width, ..pen }, width == pen.width);
        Choice::new(name, sample, |_| {})
    });
    let take = move |editor: &WordEditor, pen: WordPen| {
        editor.canvas().take_pen(pen);
        editor.canvas().focus();
    };
    let gallery = Gallery::new((38.0, 30.0), 5)
        .part("Thickness", widths.into())
        .without_preview()
        .after(move |editor, index| {
            let width = pen.widths()[index];
            take(editor, WordPen { width, ..pen });
        })
        .control(editor, done);
    gallery.set_horizontal_alignment(HorizontalAlignment::Left);
    let colors = Colors::of(session);
    let [red, green, blue] = pen.color;
    let palette = palette(
        editor,
        (false, None),
        Some(PaletteColor::Rgb(u32::from_be_bytes([0, red, green, blue]))),
        done,
        |_, _| {},
        move |editor, color| {
            if let Some(color) = colors.resolve(color) {
                take(editor, WordPen { color, ..pen });
            }
        },
    );
    let stack = StackPanel::new();
    stack.set_spacing(4.0);
    stack.children().add(gallery);
    stack.children().add(palette);
    stack.upcast()
}

/// The kinds of the eraser for ink.
pub(super) fn erasers(editor: &WordEditor) -> Vec<Entry> {
    let canvas = editor.canvas();
    let is_used = matches!(canvas.tool(), WordTool::InkEraser(_));
    let now = is_used.then(|| canvas.ink_eraser());
    let entry = |(name, width): (&str, Option<u32>)| {
        let run = move |editor: &WordEditor| {
            editor.canvas().take_ink_eraser(width);
            editor.canvas().focus();
        };
        Entry::Other(name.to_owned(), now == Some(width), Rc::new(run))
    };
    ERASERS.map(entry).into()
}
