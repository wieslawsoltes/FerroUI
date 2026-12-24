//! The drawing commands of a page: what the page objects become, drawn through the FerroUI
//! drawing context so that every render backend draws them on its GPU.
//!
//! A scene is built once per page (`convert.rs`) and drawn by the page's visual whenever it
//! renders; the compositor keeps the recorded content of the visual, so a scene is replayed only
//! when the page is shown again at another size. Nothing here rasterizes: paths are geometries,
//! text is glyph outlines, images are bitmaps, shadings are gradient brushes, and clips, blend
//! modes and soft masks are clip, compositing-layer and effect states of the context.

use ferroui_base::media::imaging::{Bitmap, BitmapBlendingMode, BitmapInterpolationMode};
use ferroui_base::media::{
    BoxShadows, DrawingContext, Geometry, IBrush, IEffect, IPen, ImmutableLuminanceToAlphaEffect, PushedState,
    RenderOptions,
};
use ferroui_base::{Matrix, Rect, Ref};
use std::rc::Rc;

/// A drawing command, in the coordinates of the group it is in.
pub(crate) enum Node {
    /// A geometry, filled and/or stroked.
    Path { geometry: Ref<Geometry>, fill: Option<Rc<dyn IBrush>>, stroke: Option<Rc<dyn IPen>> },
    /// A bitmap drawn into the unit square, mapped by `transform`.
    /// `nearest` requests crisp nearest-neighbor sampling (stencil masks and tiny pixel patterns).
    Image { bitmap: Rc<Bitmap>, transform: Matrix, nearest: bool },
    /// Nodes under a transform, clips, a compositing layer and a soft mask.
    Group(Box<Group>),
}

/// A compositing layer: the group's content is blended with what is beneath it.
pub(crate) struct Layer {
    pub blend: BitmapBlendingMode,
    pub opacity: f64,
    /// A conservative bound of the content, in the group's coordinates after its transform.
    pub bounds: Rect,
}

/// A soft mask: the group's content keeps the alpha (or the luminosity) of the mask's content.
pub(crate) struct SoftMask {
    pub luminosity: bool,
    /// The colour behind a luminosity mask, as 0xAARRGGBB; black when the mask names none.
    pub backdrop: u32,
    pub nodes: Vec<Node>,
    /// A conservative bound of the masked content.
    pub bounds: Rect,
}

#[derive(Default)]
pub(crate) struct Group {
    pub transform: Option<Matrix>,
    /// Intersected, in the group's coordinates after its transform.
    pub clips: Vec<Ref<Geometry>>,
    pub layer: Option<Layer>,
    pub mask: Option<SoftMask>,
    pub children: Vec<Node>,
}

impl Group {
    pub(crate) fn into_node(self) -> Node {
        Node::Group(Box::new(self))
    }
}

/// What a page is drawn from.
pub(crate) struct PageScene {
    /// The page's objects and annotations, in points from the page's top left corner.
    pub root: Vec<Node>,
    /// The page's size in points.
    pub size: ferroui_base::Size,
    /// What the conversion could not represent yet and drew in a simpler way, for the logs and
    /// the comparison harness.
    #[cfg_attr(not(feature = "testing"), allow(dead_code))]
    pub approximations: Vec<&'static str>,
}

impl PageScene {
    /// Draws the page; the context's transform maps points from the page's top left corner.
    pub(crate) fn draw(&self, context: &mut DrawingContext) {
        draw_nodes(&self.root, context);
    }

    /// The number of drawing commands, groups and the content of soft masks included: what a
    /// replay of the page costs, which decides whether the page is drawn from a texture.
    pub(crate) fn count(&self) -> usize {
        fn count(nodes: &[Node]) -> usize {
            nodes
                .iter()
                .map(|node| match node {
                    Node::Group(group) => {
                        1 + count(&group.children) + group.mask.as_ref().map_or(0, |mask| count(&mask.nodes))
                    }
                    _ => 1,
                })
                .sum()
        }
        count(&self.root)
    }
}

fn draw_nodes(nodes: &[Node], context: &mut DrawingContext) {
    for node in nodes {
        match node {
            Node::Path { geometry, fill, stroke } => context.draw_geometry(fill.as_ref(), stroke.as_ref(), geometry),
            Node::Image { bitmap, transform, nearest } => {
                let state = context.push_transform(*transform);
                let options_state = nearest.then(|| {
                    context.push_render_options(RenderOptions {
                        bitmap_interpolation_mode: BitmapInterpolationMode::None,
                        ..RenderOptions::default()
                    })
                });
                let size = bitmap.pixel_size();
                let source = Rect::new(0.0, 0.0, size.width as f64, size.height as f64);
                context.draw_bitmap(bitmap.platform_impl(), 1.0, source, Rect::new(0.0, 0.0, 1.0, 1.0));
                if let Some(options_state) = options_state {
                    context.pop(options_state);
                }
                context.pop(state);
            }
            Node::Group(group) => draw_group(group, context),
        }
    }
}

fn draw_group(group: &Group, context: &mut DrawingContext) {
    let mut states: Vec<PushedState> = Vec::with_capacity(2 + group.clips.len());
    if let Some(transform) = group.transform {
        states.push(context.push_transform(transform));
    }
    for clip in &group.clips {
        states.push(context.push_geometry_clip(clip));
    }
    if let Some(layer) = &group.layer {
        // A backend without compositing layers draws the content unblended rather than not at all.
        if let Some(state) = context.try_push_compositing_layer(layer.blend, layer.opacity, layer.bounds) {
            states.push(state);
        } else if layer.opacity < 1.0 {
            states.push(context.push_opacity(layer.opacity));
        }
    }
    match &group.mask {
        Some(mask) => draw_masked(&group.children, mask, context),
        None => draw_nodes(&group.children, context),
    }
    for state in states.into_iter().rev() {
        context.pop(state);
    }
}

/// The content in an isolated layer, then the mask drawn into it with `DestinationIn`: what
/// stays of the content is its alpha times the mask's alpha, or times the mask's luminosity
/// (through the luminance-to-alpha effect) for a luminosity mask on its backdrop.
fn draw_masked(children: &[Node], mask: &SoftMask, context: &mut DrawingContext) {
    let Some(content) = context.try_push_compositing_layer(BitmapBlendingMode::SourceOver, 1.0, mask.bounds) else {
        draw_nodes(children, context);
        return;
    };
    draw_nodes(children, context);
    if let Some(masking) = context.try_push_compositing_layer(BitmapBlendingMode::DestinationIn, 1.0, mask.bounds) {
        if mask.luminosity {
            let effect: Rc<dyn IEffect> = Rc::new(ImmutableLuminanceToAlphaEffect);
            let luminance = context.push_effect(&effect, mask.bounds);
            let backdrop: Rc<dyn IBrush> =
                Rc::new(ferroui_base::media::immutable::ImmutableSolidColorBrush::from_uint32(mask.backdrop));
            context.draw_rectangle(Some(&backdrop), None, mask.bounds, 0.0, 0.0, &BoxShadows::default());
            draw_nodes(&mask.nodes, context);
            context.pop(luminance);
        } else {
            draw_nodes(&mask.nodes, context);
        }
        context.pop(masking);
    }
    context.pop(content);
}
