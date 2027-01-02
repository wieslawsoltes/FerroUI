//! Hit-test-transparent multi-user cursor and selection overlay control ([`PresenceOverlay`]),
//! pointer tracking helper ([`attach_cursor_tracker`]), and conflict-free keyboard shortcut
//! binder ([`attach_undo_redo_shortcuts`]) for any FerroUI surface, editor, or grid.

use crate::presence::{CursorInterpolator, PeerCursor, PeerIdentity, PeerPresence};
use crate::session::{ListenerToken, MultiplayerSession};
use crate::types::TextAnchor;
use ferroui_base::input::{
    InputElement, InputElementImpl, Key, KeyEventArgs, KeyModifiers, PointerEventArgs,
};
use ferroui_base::interactivity::{
    Interactive, InteractiveImpl, RoutedEventHandlerToken, RoutingStrategies,
};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::{
    BoxShadows, DrawingContext, FlowDirection, FormattedText, IBrush, IPen, Pen, SolidColorBrush,
    StreamGeometry, Typeface,
};
use ferroui_base::platform::IGeometryContext;
use ferroui_base::utilities::current_locale;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect,
    Ref, StyledElementImpl, VisualImpl,
};
use ferroui_controls::{Control, ControlImpl};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Optional 2D affine viewport transform mapping world/canvas coordinates to overlay pixel space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportTransform {
    pub offset_x: f64,
    pub offset_y: f64,
    pub scale: f64,
}

impl Default for ViewportTransform {
    fn default() -> Self {
        Self {
            offset_x: 0.0,
            offset_y: 0.0,
            scale: 1.0,
        }
    }
}

impl ViewportTransform {
    /// Converts a world/canvas point into overlay-local coordinates.
    #[inline]
    pub fn world_to_overlay(&self, x: f64, y: f64) -> Point {
        Point::new(
            x * self.scale + self.offset_x,
            y * self.scale + self.offset_y,
        )
    }

    /// Converts an overlay/control-local point into world/canvas coordinates.
    #[inline]
    pub fn overlay_to_world(&self, point: Point) -> (f64, f64) {
        let s = if self.scale.abs() < 1e-9 {
            1.0
        } else {
            self.scale
        };
        ((point.x - self.offset_x) / s, (point.y - self.offset_y) / s)
    }
}

/// Overlay-local layout geometry for painting a remote peer's text caret and selection spans.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextPresenceGeometry {
    /// Overlay-local bounding rectangles covering selected text spans (one per visual line).
    pub selection_rects: Vec<Rect>,
    /// Overlay-local caret rectangle (for example `2.0px` wide by line height).
    pub caret_rect: Rect,
}

type GridCellResolver = Rc<dyn Fn(&str, &str, &str) -> Option<Rect>>;
type TextCursorResolver =
    Rc<dyn Fn(&str, &TextAnchor, &TextAnchor) -> Option<TextPresenceGeometry>>;

/// Transparent FerroUI [`Control`] that paints remote peer cursors, high-contrast name tags,
/// grid cell focus/editing highlights, collaborative text carets/selections, and bounding-box
/// selections on top of any FerroUI canvas, editor, `TableView`, or `TreeDataGrid`.
///
/// Automatically sets `is_hit_test_visible = false` so local pointer/keyboard input passes through
/// completely unobstructed.
#[repr(C)]
pub struct PresenceOverlay {
    base: Control,
    session: RefCell<Option<MultiplayerSession>>,
    listener_token: Cell<Option<ListenerToken>>,
    viewport_id: RefCell<Option<String>>,
    transform: Cell<ViewportTransform>,
    interpolator: RefCell<Option<CursorInterpolator>>,
    grid_cell_resolver: RefCell<Option<GridCellResolver>>,
    text_cursor_resolver: RefCell<Option<TextCursorResolver>>,
}

ferro_class!(PresenceOverlay: Control);
ferro_impl_classes!(
    PresenceOverlay: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl
);
ferro_class_info!(PresenceOverlay {
    new: PresenceOverlay::new
});

impl Drop for PresenceOverlay {
    fn drop(&mut self) {
        self.detach_session();
    }
}

impl PresenceOverlay {
    /// Creates a new hit-test-transparent `PresenceOverlay`.
    pub fn new() -> Ref<Self> {
        let overlay = instantiate!(Self {
            base: Control::construct(),
            session: RefCell::new(None),
            listener_token: Cell::new(None),
            viewport_id: RefCell::new(None),
            transform: Cell::new(ViewportTransform::default()),
            interpolator: RefCell::new(None),
            grid_cell_resolver: RefCell::new(None),
            text_cursor_resolver: RefCell::new(None),
        });
        overlay.set_is_hit_test_visible(false);
        overlay
    }

