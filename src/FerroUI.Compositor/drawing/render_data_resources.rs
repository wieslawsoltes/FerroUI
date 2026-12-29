use super::IRenderDataGeometry;
use crate::media::{IBrush, IPen, SharedBrush, SharedPen};
use crate::platform::{IGeometryImpl, IGlyphRunImpl};
use crate::server::ServerObjectId;
use ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot;
use ferroui_rendering_contracts::rendering::scene_graph::ICustomDrawOperation;
use rustc_hash::FxHashMap;
use std::rc::Rc;
use std::sync::Arc;

/// The handle of "no resource".
pub const NULL_HANDLE: i32 = -1;

/// The two handles of a pen: the form it is drawn with, and the one hit testing uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PenHandles {
    pub server: i32,
    pub client: i32,
}

impl PenHandles {
    pub const NULL: PenHandles = PenHandles { server: NULL_HANDLE, client: NULL_HANDLE };
}

/// A resource referenced by render data.
///
/// On the UI thread a resource that has a server-side counterpart is kept
/// as the pair of the counterpart's id and the client object (which is what
/// hit testing uses). Only the id is sent; the server resolves it to the
/// server object, so a deserialized table holds no `Server*` entries.
#[derive(Clone)]
pub enum RenderDataResource {
    Brush(Rc<dyn IBrush>),
    Pen(Rc<dyn IPen>),
    /// A brush that was sent by value, on the render thread: the handle to its values itself, so
    /// that the thousands of drawings with one brush need no object each to hold it.
    SharedBrush(SharedBrush),
    /// A pen that was sent by value, as a brush is.
    SharedPen(SharedPen),
    GeometryImpl(Arc<dyn IGeometryImpl>),
    Geometry(Rc<dyn IRenderDataGeometry>),
    /// A recorded glyph run: one counted reference (`IRef<IGlyphRunImpl>`
    /// upstream), shared by the client render data and the server render
    /// data it is sent to, so that the glyph run is held once until both
    /// are released.
    GlyphRun(Arc<dyn IGlyphRunImpl>),
    /// A recorded bitmap: one counted reference (`IRef<IBitmapImpl>`
    /// upstream), shared as a glyph run is.
    Bitmap(Arc<crate::utilities::RefCounted<crate::platform::SharedBitmapImpl>>),
    CustomDrawOperation(std::sync::Arc<dyn ICustomDrawOperation>),
    Effect(Arc<dyn crate::media::IImmutableEffect>),
    /// The snapshot of a 3D scene (#608): immutable and shared, sent to the
    /// render thread as it is.
    Scene3D(Arc<Scene3DSnapshot>),
    ServerBrush { server: ServerObjectId, client: Rc<dyn IBrush> },
    ServerPen { server: ServerObjectId, client: Rc<dyn IPen> },
    ServerGeometry { server: ServerObjectId, client: Rc<dyn IRenderDataGeometry> },
    /// A mutable pen kept on the UI thread for hit testing only; it is not
    /// sent to the server.
    ClientPen(Rc<dyn IPen>),
    /// The slot of a resource that was not sent to the server.
    NotSent,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Brush,
    Pen,
    GeometryImpl,
    Geometry,
    GlyphRun,
    Bitmap,
    Custom,
    Effect,
    Scene3D,
    Server,
}

impl RenderDataResource {
    /// The identity of the resource: resources are deduplicated by
    /// reference, like upstream.
    fn key(&self) -> (Kind, usize) {
        fn address<T: ?Sized>(rc: &Rc<T>) -> usize {
            Rc::as_ptr(rc) as *const () as usize
        }
        match self {
            RenderDataResource::Brush(v) => (Kind::Brush, address(v)),
            RenderDataResource::Pen(v) | RenderDataResource::ClientPen(v) => (Kind::Pen, address(v)),
            RenderDataResource::SharedBrush(v) => (Kind::Brush, IBrush::reference_id(v) as usize),
            RenderDataResource::SharedPen(v) => (Kind::Pen, IPen::reference_id(v) as usize),
            RenderDataResource::GeometryImpl(v) => (Kind::GeometryImpl, std::sync::Arc::as_ptr(v) as *const () as usize),
            RenderDataResource::Geometry(v) => (Kind::Geometry, address(v)),
            RenderDataResource::GlyphRun(v) => (Kind::GlyphRun, Arc::as_ptr(v) as *const () as usize),
            // The underlying counted bitmap identity: each recording clones the RefCounted handle
            // into a fresh outer `Arc`, so keying on the outer `Arc` breaks deduplication and
            // `same_recording()`.
            RenderDataResource::Bitmap(v) => (Kind::Bitmap, v.counter_ptr()),
            RenderDataResource::CustomDrawOperation(v) => (Kind::Custom, Arc::as_ptr(v) as *const () as usize),
            RenderDataResource::Effect(v) => (Kind::Effect, Arc::as_ptr(v) as *const () as usize),
            RenderDataResource::Scene3D(v) => (Kind::Scene3D, Arc::as_ptr(v) as *const () as usize),
            RenderDataResource::ServerBrush { server, .. }
            | RenderDataResource::ServerPen { server, .. }
            | RenderDataResource::ServerGeometry { server, .. } => (Kind::Server, server.index()),
            RenderDataResource::NotSent => (Kind::Server, usize::MAX),
        }
    }
}

