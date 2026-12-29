use crate::interop::canvas_helper::CanvasSurface;
use ferroui_geometry::{PixelSize, Size};
use ferroui_platform_core::utilities::HandlerList;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The state every surface of a view has: its canvas and its size in device pixels
/// and logical units (standalone, zero `Compositor` dependency).
pub struct BrowserSurface {
    js_surface: RefCell<Option<CanvasSurface>>,
    scaling: Cell<f64>,
    client_size: Cell<Size>,
    render_size: Cell<PixelSize>,
    size_changed: HandlerList<dyn Fn()>,
    scaling_changed: HandlerList<dyn Fn()>,
}

impl BrowserSurface {
    /// Creates the surface state for a canvas of the page.
    pub fn new(js_surface: CanvasSurface) -> Self {
        Self {
            js_surface: RefCell::new(Some(js_surface)),
            scaling: Cell::new(1.0),
            client_size: Cell::new(Size::new(1.0, 1.0)),
            render_size: Cell::new(PixelSize::new(1, 1)),
            size_changed: HandlerList::new(),
            scaling_changed: HandlerList::new(),
        }
    }

    /// Creates a surface state whose canvas will be attached later (when a
    /// [`BrowserWindowImpl`](crate::BrowserWindowImpl) is shown).
    pub fn new_deferred() -> Self {
        Self {
            js_surface: RefCell::new(None),
            scaling: Cell::new(1.0),
            client_size: Cell::new(Size::new(1.0, 1.0)),
            render_size: Cell::new(PixelSize::new(1, 1)),
            size_changed: HandlerList::new(),
            scaling_changed: HandlerList::new(),
        }
    }

    /// Attaches a newly created script canvas surface, destroying any prior one.
    pub fn attach_js_surface(&self, js_surface: CanvasSurface) {
        let old = self.js_surface.borrow_mut().replace(js_surface);
        if let Some(old) = old {
            CanvasSurface::destroy(&old);
        }
    }

    /// Destroys and detaches the current script canvas surface.
    pub fn detach_js_surface(&self) {
        let old = self.js_surface.borrow_mut().take();
        if let Some(old) = old {
            CanvasSurface::destroy(&old);
        }
    }

    /// The scaling from logical units to device pixels.
    pub fn scaling(&self) -> f64 {
        self.scaling.get()
    }

    /// The size in logical units.
    pub fn client_size(&self) -> Size {
        self.client_size.get()
    }

    /// The size in device pixels.
    pub fn render_size(&self) -> PixelSize {
        self.render_size.get()
    }

    /// Whether the surface has a size it can be rendered at.
    pub fn is_valid(&self) -> bool {
        let render_size = self.render_size.get();
        render_size.width > 0 && render_size.height > 0 && self.scaling.get() > 0.0
    }

    /// Subscribes to changes of the client size.
    pub fn size_changed(&self, handler: Rc<dyn Fn()>) -> u64 {
        self.size_changed.add(handler)
    }

    /// Subscribes to changes of the scaling.
    pub fn scaling_changed(&self, handler: Rc<dyn Fn()>) -> u64 {
        self.scaling_changed.add(handler)
    }

    /// The size and the scaling the canvas has right now, as
    /// `(pixel width, pixel height, scaling)`; `None` once disposed.
    pub fn initial_size(&self) -> Option<(f64, f64, f64)> {
        let js_surface = self.js_surface.borrow();
        let js_surface = js_surface.as_ref()?;
        Some((js_surface.width(), js_surface.height(), js_surface.scaling()))
    }

    /// Releases the canvas surface.
    pub fn dispose(&self) {
        self.detach_js_surface();
        self.render_size.set(PixelSize::default());
        self.client_size.set(Size::default());
    }

    /// Records the size of the canvas and raises the change events.
    pub fn on_size_changed(&self, pixel_width: f64, pixel_height: f64, dpr: f64) {
        let old_scaling = self.scaling.get();
        let old_client_size = self.client_size.get();
        self.render_size.set(PixelSize::new(pixel_width as i32, pixel_height as i32));
        self.client_size.set(self.render_size.get().to_size(dpr));
        self.scaling.set(dpr);
        if (old_scaling - dpr).abs() > 0.0001 {
            for (_, handler) in self.scaling_changed.snapshot().iter() {
                handler();
            }
        }
        if old_client_size != self.client_size.get() {
            for (_, handler) in self.size_changed.snapshot().iter() {
                handler();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_surface() -> BrowserSurface {
        BrowserSurface::new_deferred()
    }

    #[test]
    fn size_changed_updates_scaling_before_notifying_size_listeners() {
        let surface = Rc::new(test_surface());
        let seen_scaling = Rc::new(Cell::new(0.0));
        surface.size_changed({
            let surface = surface.clone();
            let seen_scaling = seen_scaling.clone();
            Rc::new(move || seen_scaling.set(surface.scaling()))
        });
        surface.on_size_changed(800.0, 600.0, 2.0);
        assert_eq!(2.0, seen_scaling.get());
        assert_eq!(Size::new(400.0, 300.0), surface.client_size());
        assert_eq!(PixelSize::new(800, 600), surface.render_size());
    }
}
