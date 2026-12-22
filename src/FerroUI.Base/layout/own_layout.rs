//! A tree within a window whose root has a layout manager of its own. The root of a window has the one of FerroUI; a binding of another language can
//! have a root in a window that gives another one, which then hears what is below that root, and nobody else does.
//!
//! Every element knows what shows it ([`IPresentationSource`]), and asks that for the layout manager. So the elements below such a root have a source
//! that gives this manager and has the rest from the window. All others have the source they had: nothing is looked at for them.

use super::{ILayoutManager, ILayoutRoot, Layoutable};
use crate::input::IInputRoot;
use crate::platform::IPlatformSettings;
use crate::rendering::{IHitTester, IPresentationSource, IRenderer};
use crate::{Matrix, PixelPoint, Point, Ref, Size, Visual, WeakRef};
use std::rc::Rc;

/// The root, as the elements below it find it.
struct OwnRoot {
    root: WeakRef<Layoutable>,
    manager: Rc<dyn ILayoutManager>,
    window: Rc<dyn IPresentationSource>,
}

impl ILayoutRoot for OwnRoot {
    fn layout_scaling(&self) -> f64 {
        self.window.layout_root_scaling()
    }

    fn layout_manager(&self) -> Rc<dyn ILayoutManager> {
        self.manager.clone()
    }

    fn root_visual(&self) -> Ref<Layoutable> {
        self.root.upgrade().unwrap_or_else(|| self.window.layout_root().root_visual())
    }
}

/// What shows the root and the elements below it: the window, but for the layout.
struct OwnSource(Rc<OwnRoot>);

impl IPresentationSource for OwnSource {
    fn root_visual(&self) -> Option<Ref<Visual>> {
        self.0.window.root_visual()
    }

    fn render_scaling(&self) -> f64 {
        self.0.window.render_scaling()
    }

    fn renderer(&self) -> Rc<dyn IRenderer> {
        self.0.window.renderer()
    }

    fn layout_root(&self) -> Rc<dyn ILayoutRoot> {
        self.0.clone()
    }

    fn layout_root_scaling(&self) -> f64 {
        self.0.window.layout_root_scaling()
    }

    fn client_size(&self) -> Size {
        self.0.window.client_size()
    }

    fn platform_settings(&self) -> Option<Rc<dyn IPlatformSettings>> {
        self.0.window.platform_settings()
    }

    fn hit_tester(&self) -> Rc<dyn IHitTester> {
        self.0.window.hit_tester()
    }

    fn input_root(&self) -> Rc<dyn IInputRoot> {
        self.0.window.input_root()
    }

    fn client_to_screen_transform(&self) -> Option<Matrix> {
        self.0.window.client_to_screen_transform()
    }

    fn point_to_screen(&self, point: Point) -> Option<PixelPoint> {
        self.0.window.point_to_screen(point)
    }

    fn point_to_client(&self, point: PixelPoint) -> Option<Point> {
        self.0.window.point_to_client(point)
    }
}

/// The source for `root` and what is below it, where `manager` lays them out in the window of the source `window`. A root that comes into the window is
/// attached with it.
pub fn source_within(
    root: &Layoutable,
    window: &Rc<dyn IPresentationSource>,
    manager: &Rc<dyn ILayoutManager>,
) -> Rc<dyn IPresentationSource> {
    let root = root.to_ref().downgrade();
    Rc::new(OwnSource(Rc::new(OwnRoot { root, manager: manager.clone(), window: window.clone() })))
}

/// From now on `manager` hears what is to be laid out of `root` and what is below it, or for `None` again the layout manager of the window. Nothing for a
/// root that is in no window, and for the one of the window itself.
pub fn lay_out_with(root: &Layoutable, manager: Option<&Rc<dyn ILayoutManager>>) {
    let Some(window) = root.visual_parent().and_then(|parent| parent.presentation_source()) else { return };
    let Some(before) = root.presentation_source() else { return };
    let source = manager.map_or_else(|| window.clone(), |manager| source_within(root, &window, manager));
    root.change_source(&before, &source);
    if let Some((manager, _)) = before.layout_and_renderer() {
        manager.ways_changed();
    }
    if manager.is_none() {
        // What became invalid meanwhile was told to the other one.
        root.ancestor_became_visible(&*window.layout_root().layout_manager());
    }
}