    /// Binds this overlay to `session` and invalidates its visual automatically whenever remote
    /// peer presence updates.
    pub fn bind(&self, session: MultiplayerSession) {
        self.detach_session();
        let weak = self.to_ref().downgrade();
        let token = session.subscribe_presence(move |peers: &[PeerPresence]| {
            if let Some(overlay) = weak.upgrade() {
                if let Some(interp) = overlay.interpolator.borrow_mut().as_mut() {
                    interp.sync_targets(peers);
                }
                overlay.invalidate_visual();
            }
        });
        if let Some(interp) = self.interpolator.borrow_mut().as_mut() {
            interp.sync_targets(&session.active_peers());
        }
        *self.session.borrow_mut() = Some(session);
        self.listener_token.set(Some(token));
        self.invalidate_visual();
    }

    /// Detaches the overlay from its current session.
    pub fn detach_session(&self) {
        if let (Some(token), Some(session)) =
            (self.listener_token.take(), self.session.borrow_mut().take())
        {
            session.unsubscribe_presence(token);
        }
    }

    /// Filters rendered canvas cursors to those matching `viewport_id` (`None` renders all canvas cursors).
    pub fn set_viewport_id(&self, viewport_id: Option<String>) {
        *self.viewport_id.borrow_mut() = viewport_id;
        self.invalidate_visual();
    }

    /// Returns the configured viewport filter, if any.
    pub fn viewport_id(&self) -> Option<String> {
        self.viewport_id.borrow().clone()
    }

    /// Sets the pan/zoom [`ViewportTransform`] applied to rendered canvas cursors and selection rectangles.
    pub fn set_viewport_transform(&self, transform: ViewportTransform) {
        self.transform.set(transform);
        self.invalidate_visual();
    }

    /// Returns the active [`ViewportTransform`].
    pub fn viewport_transform(&self) -> ViewportTransform {
        self.transform.get()
    }

    /// Registers a layout resolver mapping `(grid_id, row_id, column_id)` from [`PeerCursor::GridCell`]
    /// into an overlay-local [`Rect`] so remote peers' focused/edited cells render as color-coded
    /// highlights and badges automatically.
    pub fn set_grid_cell_resolver(
        &self,
        resolver: impl Fn(&str, &str, &str) -> Option<Rect> + 'static,
    ) {
        *self.grid_cell_resolver.borrow_mut() = Some(Rc::new(resolver));
        self.invalidate_visual();
    }

    /// Clears any registered grid cell resolver.
    pub fn clear_grid_cell_resolver(&self) {
        *self.grid_cell_resolver.borrow_mut() = None;
        self.invalidate_visual();
    }

    /// Registers a layout resolver mapping `(target_id, anchor, focus)` from
    /// [`PeerCursor::TextSelection`] into overlay-local [`TextPresenceGeometry`] so remote peer
    /// text carets, selection spans, and name flags paint automatically.
    pub fn set_text_cursor_resolver(
        &self,
        resolver: impl Fn(&str, &TextAnchor, &TextAnchor) -> Option<TextPresenceGeometry> + 'static,
    ) {
        *self.text_cursor_resolver.borrow_mut() = Some(Rc::new(resolver));
        self.invalidate_visual();
    }

    /// Clears any registered text cursor resolver.
    pub fn clear_text_cursor_resolver(&self) {
        *self.text_cursor_resolver.borrow_mut() = None;
        self.invalidate_visual();
    }

    /// Enables smooth exponential cursor interpolation (`smoothing_ms`, e.g. `45.0`).
    ///
    /// Call [`step_interpolation`](Self::step_interpolation) from a frame/dispatcher timer to
    /// advance smoothly between network presence packets.
    pub fn enable_interpolation(&self, smoothing_ms: f64) {
        let mut interp = CursorInterpolator::new(smoothing_ms);
        if let Some(session) = self.session.borrow().as_ref() {
            interp.sync_targets(&session.active_peers());
        }
        *self.interpolator.borrow_mut() = Some(interp);
    }

