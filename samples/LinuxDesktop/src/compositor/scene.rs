//! A client surface is one retained FerroUI composition visual. Moving,
//! restacking or scaling it only changes visual properties. A new buffer
//! replaces its bitmap, leaving the visual and other clients intact.
use crate::compositor_server::{CursorState, Input, Scene, Server};
use ferroui_base::input::{
    Cursor, FocusChangedEventArgs, InputElementImpl, InputElementImplExt, KeyEventArgs,
    KeyModifiers, PhysicalKey, PointerCaptureLostEventArgs, PointerEventArgs,
    PointerPressedEventArgs, PointerReleasedEventArgs, PointerType, PointerUpdateKind,
    PointerWheelEventArgs, StandardCursorType,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::platform::{AlphaFormat, PixelFormat};
use ferroui_base::rendering::composition::{
    CompositionDrawingSurface, CompositionSurfaceVisual, CompositionVisual,
    CompositionVisualCollection, Compositor, ElementComposition,
};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, FerroObjectImplExt,
    FerroPropertyChangedEventArgs, PixelPoint, PixelSize, Point, Rect, Ref, StyledElementImpl,
    Vector, Vector3D, Visual, VisualImpl, VisualImplExt, VisualTreeAttachmentEventArgs,
};
use ferroui_controls::{Control, ControlImpl};
use ferroui_view::prelude::{Element, IntoElement};
use ferroui_wayland::xkb_key_transform::XkbKeyTransform;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

/// Maps CSS / XDG / Wayland `cursor-shape-v1` cursor names to FerroUI [`StandardCursorType`].
pub fn standard_cursor_from_wayland_name(name: &str) -> StandardCursorType {
    match name {
        "none" => StandardCursorType::None,
        "text" | "xterm" | "ibeam" => StandardCursorType::Ibeam,
        "wait" | "watch" => StandardCursorType::Wait,
        "crosshair" | "cross" => StandardCursorType::Cross,
        "pointer" | "hand" | "hand1" | "hand2" => StandardCursorType::Hand,
        "help" | "question_arrow" => StandardCursorType::Help,
        "progress" | "left_ptr_watch" => StandardCursorType::AppStarting,
        "not-allowed" | "no-drop" | "crossed_circle" => StandardCursorType::No,
        "move" | "all-scroll" | "fleur" | "grabbing" => StandardCursorType::SizeAll,
        "ew-resize" | "col-resize" | "sb_h_double_arrow" => StandardCursorType::SizeWestEast,
        "ns-resize" | "row-resize" | "sb_v_double_arrow" => StandardCursorType::SizeNorthSouth,
        "n-resize" | "top_side" => StandardCursorType::TopSide,
        "s-resize" | "bottom_side" => StandardCursorType::BottomSide,
        "w-resize" | "left_side" => StandardCursorType::LeftSide,
        "e-resize" | "right_side" => StandardCursorType::RightSide,
        "nw-resize" | "top_left_corner" => StandardCursorType::TopLeftCorner,
        "ne-resize" | "top_right_corner" => StandardCursorType::TopRightCorner,
        "sw-resize" | "bottom_left_corner" => StandardCursorType::BottomLeftCorner,
        "se-resize" | "bottom_right_corner" => StandardCursorType::BottomRightCorner,
        "nwse-resize" | "nesw-resize" => StandardCursorType::SizeAll,
        "copy" => StandardCursorType::DragCopy,
        "alias" => StandardCursorType::DragLink,
        _ => StandardCursorType::Arrow,
    }
}

pub struct ClientScene(Ref<ClientPlane>);

impl ClientScene {
    pub fn new(server: Rc<Server>) -> Rc<Self> {
        let plane = instantiate(ClientPlane {
            base: Control::construct(),
            server,
            visuals: RefCell::new(None),
            hit_regions: RefCell::new(Vec::new()),
            windows: RefCell::new(HashMap::new()),
            buttons: Cell::new(0),
            active_touches: RefCell::new(HashSet::new()),
            drag: Cell::new(None),
            focused: Cell::new(None),
            size: Cell::new((0, 0)),
            epoch: Instant::now(),
        });
        plane.set_focusable(true);
        Rc::new(Self(plane))
    }

    pub fn element(&self) -> Element {
        self.0.clone().into_element()
    }

