use super::{RenderDataStream, ReplayScope};
use crate::platform::{IDrawingContextImpl, LtrbRect};
use crate::rendering::composition::server::{
    IServerObject, IServerRenderResource, IServerRenderResourceHost, IServerRenderResourceObserver, ServerCompositor,
    ServerRenderResourceCore,
};
use crate::rendering::composition::transport::BatchStreamReader;
use crate::Rect;
use smallvec::SmallVec;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

crate::ferro_thread_local! {
    /// Shared replay scope stack reused across all `ServerCompositionRenderData` replays on the
    /// render thread (eliminating a per-visual `Vec<ReplayScope>` heap allocation).
    static SHARED_REPLAY_SCOPES: RefCell<Vec<ReplayScope>> = const { RefCell::new(Vec::new()) };
}

fn with_replay_scopes(f: impl FnOnce(&mut Vec<ReplayScope>)) {
    let mut borrowed = SHARED_REPLAY_SCOPES
        .try_with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut() {
                guard.clear();
                Some(std::mem::take(&mut *guard))
            } else {
                None
            }
        })
        .ok()
        .flatten();
    if let Some(mut scopes) = borrowed.take() {
        f(&mut scopes);
        scopes.clear();
        if scopes.capacity() <= 256 {
            let _ = SHARED_REPLAY_SCOPES.try_with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if scopes.capacity() > guard.capacity() {
                        *guard = scopes;
                    }
                }
            });
        }
    } else {
        // Reentrant replay (e.g., backdrop brush): use a local stack.
        let mut local = Vec::new();
        f(&mut local);
    }
}

/// What a visual drew, on the server: the stream to replay, and the
/// subscriptions to the server-side resources it draws with.
pub struct ServerCompositionRenderData {
    this: Weak<ServerCompositionRenderData>,
    compositor: Weak<ServerCompositor>,
    core: ServerRenderResourceCore,
    stream: RefCell<Option<RenderDataStream>>,
    referenced_resources: RefCell<SmallVec<[Rc<dyn IServerRenderResource>; 1]>>,
    /// The bounds that were calculated last; `bounds_state` says whether they are those of the drawing.
    bounds: Cell<LtrbRect>,
    bounds_state: Cell<BoundsState>,
}

/// What is known of the bounds of a drawing.
#[derive(Clone, Copy, PartialEq)]
enum BoundsState {
    /// They were not asked for since the drawing changed.
    Unknown,
    /// Nothing is drawn.
    Nothing,
    Known,
}

impl ServerCompositionRenderData {
    pub fn new(compositor: &Rc<ServerCompositor>) -> Rc<ServerCompositionRenderData> {
        Rc::new_cyclic(|this| ServerCompositionRenderData {
            this: this.clone(),
            compositor: Rc::downgrade(compositor),
            core: ServerRenderResourceCore::new(),
            stream: RefCell::new(None),
            referenced_resources: RefCell::new(SmallVec::new()),
            bounds: Cell::new(LtrbRect::default()),
            bounds_state: Cell::new(BoundsState::Unknown),
        })
    }

    pub fn is_disposed(&self) -> bool {
        self.core.is_disposed()
    }

    /// Borrows the underlying recorded [`RenderDataStream`] if present.
    pub(crate) fn with_stream<R>(&self, f: impl FnOnce(&RenderDataStream) -> R) -> Option<R> {
        self.stream.borrow().as_ref().map(f)
    }

    /// Whether an application draws in it by itself, or may
    /// ([`RenderDataResources::has_application_drawing`](super::RenderDataResources::has_application_drawing)).
    pub(crate) fn has_application_drawing(&self) -> bool {
        self.with_stream(|stream| stream.resources_table().has_application_drawing()).unwrap_or(false)
    }

    fn as_observer(&self) -> Option<Rc<dyn IServerRenderResourceObserver>> {
        self.this.upgrade().map(|this| this as Rc<dyn IServerRenderResourceObserver>)
    }

    /// The bounds of the drawn content, rounded outwards to whole units;
    /// `None` if nothing is drawn.
    pub fn bounds(&self) -> Option<LtrbRect> {
        if self.bounds_state.get() == BoundsState::Unknown {
            let bounds = self.calculate_render_bounds();
            self.bounds.set(bounds.unwrap_or_default());
            self.bounds_state.set(if bounds.is_some() { BoundsState::Known } else { BoundsState::Nothing });
        }
        (self.bounds_state.get() == BoundsState::Known).then(|| self.bounds.get())
    }

    fn calculate_render_bounds(&self) -> Option<LtrbRect> {
        let bounds = self.stream.borrow().as_ref().and_then(RenderDataStream::calculate_bounds);
        Self::apply_render_bounds_rounding(bounds.map(LtrbRect::from_rect))
    }

    /// Rounds render bounds outwards to whole units.
    pub fn apply_render_bounds_rounding_rect(rect: Option<Rect>) -> Option<Rect> {
        Self::apply_render_bounds_rounding(rect.map(LtrbRect::from_rect)).map(|r| r.to_rect())
    }

