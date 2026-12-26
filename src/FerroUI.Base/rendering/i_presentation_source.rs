use super::{IHitTester, IRenderer};
use crate::input::IInputRoot;
use crate::layout::{ILayoutRoot, LayoutManager};
use crate::platform::IPlatformSettings;
use crate::{Matrix, PixelPoint, Point, Ref, Size, Visual};
use std::rc::Rc;

/// The host of a visual tree: connects the tree to its renderer, layout root
/// and input root.
pub trait IPresentationSource {
    /// The root visual of the tree.
    fn root_visual(&self) -> Option<Ref<Visual>>;

    /// The scaling factor to use in rendering.
    fn render_scaling(&self) -> f64;

    /// The renderer of the tree.
    fn renderer(&self) -> Rc<dyn IRenderer>;

    /// The layout root of the tree.
    fn layout_root(&self) -> Rc<dyn ILayoutRoot>;

    /// The layout manager of the layout root and the renderer, lent: each element that becomes invalid tells both. For a source that is its own
    /// layout root and the owner of the layout manager; another one answers `None`, and is asked for them (FerroUI addition,
    /// desktop-performance.md, section 9.118).
    #[doc(hidden)]
    fn layout_and_renderer(&self) -> Option<(&LayoutManager, &dyn IRenderer)> {
        None
    }

    /// The layout scaling of the layout root of the tree
    /// (`layout_root().layout_scaling()`). Layout reads it for every element
    /// it rounds; a source that is its own layout root answers without
    /// handing out the root (FerroUI addition, desktop-performance.md,
    /// section 9.28).
    fn layout_root_scaling(&self) -> f64 {
        self.layout_root().layout_scaling()
    }

    /// The size of the client area, in device-independent pixels.
    fn client_size(&self) -> Size;

    /// The platform settings of the host, if it has any.
    fn platform_settings(&self) -> Option<Rc<dyn IPlatformSettings>> {
        None
    }

    /// The hit tester of the tree.
    fn hit_tester(&self) -> Rc<dyn IHitTester>;

    /// The input root of the tree.
    fn input_root(&self) -> Rc<dyn IInputRoot>;

    /// Continuous root-client DIP to the same desktop coordinate space as
    /// `point_to_screen`, without integer pixel quantization. Logical-desktop
    /// platforms use logical screen units, independently of render scaling.
    /// `None` explicitly reports an unsupported conversion capability.
    fn client_to_screen_transform(&self) -> Option<Matrix> {
        None
    }

    /// Converts a point from client to screen coordinates, if the host is
    /// on a screen.
    fn point_to_screen(&self, _point: Point) -> Option<PixelPoint> {
        None
    }

    /// Converts a point from screen to client coordinates, if the host is
    /// on a screen.
    fn point_to_client(&self, _point: PixelPoint) -> Option<Point> {
        None
    }

    /// Returns the underlying platform top-level implementation hosting this tree, if any.
    fn platform_top_level_impl(&self) -> Option<Rc<dyn ferroui_windowing_contracts::platform::ITopLevelImpl>> {
        None
    }
}