    pub fn window_visual(&self, window: u32) -> Option<Rc<CompositionVisual>> {
        let tree = self.0.visuals.borrow();
        Some(
            tree.as_ref()?
                .windows
                .get(&u64::from(window))?
                .visual
                .clone(),
        )
    }

    pub fn refresh(&self, scene: &Scene) {
        self.0.apply_scene(scene);
    }

    /// Forwards the active Wayland client's cursor image/shape to the host `ClientPlane`
    /// control (which updates the DRM hardware cursor plane or outer Wayland/X11 cursor).
    pub fn apply_cursor(&self, cursor: &CursorState) {
        let resolved = match cursor {
            CursorState::Default => None,
            CursorState::Hidden => Some(Cursor::new(StandardCursorType::None)),
            CursorState::Named(name) => Some(Cursor::new(standard_cursor_from_wayland_name(name))),
            CursorState::Surface {
                pixels,
                hotspot_x,
                hotspot_y,
            } => {
                if pixels.width > 0 && pixels.height > 0 {
                    let bitmap = Bitmap::from_pixels(
                        PixelFormat::BGRA8888,
                        AlphaFormat::Premul,
                        &pixels.bytes,
                        PixelSize::new(pixels.width, pixels.height),
                        Vector::new(96., 96.),
                        pixels.width * 4,
                    );
                    Some(Cursor::from_bitmap(
                        &bitmap,
                        PixelPoint::new(*hotspot_x, *hotspot_y),
                    ))
                } else {
                    Some(Cursor::new(StandardCursorType::None))
                }
            }
        };
        self.0.set_cursor(resolved);
    }

    pub fn has_keyboard_focus(&self) -> bool {
        self.0.is_focused()
    }

    /// Restore keyboard delivery after the shell dismisses its own UI.
    pub fn focus(&self) {
        if !self.0.hit_regions.borrow().is_empty() {
            self.0.focus();
        }
    }
}

struct Layer {
    visual: CompositionSurfaceVisual,
    surface: CompositionDrawingSurface,
    revision: Option<u64>,
    seen_in: u64,
}

impl Drop for Layer {
    fn drop(&mut self) {
        self.visual.dispose();
        self.surface.dispose();
    }
}

struct VisualTree {
    compositor: Rc<Compositor>,
    root: Rc<CompositionVisual>,
    windows: HashMap<u64, WindowVisual>,
    serial: Option<u64>,
}

// Keeping the xdg window as a subtree lets a visual surface sample just that
// window even when another client occludes it on the physical output.
struct WindowVisual {
    visual: Rc<CompositionVisual>,
    layers: HashMap<u64, Layer>,
    seen_in: u64,
}

fn order_child(
    children: &CompositionVisualCollection,
    index: usize,
    visual: &Rc<CompositionVisual>,
) {
    if index >= children.count() || !Rc::ptr_eq(&children.get(index), visual) {
        children.remove(visual);
        children.insert(index, visual.clone());
    }
}

impl WindowVisual {
    fn update(
        &mut self,
        compositor: &Rc<Compositor>,
        bounds: Rect,
        surfaces: &[crate::compositor_server::Surface],
        serial: u64,
    ) {
        self.visual
            .set_offset(Vector3D::new(bounds.x, bounds.y, 0.));
        self.visual
            .set_size(Vector::new(bounds.width, bounds.height));
        self.seen_in = serial;
        let children = self.visual.children();
        for (index, s) in surfaces.iter().enumerate() {
            let layer = self.layers.entry(s.id).or_insert_with(|| {
                let surface = compositor.create_drawing_surface();
                let visual = compositor.create_surface_visual();
                visual.set_surface(Some((*surface).clone()));
                Layer {
                    visual,
                    surface,
                    revision: None,
                    seen_in: serial,
                }
            });
            layer.seen_in = serial;
            if layer.revision != Some(s.pixels.revision) {
                let p = &s.pixels;
                let bitmap = Bitmap::from_pixels(
                    PixelFormat::BGRA8888,
                    AlphaFormat::Premul,
                    &p.bytes,
                    PixelSize::new(p.width, p.height),
                    Vector::new(96., 96.),
                    p.width * 4,
                );
                drop(layer.surface.update_with_bitmap(&bitmap));
                layer.revision = Some(p.revision);
            }
            layer.visual.set_offset(Vector3D::new(
                f64::from(s.x) - bounds.x,
                f64::from(s.y) - bounds.y,
                0.,
            ));
            layer
                .visual
                .set_size(Vector::new(s.width.into(), s.height.into()));
            order_child(children, index, &layer.visual);
        }
        self.layers.retain(|_, layer| {
            if layer.seen_in == serial {
                return true;
            }
            children.remove(&layer.visual);
            false
        });
    }
}

