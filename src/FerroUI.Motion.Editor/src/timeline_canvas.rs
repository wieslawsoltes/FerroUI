//! Custom-rendered interactive Motion Timeline canvas (`MotionTimelineCanvas`).
//!
//! Renders the synchronized millisecond ruler, crisp `#F25F5C` playhead with cap,
//! hierarchical timeline segments (with drag-to-move, edge-handle resize, selection
//! highlights, and `∞` loop badges), named gold labels, expanded property rows with
//! interactive keyframe diamonds, marquee box selection, and `[ ]` clamp bracket overlays.

use crate::theme::{
    brush, formatted_text, formatted_text_bold, pen, rgb_with_alpha, ACCENT_ACTIVE, ACCENT_DIRTY,
    ACCENT_PLAYHEAD, BG_CHROME, BG_PANEL, BORDER_HAIRLINE, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use ferroui_base::input::{
    IPointer, InputElement, InputElementImpl, InputElementImplExt, MouseButton,
    PointerCaptureLostEventArgs, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs, PointerWheelEventArgs,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::{BoxShadows, DrawingContext};
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect,
    Ref, StyledElementImpl, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub const RULER_HEIGHT: f64 = 24.0;
pub const ROW_HEIGHT: f64 = 26.0;
const EDGE_HANDLE_PX: f64 = 7.0;
const INSET_LEFT: f64 = 12.0;

/// Visual row model rendered by `MotionTimelineCanvas`.
#[derive(Clone, Debug)]
pub enum TimelineCanvasRow {
    RootSummary {
        id: String,
        start_ms: f64,
        end_ms: f64,
        color_rgb: u32,
        infinite: bool,
    },
    Segment {
        entry_index: usize,
        id: String,
        start_ms: f64,
        end_ms: f64,
        color_rgb: u32,
        selected: bool,
        muted: bool,
        infinite: bool,
    },
    Label {
        entry_index: usize,
        id: String,
        time_ms: f64,
        selected: bool,
    },
    PropertyTrack {
        entry_index: usize,
        property: String,
        start_ms: f64,
        end_ms: f64,
        color_rgb: u32,
        keyframe_times_ms: Vec<f64>,
        selected_keyframes: Vec<f64>,
        selected: bool,
        muted: bool,
    },
}

/// Interactive edit emitted by `MotionTimelineCanvas` on pointer gestures.
#[derive(Clone, Debug)]
pub enum TimelineCanvasEvent {
    Seek(f64),
    SelectEntry { entry_index: usize, additive: bool },
    SelectProperty { entry_index: usize, property: String },
    MoveSegment { entry_index: usize, new_start_ms: f64 },
    ResizeSegment { entry_index: usize, new_duration_ms: f64 },
    ResizeSegmentLeft {
        entry_index: usize,
        new_start_ms: f64,
        fixed_end_ms: f64,
    },
    MoveKeyframe {
        entry_index: usize,
        property: String,
        old_ms: f64,
        new_ms: f64,
        duplicate: bool,
    },
    MarqueeSelect {
        entries: Vec<usize>,
        keyframes: Vec<(usize, String, f64)>,
    },
    SetClampRange(Option<(f64, f64)>),
    ContextMenu {
        entry_index: Option<usize>,
        property: Option<String>,
        x: f64,
        y: f64,
    },
    Zoom { factor: f64, pivot_ms: f64 },
    Pan(f64),
}

type EventCallback = Rc<dyn Fn(TimelineCanvasEvent)>;

#[derive(Clone)]
enum CanvasDrag {
    Scrub {
        pointer: Rc<dyn IPointer>,
    },
    MoveSegment {
        pointer: Rc<dyn IPointer>,
        entry_index: usize,
        initial_start_ms: f64,
        origin_x: f64,
    },
    ResizeSegmentLeft {
        pointer: Rc<dyn IPointer>,
        entry_index: usize,
        initial_start_ms: f64,
        initial_end_ms: f64,
        origin_x: f64,
    },
    ResizeSegmentRight {
        pointer: Rc<dyn IPointer>,
        entry_index: usize,
        initial_start_ms: f64,
        initial_end_ms: f64,
        origin_x: f64,
    },
    DragClampLeft {
        pointer: Rc<dyn IPointer>,
        fixed_end_ms: f64,
    },
    DragClampRight {
        pointer: Rc<dyn IPointer>,
        fixed_start_ms: f64,
    },
    MoveKeyframe {
        pointer: Rc<dyn IPointer>,
        entry_index: usize,
        property: String,
        initial_ms: f64,
        current_ms: f64,
        duplicate: bool,
    },
    Marquee {
        pointer: Rc<dyn IPointer>,
        start: Point,
        current: Point,
    },
}

#[repr(C)]
pub struct MotionTimelineCanvas {
    base: Control,
    rows: RefCell<Vec<TimelineCanvasRow>>,
    view_start_ms: Cell<f64>,
    view_end_ms: Cell<f64>,
    playhead_ms: Cell<f64>,
    clamp_range_ms: Cell<Option<(f64, f64)>>,
    snap_step_ms: Cell<Option<f64>>,
    drag: RefCell<Option<CanvasDrag>>,
    on_event: RefCell<Option<EventCallback>>,
}

ferro_class!(MotionTimelineCanvas: Control);
ferro_class_info!(MotionTimelineCanvas {
    new: MotionTimelineCanvas::new
});
ferro_impl_classes!(
    MotionTimelineCanvas: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    ControlImpl
);

impl MotionTimelineCanvas {
    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self {
            base: Control::construct(),
            rows: RefCell::new(Vec::new()),
            view_start_ms: Cell::new(0.0),
            view_end_ms: Cell::new(2000.0),
            playhead_ms: Cell::new(0.0),
            clamp_range_ms: Cell::new(None),
            snap_step_ms: Cell::new(Some(50.0)),
            drag: RefCell::new(None),
            on_event: RefCell::new(None),
        });
        this.set_focusable(true);
        this.set_min_width(240.0);
        this.set_min_height(140.0);
        this
    }

    pub fn set_rows(&self, rows: Vec<TimelineCanvasRow>) {
        let height = RULER_HEIGHT + (rows.len().max(4) as f64) * ROW_HEIGHT + 8.0;
        self.set_min_height(height);
        *self.rows.borrow_mut() = rows;
        self.invalidate_visual();
    }

    pub fn set_viewport(&self, start_ms: f64, end_ms: f64, playhead_ms: f64) {
        self.view_start_ms.set(start_ms.max(0.0));
        self.view_end_ms.set(end_ms.max(start_ms + 50.0));
        self.playhead_ms.set(playhead_ms.max(0.0));
        self.invalidate_visual();
    }

    pub fn set_clamp_range(&self, range: Option<(f64, f64)>) {
        self.clamp_range_ms.set(range);
        self.invalidate_visual();
    }

    pub fn set_snap_step(&self, step_ms: Option<f64>) {
        self.snap_step_ms.set(step_ms);
    }

    pub fn on_event(&self, cb: impl Fn(TimelineCanvasEvent) + 'static) {
        *self.on_event.borrow_mut() = Some(Rc::new(cb));
    }

    fn emit(&self, event: TimelineCanvasEvent) {
        let cb = self.on_event.borrow().clone();
        if let Some(cb) = cb {
            cb(event);
        }
    }

    fn plot_width(&self) -> f64 {
        (self.bounds().width - INSET_LEFT - 12.0).max(40.0)
    }

    fn ms_to_x(&self, ms: f64) -> f64 {
        let span = (self.view_end_ms.get() - self.view_start_ms.get()).max(1.0);
        INSET_LEFT + ((ms - self.view_start_ms.get()) / span) * self.plot_width()
    }

    fn x_to_ms(&self, x: f64) -> f64 {
        let span = (self.view_end_ms.get() - self.view_start_ms.get()).max(1.0);
        let raw = self.view_start_ms.get() + ((x - INSET_LEFT) / self.plot_width()) * span;
        raw.max(0.0)
    }

    fn snap(&self, ms: f64) -> f64 {
        match self.snap_step_ms.get() {
            Some(step) if step > 0.0 => ((ms / step).round() * step).max(0.0),
            _ => ms.max(0.0),
        }
    }

    fn clear_drag(&self) {
        if let Some(drag) = self.drag.borrow_mut().take() {
            let ptr = match drag {
                CanvasDrag::Scrub { pointer }
                | CanvasDrag::MoveSegment { pointer, .. }
                | CanvasDrag::ResizeSegmentLeft { pointer, .. }
                | CanvasDrag::ResizeSegmentRight { pointer, .. }
                | CanvasDrag::DragClampLeft { pointer, .. }
                | CanvasDrag::DragClampRight { pointer, .. }
                | CanvasDrag::MoveKeyframe { pointer, .. }
                | CanvasDrag::Marquee { pointer, .. } => pointer,
            };
            if ptr.captured().as_ref() == Some(&self.to_ref().upcast::<InputElement>()) {
                ptr.capture(None);
            }
            self.invalidate_visual();
        }
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for MotionTimelineCanvas {
    fn on_pointer_pressed(this: &Self, event: &PointerPressedEventArgs) {
        let pos = event.get_position(Some(this));
        // Right-click opens timeline context menu
        if event.properties().is_right_button_pressed {
            let row_idx = if pos.y > RULER_HEIGHT {
                Some(((pos.y - RULER_HEIGHT) / ROW_HEIGHT).floor() as usize)
            } else {
                None
            };
            let (entry_index, property) = row_idx
                .and_then(|i| this.rows.borrow().get(i).cloned())
                .map(|row| match row {
                    TimelineCanvasRow::Segment { entry_index, .. }
                    | TimelineCanvasRow::Label { entry_index, .. } => (Some(entry_index), None),
                    TimelineCanvasRow::PropertyTrack {
                        entry_index,
                        property,
                        ..
                    } => (Some(entry_index), Some(property)),
                    TimelineCanvasRow::RootSummary { .. } => (None, None),
                })
                .unwrap_or((None, None));
            this.emit(TimelineCanvasEvent::ContextMenu {
                entry_index,
                property,
                x: pos.x,
                y: pos.y,
            });
            event.set_handled(true);
            return;
        }
        if !event.properties().is_left_button_pressed {
            return Self::parent_on_pointer_pressed(this, event);
        }
        this.focus();
        let ptr = event.pointer().clone();
        let mods = event.key_modifiers();

        if pos.y <= RULER_HEIGHT {
            // Check draggable clamp bracket handles `[` and `]`
            if let Some((c_start, c_end)) = this.clamp_range_ms.get() {
                let cx0 = this.ms_to_x(c_start);
                let cx1 = this.ms_to_x(c_end);
                if (pos.x - cx0).abs() <= 7.0 {
                    *this.drag.borrow_mut() = Some(CanvasDrag::DragClampLeft {
                        pointer: ptr.clone(),
                        fixed_end_ms: c_end,
                    });
                    ptr.capture(Some(&this.to_ref().upcast::<InputElement>()));
                    event.set_handled(true);
                    return;
                }
                if (pos.x - cx1).abs() <= 7.0 {
                    *this.drag.borrow_mut() = Some(CanvasDrag::DragClampRight {
                        pointer: ptr.clone(),
                        fixed_start_ms: c_start,
                    });
                    ptr.capture(Some(&this.to_ref().upcast::<InputElement>()));
                    event.set_handled(true);
                    return;
                }
            }

            let ms = this.snap(this.x_to_ms(pos.x));
            this.playhead_ms.set(ms);
            *this.drag.borrow_mut() = Some(CanvasDrag::Scrub {
                pointer: ptr.clone(),
            });
            ptr.capture(Some(&this.to_ref().upcast::<InputElement>()));
            this.emit(TimelineCanvasEvent::Seek(ms));
            event.set_handled(true);
            this.invalidate_visual();
            return;
        }

        let row_idx = ((pos.y - RULER_HEIGHT) / ROW_HEIGHT).floor() as usize;
        let hit_row = this.rows.borrow().get(row_idx).cloned();
        if let Some(row) = hit_row {
            match row {
                TimelineCanvasRow::Segment {
                    entry_index,
                    start_ms,
                    end_ms,
                    ..
                } => {
                    let x0 = this.ms_to_x(start_ms);
                    let x1 = this.ms_to_x(end_ms).max(x0 + 18.0);
                    if pos.x >= x0 - 4.0 && pos.x <= x1 + 4.0 {
                        this.emit(TimelineCanvasEvent::SelectEntry {
                            entry_index,
                            additive: mods.contains(ferroui_base::input::KeyModifiers::SHIFT),
                        });
                        if (pos.x - x0).abs() <= EDGE_HANDLE_PX && (x1 - x0) > EDGE_HANDLE_PX * 2.5 {
                            *this.drag.borrow_mut() = Some(CanvasDrag::ResizeSegmentLeft {
                                pointer: ptr.clone(),
                                entry_index,
                                initial_start_ms: start_ms,
                                initial_end_ms: end_ms,
                                origin_x: pos.x,
                            });
                        } else if (pos.x - x1).abs() <= EDGE_HANDLE_PX {
                            *this.drag.borrow_mut() = Some(CanvasDrag::ResizeSegmentRight {
                                pointer: ptr.clone(),
                                entry_index,
                                initial_start_ms: start_ms,
                                initial_end_ms: end_ms,
                                origin_x: pos.x,
                            });
                        } else {
                            *this.drag.borrow_mut() = Some(CanvasDrag::MoveSegment {
                                pointer: ptr.clone(),
                                entry_index,
                                initial_start_ms: start_ms,
                                origin_x: pos.x,
                            });
                        }
                        ptr.capture(Some(&this.to_ref().upcast::<InputElement>()));
                        event.set_handled(true);
                        this.invalidate_visual();
                        return;
                    }
                }
                TimelineCanvasRow::Label {
                    entry_index,
                    time_ms,
                    ..
                } => {
                    this.emit(TimelineCanvasEvent::SelectEntry {
                        entry_index,
                        additive: false,
                    });
                    *this.drag.borrow_mut() = Some(CanvasDrag::MoveSegment {
                        pointer: ptr.clone(),
                        entry_index,
                        initial_start_ms: time_ms,
                        origin_x: pos.x,
                    });
                    ptr.capture(Some(&this.to_ref().upcast::<InputElement>()));
                    event.set_handled(true);
                    return;
                }
                TimelineCanvasRow::PropertyTrack {
                    entry_index,
                    property,
                    keyframe_times_ms,
                    ..
                } => {
                    this.emit(TimelineCanvasEvent::SelectProperty {
                        entry_index,
                        property: property.clone(),
                    });
                    if let Some(&kf_ms) = keyframe_times_ms
                        .iter()
                        .find(|&&t| (this.ms_to_x(t) - pos.x).abs() <= 8.0)
                    {
                        if event.click_count() >= 2 {
                            this.emit(TimelineCanvasEvent::Seek(kf_ms));
                            event.set_handled(true);
                            return;
                        }
                        *this.drag.borrow_mut() = Some(CanvasDrag::MoveKeyframe {
                            pointer: ptr.clone(),
                            entry_index,
                            property,
                            initial_ms: kf_ms,
                            current_ms: kf_ms,
                            duplicate: mods.contains(ferroui_base::input::KeyModifiers::ALT),
                        });
                        ptr.capture(Some(&this.to_ref().upcast::<InputElement>()));
                        event.set_handled(true);
                        this.invalidate_visual();
                        return;
                    }
                }
                TimelineCanvasRow::RootSummary { .. } => {}
            }
        }

        // Empty track area starts marquee box selection
        *this.drag.borrow_mut() = Some(CanvasDrag::Marquee {
            pointer: ptr.clone(),
            start: pos,
            current: pos,
        });
        ptr.capture(Some(&this.to_ref().upcast::<InputElement>()));
        event.set_handled(true);
        this.invalidate_visual();
    }

    fn on_pointer_moved(this: &Self, event: &PointerEventArgs) {
        let pos = event.get_position(Some(this));
        let action = {
            let mut drag_ref = this.drag.borrow_mut();
            match drag_ref.as_mut() {
                Some(CanvasDrag::Scrub { .. }) => {
                    let ms = this.snap(this.x_to_ms(pos.x));
                    this.playhead_ms.set(ms);
                    Some(TimelineCanvasEvent::Seek(ms))
                }
                Some(CanvasDrag::MoveSegment {
                    entry_index,
                    initial_start_ms,
                    origin_x,
                    ..
                }) => {
                    let delta_ms = this.x_to_ms(pos.x) - this.x_to_ms(*origin_x);
                    let new_start = this.snap((*initial_start_ms + delta_ms).max(0.0));
                    Some(TimelineCanvasEvent::MoveSegment {
                        entry_index: *entry_index,
                        new_start_ms: new_start,
                    })
                }
                Some(CanvasDrag::ResizeSegmentLeft {
                    entry_index,
                    initial_start_ms,
                    initial_end_ms,
                    origin_x,
                    ..
                }) => {
                    let delta_ms = this.x_to_ms(pos.x) - this.x_to_ms(*origin_x);
                    let new_start = this
                        .snap((*initial_start_ms + delta_ms).clamp(0.0, (*initial_end_ms - 20.0).max(0.0)));
                    Some(TimelineCanvasEvent::ResizeSegmentLeft {
                        entry_index: *entry_index,
                        new_start_ms: new_start,
                        fixed_end_ms: *initial_end_ms,
                    })
                }
                Some(CanvasDrag::ResizeSegmentRight {
                    entry_index,
                    initial_start_ms,
                    initial_end_ms,
                    origin_x,
                    ..
                }) => {
                    let delta_ms = this.x_to_ms(pos.x) - this.x_to_ms(*origin_x);
                    let new_end = this.snap((*initial_end_ms + delta_ms).max(*initial_start_ms + 20.0));
                    Some(TimelineCanvasEvent::ResizeSegment {
                        entry_index: *entry_index,
                        new_duration_ms: (new_end - *initial_start_ms).max(20.0),
                    })
                }
                Some(CanvasDrag::DragClampLeft { fixed_end_ms, .. }) => {
                    let ms = this.snap(this.x_to_ms(pos.x)).min((*fixed_end_ms - 20.0).max(0.0));
                    this.clamp_range_ms.set(Some((ms, *fixed_end_ms)));
                    Some(TimelineCanvasEvent::SetClampRange(Some((ms, *fixed_end_ms))))
                }
                Some(CanvasDrag::DragClampRight { fixed_start_ms, .. }) => {
                    let ms = this.snap(this.x_to_ms(pos.x)).max(*fixed_start_ms + 20.0);
                    this.clamp_range_ms.set(Some((*fixed_start_ms, ms)));
                    Some(TimelineCanvasEvent::SetClampRange(Some((*fixed_start_ms, ms))))
                }
                Some(CanvasDrag::MoveKeyframe { current_ms, .. }) => {
                    *current_ms = this.snap(this.x_to_ms(pos.x));
                    None
                }
                Some(CanvasDrag::Marquee { current, .. }) => {
                    *current = pos;
                    None
                }
                None => None,
            }
        };
        if let Some(ev) = action {
            this.emit(ev);
            event.set_handled(true);
            this.invalidate_visual();
        } else if this.drag.borrow().is_some() {
            event.set_handled(true);
            this.invalidate_visual();
        }
        Self::parent_on_pointer_moved(this, event);
    }

    fn on_pointer_released(this: &Self, event: &PointerReleasedEventArgs) {
        if event.initial_press_mouse_button() != MouseButton::Left {
            return Self::parent_on_pointer_released(this, event);
        }
        let finalize = this.drag.borrow().clone();
        this.clear_drag();
        match finalize {
            Some(CanvasDrag::MoveKeyframe {
                entry_index,
                property,
                initial_ms,
                current_ms,
                duplicate,
                ..
            }) => {
                if (current_ms - initial_ms).abs() > 1e-3 || duplicate {
                    this.emit(TimelineCanvasEvent::MoveKeyframe {
                        entry_index,
                        property,
                        old_ms: initial_ms,
                        new_ms: current_ms,
                        duplicate,
                    });
                }
            }
            Some(CanvasDrag::Marquee { start, current, .. }) => {
                let rect = Rect::new(
                    start.x.min(current.x),
                    start.y.min(current.y),
                    (current.x - start.x).abs(),
                    (current.y - start.y).abs(),
                );
                if rect.width > 4.0 || rect.height > 4.0 {
                    let mut entries = Vec::new();
                    let mut keyframes = Vec::new();
                    for (i, row) in this.rows.borrow().iter().enumerate() {
                        let y0 = RULER_HEIGHT + i as f64 * ROW_HEIGHT;
                        let y1 = y0 + ROW_HEIGHT;
                        if y1 < rect.y || y0 > rect.y + rect.height {
                            continue;
                        }
                        match row {
                            TimelineCanvasRow::Segment {
                                entry_index,
                                start_ms,
                                end_ms,
                                ..
                            } => {
                                let x0 = this.ms_to_x(*start_ms);
                                let x1 = this.ms_to_x(*end_ms);
                                if x1 >= rect.x && x0 <= rect.x + rect.width {
                                    entries.push(*entry_index);
                                }
                            }
                            TimelineCanvasRow::PropertyTrack {
                                entry_index,
                                property,
                                keyframe_times_ms,
                                ..
                            } => {
                                for &kf in keyframe_times_ms {
                                    let kx = this.ms_to_x(kf);
                                    if kx >= rect.x && kx <= rect.x + rect.width {
                                        keyframes.push((*entry_index, property.clone(), kf));
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    this.emit(TimelineCanvasEvent::MarqueeSelect { entries, keyframes });
                }
            }
            _ => {}
        }
        event.set_handled(true);
        Self::parent_on_pointer_released(this, event);
    }

    fn on_pointer_capture_lost(this: &Self, event: &PointerCaptureLostEventArgs) {
        this.clear_drag();
        Self::parent_on_pointer_capture_lost(this, event);
    }

    fn on_pointer_wheel_changed(this: &Self, event: &PointerWheelEventArgs) {
        let pos = event.get_position(Some(this));
        let mods = event.key_modifiers();
        if mods.contains(ferroui_base::input::KeyModifiers::CONTROL)
            || mods.contains(ferroui_base::input::KeyModifiers::META)
        {
            let factor = if event.delta().y > 0.0 { 1.2 } else { 0.83 };
            this.emit(TimelineCanvasEvent::Zoom {
                factor,
                pivot_ms: this.x_to_ms(pos.x),
            });
            event.set_handled(true);
        } else if mods.contains(ferroui_base::input::KeyModifiers::SHIFT) {
            let span = (this.view_end_ms.get() - this.view_start_ms.get()).max(50.0);
            this.emit(TimelineCanvasEvent::Pan(-event.delta().y * span * 0.1));
            event.set_handled(true);
        }
        Self::parent_on_pointer_wheel_changed(this, event);
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for MotionTimelineCanvas {
    fn render(this: &Self, context: &mut DrawingContext) {
        let bounds = Rect::from_size(this.bounds().size());
        if bounds.width <= 1.0 || bounds.height <= 1.0 {
            return;
        }
        let bg = brush(BG_CHROME);
        context.draw_rectangle(Some(&bg), None, bounds, 0.0, 0.0, &BoxShadows::default());
        let clip = context.push_clip(bounds);

        // Ruler background
        let ruler_bg = brush(BG_PANEL);
        context.draw_rectangle(
            Some(&ruler_bg),
            None,
            Rect::new(0.0, 0.0, bounds.width, RULER_HEIGHT),
            0.0,
            0.0,
            &BoxShadows::default(),
        );
        let hairline = pen(BORDER_HAIRLINE, 1.0);
        context.draw_line(
            &hairline,
            Point::new(0.0, RULER_HEIGHT - 0.5),
            Point::new(bounds.width, RULER_HEIGHT - 0.5),
        );

        // Adaptive tick grid
        let start = this.view_start_ms.get();
        let end = this.view_end_ms.get();
        let span = (end - start).max(1.0);
        let major_step = pick_tick_step_ms(span, this.plot_width());
        let minor_step = (major_step / 5.0).max(10.0);

        let minor_pen = pen(0xFF22_252B, 1.0);
        let major_pen = pen(0xFF2D_313A, 1.0);
        let tick_pen = pen(0xFF56_5D6C, 1.0);

        let first_minor = (start / minor_step).floor() * minor_step;
        let mut t = first_minor;
        let mut guard = 0;
        while t <= end + minor_step * 0.1 && guard < 1200 {
            guard += 1;
            if t >= start - 1e-3 {
                let x = this.ms_to_x(t).round() + 0.5;
                let is_major = ((t / major_step) - (t / major_step).round()).abs() < 0.01;
                if is_major {
                    context.draw_line(
                        &major_pen,
                        Point::new(x, RULER_HEIGHT),
                        Point::new(x, bounds.height),
                    );
                    context.draw_line(
                        &tick_pen,
                        Point::new(x, RULER_HEIGHT - 8.0),
                        Point::new(x, RULER_HEIGHT),
                    );
                    let label = formatted_text(&format!("{:.0}", t), 9.5, TEXT_MUTED);
                    context.draw_text(&label, Point::new(x + 3.0, 4.0));
                } else {
                    context.draw_line(
                        &minor_pen,
                        Point::new(x, RULER_HEIGHT - 4.0),
                        Point::new(x, RULER_HEIGHT),
                    );
                }
            }
            t += minor_step;
        }

        // Draw rows
        let rows = this.rows.borrow();
        let row_line_pen = pen(0xFF22_252B, 1.0);
        for (i, row) in rows.iter().enumerate() {
            let y = RULER_HEIGHT + i as f64 * ROW_HEIGHT;
            let row_rect = Rect::new(0.0, y, bounds.width, ROW_HEIGHT);
            if i % 2 == 1 {
                let stripe = brush(0xFF19_1B1F);
                context.draw_rectangle(Some(&stripe), None, row_rect, 0.0, 0.0, &BoxShadows::default());
            }
            context.draw_line(
                &row_line_pen,
                Point::new(0.0, y + ROW_HEIGHT - 0.5),
                Point::new(bounds.width, y + ROW_HEIGHT - 0.5),
            );

            match row {
                TimelineCanvasRow::RootSummary {
                    id,
                    start_ms,
                    end_ms,
                    color_rgb,
                    infinite,
                } => {
                    let x0 = this.ms_to_x(*start_ms);
                    let x1 = this.ms_to_x(*end_ms).max(x0 + 28.0);
                    let bar = Rect::new(x0, y + 3.0, (x1 - x0).max(20.0), ROW_HEIGHT - 6.0);
                    let fill = brush(rgb_with_alpha(*color_rgb, 0x55));
                    let stroke = pen(rgb_with_alpha(*color_rgb, 0xCC), 1.0);
                    context.draw_rectangle(Some(&fill), Some(&stroke), bar, 4.0, 4.0, &BoxShadows::default());
                    let label = formatted_text_bold(&format!("≡  {id}"), 10.5, TEXT_PRIMARY);
                    context.draw_text(&label, Point::new(bar.x + 8.0, y + 6.0));
                    if *infinite {
                        let inf = formatted_text("∞", 12.0, ACCENT_DIRTY);
                        context.draw_text(&inf, Point::new((bar.x + bar.width - 18.0).max(bar.x + 6.0), y + 4.5));
                    }
                }
                TimelineCanvasRow::Segment {
                    id,
                    start_ms,
                    end_ms,
                    color_rgb,
                    selected,
                    muted,
                    infinite,
                    ..
                } => {
                    let x0 = this.ms_to_x(*start_ms);
                    let x1 = this.ms_to_x(*end_ms).max(x0 + 22.0);
                    let bar = Rect::new(x0, y + 3.0, (x1 - x0).max(18.0), ROW_HEIGHT - 6.0);
                    let alpha = if *muted {
                        0x26
                    } else if *selected {
                        0xCC
                    } else {
                        0x58
                    };
                    let fill = brush(rgb_with_alpha(*color_rgb, alpha));
                    let stroke = pen(
                        if *selected {
                            0xFFFF_FFFF
                        } else {
                            rgb_with_alpha(*color_rgb, if *muted { 0x44 } else { 0xAA })
                        },
                        if *selected { 1.5 } else { 1.0 },
                    );
                    context.draw_rectangle(Some(&fill), Some(&stroke), bar, 4.0, 4.0, &BoxShadows::default());
                    let text_col = if *selected {
                        0xFF10_1412
                    } else if *muted {
                        TEXT_MUTED
                    } else {
                        TEXT_PRIMARY
                    };
                    let txt = formatted_text(&format!("▷  {id}"), 10.5, text_col);
                    context.draw_text(&txt, Point::new(bar.x + 7.0, y + 6.0));
                    // Subtle resize handles when selected
                    if *selected && bar.width > 16.0 {
                        let handle = brush(0xFF10_1412);
                        context.draw_rectangle(
                            Some(&handle),
                            None,
                            Rect::new(bar.x + 3.0, bar.y + 4.0, 2.0, bar.height - 8.0),
                            1.0,
                            1.0,
                            &BoxShadows::default(),
                        );
                        context.draw_rectangle(
                            Some(&handle),
                            None,
                            Rect::new(bar.x + bar.width - 5.0, bar.y + 4.0, 2.0, bar.height - 8.0),
                            1.0,
                            1.0,
                            &BoxShadows::default(),
                        );
                    }
                    if *infinite {
                        let inf = formatted_text("∞", 11.5, text_col);
                        context.draw_text(&inf, Point::new((bar.x + bar.width - 18.0).max(bar.x + 6.0), y + 4.5));
                    }
                }
                TimelineCanvasRow::Label {
                    id,
                    time_ms,
                    selected,
                    ..
                } => {
                    let x = this.ms_to_x(*time_ms);
                    let cy = y + ROW_HEIGHT * 0.5;
                    draw_diamond(
                        context,
                        Point::new(x, cy),
                        5.0,
                        if *selected { ACCENT_DIRTY } else { 0xFF8A_7230 },
                        ACCENT_DIRTY,
                    );
                    let txt = formatted_text(id, 10.5, ACCENT_DIRTY);
                    context.draw_text(&txt, Point::new(x + 10.0, y + 6.0));
                }
                TimelineCanvasRow::PropertyTrack {
                    start_ms,
                    end_ms,
                    color_rgb,
                    keyframe_times_ms,
                    selected_keyframes,
                    selected,
                    muted,
                    ..
                } => {
                    if *selected {
                        let hi = brush(0xFF21_2726);
                        context.draw_rectangle(Some(&hi), None, row_rect, 0.0, 0.0, &BoxShadows::default());
                    }
                    let cy = y + ROW_HEIGHT * 0.5;
                    let x0 = this.ms_to_x(*start_ms);
                    let x1 = this.ms_to_x(*end_ms);
                    let span_pen = pen(
                        rgb_with_alpha(*color_rgb, if *muted { 0x44 } else { 0xAA }),
                        1.5,
                    );
                    context.draw_line(&span_pen, Point::new(x0, cy), Point::new(x1, cy));
                    for &kf in keyframe_times_ms {
                        let kx = this.ms_to_x(kf);
                        let is_sel = selected_keyframes.iter().any(|&s| (s - kf).abs() < 1.0);
                        let fill = if is_sel {
                            0xFFFF_FFFF
                        } else if *muted {
                            BG_PANEL
                        } else {
                            rgb_with_alpha(*color_rgb, 0xFF)
                        };
                        let border = if is_sel { ACCENT_ACTIVE } else { TEXT_SECONDARY };
                        draw_diamond(context, Point::new(kx, cy), 4.5, fill, border);
                    }
                }
            }
        }

        // Clamp range dim overlay & `[ ]` markers
        if let Some((c_start, c_end)) = this.clamp_range_ms.get() {
            let x0 = this.ms_to_x(c_start).clamp(0.0, bounds.width);
            let x1 = this.ms_to_x(c_end).clamp(0.0, bounds.width);
            let dim = brush(0x7000_0000);
            if x0 > 0.0 {
                context.draw_rectangle(
                    Some(&dim),
                    None,
                    Rect::new(0.0, RULER_HEIGHT, x0, bounds.height - RULER_HEIGHT),
                    0.0,
                    0.0,
                    &BoxShadows::default(),
                );
            }
            if x1 < bounds.width {
                context.draw_rectangle(
                    Some(&dim),
                    None,
                    Rect::new(x1, RULER_HEIGHT, bounds.width - x1, bounds.height - RULER_HEIGHT),
                    0.0,
                    0.0,
                    &BoxShadows::default(),
                );
            }
            let clamp_pen = pen(ACCENT_DIRTY, 1.5);
            context.draw_line(&clamp_pen, Point::new(x0, 0.0), Point::new(x0, bounds.height));
            context.draw_line(&clamp_pen, Point::new(x1, 0.0), Point::new(x1, bounds.height));
            let clamp_bar = brush(ACCENT_DIRTY);
            context.draw_rectangle(
                Some(&clamp_bar),
                None,
                Rect::new(x0, RULER_HEIGHT - 3.0, (x1 - x0).max(2.0), 3.0),
                0.0,
                0.0,
                &BoxShadows::default(),
            );
        }

        // Marquee rectangle
        if let Some(CanvasDrag::Marquee { start, current, .. }) = this.drag.borrow().as_ref() {
            let rect = Rect::new(
                start.x.min(current.x),
                start.y.min(current.y),
                (current.x - start.x).abs(),
                (current.y - start.y).abs(),
            );
            let fill = brush(0x337D_E068);
            let stroke = pen(ACCENT_ACTIVE, 1.0);
            context.draw_rectangle(Some(&fill), Some(&stroke), rect, 2.0, 2.0, &BoxShadows::default());
        }

        // Red playhead line + top handle cap
        let px = this.ms_to_x(this.playhead_ms.get()).round() + 0.5;
        let playhead_pen = pen(ACCENT_PLAYHEAD, 1.5);
        context.draw_line(&playhead_pen, Point::new(px, 0.0), Point::new(px, bounds.height));
        let cap = brush(ACCENT_PLAYHEAD);
        context.draw_rectangle(
            Some(&cap),
            None,
            Rect::new(px - 4.5, 0.0, 9.0, 8.0),
            2.0,
            2.0,
            &BoxShadows::default(),
        );
        context.pop(clip);
    }
}

fn draw_diamond(context: &mut DrawingContext, center: Point, radius: f64, fill_argb: u32, stroke_argb: u32) {
    let top = Point::new(center.x, center.y - radius);
    let right = Point::new(center.x + radius, center.y);
    let bottom = Point::new(center.x, center.y + radius);
    let left = Point::new(center.x - radius, center.y);
    let fill = brush(fill_argb);
    let inner = Rect::new(
        center.x - radius * 0.65,
        center.y - radius * 0.65,
        radius * 1.3,
        radius * 1.3,
    );
    context.draw_rectangle(Some(&fill), None, inner, 1.0, 1.0, &BoxShadows::default());
    let stroke = pen(stroke_argb, 1.25);
    context.draw_line(&stroke, top, right);
    context.draw_line(&stroke, right, bottom);
    context.draw_line(&stroke, bottom, left);
    context.draw_line(&stroke, left, top);
}

fn pick_tick_step_ms(span_ms: f64, width_px: f64) -> f64 {
    let desired_ticks = (width_px / 95.0).max(2.0);
    let raw = span_ms / desired_ticks;
    for candidate in [50.0, 100.0, 200.0, 250.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0] {
        if raw <= candidate {
            return candidate;
        }
    }
    10000.0
}
