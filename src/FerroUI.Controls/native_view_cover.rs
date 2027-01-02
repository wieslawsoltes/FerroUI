//! What of a native view below the main surface of its top level shows, and what FerroUI paints
//! over it (#2672, docs/porting/regions-and-overlays.md, section 5).
//!
//! The native view lies below the surface and the host clears its place in the scene
//! ([`NativeViewPlace`]), so what is painted after the host is over the native view without more
//! work, and every clip and corner above the host applies. What is left to find is where the
//! pointer goes: to the native view where nothing of FerroUI takes it, else to FerroUI. Only what
//! is painted after the host can lie over it: the visuals after it among its siblings, and those
//! after each of its ancestors. Nothing else of the tree is looked at.

use crate::presentation_source::PresentationSource;
use crate::NativeControlHost;
use ferroui_base::input::InputElement;
use ferroui_base::media::{Colors, DrawingContext, ImmediateDrawingContext};
use ferroui_base::reactive::Subscription;
use ferroui_base::rendering::composition::drawing::RenderDataDrawingContext;
use ferroui_base::rendering::composition::server::note_shows_what_is_behind;
use ferroui_base::rendering::composition::INativeOverlaySurfaceProvider;
use ferroui_base::rendering::scene_graph::ICustomDrawOperation;
use ferroui_base::rendering::IPresentationSource;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::visual_tree::TransformsTo;
use ferroui_base::{PixelRect, PixelRegion, Point, Rect, Ref, Visual, WeakRef};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// Clears the place of a native view in the scene, so that the view shows through the surface.
pub(crate) struct NativeViewPlace {
    pub(crate) bounds: Rect,
}

impl ICustomDrawOperation for NativeViewPlace {
    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn hit_test(&self, p: Point) -> bool {
        self.bounds.contains(p)
    }

    fn render(&self, context: &mut ImmediateDrawingContext<'_>) {
        // In a picture that is kept and drawn over the surface, the place would hide nothing.
        note_shows_what_is_behind();
        let clip = context.push_clip(self.bounds);
        context.platform_impl().clear(Colors::TRANSPARENT);
        context.pop(clip);
    }

    fn equals(&self, other: &dyn ICustomDrawOperation) -> bool {
        std::ptr::eq(self as &dyn ICustomDrawOperation, other)
    }

    fn dispose(&self) {}

    fn place_below_surface(&self) -> Option<Rect> {
        Some(self.bounds)
    }
}

/// The place of a native view in its window, in device pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct NativeViewCover {
    /// The bounds of the host within the clips of its ancestors: where the native view shows.
    pub(crate) shown: PixelRect,
    /// What takes the pointer over `shown`: one entry for each subtree painted after the host.
    pub(crate) covers: Vec<PixelRegion>,
}

impl NativeViewCover {
    /// Where the pointer goes to the native view.
    pub(crate) fn interactive(&self) -> PixelRegion {
        let mut region = PixelRegion::from_rect(self.shown);
        for cover in &self.covers {
            region.difference_with(cover);
        }
        region
    }
}

/// `rect` of the coordinates of `visual` in device pixels of the root, rounded outwards.
fn pixels_of(transforms: &mut TransformsTo<'_>, visual: &Visual, rect: Rect, scale: f64) -> Option<PixelRect> {
    let rect = rect.transform_to_aabb(transforms.of(visual)?);
    if !(rect.width > 0.0 && rect.height > 0.0) {
        return None;
    }
    // A hundredth of a pixel is the error of a layout that is rounded to pixels.
    let left = (rect.x * scale + 0.01).floor() as i32;
    let top = (rect.y * scale + 0.01).floor() as i32;
    let right = (rect.right() * scale - 0.01).ceil() as i32;
    let bottom = (rect.bottom() * scale - 0.01).ceil() as i32;
    (right > left && bottom > top).then(|| PixelRect::new(left, top, right - left, bottom - top))
}

fn is_empty(rect: PixelRect) -> bool {
    rect.width <= 0 || rect.height <= 0
}

/// The children of `parent` painted after `child`.
fn painted_after(parent: &Visual, child: &Visual) -> Vec<Ref<Visual>> {
    let Some(children) = parent.visual_children_snapshot() else { return Vec::new() };
    let is_child = |visual: &Ref<Visual>| std::ptr::eq::<Visual>(&**visual, child);
    if parent.has_non_uniform_z_index_children() {
        // The topmost first.
        return Visual::sort_by_z_index(&children).iter().take_while(|visual| !is_child(visual)).cloned().collect();
    }
    match children.iter().position(is_child) {
        Some(at) => children[at + 1..].to_vec(),
        None => Vec::new(),
    }
}