#[derive(Copy, Clone)]
struct Drag {
    window: u64,
    start: Point,
    bounds: Rect,
    resize: bool,
}

#[repr(C)]
struct ClientPlane {
    base: Control,
    server: Rc<Server>,
    visuals: RefCell<Option<VisualTree>>,
    hit_regions: RefCell<Vec<(u64, Rect)>>,
    windows: RefCell<HashMap<u64, Rect>>,
    buttons: Cell<u8>,
    active_touches: RefCell<HashSet<i32>>,
    drag: Cell<Option<Drag>>,
    focused: Cell<Option<u64>>,
    size: Cell<(i32, i32)>,
    epoch: Instant,
}

ferro_class!(ClientPlane: Control);
ferro_impl_classes!(ClientPlane: ControlImpl, LayoutableImpl, InteractiveImpl, StyledElementImpl);

#[ferroui_base::ferro_override]
impl FerroObjectImpl for ClientPlane {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        if change.property() == Visual::bounds_property().as_property() {
            this.resize();
        }
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for ClientPlane {
    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        if let Some(host) = ElementComposition::get_element_visual(this) {
            let compositor = host.compositor().clone();
            let root = compositor.create_container_visual();
            root.set_clip_to_bounds(true);
            ElementComposition::set_element_child_visual(this, Some(root.clone()));
            *this.visuals.borrow_mut() = Some(VisualTree {
                compositor,
                root,
                windows: HashMap::new(),
                serial: None,
            });
            this.size.set((0, 0));
            this.resize();
            this.apply_scene(&this.server.snapshot());
        }
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        if let Some(tree) = this.visuals.borrow_mut().take() {
            ElementComposition::set_element_child_visual(this, None);
            tree.root.children().clear();
            tree.root.dispose();
        }
        Self::parent_on_detached_from_visual_tree(this, e);
    }

    fn custom_hit_test(this: &Self, pt: Point) -> Option<bool> {
        // Empty desktop pixels still belong to the wallpaper and shortcuts below.
        Some(this.window_at(pt).is_some())
    }
}

impl ClientPlane {
    fn time(&self) -> u32 {
        self.epoch.elapsed().as_millis() as u32
    }

    fn resize(&self) {
        let bounds = self.bounds();
        let size = (bounds.width.round() as i32, bounds.height.round() as i32);
        if size.0 <= 0 || size.1 <= 0 || size == self.size.get() {
            return;
        }
        let tree = self.visuals.borrow();
        if let Some(tree) = tree.as_ref() {
            self.size.set(size);
            tree.root.set_size(Vector::new(bounds.width, bounds.height));
            self.server.send(Input::Resize {
                width: size.0,
                height: size.1,
            });
        }
    }

    fn window_at(&self, pt: Point) -> Option<u64> {
        self.hit_regions
            .borrow()
            .iter()
            .rev()
            .find(|(_, rect)| rect.contains(pt))
            .map(|(id, _)| *id)
    }