use smallvec::SmallVec;

/// The resource table of a render data stream: operations refer to
/// resources by handle.
///
/// Ordinary controls reference 1–2 resources (e.g., background brush + border pen, or foreground
/// brush + glyph run); storing up to 2 entries inline avoids a heap block per visual recording.
#[derive(Default)]
pub struct RenderDataResources {
    resources: SmallVec<[RenderDataResource; 2]>,
    /// Few recordings have one: a word in the others.
    intern_map: Option<Box<FxHashMap<(Kind, usize), i32>>>,
}

impl RenderDataResources {
    /// The length up to which [`Self::intern`] searches the table instead of a map.
    const LINEAR_INTERN_LIMIT: usize = 8;

    /// Whether `other` holds the same resources, by identity and in the same order, none of
    /// them a custom draw operation (which the recording that is dropped disposes) or a resource
    /// not sent (an addition, desktop-performance.md section 9.14).
    pub(crate) fn same_resources(&self, other: &RenderDataResources) -> bool {
        self.resources.len() == other.resources.len()
            && self.resources.iter().zip(&other.resources).all(|(mine, theirs)| {
                !matches!(mine, RenderDataResource::CustomDrawOperation(_) | RenderDataResource::NotSent)
                    && mine.key() == theirs.key()
            })
    }

    pub fn count(&self) -> usize {
        self.resources.len()
    }

    /// Whether this table retains external bitmap, brush, effect, 3D scene, or
    /// custom-draw resources that should be released when a visual is hidden or
    /// recycled offscreen.
    pub(crate) fn has_retained_resources(&self) -> bool {
        self.resources.iter().any(|r| {
            matches!(
                r,
                RenderDataResource::Bitmap(_)
                    | RenderDataResource::Brush(_)
                    | RenderDataResource::SharedBrush(_)
                    | RenderDataResource::ServerBrush { .. }
                    | RenderDataResource::Effect(_)
                    | RenderDataResource::Scene3D(_)
                    | RenderDataResource::CustomDrawOperation(_)
            )
        })
    }

    /// Whether what is drawn with these resources may be another drawing at another place of the
    /// window (desktop-performance.md section 9.152): an application draws it by itself, or a
    /// composition brush in it draws other visuals, in which one may.
    pub(crate) fn has_application_drawing(&self) -> bool {
        use super::CompositionPaintedBrush;
        self.resources.iter().any(|resource| match resource {
            RenderDataResource::CustomDrawOperation(_) => true,
            RenderDataResource::Brush(brush) => CompositionPaintedBrush::of(Some(&**brush)).is_some(),
            RenderDataResource::Pen(pen) => CompositionPaintedBrush::of(pen.brush().as_deref()).is_some(),
            _ => false,
        })
    }

    /// Recording path: dedupes by reference equality so a resource reused
    /// across many draws gets one slot.
    ///
    /// A recording of a control has a handful of resources (a brush, a pen, a glyph run), so
    /// the table itself is searched while it is short and the map is only built for a table
    /// that outgrows [`Self::LINEAR_INTERN_LIMIT`]: nothing is hashed or allocated for the
    /// recordings of ordinary controls (desktop-performance.md section 9.27).
    pub fn intern(&mut self, resource: Option<RenderDataResource>) -> i32 {
        let Some(resource) = resource else { return NULL_HANDLE };
        let key = resource.key();
        if let Some(intern_map) = self.intern_map.as_mut() {
            if let Some(handle) = intern_map.get(&key) {
                return *handle;
            }
            let handle = self.resources.len() as i32;
            self.resources.push(resource);
            intern_map.insert(key, handle);
            return handle;
        }
        if let Some(index) = self.resources.iter().position(|existing| existing.key() == key) {
            return index as i32;
        }
        let handle = self.push(resource);
        if self.resources.len() > Self::LINEAR_INTERN_LIMIT {
            let mut intern_map = FxHashMap::with_capacity_and_hasher(self.resources.len() * 2, Default::default());
            for (index, existing) in self.resources.iter().enumerate() {
                // The first slot of a key is its handle, as in the search above.
                intern_map.entry(existing.key()).or_insert(index as i32);
            }
            self.intern_map = Some(Box::new(intern_map));
        }
        handle
    }

    /// Both forms of a pen, the one it is drawn with first ([`Self::intern`]).
    pub(super) fn intern_pen(&mut self, server: Option<RenderDataResource>, client: Option<RenderDataResource>) -> PenHandles {
        PenHandles { server: self.intern(server), client: self.intern(client) }
    }

    /// Whether the handle is the one hit testing uses of the pen `pen`.
    pub(super) fn is_client_pen(&self, handle: i32, pen: &Rc<dyn IPen>) -> bool {
        matches!(self.get(handle), Some(RenderDataResource::Pen(known) | RenderDataResource::ClientPen(known)) if Rc::ptr_eq(known, pen))
    }