/// The place of `host` in the window of `root`. Empty where the host or one of its ancestors is
/// not visible, or a clip leaves nothing of it.
pub(crate) fn cover_of(host: &Visual, root: &Visual, scale: f64) -> NativeViewCover {
    let mut transforms = TransformsTo::new(root);
    let Some(mut shown) = pixels_of(&mut transforms, host, Rect::from_size(host.bounds().size()), scale) else {
        return NativeViewCover::default();
    };

    let mut later = Vec::new();
    let mut below = host.to_ref();
    loop {
        if !below.is_visible() || below.opacity() <= 0.0 {
            return NativeViewCover::default();
        }
        let is_root = std::ptr::eq::<Visual>(&*below, root);
        let is_host = std::ptr::eq::<Visual>(&*below, host);
        if is_root || (!is_host && below.clip_to_bounds()) {
            let clip = pixels_of(&mut transforms, &below, Rect::from_size(below.bounds().size()), scale);
            shown = clip.map_or(PixelRect::default(), |clip| clip.intersect(shown));
            if is_empty(shown) {
                return NativeViewCover::default();
            }
        }
        if is_root {
            break;
        }
        let Some(parent) = below.visual_parent() else {
            // The host is not in the tree of `root`.
            return NativeViewCover::default();
        };
        later.extend(painted_after(&parent, &below));
        below = parent;
    }

    let mut cover = NativeViewCover { shown, covers: Vec::new() };
    let mut all = PixelRegion::new();
    for visual in &later {
        if all.contains_rect(shown) {
            break;
        }
        let mut region = PixelRegion::new();
        add_painted(&mut transforms, visual, scale, shown, &mut region);
        if !region.is_empty() {
            all.union_with(&region);
            cover.covers.push(region);
        }
    }
    cover
}

/// Adds where `visual` and what is in it take the pointer within `clip` to `region`.
fn add_painted(
    transforms: &mut TransformsTo<'_>,
    visual: &Visual,
    scale: f64,
    clip: PixelRect,
    region: &mut PixelRegion,
) {
    if !visual.is_visible() || visual.opacity() <= 0.0 {
        return;
    }
    // The pointer passes through it and through what is in it.
    if visual.to_ref().cast::<InputElement>().is_some_and(|element| !element.is_hit_test_visible()) {
        return;
    }

    let bounds = Rect::from_size(visual.bounds().size());
    let within = pixels_of(transforms, visual, bounds, scale).map_or(PixelRect::default(), |rect| rect.intersect(clip));
    if let Some(painted) = painted_by(visual, bounds) {
        let painted = pixels_of(transforms, visual, painted, scale).map(|rect| rect.intersect(clip));
        if let Some(painted) = painted.filter(|painted| !is_empty(*painted) && !region.contains_rect(*painted)) {
            if takes_pointer(transforms, visual, painted, scale) {
                region.add_rect(painted);
            }
        }
    }

    let clip = if visual.clip_to_bounds() { within } else { clip };
    if is_empty(clip) || region.contains_rect(clip) {
        return;
    }
    if let Some(children) = visual.visual_children_snapshot() {
        for child in children.iter() {
            add_painted(transforms, child, scale, clip, region);
        }
    }
}

/// The bounds of what `visual` itself draws, in its own coordinates.
fn painted_by(visual: &Visual, bounds: Rect) -> Option<Rect> {
    // A visual that decides for itself is asked below; one with a composition visual of its own
    // (the frames of a video, a surface) fills its bounds with it.
    if visual.has_custom_hit_test() || visual.child_composition_visual().is_some() {
        return Some(bounds);
    }
    record(visual, |recorder| recorder.recorded_bounds())
}

/// Whether `visual` itself takes the pointer in the middle of `painted`: a frame without a
/// background (the focus rectangle, a border with its stroke only) leaves what it surrounds.
fn takes_pointer(transforms: &mut TransformsTo<'_>, visual: &Visual, painted: PixelRect, scale: f64) -> bool {
    let middle = Point::new(
        (f64::from(painted.x) + f64::from(painted.width) / 2.0) / scale,
        (f64::from(painted.y) + f64::from(painted.height) / 2.0) / scale,
    );
    let Some(to_visual) = transforms.of(visual).and_then(|transform| transform.try_invert()) else { return false };
    let middle = middle.transform(to_visual);
    if let Some(hit) = visual.custom_hit_test(middle) {
        return hit;
    }
    visual.child_composition_visual().is_some() || record(visual, |recorder| recorder.recorded_hit(middle))
}