    fn apply_scene(&self, scene: &Scene) {
        let mut tree = self.visuals.borrow_mut();
        let Some(tree) = tree.as_mut() else { return };
        if tree.serial == Some(scene.serial) {
            return;
        }
        let mut windows = self.windows.borrow_mut();
        windows.clear();
        windows.extend(scene.windows.iter().map(|w| {
            (
                w.id,
                Rect::new(w.x.into(), w.y.into(), w.width.into(), w.height.into()),
            )
        }));
        let children = tree.root.children();
        let mut regions = self.hit_regions.borrow_mut();
        regions.clear();
        // The protocol snapshot emits one contiguous, bottom-to-top group per
        // toplevel, including its synchronized children and xdg popups.
        for (index, surfaces) in scene
            .surfaces
            .chunk_by(|a, b| a.window == b.window)
            .enumerate()
        {
            let id = surfaces[0].window;
            let window = tree.windows.entry(id).or_insert_with(|| WindowVisual {
                visual: tree.compositor.create_container_visual(),
                layers: HashMap::new(),
                seen_in: scene.serial,
            });
            window.update(&tree.compositor, windows[&id], surfaces, scene.serial);
            order_child(children, index, &window.visual);
            regions.extend(surfaces.iter().map(|s| {
                (
                    id,
                    Rect::new(s.x.into(), s.y.into(), s.width.into(), s.height.into()),
                )
            }));
        }
        tree.windows.retain(|_, w| {
            if w.seen_in == scene.serial {
                return true;
            }
            children.remove(&w.visual);
            false
        });
        drop(regions);
        drop(windows);
        let focused = scene
            .windows
            .iter()
            .find(|w| w.focused && !w.minimized)
            .map(|w| w.id);
        if self.focused.replace(focused) != focused && focused.is_some() {
            self.focus();
        }
        tree.serial = Some(scene.serial);
        let serial = scene.serial;
        let presented = self.server.present_callback();
        tree.compositor
            .request_composition_batch_commit_async()
            .rendered()
            .on_completed(move || presented(serial));
    }

    fn motion(&self, pt: Point) {
        if let Some(drag) = self.drag.get() {
            let dx = pt.x - drag.start.x;
            let dy = pt.y - drag.start.y;
            self.server.send(if drag.resize {
                Input::Configure {
                    id: drag.window,
                    width: (drag.bounds.width + dx).round().max(1.) as i32,
                    height: (drag.bounds.height + dy).round().max(1.) as i32,
                }
            } else {
                Input::Move {
                    id: drag.window,
                    x: (drag.bounds.x + dx).round() as i32,
                    y: (drag.bounds.y + dy).round() as i32,
                }
            });
        } else {
            self.server.send(Input::Motion {
                x: pt.x,
                y: pt.y,
                time: self.time(),
            });
        }
    }

    fn key(&self, e: &KeyEventArgs, pressed: bool) {
        if let Some(event) = e
            .platform_input_event_cookie()
            .and_then(|cookie| cookie.downcast_ref::<ferroui_wayland::WaylandKeyEvent>())
        {
            // Forward the physical code with the exact keymap and modifier
            // state in effect when the outer seat delivered it. The child
            // handles repeat according to wl_keyboard.repeat_info.
            if !event.repeat {
                self.server.send(Input::WaylandKey {
                    event: event.clone(),
                    pressed,
                    time: self.time(),
                });
            }
            e.set_handled(true);
            return;
        }
        // Invert FerroUI's native scan-code table once. Layout-dependent text
        // is translated by the child's keymap from the physical key.
        static CODES: OnceLock<HashMap<PhysicalKey, u32>> = OnceLock::new();
        let codes = CODES.get_or_init(|| {
            (1..=0x2ff)
                .filter_map(|code| {
                    let key = XkbKeyTransform::physical_key_from_evdev(code);
                    (key != PhysicalKey::None).then_some((key, code))
                })
                .collect()
        });
        if let Some(&code) = codes.get(&e.physical_key) {
            self.server.send(Input::Key {
                code,
                pressed,
                time: self.time(),
            });
            e.set_handled(true);
        }
    }
}

// Linux input-event-codes.h; bit positions also track simultaneous held buttons.
fn button(kind: PointerUpdateKind) -> Option<(u8, u32)> {
    use PointerUpdateKind::*;
    Some(match kind {
        LeftButtonPressed | LeftButtonReleased => (1, 0x110),
        RightButtonPressed | RightButtonReleased => (2, 0x111),
        MiddleButtonPressed | MiddleButtonReleased => (4, 0x112),
        XButton1Pressed | XButton1Released => (8, 0x113),
        XButton2Pressed | XButton2Released => (16, 0x114),
        Other => return None,
    })
}

