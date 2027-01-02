//! Small pictures of what a choice would look like: shapes and slides as the renderer of the slides
//! draws them.

use crate::util::solid;
use ferroui_base::media::{DrawingContext, IBrush};
use ferroui_base::{Matrix, Rect, Size};
use ferroui_controls_office::{DrawTile, SceneTarget};
use ferroui_drawingml::color::{DrawingColor, SchemeColor};
use ferroui_drawingml::drawing::Scene;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_openxml::units::pixels_to_emu;
use ferroui_presentation::edit::Editor;
use ferroui_presentation::model::{Presentation, Shape, Sheet, SheetRef};
use ferroui_presentation::render::{LaidSheet, RenderOptions, SlideRenderer};
use std::cell::{Cell, OnceCell};
use std::rc::Rc;
use std::sync::Arc;

/// Draws something of a size into the rectangle of a tile, in the middle and as large as it fits.
pub(super) fn fitted(
    context: &mut DrawingContext,
    rect: Rect,
    size: Size,
    draw: impl FnOnce(&mut DrawingContext, f64),
) {
    let scale = (rect.width / size.width.max(1.0)).min(rect.height / size.height.max(1.0));
    let (left, top) = ((rect.width - size.width * scale) / 2.0, (rect.height - size.height * scale) / 2.0);
    let seen = Rect::new(rect.x + left, rect.y + top, size.width * scale, size.height * scale);
    let clip = context.push_clip(seen);
    let moved = context.push_transform(Matrix::create_scale(scale, scale) * Matrix::create_translation(seen.x, seen.y));
    draw(context, scale);
    context.pop(moved);
    context.pop(clip);
}

pub(super) fn fill(context: &mut DrawingContext, brush: &Rc<dyn IBrush>, rect: Rect) {
    context.draw_rectangle(Some(brush), None, rect, 0.0, 0.0, &Default::default());
}

/// The bounds of a shape that fills a sample, with a margin in pixels.
pub(super) fn inside(area: Size, margin: f64) -> EmuRect {
    let emu = pixels_to_emu;
    EmuRect::new(emu(margin), emu(margin), emu(area.width - 2.0 * margin), emu(area.height - 2.0 * margin))
}

/// Shapes that are laid out as if they were on the sheet that is edited. Each of them is a sample of
/// its own, in the same area at the corner of the sheet. They are made when the first one is seen.
pub(super) struct Samples {
    pub renderer: Rc<SlideRenderer>,
    pub area: Size,
    make: Cell<Option<MakeSamples>>,
    made: OnceCell<(LaidSheet, Rc<dyn IBrush>)>,
}

type MakeSamples = Box<dyn FnOnce() -> (LaidSheet, Rc<dyn IBrush>)>;

impl Samples {
    /// Lays the shapes out. `prepare` can change the copy of the document they are on, such as adding
    /// a picture or a table style.
    pub fn new(
        editor: &Editor,
        area: Size,
        prepare: impl FnOnce(&mut Presentation, SheetRef) -> Vec<Shape> + 'static,
    ) -> Rc<Self> {
        let renderer = Rc::clone(editor.renderer());
        let (own, mut document, master) = (Rc::clone(&renderer), editor.document().clone(), editor.master());
        let view = match editor.view() {
            view @ (SheetRef::Slide(_) | SheetRef::Layout(..)) if document.sheet(view).is_some() => view,
            _ => SheetRef::Master(master),
        };
        let make = move || {
            let shapes = prepare(&mut document, view);
            document.change_sheet(view, |sheet: &mut Sheet| {
                let numbered = shapes.into_iter().enumerate().map(|(index, mut shape)| {
                    (shape.id, shape.placeholder) = (index as u32 + 2, None);
                    Arc::new(shape)
                });
                sheet.shapes = numbered.collect();
                sheet.timing = None;
            });
            let sheet = document.sheet(view).expect("the sheet that was looked for before");
            let context = document.context(&sheet);
            let white = DrawingColor::scheme(SchemeColor::Background1);
            let back = white.resolve(&context.theme_context().colors(None)).to_color();
            let size = (pixels_to_emu(area.width), pixels_to_emu(area.height));
            (own.lay_out(context, size, RenderOptions::default(), None), solid(back))
        };
        Rc::new(Self { renderer, area, make: Cell::new(Some(Box::new(make))), made: OnceCell::new() })
    }

