//! The rulers at the edges of the editor, in inches or centimeters from the middle of the slide.
//! While a text is edited, the one above it is for the text: it has its indents and tab stops.

use crate::slide_editor::SlideEditor;
use ferroui_base::input::{
    InputElementImpl, InputElementImplExt, PointerCaptureLostEventArgs, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, Orientation};
use ferroui_base::media::{DrawingContext, FlowDirection, FormattedText, IBrush, Typeface};
use ferroui_base::utilities::Locale;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Point, Rect, Ref, Size, StyledElementImpl,
    Visual, VisualImpl, WeakRef,
};
use ferroui_controls::documents::TextElement;
use ferroui_controls::{Control, ControlImpl};
use ferroui_drawingml::text::{ParagraphProperties, TabAlignment, TabStop};
use ferroui_openxml::units::{emu_to_pixels, pixels_to_emu};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// How wide a ruler is.
const THICKNESS: f64 = 20.0;
/// How far a tab stop has to be dragged off the ruler to be gone.
const OFF: f64 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mark {
    /// Where the first line starts.
    FirstLine,
    /// Where the other lines start.
    Hanging,
    /// Both of them.
    Both,
    Tab(TabStop),
}

/// The text that is edited, seen from the ruler.
struct TextScale {
    /// The left and the right edge of the text on the sheet.
    left: f64,
    right: f64,
    margin: i64,
    indent: i64,
    tabs: Vec<TabStop>,
}

struct MarkDrag {
    mark: Mark,
    /// From the pointer to the mark, in pixels of the sheet.
    grip: f64,
    margin: i64,
    indent: i64,
    tabs: Vec<TabStop>,
}

/// A ruler of a [`SlideEditor`].
#[repr(C)]
pub struct SlideRuler {
    base: Control,
    orientation: Cell<Orientation>,
    editor: RefCell<Option<WeakRef<SlideEditor>>>,
    drag: RefCell<Option<MarkDrag>>,
}

ferro_class!(SlideRuler: Control);
ferroui_base::ferro_class_info!(SlideRuler {
    new: SlideRuler::new,
    markup: { namespace: "FerroUI.Controls" },
});
ferro_impl_classes!(SlideRuler: StyledElementImpl, InteractiveImpl, FerroObjectImpl, ControlImpl);

impl LayoutableImpl for SlideRuler {
    fn measure_override(this: &Self, _available: Size) -> Size {
        match this.orientation.get() {
            Orientation::Horizontal => Size::new(0.0, THICKNESS),
            Orientation::Vertical => Size::new(THICKNESS, 0.0),
        }
    }
}

impl VisualImpl for SlideRuler {
    fn render(this: &Self, context: &mut DrawingContext) {
        this.draw(context);
    }
}

impl InputElementImpl for SlideRuler {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        if this.press(e.get_position(Some(this))) {
            e.pointer().capture(Some(&this.to_ref().upcast()));
            e.set_handled(true);
        }
        Self::parent_on_pointer_pressed(this, e);
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        this.drag_to(e.get_position(Some(this)));
        Self::parent_on_pointer_moved(this, e);
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        if this.drag.borrow_mut().take().is_some() {
            e.pointer().capture(None);
            if let Some(session) = this.editor().and_then(|editor| editor.session()) {
                session.edit(|editor| editor.end_gesture("Paragraph"));
            }
        }
        Self::parent_on_pointer_released(this, e);
    }

    fn on_pointer_capture_lost(this: &Self, e: &PointerCaptureLostEventArgs) {
        if this.drag.borrow_mut().take().is_some() {
            if let Some(session) = this.editor().and_then(|editor| editor.session()) {
                session.edit(|editor| editor.cancel_gesture());
            }
        }
        Self::parent_on_pointer_capture_lost(this, e);
    }
}

