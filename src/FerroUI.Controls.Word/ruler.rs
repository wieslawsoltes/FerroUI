//! The rulers at the edges of the editor: the margins of the page, and on the horizontal one the
//! indents and the tab stops of the paragraph with the caret.

use crate::canvas::{brush, pen};
use crate::word_editor::WordEditor;
use ferroui_base::input::{
    Cursor, InputElementImpl, InputElementImplExt, PointerCaptureLostEventArgs, PointerEventArgs,
    PointerPressedEventArgs, PointerReleasedEventArgs, StandardCursorType,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, Orientation};
use ferroui_base::media::{DrawingContext, FlowDirection, FormattedText, IBrush, Typeface};
use ferroui_base::utilities::Locale;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Point, Rect, Ref, Size,
    StyledElementImpl, VisualImpl, WeakRef,
};
use ferroui_controls::documents::TextElement;
use ferroui_controls::{Control, ControlImpl};
use ferroui_word_model::edit::{Action, SectionScope};
use ferroui_word_model::{PageMargins, ParagraphProps, Tab, TabKind, TabLeader};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// How wide a ruler is.
const THICKNESS: f64 = 20.0;
/// How far a tab stop has to be dragged off the ruler to be gone.
const OFF: f64 = 24.0;
const TWIPS: f64 = 15.0;
/// The least room for text between two margins, in twips.
const LEAST: i32 = 360;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mark {
    /// Where the first line starts.
    FirstLine,
    /// Where the other lines start.
    Hanging,
    /// Both of them.
    Start,
    /// Where the lines end.
    End,
    Tab(Tab),
    /// The left or top margin of the page, and the one across.
    NearMargin,
    FarMargin,
}

/// The paragraph with the caret, seen from the ruler. Lengths are in twips.
#[derive(Clone, Debug)]
struct TextScale {
    /// The edges of the column on the page, in pixels.
    left: f64,
    right: f64,
    right_to_left: bool,
    start: i32,
    end: i32,
    first: i32,
    tabs: Vec<Tab>,
}

/// What the ruler shows.
struct Scale {
    page: usize,
    /// Where the page starts on the ruler.
    origin: f64,
    zoom: f64,
    /// The length of the page, and the part inside of the margins, in pixels.
    length: f64,
    inside: (f64, f64),
    text: Option<TextScale>,
}

struct MarkDrag {
    mark: Mark,
    /// From the pointer to the mark, in pixels of the ruler.
    grip: f64,
    text: Option<TextScale>,
    margins: Option<PageMargins>,
    /// What it was at the start, for the margins.
    inside: (f64, f64),
}

/// A ruler of a [`WordEditor`].
#[repr(C)]
pub struct WordRuler {
    base: Control,
    orientation: Cell<Orientation>,
    editor: RefCell<Option<WeakRef<WordEditor>>>,
    drag: RefCell<Option<MarkDrag>>,
    /// What a press on the ruler puts there.
    tab_kind: Cell<TabKind>,
}

ferro_class!(WordRuler: Control);
ferroui_base::ferro_class_info!(WordRuler {
    new: WordRuler::new,
    markup: { namespace: "FerroUI.Controls" },
});
ferro_impl_classes!(WordRuler: StyledElementImpl, InteractiveImpl, FerroObjectImpl, ControlImpl);

impl LayoutableImpl for WordRuler {
    fn measure_override(this: &Self, _available: Size) -> Size {
        match this.orientation.get() {
            Orientation::Horizontal => Size::new(0.0, THICKNESS),
            Orientation::Vertical => Size::new(THICKNESS, 0.0),
        }
    }
}

impl VisualImpl for WordRuler {
    fn render(this: &Self, context: &mut DrawingContext) {
        this.draw(context);
    }
}