    /// Rounds render bounds outwards to whole units.
    pub fn apply_render_bounds_rounding(rect: Option<LtrbRect>) -> Option<LtrbRect> {
        rect.map(|r| LtrbRect { left: r.left.floor(), top: r.top.floor(), right: r.right.ceil(), bottom: r.bottom.ceil() })
    }

    /// The bytes of the recorded operations: a measure of the commands of the drawing, for the
    /// count of unchanged drawings (`unchanged_drawings`, #821).
    pub(crate) fn recorded_bytes(&self) -> usize {
        self.stream.borrow().as_ref().map_or(0, |stream| stream.opcodes().len())
    }

    /// Replays the drawn content onto a platform drawing context.
    pub fn render(&self, context: &mut dyn IDrawingContextImpl) {
        if let Some(stream) = self.stream.borrow().as_ref() {
            if stream.max_depth() == 0 {
                let mut empty = Vec::new();
                stream.replay_with_scopes(context, &mut empty);
            } else {
                with_replay_scopes(|scopes| stream.replay_with_scopes(context, scopes));
            }
        }
    }

    /// Draws the geometry of a rectangular shape with radii supplied by its visual.
    /// This preserves cap sizes during composition scaling without UI-thread redraws.
    pub fn render_as_rounded_rectangle(&self, context: &mut dyn IDrawingContextImpl, radius: crate::Vector) {
        if let Some(stream) = self.stream.borrow().as_ref() {
            if stream.max_depth() == 0 {
                let mut empty = Vec::new();
                stream.replay_as_rounded_rectangle(context, &mut empty, radius);
            } else {
                with_replay_scopes(|scopes| stream.replay_as_rounded_rectangle(context, scopes, radius));
            }
        }
    }

    /// Lets go of what the data drew: the subscriptions to the server-side resources and the
    /// custom draw operations. Returns the emptied stream, with its buffers, for the next
    /// content (FerroUI addition, desktop-performance.md, section 9.31): a visual whose drawing
    /// changes every frame reads every frame into the storage it already has, where upstream
    /// frees the stream and the list of resources and allocates them again.
    fn release_content(&self) -> Option<RenderDataStream> {
        self.bounds_state.set(BoundsState::Unknown);
        {
            let mut referenced = self.referenced_resources.borrow_mut();
            if !referenced.is_empty() {
                if let Some(observer) = self.as_observer() {
                    for resource in referenced.iter() {
                        resource.remove_observer(&observer);
                    }
                }
                referenced.clear();
            }
        }
        let mut stream = self.stream.borrow_mut().take()?;
        stream.dispose_resources();
        stream.recycle();
        Some(stream)
    }

    fn reset(&self) {
        if let Some(mut stream) = self.release_content() {
            stream.dispose();
        }
        *self.referenced_resources.borrow_mut() = SmallVec::new();
    }
}

impl IServerObject for ServerCompositionRenderData {
    fn deserialize_changes_core(&self, reader: &mut BatchStreamReader<'_>, _committed_at: Duration) {
        let mut stream = self.release_content().unwrap_or_default();
        let compositor = self.compositor.upgrade();
        let observer = self.as_observer();

        // Server-side brushes, pens and geometries are render resources:
        // follow their changes.
        stream.deserialize_from(reader, &|id| {
            let object = compositor.as_ref().and_then(|c| c.get_object(id))?;
            if let (Some(observer), Some(resource)) = (&observer, object.clone().as_render_resource()) {
                resource.add_observer(observer);
                self.referenced_resources.borrow_mut().push(resource);
            }
            Some(object)
        });
        *self.stream.borrow_mut() = Some(stream);
    }

    fn values_invalidated(&self) {
        self.core.invalidated(self);
    }

    fn dispose(&self) {
        self.reset();
        self.core.dispose();
    }

    fn as_render_resource(self: Rc<Self>) -> Option<Rc<dyn IServerRenderResource>> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}

impl IServerRenderResourceObserver for ServerCompositionRenderData {
    fn dependency_queued_invalidate(&self, _sender: &dyn IServerRenderResource) {
        self.bounds_state.set(BoundsState::Unknown);
        self.core.dependency_queued_invalidate(self);
    }
}

impl IServerRenderResource for ServerCompositionRenderData {
    fn add_observer(&self, observer: &Rc<dyn IServerRenderResourceObserver>) {
        self.core.add_observer(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn IServerRenderResourceObserver>) {
        self.core.remove_observer(observer);
    }

    fn queued_invalidate(&self) {
        self.core.queued_invalidate(self);
    }
}

impl IServerRenderResourceHost for ServerCompositionRenderData {
    fn compositor(&self) -> Option<Rc<ServerCompositor>> {
        self.compositor.upgrade()
    }

    fn as_render_resource_rc(&self) -> Option<Rc<dyn IServerRenderResource>> {
        self.this.upgrade().map(|this| this as Rc<dyn IServerRenderResource>)
    }
}
