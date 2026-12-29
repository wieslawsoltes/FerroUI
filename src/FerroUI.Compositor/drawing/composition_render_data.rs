use super::render_data_drawing_context::RecordedResource;
use super::{RenderDataStream, ServerCompositionRenderData};
use crate::media::IntersectionResult;
use crate::platform::{IHitTestGeometry, LtrbRect};
use crate::server::ServerObjectId;
use crate::transport::BatchStreamWriter;
use crate::{Compositor, ICompositorSerializable, Point};
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What a visual drew, on the UI thread: the recorded stream (kept for hit
/// testing) and the id of its server-side counterpart.
pub struct CompositionRenderData {
    compositor: Weak<Compositor>,
    stream: RefCell<RenderDataStream>,
    resources: RefCell<SmallVec<[RecordedResource; 1]>>,
    items_sent: Cell<bool>,
    disposed: Cell<bool>,
    server: ServerObjectId,
}

impl CompositionRenderData {
    /// The render data of a recording. `resources` is emptied, and keeps its storage for the next recording.
    pub(crate) fn new(
        compositor: &Rc<Compositor>,
        mut stream: RenderDataStream,
        resources: &mut Vec<RecordedResource>,
    ) -> Rc<CompositionRenderData> {
        stream.seal_into_arena();
        let server = compositor.create_server_object(|server_compositor, _| ServerCompositionRenderData::new(server_compositor));
        Rc::new(CompositionRenderData {
            compositor: Rc::downgrade(compositor),
            stream: RefCell::new(stream),
            resources: RefCell::new(resources.drain(..).collect()),
            items_sent: Cell::new(false),
            disposed: Cell::new(false),
            server,
        })
    }

    /// Whether the recorded stream retains bitmaps, brushes, effects, 3D scenes, or
    /// custom draw operations.
    pub fn has_retained_resources(&self) -> bool {
        self.stream.borrow().has_retained_resources()
    }

    /// Whether this render data holds `stream` with `resources`: the same operations on the same
    /// resources, by identity (an addition, desktop-performance.md section 9.14).
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn has_recording(&self, stream: &RenderDataStream, resources: &[RecordedResource]) -> bool {
        self.has_recording_inner(stream, resources)
    }

    #[cfg(not(any(test, feature = "testing")))]
    pub(crate) fn has_recording(&self, stream: &RenderDataStream, resources: &[RecordedResource]) -> bool {
        self.has_recording_inner(stream, resources)
    }

    fn has_recording_inner(&self, stream: &RenderDataStream, resources: &[RecordedResource]) -> bool {
        let mine = self.resources.borrow();
        mine.len() == resources.len()
            && mine.iter().zip(resources).all(|(a, b)| a.identity() == b.identity())
            && self.stream.borrow().same_recording(stream)
    }

    /// Takes a new recording in place of the one the render data holds, and returns the stream
    /// it held, emptied for another recording. The server-side render data stays: it receives
    /// the recording with the next batch, as it received the first one, where a new render data
    /// would be created for the recording and this one disposed (FerroUI addition,
    /// desktop-performance.md, section 9.28). `resources` is emptied as in [`Self::new`]. The
    /// caller registers the render data for serialization and has the visual drawn again.
    pub(crate) fn replace_recording(
        &self,
        mut stream: RenderDataStream,
        resources: &mut Vec<RecordedResource>,
    ) -> RenderDataStream {
        let mut held = self.stream.borrow_mut();
        let scratch = stream.seal_in_place_of(&mut held);
        let mut old_stream = std::mem::replace(&mut *held, stream);
        drop(held);
        // As in `dispose`: a stream that was sent is released by the server-side render data,
        // which resets itself when it reads the new one.
        if !self.items_sent.get() {
            old_stream.dispose_resources();
        }
        self.items_sent.set(false);
        // The new recording took its references while it was recorded, so a resource of both
        // recordings stays referenced while those of the old one are released.
        let old_resources = self.resources.replace(resources.drain(..).collect());
        if let Some(compositor) = self.compositor.upgrade() {
            for resource in old_resources {
                resource.with_resource(|r| r.release_on_compositor(&compositor));
            }
        }
        old_stream.recycle_with_scratch(scratch);
        old_stream
    }

    /// Whether the render data was made for `compositor`.
    pub fn is_of(&self, compositor: &Rc<Compositor>) -> bool {
        std::ptr::eq(self.compositor.as_ptr(), Rc::as_ptr(compositor))
    }

    /// The id of the server-side render data.
    pub fn server(&self) -> ServerObjectId {
        self.server
    }

    /// Releases the render data: the resource references it holds and its
    /// server-side counterpart.
    pub fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        let mut stream = self.stream.borrow_mut();
        if !self.items_sent.get() {
            stream.dispose_resources();
        }
        let compositor = self.compositor.upgrade();
        for resource in self.resources.borrow_mut().drain(..) {
            if let Some(compositor) = &compositor {
                resource.with_resource(|r| r.release_on_compositor(compositor));
            }
        }
        stream.dispose();
        self.items_sent.set(false);
        if let Some(compositor) = compositor {
            compositor.dispose_on_next_batch(self.server);
        }
    }

    /// The bounds of what is drawn, rounded outwards to whole units as the server-side render
    /// data rounds them; `None` if nothing is drawn. They are calculated from the recording
    /// each time.
    pub fn bounds(&self) -> Option<LtrbRect> {
        let bounds = self.stream.borrow().calculate_bounds();
        ServerCompositionRenderData::apply_render_bounds_rounding(bounds.map(LtrbRect::from_rect))
    }

    /// Whether anything drawn is hit at a point.
    pub fn hit_test(&self, pt: Point) -> bool {
        self.stream.borrow().hit_test(pt)
    }

    /// How the drawn content intersects a geometry.
    pub fn hit_test_geometry(&self, geometry: &dyn IHitTestGeometry) -> IntersectionResult {
        self.stream.borrow().hit_test_geometry(geometry)
    }
}

impl Drop for CompositionRenderData {
    fn drop(&mut self) {
        if !self.disposed.get() {
            self.dispose();
        }
    }
}

impl ICompositorSerializable for CompositionRenderData {
    fn try_get_server(&self, _c: &Compositor) -> Option<ServerObjectId> {
        Some(self.server)
    }

    fn serialize_changes(&self, _c: &Compositor, writer: &mut BatchStreamWriter<'_>) {
        self.stream.borrow().serialize_to(writer);
        self.items_sent.set(true);
    }
}