    /// Advances smooth cursor interpolation by `dt_ms` milliseconds and invalidates the visual
    /// if any cursor moved.
    pub fn step_interpolation(&self, dt_ms: f64) -> bool {
        let moved = self
            .interpolator
            .borrow_mut()
            .as_mut()
            .is_some_and(|interp| interp.step(dt_ms));
        if moved {
            self.invalidate_visual();
        }
        moved
    }

    /// Returns the active remote peers visible to this overlay right now.
    pub fn active_peers(&self) -> Vec<PeerPresence> {
        self.session
            .borrow()
            .as_ref()
            .map(MultiplayerSession::active_peers)
            .unwrap_or_default()
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for PresenceOverlay {
    fn render(this: &Self, context: &mut DrawingContext) {
        let Some(session) = this.session.borrow().clone() else {
            return;
        };
        let peers = session.active_peers();
        if peers.is_empty() {
            return;
        }
        let transform = this.transform.get();
        let filter_vp = this.viewport_id.borrow().clone();
        let grid_resolver = this.grid_cell_resolver.borrow().clone();
        let text_resolver = this.text_cursor_resolver.borrow().clone();
        let interp_guard = this.interpolator.borrow();

        for peer in &peers {
            let color_argb = peer.identity.color_argb;
            let fill_tint_argb = (0x28u32 << 24) | (color_argb & 0x00FF_FFFF);
            let edit_tint_argb = (0x44u32 << 24) | (color_argb & 0x00FF_FFFF);

            let stroke_brush: Rc<dyn IBrush> = SolidColorBrush::from_uint32(color_argb).into();
            let tint_brush: Rc<dyn IBrush> = SolidColorBrush::from_uint32(fill_tint_argb).into();
            let edit_tint_brush: Rc<dyn IBrush> =
                SolidColorBrush::from_uint32(edit_tint_argb).into();
            let pen: Rc<dyn IPen> = Pen::from_uint32(color_argb, 1.5).into();
            let bold_pen: Rc<dyn IPen> = Pen::from_uint32(color_argb, 2.25).into();

            // 1. Draw peer selection bounding boxes.
            for rect in &peer.selection.bounds {
                let top_left = transform.world_to_overlay(rect[0], rect[1]);
                let width = rect[2] * transform.scale;
                let height = rect[3] * transform.scale;
                let box_rect = Rect::new(top_left.x, top_left.y, width, height);
                context.draw_rectangle(
                    Some(&tint_brush),
                    Some(&pen),
                    box_rect,
                    3.0,
                    3.0,
                    &BoxShadows::default(),
                );
            }

            // 2. Draw peer cursor based on its active mode (Canvas, GridCell, or TextSelection).
            match &peer.cursor {
                Some(PeerCursor::Canvas { x, y, viewport_id }) => {
                    let cursor_xy = if let Some(interp) = interp_guard.as_ref() {
                        interp
                            .cursors()
                            .find(|c| c.identity.actor == peer.identity.actor)
                            .and_then(|c| {
                                if filter_vp.is_some() && c.viewport_id != filter_vp {
                                    None
                                } else {
                                    Some((c.x, c.y))
                                }
                            })
                    } else if filter_vp.is_some() && *viewport_id != filter_vp {
                        None
                    } else {
                        Some((*x, *y))
                    };
                    if let Some((wx, wy)) = cursor_xy {
                        let p = transform.world_to_overlay(wx, wy);
                        draw_cursor_pointer(context, p, &stroke_brush, &peer.identity);
                    }
                }
                Some(PeerCursor::GridCell {
                    grid_id,
                    row_id,
                    column_id,
                    editing,
                }) => {
                    if let Some(resolver) = &grid_resolver {
                        if let Some(cell_rect) = resolver(grid_id, row_id, column_id) {
                            if rect_is_valid(&cell_rect) {
                                let fill = if *editing {
                                    &edit_tint_brush
                                } else {
                                    &tint_brush
                                };
                                let border = if *editing { &bold_pen } else { &pen };
                                context.draw_rectangle(
                                    Some(fill),
                                    Some(border),
                                    cell_rect,
                                    2.0,
                                    2.0,
                                    &BoxShadows::default(),
                                );
                                let badge_y = (cell_rect.y - 18.0).max(0.0);
                                let suffix = if *editing { " ✎" } else { "" };
                                draw_peer_badge(
                                    context,
                                    Point::new(cell_rect.x, badge_y),
                                    &stroke_brush,
                                    &peer.identity,
                                    suffix,
                                );
                            }
                        }
                    }
                }
                Some(PeerCursor::TextSelection {
                    target_id,
                    anchor,
                    focus,
                }) => {
                    if let Some(resolver) = &text_resolver {
                        if let Some(geom) = resolver(target_id, anchor, focus) {
                            for sel_rect in &geom.selection_rects {
                                if rect_is_valid(sel_rect) {
                                    context.draw_rectangle(
                                        Some(&tint_brush),
                                        None,
                                        *sel_rect,
                                        2.0,
                                        2.0,
                                        &BoxShadows::default(),
                                    );
                                }
                            }
                            if geom.caret_rect.x.is_finite()
                                && geom.caret_rect.y.is_finite()
                                && geom.caret_rect.height.is_finite()
                                && geom.caret_rect.height > 0.0
                            {
                                let caret = Rect::new(
                                    geom.caret_rect.x,
                                    geom.caret_rect.y,
                                    geom.caret_rect.width.max(2.0),
                                    geom.caret_rect.height,
                                );
                                context.draw_rectangle(
                                    Some(&stroke_brush),
                                    None,
                                    caret,
                                    1.0,
                                    1.0,
                                    &BoxShadows::default(),
                                );
                                let flag_y = (caret.y - 18.0).max(0.0);
                                draw_peer_badge(
                                    context,
                                    Point::new(caret.x, flag_y),
                                    &stroke_brush,
                                    &peer.identity,
                                    "",
                                );
                            }
                        }
                    }
                }
                None => {}
            }
        }
    }
}

fn rect_is_valid(r: &Rect) -> bool {
    r.x.is_finite()
        && r.y.is_finite()
        && r.width.is_finite()
        && r.height.is_finite()
        && r.width > 0.0
        && r.height > 0.0
}

fn draw_peer_badge(
    context: &mut DrawingContext,
    origin: Point,
    brush: &Rc<dyn IBrush>,
    identity: &PeerIdentity,
    suffix: &str,
) {
    let mut label: String = identity.display_name.chars().take(24).collect();
    if !suffix.is_empty() {
        label.push_str(suffix);
    }
    let fg_argb = if identity.prefers_dark_foreground() {
        0xFF111827
    } else {
        0xFFFFFFFF
    };
    let fg_brush: Rc<dyn IBrush> = SolidColorBrush::from_uint32(fg_argb).into();
    let formatted = FormattedText::new(
        &label,
        current_locale(),
        FlowDirection::LeftToRight,
        Typeface::default(),
        10.5,
        Some(fg_brush),
    );
    let pill_w = (label.chars().count() as f64 * 6.5 + 12.0).clamp(36.0, 190.0);
    let pill_rect = Rect::new(origin.x, origin.y, pill_w, 18.0);
    context.draw_rectangle(
        Some(brush),
        None,
        pill_rect,
        5.0,
        5.0,
        &BoxShadows::default(),
    );
    context.draw_text(&formatted, Point::new(pill_rect.x + 6.0, pill_rect.y + 2.0));
}

fn draw_cursor_pointer(
    context: &mut DrawingContext,
    tip: Point,
    brush: &Rc<dyn IBrush>,
    identity: &PeerIdentity,
) {
    // Crisp filled multiplayer cursor arrow polygon with subtle white outline.
    let geometry = StreamGeometry::new();
    {
        let mut ctx = geometry.open();
        ctx.begin_figure(tip, true);
        ctx.line_to(Point::new(tip.x + 1.5, tip.y + 15.5), true);
        ctx.line_to(Point::new(tip.x + 5.5, tip.y + 11.5), true);
        ctx.line_to(Point::new(tip.x + 12.0, tip.y + 11.0), true);
        ctx.end_figure(true);
    }
    let outline_pen: Rc<dyn IPen> = Pen::from_uint32(0xFFFFFFFF, 1.25).into();
    let geom_ref = geometry.upcast();
    context.draw_geometry(Some(brush), Some(&outline_pen), &geom_ref);

    // High-contrast rounded pill name tag next to the cursor arrow.
    draw_peer_badge(
        context,
        Point::new(tip.x + 12.0, tip.y + 13.0),
        brush,
        identity,
        "",
    );
}

/// RAII guard returned by [`attach_cursor_tracker`]; detaches pointer listeners on drop.
pub struct CursorTrackerGuard {
    target: Option<Ref<Control>>,
    move_token: Option<RoutedEventHandlerToken>,
    exit_token: Option<RoutedEventHandlerToken>,
}

impl Drop for CursorTrackerGuard {
    fn drop(&mut self) {
        if let Some(target) = self.target.take() {
            if let Some(t) = self.move_token.take() {
                target.remove_handler(InputElement::pointer_moved_event(), t);
            }
            if let Some(t) = self.exit_token.take() {
                target.remove_handler(InputElement::pointer_exited_event(), t);
            }
        }
    }
}

/// Hooks pointer-move and pointer-exit events on any FerroUI [`Control`] (canvas, panel, grid,
/// window content) and publishes throttled [`PeerCursor::Canvas`] presence updates automatically.
///
/// Uses `handled_events_too = true` so child controls that handle pointer input never create
/// dead zones for remote cursor tracking.
pub fn attach_cursor_tracker(
    control: &Ref<Control>,
    session: MultiplayerSession,
    viewport_id: Option<String>,
    throttle_ms: u64,
) -> CursorTrackerGuard {
    let last_sent_ms = Rc::new(Cell::new(0u64));
    let has_sent = Rc::new(Cell::new(false));
    let weak_control = control.downgrade();

    let session_move = session.clone();
    let vp_move = viewport_id.clone();
    let last_move = last_sent_ms.clone();
    let sent_move = has_sent.clone();
    let move_token = control.add_handler_with(
        InputElement::pointer_moved_event(),
        move |_: &Interactive, args: &PointerEventArgs| {
            let Some(ctrl) = weak_control.upgrade() else {
                return;
            };
            let now = session_move.now_ms();
            if throttle_ms > 0
                && sent_move.get()
                && now.saturating_sub(last_move.get()) < throttle_ms
            {
                return;
            }
            let pos = args.get_position(Some(&ctrl.upcast()));
            if pos.x.is_finite() && pos.y.is_finite() {
                last_move.set(now);
                sent_move.set(true);
                let _ = session_move.set_cursor(Some(PeerCursor::Canvas {
                    x: pos.x,
                    y: pos.y,
                    viewport_id: vp_move.clone(),
                }));
            }
        },
        RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
        true,
    );

    let session_exit = session;
    let sent_exit = has_sent;
    let exit_token = control.add_handler_with(
        InputElement::pointer_exited_event(),
        move |_: &Interactive, _: &PointerEventArgs| {
            if sent_exit.replace(false) {
                let _ = session_exit.set_cursor(None);
            }
        },
        RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
        true,
    );

    CursorTrackerGuard {
        target: Some(control.clone()),
        move_token: Some(move_token),
        exit_token: Some(exit_token),
    }
}

/// RAII guard returned by [`attach_undo_redo_shortcuts`]; detaches keyboard shortcut listeners on drop.
pub struct UndoShortcutGuard {
    target: Option<Ref<Control>>,
    key_token: Option<RoutedEventHandlerToken>,
}

impl Drop for UndoShortcutGuard {
    fn drop(&mut self) {
        if let Some(target) = self.target.take() {
            if let Some(t) = self.key_token.take() {
                target.remove_handler(InputElement::key_down_event(), t);
            }
        }
    }
}

/// Wires standard conflict-free Undo/Redo keyboard shortcuts onto any FerroUI [`Control`]
/// (window, root panel, editor container, or workspace):
/// - `Ctrl+Z` / `Cmd+Z` -> [`MultiplayerSession::undo`]
/// - `Ctrl+Shift+Z` / `Cmd+Shift+Z` / `Ctrl+Y` / `Cmd+Y` -> [`MultiplayerSession::redo`]
pub fn attach_undo_redo_shortcuts(
    control: &Ref<Control>,
    session: MultiplayerSession,
) -> UndoShortcutGuard {
    let key_token = control.add_handler_with(
        InputElement::key_down_event(),
        move |_: &Interactive, args: &KeyEventArgs| {
            if args.handled() {
                return;
            }
            let mods = args.key_modifiers;
            let primary = mods.contains(KeyModifiers::CONTROL) || mods.contains(KeyModifiers::META);
            if !primary || mods.contains(KeyModifiers::ALT) {
                return;
            }
            let shift = mods.contains(KeyModifiers::SHIFT);
            match (args.key, shift) {
                (Key::Z, false) if session.can_undo() => {
                    let _ = session.undo();
                    args.set_handled(true);
                }
                (Key::Z, true) | (Key::Y, false) if session.can_redo() => {
                    let _ = session.redo();
                    args.set_handled(true);
                }
                _ => {}
            }
        },
        RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
        false,
    );

    UndoShortcutGuard {
        target: Some(control.clone()),
        key_token: Some(key_token),
    }
}