fn record<T>(visual: &Visual, read: impl FnOnce(&mut RenderDataDrawingContext) -> T) -> T {
    let mut recorder = RenderDataDrawingContext::new(None);
    visual.render(&mut DrawingContext::new(&mut recorder));
    let result = read(&mut recorder);
    recorder.reset();
    result
}

/// The native views below the surface of one top level. Tells the platform where they show and
/// where the pointer goes to them, once for each frame that changes it.
pub(crate) struct NativeViewRegions {
    this: Weak<NativeViewRegions>,
    source: Weak<PresentationSource>,
    provider: Rc<dyn INativeOverlaySurfaceProvider>,
    hosts: RefCell<Vec<WeakRef<NativeControlHost>>>,
    queued: Cell<bool>,
    /// What the platform was told last.
    told: RefCell<(PixelRegion, PixelRegion, f64)>,
    /// A frame was rendered: what lies over the native views may have moved.
    _scene: Subscription,
}

impl NativeViewRegions {
    pub(crate) fn new(source: &Rc<PresentationSource>, provider: Rc<dyn INativeOverlaySurfaceProvider>) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let weak = this.clone();
            let scene = IPresentationSource::renderer(&**source).scene_invalidated(Rc::new(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.queue();
                }
            }));
            Self {
                this: this.clone(),
                source: Rc::downgrade(source),
                provider,
                hosts: RefCell::new(Vec::new()),
                queued: Cell::new(false),
                told: RefCell::new((PixelRegion::new(), PixelRegion::new(), 0.0)),
                _scene: Subscription::new(scene),
            }
        })
    }

    pub(crate) fn add(&self, host: &NativeControlHost) {
        let mut hosts = self.hosts.borrow_mut();
        if !hosts.iter().any(|known| known.upgrade().is_some_and(|known| std::ptr::eq(&*known, host))) {
            hosts.push(host.to_ref().downgrade());
        }
        drop(hosts);
        self.queue();
    }

    pub(crate) fn remove(&self, host: &NativeControlHost) {
        self.hosts.borrow_mut().retain(|known| known.upgrade().is_some_and(|known| !std::ptr::eq(&*known, host)));
        self.queue();
    }

    /// The last native view left the top level.
    pub(crate) fn clear(&self) {
        self.hosts.borrow_mut().clear();
        self.tell(PixelRegion::new(), PixelRegion::new(), 1.0);
    }

    /// Looks at the scene again before the next input.
    pub(crate) fn queue(&self) {
        if self.queued.replace(true) {
            return;
        }
        let weak = self.this.clone();
        Dispatcher::ui_thread().post_local(
            move || {
                if let Some(this) = weak.upgrade() {
                    this.queued.set(false);
                    this.update();
                }
            },
            DispatcherPriority::AFTER_RENDER,
        );
    }

    fn update(&self) {
        let Some(source) = self.source.upgrade() else { return };
        let Some(root) = source.root_visual() else { return };
        let root: Ref<Visual> = root.upcast();
        let scale = source.render_scaling();
        // Nothing of an application runs while the list is lent: a host may be added in `render`.
        let hosts: Vec<_> = self.hosts.borrow().iter().filter_map(WeakRef::upgrade).collect();
        let (mut shown, mut interactive) = (PixelRegion::new(), PixelRegion::new());
        for host in hosts.iter().filter(|host| host.shows_below_surface()) {
            let cover = cover_of(host, &root, scale);
            if !is_empty(cover.shown) {
                shown.add_rect(cover.shown);
                interactive.union_with(&cover.interactive());
            }
        }
        self.tell(shown, interactive, scale);
    }

    fn tell(&self, shown: PixelRegion, interactive: PixelRegion, scale: f64) {
        let now = (shown, interactive, scale);
        let empty = now.0.is_empty() && now.1.is_empty();
        let same = {
            let told = self.told.borrow();
            *told == now || (empty && told.0.is_empty() && told.1.is_empty())
        };
        if same {
            return;
        }
        self.provider.set_native_regions(&now.0, &now.1, now.2);
        *self.told.borrow_mut() = now;
    }
}