    fn made(&self) -> &(LaidSheet, Rc<dyn IBrush>) {
        self.made.get_or_init(|| self.make.take().expect("the samples are made once")())
    }

    /// The sheet with the shapes.
    pub fn sheet(&self) -> &LaidSheet {
        &self.made().0
    }

    /// Draws one of the shapes on the background of a slide.
    pub fn tile(self: &Rc<Self>, index: usize) -> DrawTile {
        let this = Rc::clone(self);
        Rc::new(move |context: &mut DrawingContext, rect: Rect| {
            let rect = rect.inflate(-2.0);
            let (sheet, back) = this.made();
            fill(context, back, rect);
            fitted(context, rect, this.area, |context, _| {
                if let Some(laid) = sheet.shapes.get(index) {
                    this.renderer.draw_laid(laid, &mut SceneTarget::new(context));
                }
            });
        })
    }
}

/// Puts a shape in the middle of a sample, as large as it fits with its proportions.
pub(super) fn centered(shape: &mut Shape, size: (i64, i64), area: Size, margin: f64) {
    let room = inside(area, margin);
    let scale = (room.width as f64 / size.0.max(1) as f64).min(room.height as f64 / size.1.max(1) as f64);
    let (width, height) = ((size.0 as f64 * scale) as i64, (size.1 as f64 * scale) as i64);
    let (x, y) = (room.x + (room.width - width) / 2, room.y + (room.height - height) / 2);
    shape.set_transform(Some(Transform2D::new(EmuRect::new(x, y, width, height))));
}

/// Draws a sheet of a document that is made and laid out when the tile is first seen.
pub(super) fn sheet_tile(
    renderer: &Rc<SlideRenderer>,
    make: impl Fn() -> Option<(Presentation, SheetRef)> + 'static,
    over: impl Fn(&mut DrawingContext, &LaidSheet, f64) + 'static,
    only_behind: bool,
) -> DrawTile {
    let (renderer, made) = (Rc::clone(renderer), OnceCell::<Option<LaidSheet>>::new());
    Rc::new(move |context: &mut DrawingContext, rect: Rect| {
        let laid = made.get_or_init(|| {
            let (document, view) = make()?;
            let sheet = document.sheet(view)?;
            let options = RenderOptions { shows_prompts: true, ..RenderOptions::default() };
            Some(renderer.lay_out(document.context(&sheet), document.sheet_size(view), options, None))
        });
        let Some(laid) = laid else { return };
        fitted(context, rect.inflate(-4.0), laid.size, |context, scale| {
            if only_behind {
                renderer.draw_behind(laid, &mut SceneTarget::new(context));
            } else {
                renderer.draw(laid, &mut SceneTarget::new(context));
            }
            over(context, laid, scale);
            let edge = crate::canvas::pen(0x6080_8080, 1.0 / scale.max(0.001));
            context.draw_rectangle(None, Some(&edge), Rect::from_size(laid.size), 0.0, 0.0, &Default::default());
        });
    })
}

/// Draws a scene of a size.
pub(super) fn scene_tile(scene: impl Fn() -> Scene + 'static, size: Size) -> DrawTile {
    let made = OnceCell::<Scene>::new();
    Rc::new(move |context: &mut DrawingContext, rect: Rect| {
        fitted(context, rect.inflate(-3.0), size, |context, _| {
            made.get_or_init(&scene).draw(&mut SceneTarget::new(context));
        });
    })
}