impl SlideRuler {
    fn static_constructor() {
        Visual::affects_render::<Self>(&[TextElement::foreground_property().as_property()]);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            orientation: Cell::new(Orientation::Horizontal),
            editor: RefCell::default(),
            drag: RefCell::default(),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    pub(crate) fn attach(&self, editor: &Ref<SlideEditor>, orientation: Orientation) {
        self.orientation.set(orientation);
        *self.editor.borrow_mut() = Some(editor.downgrade());
        self.invalidate_measure();
    }

    fn editor(&self) -> Option<Ref<SlideEditor>> {
        self.editor.borrow().as_ref()?.upgrade()
    }

    fn is_horizontal(&self) -> bool {
        self.orientation.get() == Orientation::Horizontal
    }

    /// Where the left or the top edge of the sheet is on the ruler.
    fn sheet_start(&self, editor: &SlideEditor) -> f64 {
        let corner = editor.to_viewport(Point::default());
        if self.is_horizontal() {
            corner.x
        } else {
            corner.y
        }
    }

    /// The text for the horizontal ruler. A text that is turned has none.
    fn text_scale(&self, editor: &SlideEditor) -> Option<TextScale> {
        if !self.is_horizontal() {
            return None;
        }
        editor.session()?.read(|editor| {
            let (place, text, _) = editor.edited_text()?;
            let view = editor.text_view(place)?;
            let layout = view.layout()?;
            let to_sheet: Matrix = layout.transform * view.to_sheet();
            let (left, right) = (Point::default() * to_sheet, Point::new(layout.room.width, 0.0) * to_sheet);
            if (left.y - right.y).abs() > 0.5 || right.x <= left.x {
                return None;
            }
            let properties = &layout.paragraphs.get(text.focus.paragraph)?.properties;
            if properties.right_to_left == Some(true) {
                return None;
            }
            Some(TextScale {
                left: left.x,
                right: right.x,
                margin: properties.margin_start.unwrap_or(0),
                indent: properties.indent.unwrap_or(0),
                tabs: properties.tabs.as_deref().unwrap_or_default().to_vec(),
            })
        })
    }

    fn draw(&self, context: &mut DrawingContext) {
        let size = self.bounds().size();
        let clear: Rc<dyn IBrush> = crate::canvas::brush(0x00FF_FFFF);
        context.draw_rectangle(Some(&clear), None, Rect::from_size(size), 0.0, 0.0, &Default::default());
        let Some(editor) = self.editor() else { return };
        let Some(laid) = editor.canvas().laid() else { return };
        let is_horizontal = self.is_horizontal();
        let (length, across) = if is_horizontal { (size.width, size.height) } else { (size.height, size.width) };
        let sheet = if is_horizontal { laid.size.width } else { laid.size.height };
        let (start, zoom) = (self.sheet_start(&editor), editor.canvas().zoom());
        let text = self.text_scale(&editor);
        // The part that can be used is light, as a strip of paper.
        let (from, to) = text.as_ref().map_or((0.0, sheet), |text| (text.left, text.right));
        let strip = |from: f64, to: f64, color: u32, context: &mut DrawingContext| {
            let (from, to) = (from.clamp(0.0, length), to.clamp(0.0, length));
            let (near, far) = (2.0, across - 4.0);
            let rect = if is_horizontal {
                Rect::new(from, near, to - from, far)
            } else {
                Rect::new(near, from, far, to - from)
            };
            let brush: Rc<dyn IBrush> = crate::canvas::brush(color);
            context.draw_rectangle(Some(&brush), None, rect, 0.0, 0.0, &Default::default());
        };
        strip(start, start + sheet * zoom, 0x1880_8080, context);
        strip(start + from * zoom, start + to * zoom, 0x2880_8080, context);

        let is_metric = editor.is_metric();
        let unit = if is_metric { 96.0 / 2.54 } else { 96.0 };
        // Numbers are not nearer than they can be read, and parts of a unit not nearer than seen.
        let step = [1.0, 2.0, 5.0, 10.0, 20.0].into_iter().find(|step| step * unit * zoom >= 28.0).unwrap_or(50.0);
        let parts = if is_metric { [2.0, 4.0] } else { [2.0, 8.0] };
        let part = parts.into_iter().rev().find(|part| unit * step * zoom / part >= 6.0).unwrap_or(1.0);
        let zero = text.as_ref().map_or(sheet / 2.0, |text| text.left);
        let foreground = TextElement::get_foreground(self);
        let pen = crate::canvas::pen(0xA080_8080, 1.0);
        let pixel = unit * step * zoom / part;
        let origin = start + zero * zoom;
        let first = ((-origin) / pixel).floor() as i64;
        let last = ((length - origin) / pixel).ceil() as i64;
        for index in first..=last {
            let at = (origin + index as f64 * pixel).round() + 0.5;
            let value = index as f64 * step / part;
            let line = |from: f64, to: f64, context: &mut DrawingContext| match is_horizontal {
                true => context.draw_line(&pen, Point::new(at, from), Point::new(at, to)),
                false => context.draw_line(&pen, Point::new(from, at), Point::new(to, at)),
            };
            if index % part as i64 != 0 {
                let is_half = index * 2 % part as i64 == 0;
                let half = if is_half { 3.0 } else { 1.5 };
                line(across / 2.0 - half, across / 2.0 + half, context);
                continue;
            }
            let number = FormattedText::new(
                &format!("{}", value.abs() as i64),
                Locale::UNKNOWN,
                FlowDirection::LeftToRight,
                Typeface::default_typeface(),
                9.0,
                foreground.clone(),
            );
            let (width, height) = (number.width(), number.height());
            let place = Point::new(at - width / 2.0, (across - height) / 2.0);
            if is_horizontal {
                context.draw_text(&number, place);
            } else {
                // The number is turned, to be read from the right.
                let turn = Matrix::create_translation(-at, -across / 2.0)
                    * Matrix::create_rotation(-std::f64::consts::FRAC_PI_2)
                    * Matrix::create_translation(across / 2.0, at);
                let turned = context.push_transform(turn);
                context.draw_text(&number, place);
                context.pop(turned);
            }
        }

        if let Some(text) = text {
            self.draw_marks(context, &text, start, zoom);
        } else if let Some(pointer) = editor.canvas().pointer_on_sheet() {
            let at = start + zoom * if is_horizontal { pointer.x } else { pointer.y };
            let pen = crate::canvas::pen(0xFF2B_7CD3, 1.0);
            match is_horizontal {
                true => context.draw_line(&pen, Point::new(at, 0.0), Point::new(at, across)),
                false => context.draw_line(&pen, Point::new(0.0, at), Point::new(across, at)),
            }
        }
    }

    /// The places of the marks on the ruler.
    fn marks(text: &TextScale, start: f64, zoom: f64) -> Vec<(Mark, Rect)> {
        let at = |emu: i64| start + (text.left + emu_to_pixels(emu)) * zoom;
        let (first, rest) = (at(text.margin + text.indent), at(text.margin));
        let mut marks = vec![
            (Mark::FirstLine, Rect::new(first - 4.5, 0.0, 9.0, 7.0)),
            (Mark::Hanging, Rect::new(rest - 4.5, THICKNESS - 12.0, 9.0, 6.0)),
            (Mark::Both, Rect::new(rest - 4.5, THICKNESS - 6.0, 9.0, 5.0)),
        ];
        marks.extend(text.tabs.iter().map(|tab| (Mark::Tab(*tab), Rect::new(at(tab.position) - 4.0, 7.0, 8.0, 8.0))));
        marks
    }

    fn draw_marks(&self, context: &mut DrawingContext, text: &TextScale, start: f64, zoom: f64) {
        let pen = crate::canvas::pen(0xFF2B_7CD3, 1.5);
        for (mark, rect) in Self::marks(text, start, zoom) {
            let (left, right, middle) = (rect.x, rect.right(), rect.center().x);
            let mut shape = |points: &[Point]| {
                for pair in points.windows(2) {
                    context.draw_line(&pen, pair[0], pair[1]);
                }
            };
            let point = Point::new;
            match mark {
                Mark::FirstLine => shape(&[
                    point(left, rect.y + 1.0),
                    point(right, rect.y + 1.0),
                    point(middle, rect.bottom()),
                    point(left, rect.y + 1.0),
                ]),
                Mark::Hanging => shape(&[
                    point(left, rect.bottom()),
                    point(right, rect.bottom()),
                    point(middle, rect.y),
                    point(left, rect.bottom()),
                ]),
                Mark::Both => shape(&[
                    point(left, rect.y),
                    point(right, rect.y),
                    point(right, rect.bottom()),
                    point(left, rect.bottom()),
                    point(left, rect.y),
                ]),
                Mark::Tab(tab) => {
                    let foot = match tab.alignment {
                        TabAlignment::Left => (middle, right),
                        TabAlignment::Right => (left, middle),
                        _ => (left, right),
                    };
                    shape(&[point(middle, rect.y), point(middle, rect.bottom())]);
                    shape(&[point(foot.0, rect.bottom()), point(foot.1, rect.bottom())]);
                    if tab.alignment == TabAlignment::Decimal {
                        shape(&[point(right - 1.0, rect.y + 2.0), point(right, rect.y + 2.0)]);
                    }
                }
            }
        }
    }

    fn press(&self, at: Point) -> bool {
        let Some(editor) = self.editor() else { return false };
        let Some(text) = self.text_scale(&editor) else { return false };
        let (start, zoom) = (self.sheet_start(&editor), editor.canvas().zoom());
        let Some(session) = editor.session() else { return false };
        let on_text = |x: f64| (x - start) / zoom - text.left;
        let hit = Self::marks(&text, start, zoom).into_iter().find(|(_, rect)| rect.inflate(1.0).contains(at));
        session.edit(|editor| editor.begin_gesture());
        let (mark, grip, tabs) = match hit {
            Some((mark, rect)) => (mark, rect.center().x - at.x, text.tabs.clone()),
            None => {
                let place = on_text(at.x);
                if place <= 0.0 || place > text.right - text.left {
                    session.edit(|editor| editor.cancel_gesture());
                    return false;
                }
                // A press beside the marks makes a tab stop there.
                let tab = TabStop { position: pixels_to_emu(round(place)), alignment: TabAlignment::Left };
                let mut tabs = text.tabs.clone();
                tabs.push(tab);
                (Mark::Tab(tab), 0.0, tabs)
            }
        };
        let is_new = hit.is_none();
        *self.drag.borrow_mut() =
            Some(MarkDrag { mark, grip: grip / zoom, margin: text.margin, indent: text.indent, tabs });
        if is_new {
            self.drag_to(at);
        }
        true
    }

    fn drag_to(&self, at: Point) {
        let drag = self.drag.borrow();
        let Some(drag) = &*drag else { return };
        let Some(editor) = self.editor() else { return };
        let Some(text) = self.text_scale(&editor) else { return };
        let (start, zoom) = (self.sheet_start(&editor), editor.canvas().zoom());
        let place = ((at.x - start) / zoom - text.left + drag.grip).clamp(0.0, text.right - text.left);
        let to = pixels_to_emu(round(place));
        let mut properties = ParagraphProperties::default();
        match drag.mark {
            Mark::FirstLine => properties.indent = Some(to - drag.margin),
            // The first line stays where it is.
            Mark::Hanging => {
                properties.margin_start = Some(to);
                properties.indent = Some(drag.margin + drag.indent - to);
            }
            Mark::Both => {
                properties.margin_start = Some(to.max(-drag.indent));
                properties.indent = Some(drag.indent);
            }
            Mark::Tab(tab) => {
                let mut tabs: Vec<TabStop> = drag.tabs.iter().copied().filter(|other| *other != tab).collect();
                if at.y < self.bounds().height + OFF && at.y > -OFF {
                    tabs.push(TabStop { position: to, ..tab });
                }
                tabs.sort_by_key(|tab| tab.position);
                properties.tabs = Some(tabs.into());
            }
        }
        if let Some(session) = editor.session() {
            session.edit(|editor| {
                editor.update_gesture(|editor| {
                    editor.format_paragraphs("Paragraph", &properties);
                })
            });
        }
    }
}

/// To a sixteenth of an inch.
fn round(pixels: f64) -> f64 {
    (pixels / 6.0).round() * 6.0
}
