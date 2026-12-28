use super::{ICompositionRenderResource, RenderDataResource};
use crate::media::immutable::ImmutableTransform;
use crate::media::{IBrush, IPen, ITransform};
use crate::resource_hooks::{
    resolve_brush_render_resource, resolve_pen_render_resource, resolve_transform_render_resource, BrushCompositionExt,
};
use crate::transport::BatchResource;
use crate::Compositor;
use std::rc::Rc;

/// The composition render resource behind a brush, if the brush is a
/// mutable brush with server-side counterparts.
#[inline]
pub(crate) fn brush_render_resource(brush: &dyn IBrush) -> Option<&dyn ICompositionRenderResource> {
    resolve_brush_render_resource(brush)
}

/// The composition render resource behind a pen, if the pen is a mutable
/// pen with server-side counterparts.
#[inline]
pub(crate) fn pen_render_resource(pen: &dyn IPen) -> Option<&dyn ICompositionRenderResource> {
    resolve_pen_render_resource(pen)
}

/// The composition render resource behind a transform, if the transform is
/// a mutable transform with server-side counterparts.
#[inline]
pub(crate) fn transform_render_resource(transform: &dyn ITransform) -> Option<&dyn ICompositionRenderResource> {
    resolve_transform_render_resource(transform)
}

/// `brush is IImmutableBrush`. A brush that states neither form (a brush
/// type of an application that implements only the interface) is taken as
/// immutable when it has no server-side form either.
#[inline]
pub(crate) fn is_immutable_brush(brush: &dyn IBrush) -> bool {
    if brush.as_immutable_brush().is_some() {
        return true;
    }
    if brush.as_mutable_brush().is_some() || brush.as_composition_brush().is_some() {
        return false;
    }
    brush_render_resource(brush).is_none()
}

/// `pen is ImmutablePen`. A binding of another language has the values of one for any thread, too.
#[inline]
pub(crate) fn is_immutable_pen(pen: &dyn IPen) -> bool {
    pen.as_immutable_pen().is_some()
        || (cfg!(feature = "language-binding") && pen.as_any().is::<crate::media::SharedPen>())
}

/// What a brush, a pen or a geometry of another kind is drawn as: nothing.
fn not_compatible<T>(what: &str) -> Option<T> {
    crate::refuse!(Argument, None, "{what} is not compatible with composition")
}

/// The form of a brush that is sent to a compositor (`GetServer`): the
/// brush itself without a compositor or when it is immutable, otherwise the
/// id of its server-side counterpart on the compositor.
pub fn brush_get_server_resource(
    brush: Option<&Rc<dyn IBrush>>,
    compositor: Option<&Compositor>,
) -> Option<BatchResource<dyn IBrush>> {
    let brush = brush?;
    let Some(compositor) = compositor else {
        return Some(BatchResource::Value(brush.clone()));
    };
    if is_immutable_brush(&**brush) {
        return Some(BatchResource::Value(brush.clone()));
    }
    if let Some(composition_brush) = brush.as_composition_brush() {
        // The server object belongs to its own compositor's render loop;
        // handing it to another compositor would share one resource across
        // two render threads.
        if !std::ptr::eq(&**composition_brush.compositor(), compositor) {
            crate::refuse!(State, return None, "{} belongs to a different compositor", composition_brush.type_name());
        }
        return Some(BatchResource::Server(composition_brush.server()));
    }
    if let Some(resource) = brush_render_resource(&**brush) {
        return Some(BatchResource::Server(resource.get_for_compositor(compositor)));
    }
    not_compatible("The brush")
}

/// The form of a brush that render data refers to (`GetServer`).
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub fn brush_get_server(brush: Option<&Rc<dyn IBrush>>, compositor: Option<&Compositor>) -> Option<RenderDataResource> {
    brush_get_server_inner(brush, compositor)
}

#[cfg(not(any(test, feature = "testing")))]
pub(crate) fn brush_get_server(brush: Option<&Rc<dyn IBrush>>, compositor: Option<&Compositor>) -> Option<RenderDataResource> {
    brush_get_server_inner(brush, compositor)
}

fn brush_get_server_inner(brush: Option<&Rc<dyn IBrush>>, compositor: Option<&Compositor>) -> Option<RenderDataResource> {
    match brush_get_server_resource(brush, compositor)? {
        BatchResource::Value(brush) => Some(RenderDataResource::Brush(brush)),
        BatchResource::Server(server) => Some(RenderDataResource::ServerBrush { server, client: brush?.clone() }),
    }
}

/// The form of a transform that is sent to a compositor (`GetServer`): the
/// transform itself without a compositor or when it is immutable, otherwise
/// an immutable copy of its current value.
pub fn transform_get_server(
    transform: Option<&Rc<dyn ITransform>>,
    compositor: Option<&Compositor>,
) -> Option<BatchResource<dyn ITransform>> {
    let Some(compositor) = compositor else {
        return transform.map(|transform| BatchResource::Value(transform.clone()));
    };
    let transform = transform?;
    if transform.as_any().is::<ImmutableTransform>() {
        return Some(BatchResource::Value(transform.clone()));
    }
    if let Some(resource) = transform_render_resource(&**transform) {
        // As upstream: the counterpart must exist on the compositor, but
        // what is sent is a copy of the current value.
        resource.get_for_compositor(compositor);
    }
    Some(BatchResource::Value(Rc::new(ImmutableTransform::new(transform.value()))))
}

/// The form of a pen that render data draws with (`GetServer`).
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub fn pen_get_server(pen: Option<&Rc<dyn IPen>>, compositor: Option<&Compositor>) -> Option<RenderDataResource> {
    pen_get_server_inner(pen, compositor)
}

#[cfg(not(any(test, feature = "testing")))]
pub(crate) fn pen_get_server(pen: Option<&Rc<dyn IPen>>, compositor: Option<&Compositor>) -> Option<RenderDataResource> {
    pen_get_server_inner(pen, compositor)
}

fn pen_get_server_inner(pen: Option<&Rc<dyn IPen>>, compositor: Option<&Compositor>) -> Option<RenderDataResource> {
    let pen = pen?;
    let Some(compositor) = compositor else {
        return Some(RenderDataResource::Pen(pen.clone()));
    };
    if is_immutable_pen(&**pen) {
        return Some(RenderDataResource::Pen(pen.clone()));
    }
    match pen_render_resource(&**pen) {
        Some(resource) => {
            Some(RenderDataResource::ServerPen { server: resource.get_for_compositor(compositor), client: pen.clone() })
        }
        None => not_compatible("The pen"),
    }
}

/// The form of a pen that render data keeps for hit testing on the UI
/// thread: the pen itself. A mutable pen is not sent to the server.
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub fn pen_get_client(pen: Option<&Rc<dyn IPen>>, compositor: Option<&Compositor>) -> Option<RenderDataResource> {
    pen_get_client_inner(pen, compositor)
}

#[cfg(not(any(test, feature = "testing")))]
pub(crate) fn pen_get_client(pen: Option<&Rc<dyn IPen>>, compositor: Option<&Compositor>) -> Option<RenderDataResource> {
    pen_get_client_inner(pen, compositor)
}

fn pen_get_client_inner(pen: Option<&Rc<dyn IPen>>, compositor: Option<&Compositor>) -> Option<RenderDataResource> {
    let pen = pen?;
    if compositor.is_none() || is_immutable_pen(&**pen) {
        Some(RenderDataResource::Pen(pen.clone()))
    } else {
        Some(RenderDataResource::ClientPen(pen.clone()))
    }
}