impl InputElementImpl for WordRuler {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        let point = e.get_current_point(Some(this));
        if point.properties.is_left_button_pressed {
            if e.click_count() == 2 {
                this.open(point.position);
                e.set_handled(true);
            } else if this.press(point.position) {
                e.pointer().capture(Some(&this.to_ref().upcast()));
                e.set_handled(true);
            }
        }
        Self::parent_on_pointer_pressed(this, e);
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        let at = e.get_position(Some(this));
        if this.drag.borrow().is_some() {
            this.drag_to(at);
        } else {
            this.update_cursor(at);
        }
        Self::parent_on_pointer_moved(this, e);
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        if this.drag.borrow_mut().take().is_some() {
            e.pointer().capture(None);
            if let Some(session) = this.editor().and_then(|editor| editor.session()) {
                session.edit(|editor| editor.end_gesture());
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

impl WordRuler {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            orientation: Cell::new(Orientation::Horizontal),
            editor: RefCell::default(),
            drag: RefCell::default(),
            tab_kind: Cell::new(TabKind::Start),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    pub(crate) fn attach(&self, editor: &Ref<WordEditor>, orientation: Orientation) {
        self.orientation.set(orientation);
        *self.editor.borrow_mut() = Some(editor.downgrade());
        self.invalidate_measure();
    }

    fn editor(&self) -> Option<Ref<WordEditor>> {
        self.editor.borrow().as_ref()?.upgrade()
    }

    fn is_horizontal(&self) -> bool {
        self.orientation.get() == Orientation::Horizontal
    }

    /// What kind of tab stop a press on the ruler makes.
    pub fn tab_kind(&self) -> TabKind {
        self.tab_kind.get()
    }

    pub fn set_tab_kind(&self, kind: TabKind) {
        self.tab_kind.set(kind);
    }

    fn scale(&self, editor: &WordEditor) -> Option<Scale> {
        let canvas = editor.canvas();
        let session = editor.session()?;
        let page = canvas.focus_page();
        let place = canvas.page_rect(page)?;
        let corner = editor.to_viewport(place.position());
        let margins = session.layout(|layout, _| layout.page_margins(page))?;
        let zoom = canvas.zoom();
        if !self.is_horizontal() {
            return Some(Scale {
                page,
                origin: corner.y,
                zoom,
                length: place.height / zoom,
                inside: (margins.y, margins.bottom()),
                text: None,
            });
        }
        let column = session.locate(|editor, locator| {
            let (page, patch) = locator.column(&editor.selection().focus, page)?;
            // Turned text has no marks on the ruler.
            let (from, to) = (patch.rect.top_left(), patch.rect.top_right());
            let (from, to) = (patch.matrix.transform(from), patch.matrix.transform(to));
            (from.x < to.x && (from.y - to.y).abs() < 0.5).then_some((page, from.x, to.x))
        });
        let column = column.filter(|(at, ..)| *at == page);
        let text = column.map(|(_, left, right)| {
            let props = session.ask(|editor| editor.format().paragraph);
            let tabs = props.tabs.unwrap_or_default();
            TextScale {
                left,
                right,
                right_to_left: props.right_to_left == Some(true),
                start: props.indent_start.unwrap_or(0),
                end: props.indent_end.unwrap_or(0),
                first: props.first_line.unwrap_or(0),
                tabs: tabs
                    .into_iter()
                    .filter(|tab| tab.kind != TabKind::Clear)
                    .collect(),
            }
        });
        Some(Scale {
            page,
            origin: corner.x,
            zoom,
            length: place.width / zoom,
            inside: (margins.x, margins.right()),
            text,
        })
    }

    fn draw(&self, context: &mut DrawingContext) {
        let size = self.bounds().size();
        let clear: Rc<dyn IBrush> = brush(0x00FF_FFFF);
        let all = Rect::from_size(size);
        context.draw_rectangle(Some(&clear), None, all, 0.0, 0.0, &Default::default());
        let Some(editor) = self.editor() else { return };
        let Some(scale) = self.scale(&editor) else {
            return;
        };
        let is_horizontal = self.is_horizontal();
        let (length, across) = match is_horizontal {
            true => (size.width, size.height),
            false => (size.height, size.width),
        };
        // In a split editor the ruler is beside the view that the user works in.
        let beside = editor.scroll_viewer().map(|viewer| viewer.bounds());
        let beside = beside.filter(|_| !is_horizontal && editor.is_split());
        let clip = beside.map(|area| {
            let area = Rect::new(0.0, area.y, size.width, area.height);
            context.push_clip(area)
        });
        let strip = |from: f64, to: f64, color: u32, context: &mut DrawingContext| {
            let to_ruler = |at: f64| (scale.origin + at * scale.zoom).clamp(0.0, length);
            let (from, to) = (to_ruler(from), to_ruler(to));
            let (near, far) = (3.0, across - 6.0);
            let rect = match is_horizontal {
                true => Rect::new(from, near, to - from, far),
                false => Rect::new(near, from, far, to - from),
            };
            context.draw_rectangle(
                Some(&brush(color)),
                None,
                rect,
                0.0,
                0.0,
                &Default::default(),
            );
        };
        strip(0.0, scale.length, 0x3080_8080, context);
        // The part for text is light, as paper.
        strip(scale.inside.0, scale.inside.1, 0xFFFF_FFFF, context);
        let (mut zero, mut sign) = (scale.inside.0, 1.0);
        if let Some(text) = &scale.text {
            (zero, sign) = if text.right_to_left {
                (text.right, -1.0)
            } else {
                (text.left, 1.0)
            };
        }
        self.draw_numbers(context, &editor, &scale, (zero, sign), (length, across));
        if scale.text.is_some() {
            self.draw_marks(context, &scale);
        }
        if let Some(clip) = clip {
            context.pop(clip);
        }
    }

    fn draw_numbers(
        &self,
        context: &mut DrawingContext,
        editor: &WordEditor,
        scale: &Scale,
        (zero, sign): (f64, f64),
        (length, across): (f64, f64),
    ) {
        let is_horizontal = self.is_horizontal();
        let is_metric = editor.is_metric();
        let unit = if is_metric { 96.0 / 2.54 } else { 96.0 };
        // Numbers are not nearer than they can be read, and parts of a unit not nearer than seen.
        let steps = [1.0, 2.0, 5.0, 10.0, 20.0];
        let step = steps
            .into_iter()
            .find(|step| step * unit * scale.zoom >= 26.0)
            .unwrap_or(50.0);
        let parts: &[f64] = if is_metric {
            &[4.0, 2.0]
        } else {
            &[8.0, 4.0, 2.0]
        };
        let is_wide = |part: &f64| unit * step * scale.zoom / part >= 6.0;
        let part = parts.iter().copied().find(is_wide).unwrap_or(1.0);
        let pixel = unit * step * scale.zoom / part;
        let origin = scale.origin + zero * scale.zoom;
        let first = (scale.origin.max(0.0) - origin) / pixel;
        let last = ((scale.origin + scale.length * scale.zoom).min(length) - origin) / pixel;
        let lines = pen(0xFF8A_8A8A, 1.0);
        let foreground = TextElement::get_foreground(self);
        let dark = brush(0xFF50_5050);
        for index in first.ceil() as i64..=last.floor() as i64 {
            let place = origin + index as f64 * pixel;
            let at = place.round() + 0.5;
            let line = |from: f64, to: f64, context: &mut DrawingContext| match is_horizontal {
                true => context.draw_line(&lines, Point::new(at, from), Point::new(at, to)),
                false => context.draw_line(&lines, Point::new(from, at), Point::new(to, at)),
            };
            if index % part as i64 != 0 {
                let half = if index * 2 % part as i64 == 0 {
                    3.0
                } else {
                    1.0
                };
                line(across / 2.0 - half, across / 2.0 + half, context);
                continue;
            }
            let value = (index as f64 * step / part * sign).abs().round();
            if value == 0.0 {
                continue;
            }
            let on_page = (place - scale.origin) / scale.zoom;
            let is_inside = (scale.inside.0..=scale.inside.1).contains(&on_page);
            let number = FormattedText::new(
                &format!("{value}"),
                Locale::UNKNOWN,
                FlowDirection::LeftToRight,
                Typeface::default_typeface(),
                9.0,
                if is_inside {
                    Some(dark.clone())
                } else {
                    foreground.clone()
                },
            );
            let (width, height) = (number.width(), number.height());
            let corner = Point::new(at - width / 2.0, (across - height) / 2.0);
            if is_horizontal {
                context.draw_text(&number, corner);
            } else {
                // The number is turned, to be read from the right.
                let turn = Matrix::create_translation(-at, -across / 2.0)
                    * Matrix::create_rotation(-std::f64::consts::FRAC_PI_2)
                    * Matrix::create_translation(across / 2.0, at);
                let turned = context.push_transform(turn);
                context.draw_text(&number, corner);
                context.pop(turned);
            }
        }
    }

    /// The marks with their places on the ruler, those on top first.
    fn marks(scale: &Scale) -> Vec<(Mark, Rect)> {
        let Some(text) = &scale.text else {
            return Vec::new();
        };
        let on_ruler = |place: f64| scale.origin + place * scale.zoom;
        let from_start = |twips: i32| match text.right_to_left {
            true => on_ruler(text.right - f64::from(twips) / TWIPS),
            false => on_ruler(text.left + f64::from(twips) / TWIPS),
        };
        let end = match text.right_to_left {
            true => on_ruler(text.left + f64::from(text.end) / TWIPS),
            false => on_ruler(text.right - f64::from(text.end) / TWIPS),
        };
        let (first, rest) = (from_start(text.start + text.first), from_start(text.start));
        let mut marks = vec![
            (Mark::FirstLine, Rect::new(first - 4.5, 0.0, 9.0, 7.0)),
            (
                Mark::Hanging,
                Rect::new(rest - 4.5, THICKNESS - 12.0, 9.0, 6.0),
            ),
            (
                Mark::Start,
                Rect::new(rest - 4.5, THICKNESS - 6.0, 9.0, 5.0),
            ),
            (Mark::End, Rect::new(end - 4.5, THICKNESS - 8.0, 9.0, 7.0)),
        ];
        marks.extend(text.tabs.iter().map(|tab| {
            (
                Mark::Tab(*tab),
                Rect::new(from_start(tab.position) - 4.0, 8.0, 8.0, 8.0),
            )
        }));
        marks
    }

    fn draw_marks(&self, context: &mut DrawingContext, scale: &Scale) {
        let line = pen(0xFF2B_7CD3, 1.4);
        for (mark, rect) in Self::marks(scale) {
            let (left, right, middle) = (rect.x, rect.right(), rect.center().x);
            let (top, bottom) = (rect.y, rect.bottom());
            let mut shape = |points: &[(f64, f64)]| {
                for pair in points.windows(2) {
                    let [from, to] = [pair[0], pair[1]].map(|(x, y)| Point::new(x, y));
                    context.draw_line(&line, from, to);
                }
            };
            match mark {
                Mark::FirstLine => {
                    shape(&[
                        (left, top + 1.0),
                        (right, top + 1.0),
                        (middle, bottom),
                        (left, top + 1.0),
                    ]);
                }
                Mark::Hanging | Mark::End => {
                    shape(&[
                        (left, bottom),
                        (right, bottom),
                        (middle, top),
                        (left, bottom),
                    ]);
                }
                Mark::Start => {
                    shape(&[
                        (left, top),
                        (right, top),
                        (right, bottom),
                        (left, bottom),
                        (left, top),
                    ]);
                }
                Mark::Tab(tab) => {
                    shape(&[(middle, top), (middle, bottom)]);
                    match tab.kind {
                        TabKind::Start | TabKind::Number => {
                            shape(&[(middle, bottom), (right, bottom)])
                        }
                        TabKind::End => shape(&[(left, bottom), (middle, bottom)]),
                        TabKind::Bar | TabKind::Clear => {}
                        TabKind::Center => shape(&[(left, bottom), (right, bottom)]),
                        TabKind::Decimal => {
                            shape(&[(left, bottom), (right, bottom)]);
                            shape(&[(right - 1.5, top + 2.5), (right, top + 2.5)]);
                        }
                    }
                }
                Mark::NearMargin | Mark::FarMargin => {}
            }
        }
    }

    /// The mark or the margin at a point of the ruler, with its distance to the point.
    fn mark_at(&self, scale: &Scale, at: Point) -> Option<(Mark, f64)> {
        let marks = Self::marks(scale);
        // Tab stops lie over the others.
        let hit = marks
            .iter()
            .rev()
            .find(|(_, rect)| rect.inflate(1.0).contains(at));
        if let Some((mark, rect)) = hit {
            return Some((*mark, rect.center().x - at.x));
        }
        let along = if self.is_horizontal() { at.x } else { at.y };
        let edges = [
            (Mark::NearMargin, scale.inside.0),
            (Mark::FarMargin, scale.inside.1),
        ];
        edges.into_iter().find_map(|(mark, edge)| {
            let away = scale.origin + edge * scale.zoom - along;
            (away.abs() <= 3.5).then_some((mark, away))
        })
    }

    fn update_cursor(&self, at: Point) {
        let is_margin = self.editor().and_then(|editor| {
            let scale = self.scale(&editor)?;
            let (mark, _) = self.mark_at(&scale, at)?;
            Some(matches!(mark, Mark::NearMargin | Mark::FarMargin) && !editor.is_read_only())
        });
        let cursor = match (is_margin == Some(true), self.is_horizontal()) {
            (false, _) => StandardCursorType::Arrow,
            (true, true) => StandardCursorType::SizeWestEast,
            (true, false) => StandardCursorType::SizeNorthSouth,
        };
        self.set_cursor(Some(Cursor::new(cursor)));
    }

    /// A double click opens the dialog for what is there.
    fn open(&self, at: Point) {
        use crate::commands::WordCommand;
        let Some(editor) = self.editor() else { return };
        let mark = self
            .scale(&editor)
            .and_then(|scale| self.mark_at(&scale, at));
        editor.canvas().request(match mark {
            Some((Mark::Tab(_), _)) => WordCommand::TabsDialog,
            Some((Mark::FirstLine | Mark::Hanging | Mark::Start | Mark::End, _)) => {
                WordCommand::ParagraphDialog
            }
            _ => WordCommand::PageSetupDialog,
        });
    }

    fn press(&self, at: Point) -> bool {
        let Some(editor) = self.editor().filter(|editor| !editor.is_read_only()) else {
            return false;
        };
        let (Some(scale), Some(session)) = (self.scale(&editor), editor.session()) else {
            return false;
        };
        let hit = self.mark_at(&scale, at);
        let (mark, grip, text) = match (hit, &scale.text) {
            (Some((mark, grip)), text) => (mark, grip, text.clone()),
            (None, Some(text)) => {
                // A press beside the marks makes a tab stop there.
                let place = self.twips_at(&scale, text, at.x);
                let room = ((text.right - text.left) * TWIPS) as i32;
                if !(1..=room).contains(&place) {
                    return false;
                }
                let kind = self.tab_kind.get();
                let tab = Tab {
                    position: self.snap(&editor, place),
                    kind,
                    leader: TabLeader::None,
                };
                let mut text = text.clone();
                text.tabs.push(tab);
                (Mark::Tab(tab), 0.0, Some(text))
            }
            _ => return false,
        };
        let margins = session.read(|known| {
            let sections = known.document().sections();
            let section = session
                .layout(|layout, _| layout.page_edge(scale.page, false))?
                .section;
            sections.get(section)?.1.margins
        });
        session.edit(|editor| editor.begin_gesture());
        *self.drag.borrow_mut() = Some(MarkDrag {
            mark,
            grip,
            text,
            margins,
            inside: scale.inside,
        });
        if hit.is_none() {
            self.drag_to(at);
        }
        true
    }

    /// A place on the ruler in twips from the start of the lines.
    fn twips_at(&self, scale: &Scale, text: &TextScale, at: f64) -> i32 {
        let place = (at - scale.origin) / scale.zoom;
        let place = if text.right_to_left {
            text.right - place
        } else {
            place - text.left
        };
        (place * TWIPS).round() as i32
    }

    /// To a sixteenth of an inch, or to a quarter of a centimeter.
    fn snap(&self, editor: &WordEditor, twips: i32) -> i32 {
        let step = if editor.is_metric() {
            1440.0 / 2.54 / 4.0
        } else {
            90.0
        };
        ((f64::from(twips) / step).round() * step).round() as i32
    }

    fn drag_to(&self, at: Point) {
        let drag = self.drag.borrow();
        let Some(drag) = &*drag else { return };
        let Some(editor) = self.editor() else { return };
        let (Some(scale), Some(session)) = (self.scale(&editor), editor.session()) else {
            return;
        };
        let along = if self.is_horizontal() { at.x } else { at.y } + drag.grip;
        if matches!(drag.mark, Mark::NearMargin | Mark::FarMargin) {
            let Some(old) = drag.margins else { return };
            let place = (along - scale.origin) / scale.zoom;
            let is_near = drag.mark == Mark::NearMargin;
            let from = if is_near {
                drag.inside.0
            } else {
                drag.inside.1
            };
            let by = ((place - from) * TWIPS).round() as i32;
            let length = (scale.length * TWIPS).round() as i32;
            let mut new = old;
            let (near, far) = match self.is_horizontal() {
                true => (&mut new.left, &mut new.right),
                false => (&mut new.top, &mut new.bottom),
            };
            let (edge, other, by) = if is_near {
                (near, *far, by)
            } else {
                (far, *near, -by)
            };
            let most = (length - other.abs() - LEAST).max(0);
            let value = self.snap(&editor, edge.abs() + by).clamp(0, most);
            *edge = if *edge < 0 { -value } else { value };
            session.edit(|editor| {
                editor.update_gesture(Action::Section, |editor| {
                    editor.change_page(SectionScope::Selected, &mut |props| {
                        props.margins = Some(new)
                    });
                })
            });
            return;
        }
        let Some(text) = &drag.text else { return };
        let room = ((text.right - text.left) * TWIPS) as i32;
        let to = self.snap(&editor, self.twips_at(&scale, text, along));
        let (start, first) = (text.start, text.first);
        let most = (room - text.end - LEAST).max(0);
        let over = match drag.mark {
            Mark::FirstLine => ParagraphProps {
                first_line: Some(to.min(most) - start),
                ..ParagraphProps::default()
            },
            // The first line stays where it is.
            Mark::Hanging => {
                let to = to.min(most);
                ParagraphProps {
                    indent_start: Some(to),
                    first_line: Some(start + first - to),
                    ..ParagraphProps::default()
                }
            }
            Mark::Start => ParagraphProps {
                indent_start: Some(to.min(most)),
                first_line: Some(first),
                ..ParagraphProps::default()
            },
            Mark::End => ParagraphProps {
                indent_end: Some((room - to).min(room - start - LEAST)),
                ..ParagraphProps::default()
            },
            Mark::Tab(tab) => {
                let mut tabs: Vec<Tab> = text.tabs.clone();
                tabs.retain(|other| *other != tab);
                if at.y < self.bounds().height + OFF && at.y > -OFF {
                    tabs.retain(|other| other.position != to);
                    tabs.push(Tab {
                        position: to.clamp(0, room),
                        ..tab
                    });
                }
                session.edit(|editor| {
                    editor.update_gesture(Action::ParagraphFormat, |editor| editor.set_tabs(&tabs))
                });
                return;
            }
            Mark::NearMargin | Mark::FarMargin => return,
        };
        session.edit(|editor| {
            editor.update_gesture(Action::ParagraphFormat, |editor| {
                editor.format_paragraphs(&over)
            })
        });
    }
}