    /// Deserialize path: appends without deduping since the wire format is
    /// already deduped.
    pub fn append_deserialized(&mut self, resource: RenderDataResource) -> i32 {
        let handle = self.resources.len() as i32;
        self.resources.push(resource);
        handle
    }

    /// Adds a resource. The third makes room for three and not for four: a frame around a control has its brush and both forms of its pen, and no more.
    fn push(&mut self, resource: RenderDataResource) -> i32 {
        let handle = self.resources.len();
        if handle == self.resources.inline_size() {
            self.resources.reserve_exact(1);
        }
        self.resources.push(resource);
        handle as i32
    }

    /// Makes room for the resources of a drawing, when it is known how many come. Most drawings have one or two, which have their place already.
    #[inline]
    pub(super) fn make_room(&mut self, count: usize) {
        if count > self.resources.inline_size() {
            self.resources.reserve_exact(count);
        }
    }

    /// For how many resources there is room.
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn room(&self) -> usize {
        self.resources.capacity()
    }

    /// The resource of a handle; `None` for [`NULL_HANDLE`].
    pub fn get(&self, handle: i32) -> Option<&RenderDataResource> {
        if handle == NULL_HANDLE {
            None
        } else {
            Some(&self.resources[handle as usize])
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &RenderDataResource> {
        self.resources.iter()
    }

    pub fn brush(&self, handle: i32) -> Option<&dyn IBrush> {
        match self.get(handle)? {
            RenderDataResource::Brush(brush) | RenderDataResource::ServerBrush { client: brush, .. } => Some(&**brush),
            RenderDataResource::SharedBrush(brush) => Some(brush),
            _ => panic!("the render data resource is not a brush"),
        }
    }

    pub(crate) fn brush_rc(&self, handle: i32) -> Option<Rc<dyn IBrush>> {
        match self.get(handle)? {
            RenderDataResource::Brush(brush) | RenderDataResource::ServerBrush { client: brush, .. } => {
                Some(brush.clone())
            }
            RenderDataResource::SharedBrush(brush) => Some(Rc::new(brush.clone())),
            _ => panic!("the render data resource is not a brush"),
        }
    }

    pub fn pen(&self, handle: i32) -> Option<&dyn IPen> {
        match self.get(handle)? {
            RenderDataResource::Pen(pen)
            | RenderDataResource::ClientPen(pen)
            | RenderDataResource::ServerPen { client: pen, .. } => Some(&**pen),
            RenderDataResource::SharedPen(pen) => Some(pen),
            RenderDataResource::NotSent => None,
            _ => panic!("the render data resource is not a pen"),
        }
    }

    pub fn geometry_impl(&self, handle: i32) -> Option<Arc<dyn IGeometryImpl>> {
        match self.get(handle)? {
            RenderDataResource::GeometryImpl(geometry) => Some(geometry.clone()),
            RenderDataResource::Geometry(geometry) | RenderDataResource::ServerGeometry { client: geometry, .. } => {
                geometry.geometry_impl()
            }
            _ => panic!("the render data resource is not a geometry"),
        }
    }

    pub fn glyph_run(&self, handle: i32) -> Option<&std::sync::Arc<dyn IGlyphRunImpl>> {
        match self.get(handle)? {
            RenderDataResource::GlyphRun(glyph_run) => Some(glyph_run),
            _ => panic!("the render data resource is not a glyph run"),
        }
    }

    pub fn bitmap(&self, handle: i32) -> Option<std::sync::Arc<crate::platform::SharedBitmapImpl>> {
        match self.get(handle)? {
            RenderDataResource::Bitmap(bitmap) => Some(bitmap.item()),
            _ => panic!("the render data resource is not a bitmap"),
        }
    }

    pub fn custom_draw_operation(&self, handle: i32) -> Option<&std::sync::Arc<dyn ICustomDrawOperation>> {
        match self.get(handle)? {
            RenderDataResource::CustomDrawOperation(operation) => Some(operation),
            _ => panic!("the render data resource is not a custom draw operation"),
        }
    }

    pub fn effect(&self, handle: i32) -> Option<&Arc<dyn crate::media::IImmutableEffect>> {
        match self.get(handle)? {
            RenderDataResource::Effect(effect) => Some(effect),
            _ => panic!("the render data resource is not an effect"),
        }
    }

    pub fn scene_3d(&self, handle: i32) -> Option<&Arc<Scene3DSnapshot>> {
        match self.get(handle)? {
            RenderDataResource::Scene3D(scene) => Some(scene),
            _ => panic!("the render data resource is not a 3D scene"),
        }
    }

    /// Releases the table.
    pub fn dispose(&mut self) {
        self.resources.clear();
        self.intern_map = None;
    }

    /// Empties the table for another recording and keeps its storage: the references are let go
    /// as [`Self::dispose`] lets them go (FerroUI addition, desktop-performance.md, section 9.28).
    pub(crate) fn recycle(&mut self) {
        self.resources.clear();
        if self.resources.capacity() > 2 * Self::LINEAR_INTERN_LIMIT {
            self.resources = SmallVec::new();
        }
        self.intern_map = None;
    }
}