#[ferroui_base::ferro_override]
impl InputElementImpl for ClientPlane {
    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        let pt = e.get_position(Some(this));
        if e.pointer().type_() == PointerType::Touch {
            let id = e.pointer().id();
            if this.active_touches.borrow().contains(&id) {
                this.server.send(Input::TouchMotion {
                    id,
                    x: pt.x,
                    y: pt.y,
                    time: this.time(),
                });
                e.set_handled(true);
            }
            return;
        }
        this.motion(pt);
        e.set_handled(true);
    }

    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        let pt = e.get_position(Some(this));
        if e.pointer().type_() == PointerType::Touch {
            let id = e.pointer().id();
            this.focus();
            e.pointer().capture(Some(&this.to_ref().upcast()));
            this.active_touches.borrow_mut().insert(id);
            this.server.send(Input::TouchDown {
                id,
                x: pt.x,
                y: pt.y,
                time: this.time(),
            });
            e.set_handled(true);
            return;
        }
        let Some((bit, code)) = button(e.properties().pointer_update_kind) else {
            return;
        };
        this.focus();
        this.motion(pt);
        if this.buttons.get() == 0 {
            e.pointer().capture(Some(&this.to_ref().upcast()));
            if e.key_modifiers().contains(KeyModifiers::ALT) && (bit == 1 || bit == 2) {
                if let Some(id) = this.window_at(pt) {
                    if let Some(bounds) = this.windows.borrow().get(&id).copied() {
                        this.server.send(Input::Activate(id));
                        this.drag.set(Some(Drag {
                            window: id,
                            start: pt,
                            bounds,
                            resize: bit == 2,
                        }));
                    }
                }
            }
        }
        this.buttons.set(this.buttons.get() | bit);
        if this.drag.get().is_none() {
            this.server.send(Input::Button {
                code,
                pressed: true,
                time: this.time(),
            });
        }
        e.set_handled(true);
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        if e.pointer().type_() == PointerType::Touch {
            let id = e.pointer().id();
            if this.active_touches.borrow_mut().remove(&id) {
                this.server.send(Input::TouchUp {
                    id,
                    time: this.time(),
                });
                e.pointer().capture(None);
                e.set_handled(true);
            }
            return;
        }
        let Some((bit, code)) = button(e.properties().pointer_update_kind) else {
            return;
        };
        if this.buttons.get() & bit == 0 {
            return;
        }
        let pt = e.get_position(Some(this));
        this.motion(pt);
        if this.drag.get().is_none() {
            this.server.send(Input::Button {
                code,
                pressed: false,
                time: this.time(),
            });
        }
        let remaining = this.buttons.get() & !bit;
        this.buttons.set(remaining);
        if remaining == 0 {
            this.drag.set(None);
            e.pointer().capture(None);
            this.motion(pt);
        }
        e.set_handled(true);
    }

    fn on_pointer_exited(this: &Self, e: &PointerEventArgs) {
        if e.pointer().type_() == PointerType::Touch {
            return;
        }
        if this.buttons.get() == 0 {
            this.server.send(Input::Leave { time: this.time() });
        }
    }

    fn on_pointer_capture_lost(this: &Self, e: &PointerCaptureLostEventArgs) {
        if e.pointer().type_() == PointerType::Touch {
            if !this.active_touches.borrow_mut().is_empty() {
                this.active_touches.borrow_mut().clear();
                this.server.send(Input::TouchCancel);
            }
            Self::parent_on_pointer_capture_lost(this, e);
            return;
        }
        let buttons = this.buttons.replace(0);
        if this.drag.take().is_none() {
            for i in 0..5 {
                if buttons & (1 << i) != 0 {
                    this.server.send(Input::Button {
                        code: 0x110 + i,
                        pressed: false,
                        time: this.time(),
                    });
                }
            }
        }
        Self::parent_on_pointer_capture_lost(this, e);
    }

    fn on_pointer_wheel_changed(this: &Self, e: &PointerWheelEventArgs) {
        this.motion(e.get_position(Some(this)));
        let d = e.delta();
        // FerroUI wheel units are detents, positive upward; Wayland's axis
        // units are pixels, positive downward (ten pixels per detent).
        this.server.send(Input::Axis {
            horizontal: -d.x * 10.,
            vertical: -d.y * 10.,
            time: this.time(),
        });
        e.set_handled(true);
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        this.key(e, true);
    }
    fn on_key_up(this: &Self, e: &KeyEventArgs) {
        this.key(e, false);
    }

    fn on_lost_focus(this: &Self, e: &FocusChangedEventArgs) {
        this.server.send(Input::KeyboardLeave { time: this.time() });
        Self::parent_on_lost_focus(this, e);
    }
}
