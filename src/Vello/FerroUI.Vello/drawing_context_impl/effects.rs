//! The effects of the drawing context: a blur and a drop shadow of
//! everything that is drawn between a push and its pop, and the layers with
//! an effect (colour matrices, the multiply layers of lit visuals, the pixel
//! operations, the matrix convolution, the luminance mask).
//!
//! The Skia backend draws an effect as a layer whose paint has an image
//! filter. Here an effect is a filter layer of the scene where the renderer
//! of the scene has filters and nothing clips the scene; otherwise what is
//! drawn inside the effect is recorded into a scene of its own, which is
//! drawn, with the filter, into a picture that is composed into the scene of
//! the context when the effect is popped: by the hybrid renderer on the
//! device of the scene in a GPU mode (a texture of the pool of
//! `gpu/effect_passes.rs`), by the CPU renderer otherwise:
//!
//! - a rendering mode without filters ([`VelloSceneFilterCapabilities`])
//!   draws the picture;
//! - under a clip the filter layer of `vello_cpu` 0.3 is not usable: a clip
//!   that is open when the layer is pushed cuts the content of the layer
//!   before it is blurred and does not cut the blurred layer, where the
//!   canvas of Skia does the opposite. The picture is composed under the
//!   clips.
//!
//! vello's renderers have no colour matrix, no multiply that keeps the
//! alpha below, no pixel operations and no convolution. In the hybrid and
//! GPU modes such a layer is drawn on the device (gpu-rendering.md, "Vello",
//! step 2): its content is recorded into a scene of the device, rendered
//! into a texture of the pool, and a pass of `gpu/effect_passes.rs` reads it
//! into another texture of the pool, which the scene the layer was pushed
//! in paints with. In the CPU mode, and inside a scene of the CPU renderer,
//! the content is rendered by the CPU renderer and changed on the processor
//! (the reference).
//!
//! In the hybrid mode of a web page (WebGL2, step 3 of the route, #623) the
//! same layers are drawn on the WebGL2 context of the canvas: the content is
//! recorded into a scene of the canvas, rendered into its drawing buffer and
//! copied into a texture of the pool of the context, and a program of
//! `web_gl/layer_programs.rs` (the GLSL ES 3.0 of the program of the device,
//! with the same uniform block, `effect_uniforms.rs`) writes another texture
//! of the pool, which the scene the layer was pushed in paints with: the
//! colour matrix, the luminance mask, the multiply layer of lit visuals, the
//! pixel operations of two sources and the convolution.
//!
//! A custom effect whose type is a runtime shader (#455, E5) takes the same
//! route in the hybrid and GPU modes: its content is recorded into a scene of
//! the device over the area of the effect and rendered into a texture of the
//! pool, and the pass of its WGSL (`gpu/effect_passes.rs`, checked by naga
//! once per type, compiled once per device and type) writes the result the
//! scene paints with. In the CPU mode, and inside a scene of the CPU
//! renderer, the content is rendered by the CPU renderer and the CPU
//! reference of the effect applied to it (decision 3 of the plan).
//!
//! [`VelloSceneFilterCapabilities`]: crate::scene::VelloSceneFilterCapabilities

use super::box_shadows::blur_radius_to_sigma;
use super::{DrawingContextImpl, SavedKind};
use crate::helpers::pixel_format_helper::to_image;
use crate::scene::{IVelloSceneSink, VelloCpuSceneSink, VelloSceneBrush, VelloSceneFilter, VelloSceneImage};
use crate::vello_extensions::rect_path;
use ferroui_rendering_contracts::media::effects::{IEffect, ImmutableCustomEffect};
use ferroui_rendering_contracts::media::{ColorMatrix, ColorMatrixAlphaMode, ConvolveMatrix};
use ferroui_rendering_contracts::platform::{
    IDrawingContextImpl, IDrawingContextImplWithEffects, LightingParameters, MultiplyLayerFactors, PixelOperation,
};
use ferroui_rendering_contracts::{PixelSize, Rect};
use kurbo::{Affine, Shape, Vec2};
use peniko::color::AlphaColor;
use peniko::BlendMode;
use std::cell::Cell;

ferroui_rendering_contracts::ferro_thread_local! {
    static CPU_LAYERS: Cell<u64> = Cell::new(0);
}

/// How many layers with an effect this thread drew on the processor: their
/// content rendered by the CPU renderer, read and changed there and drawn as
/// an image (the colour matrix, multiply and convolution layers, the
/// luminance mask). The layers of the hybrid and GPU modes take the route
/// of the device and count nothing.
#[allow(dead_code)]
pub(crate) fn cpu_layer_count() -> u64 {
    CPU_LAYERS.with(Cell::get)
}

fn note_cpu_layer() {
    CPU_LAYERS.with(|count| count.set(count.get() + 1));
}

/// A layer whose content is recorded into a scene of the device, rendered
/// into a texture of the pool and passed through a program of
/// `gpu/effect_passes.rs` into another texture of the pool, which the scene
/// the layer was pushed in paints with.
#[cfg(any(feature = "hybrid", feature = "gpu"))]
#[derive(Clone)]
pub(super) struct DeviceLayer {
    device: std::sync::Arc<crate::gpu::VelloWgpuDevice>,
    /// The top left pixel of the area of the layer in the scene it was
    /// pushed in.
    x: f64,
    y: f64,
    /// The size of the area in pixels.
    width: u32,
    height: u32,
    /// The size of the scene of the content: a size of the pool, at least
    /// the area.
    scene_width: u16,
    scene_height: u16,
    /// The blur or drop shadow the content goes through in the compute mode, which has no filter
    /// layers, with the linear part (a, b, c, d) of the transform to the target.
    #[cfg(feature = "gpu")]
    filter: Option<(VelloSceneFilter, [f64; 4])>,
    /// The bounds of the layer in the coordinates of the context when it
    /// was pushed, with the transform from them to the pixels of the scene
    /// it was pushed in; `None` for the whole area.
    bounds: Option<(Rect, Affine)>,
}

/// No layer is drawn on a device in a build without the hybrid renderer.
#[cfg(not(any(feature = "hybrid", feature = "gpu")))]
pub(super) enum DeviceLayer {}

/// A layer whose content is recorded into a scene of the WebGL2 context of the canvas, rendered
/// there and copied into a texture of the pool of the context, and passed through a program of
/// `web_gl/layer_programs.rs` into another, which the scene the layer was pushed in paints with
/// (step 3 of the GPU route, gpu-rendering.md, #623).
#[cfg(feature = "hybrid-webgl")]
pub(super) struct WebGlLayer {
    gpu: std::rc::Rc<crate::web_gl::VelloWebGlGpu>,
    /// The area of the layer in the pixels of the canvas.
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    /// The bounds of the layer in the coordinates of the context when it was pushed, with the
    /// transform from them to the pixels of the canvas (the canvas itself, in its pixels, for a
    /// layer over all of it).
    bounds: Rect,
    transform: Affine,
}

/// A texture of the pool of the WebGL2 context that a layer made, and whether its first row is
/// the bottom one of the area of the layer (the content as copied from the drawing buffer)
/// rather than the top one (the result of a pass).
#[cfg(feature = "hybrid-webgl")]
type WebGlLayerTexture = (std::rc::Rc<crate::web_gl::VelloWebGlTexture>, bool);

/// No layer is drawn on a WebGL2 context in a build without the hybrid renderer over WebGL2.
#[cfg(not(feature = "hybrid-webgl"))]
pub(super) enum WebGlLayer {}

/// The result of a layer drawn on the device: a texture of the pool.
#[cfg(any(feature = "hybrid", feature = "gpu"))]
type LayerTexture = std::sync::Arc<crate::gpu::VelloDeviceTexture>;

/// An effect that is pushed.
pub(super) struct EffectFrame {
    /// Whether the content of the effect is cut to the clip rectangle of
    /// the push, by a clip that ends before the effect does.
    cropped: bool,
    /// The scene the effect was pushed in, when what is drawn inside the
    /// effect is recorded into a scene of its own.
    outer: Option<OuterScene>,
    /// The content is turned into a luminance mask when the effect ends
    /// (`ImmutableLuminanceToAlphaEffect`): by the colour matrix pass on the
    /// device when `device` is set, on the WebGL2 context when `web_gl` is,
    /// on the processor otherwise.
    luminance_to_alpha: bool,
    device: Option<DeviceLayer>,
    web_gl: Option<WebGlLayer>,
    /// The content is drawn through a runtime shader effect when the effect
    /// ends: by its pass on the device when `device` is set, by its CPU
    /// reference otherwise.
    shader: Option<ShaderEffectFrame>,
}

/// A runtime shader effect that is pushed (#455, E5).
struct ShaderEffectFrame {
    effect: ImmutableCustomEffect,
    /// The area of the effect in the pixels of the scene it was pushed in,
    /// in whole pixels (it may reach beyond that scene).
    #[cfg_attr(not(any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl")), allow(dead_code))]
    area: kurbo::Rect,
    /// The size of the area (`layer_size`).
    #[cfg_attr(not(any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl")), allow(dead_code))]
    size: [f32; 2],
    /// Device pixels per device independent pixel (`layer_scale`).
    scale: f32,
    /// The opacity in effect when the effect was pushed: the content is
    /// drawn with full opacity and the result composed with it.
    inherited_opacity: f64,
}

/// The largest area, in pixels, whose content the CPU reference of a shader
/// effect is applied to as a whole; a larger area is cut to the scene.
const MAX_REFERENCE_PIXELS: f64 = 16_777_216.0;

/// The scene of the context while an effect is recorded into another.
pub(super) struct OuterScene {
    sink: Box<dyn IVelloSceneSink>,
    /// The pixel of the target that is the top left pixel of this scene.
    origin: Vec2,
    /// The clips that are open in this scene.
    open_clips: usize,
    /// The size in pixels of the area of this scene the scene that replaced
    /// it is composed into: the size of that scene, or less for a scene of
    /// the device (whose size is a size of the pool).
    area: (u16, u16),
}

impl DrawingContextImpl {
    /// The filter of an effect, or `None` for an effect that changes
    /// nothing.
    fn create_effect(&self, effect: &dyn IEffect) -> Option<VelloSceneFilter> {
        if let Some(blur) = effect.as_blur_effect() {
            if blur.radius() <= 0.0 {
                return None;
            }
            return Some(VelloSceneFilter::Blur { std_deviation: blur_radius_to_sigma(blur.radius()) });
        }

        if let Some(drop) = effect.as_drop_shadow_effect() {
            let std_deviation = if drop.blur_radius() > 0.0 { blur_radius_to_sigma(drop.blur_radius()) } else { 0.0 };
            let drop_color = drop.color();
            let mut alpha = drop_color.a as f64 * drop.opacity();
            if !self.use_opacity_save_layer {
                alpha *= self.current_opacity;
            }
            let color =
                AlphaColor::from_rgba8(drop_color.r, drop_color.g, drop_color.b, alpha.clamp(0.0, 255.0) as u8);

            return Some(VelloSceneFilter::DropShadow {
                dx: drop.offset_x() as f32,
                dy: drop.offset_y() as f32,
                std_deviation,
                color,
            });
        }

        // A custom effect (#455) without a graph or a shader: its content is
        // drawn unchanged, in a layer without a filter. A shader effect whose
        // module failed was reported by `gpu/effect_passes.rs` already.
        if let Some(custom) = effect.as_custom_effect() {
            if !custom.has_shader() {
                custom.report_unhandled("Vello");
            }
        }

        None
    }

    /// Whether an effect that is pushed now can be a filter layer of the
    /// scene of the context.
    fn draws_effects_in_the_scene(&mut self) -> bool {
        self.open_clips == 0 && self.sink().filter_capabilities().filter_layers
    }

    /// Replaces the scene of the context by a new one that covers
    /// `clip_rect` and what `filter` spreads of it beyond the rectangle (the
    /// whole scene without one), and returns the scene that was replaced.
    ///
    /// The clip rectangle cuts the content of the effect, not what the
    /// filter makes of it: a blur of content that is cut spreads beyond the
    /// cut, as far as a blur reaches, and a shadow lies where its offset
    /// puts it.
    fn begin_effect_scene(&mut self, clip_rect: Option<Rect>, filter: &VelloSceneFilter, force_cpu: bool) -> OuterScene {
        let (width, height) = (self.sink().width(), self.sink().height());
        let whole = kurbo::Rect::new(0.0, 0.0, width as f64, height as f64);

        let bounds = match clip_rect {
            Some(clip_rect) => {
                let transform = self.device_transform();
                let scale = super::box_shadows::largest_scale(transform);
                let (std_deviation, offset) = match *filter {
                    VelloSceneFilter::Blur { std_deviation } => (f64::from(std_deviation), 0.0),
                    VelloSceneFilter::DropShadow { dx, dy, std_deviation, .. } => {
                        (f64::from(std_deviation), f64::from(dx.abs().max(dy.abs())))
                    }
                };
                let reach = ((super::box_shadows::BLUR_REACH * std_deviation + offset) * scale).ceil() + 1.0;
                let bounds = (transform * rect_path(clip_rect))
                    .bounding_box()
                    .inflate(reach, reach)
                    .expand()
                    .intersect(whole);
                // A scene has at least a pixel.
                let (x0, y0) = (bounds.x0.clamp(0.0, whole.x1 - 1.0), bounds.y0.clamp(0.0, whole.y1 - 1.0));
                kurbo::Rect::new(x0, y0, bounds.x1.clamp(x0 + 1.0, whole.x1), bounds.y1.clamp(y0 + 1.0, whole.y1))
            }
            None => whole,
        };
        let area = (bounds.width() as u16, bounds.height() as u16);

        // A scene whose pixels are read back on the processor (the luminance
        // mask outside the GPU modes) is drawn there.
        let scene: Box<dyn IVelloSceneSink> = if force_cpu {
            Box::new(VelloCpuSceneSink::new(area.0, area.1))
        } else {
            self.create_filter_scene(area.0, area.1)
        };
        let sink = match self.sink.replace(scene) {
            Some(sink) => sink,
            None => panic!("The drawing context has been disposed"),
        };

        let outer = OuterScene { sink, origin: self.sink_origin, open_clips: self.open_clips, area };
        self.sink_origin += Vec2::new(bounds.x0, bounds.y0);
        self.open_clips = 0;
        outer
    }

    /// Puts the scene `outer` back as the scene of the context, and returns
    /// the scene that replaced it.
    fn leave_scene(&mut self, outer: OuterScene) -> Box<dyn IVelloSceneSink> {
        let scene = match self.sink.replace(outer.sink) {
            Some(scene) => scene,
            None => panic!("The drawing context has been disposed"),
        };
        self.sink_origin = outer.origin;
        self.open_clips = outer.open_clips;
        scene
    }

    /// Ends the innermost effect: its layer, and when it was recorded into
    /// a scene of its own, that scene, which is rendered and composed into
    /// the scene the effect was pushed in.
    pub(super) fn end_effect(&mut self) {
        let frame = self.effect_stack.pop().unwrap_or_else(|| panic!("The effect stack is empty"));

        self.sink().pop_layer();

        let Some(outer) = frame.outer else {
            return;
        };

        let position = self.sink_origin - outer.origin;
        let area = outer.area;
        let mut scene = self.leave_scene(outer);

        if let Some(shader) = frame.shader {
            if let Some(layer) = frame.web_gl {
                #[cfg(feature = "hybrid-webgl")]
                {
                    self.end_web_gl_shader_effect(scene, layer, shader);
                    return;
                }
                #[cfg(not(feature = "hybrid-webgl"))]
                match layer {}
            }
            self.end_shader_effect(scene, position, frame.device, shader);
            return;
        }

        if frame.luminance_to_alpha {
            if let Some(layer) = frame.web_gl {
                #[cfg(feature = "hybrid-webgl")]
                {
                    let matrix = crate::effect_uniforms::luminance_mask_matrix();
                    let operation = LayerOperation::Matrix { matrix, alpha_mode: ColorMatrixAlphaMode::Straight };
                    self.end_web_gl_layer(scene, layer, &operation);
                    return;
                }
                #[cfg(not(feature = "hybrid-webgl"))]
                match layer {}
            }
            if let Some(layer) = frame.device {
                #[cfg(any(feature = "hybrid", feature = "gpu"))]
                {
                    let matrix = crate::effect_uniforms::luminance_mask_matrix();
                    let operation = LayerOperation::Matrix { matrix, alpha_mode: ColorMatrixAlphaMode::Straight };
                    self.end_device_layer(scene, layer, &operation);
                    return;
                }
                #[cfg(not(any(feature = "hybrid", feature = "gpu")))]
                match layer {}
            }
            note_cpu_layer();
            let (width, height) = (scene.width(), scene.height());
            crate::perf::count(crate::perf::Phase::EffectAsImage, u64::from(width) * u64::from(height) * 4);
            let mut rgba = vec![0u8; width as usize * height as usize * 4];
            scene.render_to_pixels(&mut rgba);
            for pixel in rgba.chunks_exact_mut(4) {
                // The pixels are premultiplied: multiplying by alpha again would
                // darken a translucent luminance mask.
                let alpha = (0.2126 * f64::from(pixel[0]) + 0.7152 * f64::from(pixel[1]) + 0.0722 * f64::from(pixel[2]))
                    .round()
                    .clamp(0.0, 255.0) as u8;
                pixel.copy_from_slice(&[0, 0, 0, alpha]);
            }
            self.draw_image_at_pixels(to_image(rgba, PixelSize::new(width as i32, height as i32)), position.x, position.y);
        } else {
            #[cfg(feature = "gpu")]
            if let Some(layer) = frame.device {
                self.end_compute_filter(scene, layer);
                return;
            }
            self.draw_filter_scene(&mut *scene, position.x, position.y, area.0, area.1, crate::perf::Phase::EffectAsImage);
        }
    }

    /// A scene of its own for something that is drawn through a filter and
    /// composed into the scene of the context as a picture of `width` by
    /// `height` pixels: on the device of the scene of the context by the
    /// hybrid renderer, which has filter layers, when the scene is drawn on
    /// a device (the hybrid mode, and the GPU mode, whose renderer has no
    /// filters, in a build with both), of the size of a texture of the pool
    /// (at least the picture); by the CPU renderer otherwise, of the size of
    /// the picture.
    pub(super) fn create_filter_scene(&mut self, width: u16, height: u16) -> Box<dyn IVelloSceneSink> {
        #[cfg(feature = "hybrid")]
        if let Some(device) = self.filter_scene_device() {
            let (scene_width, scene_height) =
                crate::gpu::effect_passes::pooled_size(&device, u32::from(width), u32::from(height));
            let limit = u32::from(u16::MAX);
            let (scene_width, scene_height) = (scene_width.min(limit) as u16, scene_height.min(limit) as u16);
            return Box::new(crate::scene::VelloHybridSceneSink::new(device, scene_width, scene_height));
        }

        Box::new(VelloCpuSceneSink::single_threaded(width, height))
    }

    /// The device a filter scene is drawn on (see
    /// [`create_filter_scene`](Self::create_filter_scene)).
    #[cfg(feature = "hybrid")]
    fn filter_scene_device(&mut self) -> Option<std::sync::Arc<crate::gpu::VelloWgpuDevice>> {
        let scene = self.scene();
        let on_device = match scene.rendering_mode() {
            crate::VelloRenderingMode::Hybrid => scene.filter_capabilities().filter_layers,
            crate::VelloRenderingMode::Gpu => scene.capabilities().device_textures,
            crate::VelloRenderingMode::Cpu => false,
        };
        on_device.then(|| scene.device().cloned()).flatten()
    }

    /// Whether [`create_filter_scene`](Self::create_filter_scene) makes a
    /// scene of the device.
    pub(super) fn filter_scene_on_device(&mut self) -> bool {
        #[cfg(feature = "hybrid")]
        return self.filter_scene_device().is_some();
        #[cfg(not(feature = "hybrid"))]
        false
    }

    /// Renders a scene of the CPU renderer that
    /// [`create_filter_scene`](Self::create_filter_scene) made into a
    /// picture.
    pub(super) fn render_filter_scene_to_image(
        &mut self,
        scene: &mut dyn IVelloSceneSink,
        phase: crate::perf::Phase,
    ) -> peniko::ImageData {
        let (width, height) = (scene.width(), scene.height());
        crate::perf::count(phase, u64::from(width) * u64::from(height) * 4);
        let mut rgba = vec![0u8; width as usize * height as usize * 4];
        scene.render_to_pixels(&mut rgba);
        to_image(rgba, PixelSize::new(width as i32, height as i32))
    }

    /// Renders a scene of [`create_filter_scene`](Self::create_filter_scene)
    /// and draws its picture of `width` by `height` pixels (the top left of
    /// the scene) into the scene of the context, its top left pixel at
    /// (`x`, `y`) of that scene: as a texture of the pool of the device when
    /// the scene was drawn there, as an image otherwise.
    pub(super) fn draw_filter_scene(
        &mut self,
        scene: &mut dyn IVelloSceneSink,
        x: f64,
        y: f64,
        width: u16,
        height: u16,
        phase: crate::perf::Phase,
    ) {
        crate::perf::count(phase, u64::from(width) * u64::from(height) * 4);

        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        if let Some(device) = scene.device().cloned() {
            if self.draws_on_device(&device) {
                // A texture of the pool, of the size of the scene: the
                // scene of the frame holds it until it is rendered.
                let texture = crate::gpu::effect_passes::pooled_texture(
                    &device,
                    u32::from(scene.width()),
                    u32::from(scene.height()),
                );
                match scene.render_to_texture(&crate::gpu::VelloGpuTexture { texture: texture.texture() }) {
                    Ok(()) => {
                        let brush = crate::scene::VelloSceneBrush::Texture(crate::scene::VelloSceneTexture {
                            texture,
                            x_extend: peniko::Extend::Pad,
                            y_extend: peniko::Extend::Pad,
                            quality: peniko::ImageQuality::Low,
                            alpha: 1.0,
                        });
                        self.draw_brush_at_pixels(brush, x, y, f64::from(width), f64::from(height));
                    }
                    Err(error) => crate::gpu::log_render_failure("hybrid", &error),
                }
                return;
            }
        }

        let (scene_width, scene_height) = (scene.width(), scene.height());
        let mut rgba = vec![0u8; scene_width as usize * scene_height as usize * 4];
        scene.render_to_pixels(&mut rgba);
        // The picture is the top left of the scene.
        let (width, height) = (width.min(scene_width), height.min(scene_height));
        if (width, height) != (scene_width, scene_height) {
            let row = width as usize * 4;
            let mut cropped = Vec::with_capacity(row * height as usize);
            for line in rgba.chunks_exact(scene_width as usize * 4).take(height as usize) {
                cropped.extend_from_slice(&line[..row]);
            }
            rgba = cropped;
        }
        let image = to_image(rgba, PixelSize::new(width as i32, height as i32));
        self.draw_image_at_pixels(image, x, y);
    }
}

/// The runtime shader effects (#455, E5).
impl DrawingContextImpl {
    /// The area of a shader effect pushed over `clip_rect` (the whole scene
    /// of the context without one) in the pixels of that scene, rounded out
    /// to whole pixels as Skia's layer of the effect is, and the device pixels
    /// per device independent pixel (the mean of the lengths of the two axes
    /// of the transform); `None` for an empty area or a transform that
    /// collapses it. Under a rotation the area is the bounding box of the
    /// rotated bounds, in device pixels (Skia scales the area to the lengths
    /// of the axes and rotates the result).
    fn shader_effect_area(&mut self, clip_rect: Option<Rect>) -> Option<(kurbo::Rect, f32)> {
        let transform = self.device_transform();
        let [a, b, c, d, _, _] = transform.as_coeffs();
        let scale = ((a.hypot(b) + c.hypot(d)) / 2.0) as f32;
        let area = match clip_rect {
            Some(clip_rect) => (transform * rect_path(clip_rect)).bounding_box().expand(),
            None => {
                let (width, height) = (f64::from(self.scene().width()), f64::from(self.scene().height()));
                kurbo::Rect::new(0.0, 0.0, width, height)
            }
        };
        let finite = [area.x0, area.y0, area.x1, area.y1].iter().all(|value| value.is_finite());
        (finite && area.width() >= 1.0 && area.height() >= 1.0 && scale > 0.0 && scale.is_finite())
            .then_some((area, scale))
    }

    /// Pushes the shader effect `effect` over `clip_rect`: its content is
    /// recorded into a scene of its own over the area of the effect (cut to
    /// it, as Skia clips the layer of the effect), drawn with full opacity,
    /// and drawn through the effect when it is popped
    /// ([`end_shader_effect`](Self::end_shader_effect)). In the hybrid and
    /// GPU modes the scene is a scene of the device and the effect its pass;
    /// in the CPU mode and inside a scene of the CPU renderer the scene is
    /// one of the CPU renderer and the effect its CPU reference. `false`,
    /// pushing nothing, for an empty area or, on the device, a module that
    /// failed (reported once): the effect is then drawn as an effect without
    /// a factory.
    fn push_shader_effect(&mut self, clip_rect: Option<Rect>, effect: &ImmutableCustomEffect) -> bool {
        // Images are the children of overlays only (#455, E6): a description
        // that breaks this is drawn as an effect without a factory in every
        // mode, as the device refuses its module.
        if effect.check_shader_children().is_err() {
            effect.report_unhandled("Vello");
            return false;
        }
        let Some((area, scale)) = self.shader_effect_area(clip_rect) else {
            return false;
        };
        // The scene to draw into: what the target held is under the effect.
        let (width, height) = (f64::from(self.sink().width()), f64::from(self.sink().height()));
        let visible = area.intersect(kurbo::Rect::new(0.0, 0.0, width, height));
        if visible.width() < 1.0 || visible.height() < 1.0 {
            // Nothing of the area is on the scene, and nothing of the content
            // outside it is drawn.
            self.sink().push_layer(BlendMode::default(), 0.0);
            self.effect_stack.push(EffectFrame {
                cropped: false,
                outer: None,
                luminance_to_alpha: false,
                device: None,
                web_gl: None,
                shader: None,
            });
            self.save(SavedKind::Effect);
            return true;
        }
        let shader = ShaderEffectFrame {
            effect: effect.clone(),
            area,
            size: [area.width() as f32, area.height() as f32],
            scale,
            inherited_opacity: self.current_opacity,
        };

        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        if let Some(device) = self.layer_device() {
            if crate::gpu::effect_passes::shader_module(effect).is_none() {
                return false;
            }
            let (visible_width, visible_height) = (visible.width() as u32, visible.height() as u32);
            let (scene_width, scene_height) =
                crate::gpu::effect_passes::pooled_size(&device, visible_width, visible_height);
            let limit = u32::from(u16::MAX);
            let layer = DeviceLayer {
                device,
                x: visible.x0,
                y: visible.y0,
                width: visible_width,
                height: visible_height,
                scene_width: scene_width.min(limit) as u16,
                scene_height: scene_height.min(limit) as u16,
                #[cfg(feature = "gpu")]
                filter: None,
                // The result covers the area in whole pixels.
                bounds: None,
            };
            let outer = self.enter_device_scene(&layer);
            self.begin_shader_content(outer, Some(layer), None, shader);
            return true;
        }

        // On the WebGL2 context of the canvas: an effect with GLSL stages, whose program compiled.
        #[cfg(feature = "hybrid-webgl")]
        if let Some(gpu) = self.scene().web_gl_gpu() {
            if self.sink_origin == Vec2::ZERO && gpu.prepare_shader(effect) {
                let layer = WebGlLayer {
                    gpu,
                    x: visible.x0 as u32,
                    y: visible.y0 as u32,
                    width: visible.width() as u32,
                    height: visible.height() as u32,
                    bounds: Rect::new(visible.x0, visible.y0, visible.width(), visible.height()),
                    transform: Affine::IDENTITY,
                };
                let outer = self.enter_web_gl_scene();
                self.begin_shader_content(outer, None, Some(layer), shader);
                return true;
            }
        }

        // The content of the area as a whole when it is not too large, so
        // that the reference sees the area the program sees.
        let fits = area.width() <= f64::from(u16::MAX)
            && area.height() <= f64::from(u16::MAX)
            && area.width() * area.height() <= MAX_REFERENCE_PIXELS;
        let outer = self.begin_cpu_area_scene(if fits { area } else { visible });
        self.begin_shader_content(outer, None, None, shader);
        true
    }

    /// Pushes the frame of a shader effect whose content is recorded into
    /// the scene that replaced `outer`.
    fn begin_shader_content(
        &mut self,
        outer: OuterScene,
        device: Option<DeviceLayer>,
        web_gl: Option<WebGlLayer>,
        shader: ShaderEffectFrame,
    ) {
        self.sink().push_layer(BlendMode::default(), 1.0);
        self.effect_stack.push(EffectFrame {
            cropped: false,
            outer: Some(outer),
            luminance_to_alpha: false,
            device,
            web_gl,
            shader: Some(shader),
        });
        self.save(SavedKind::Effect);
        self.current_opacity = 1.0;
    }

    /// Replaces the scene of the context by one of the CPU renderer over
    /// `area` (whole pixels of the scene of the context, which it may reach
    /// beyond), and returns the scene that was replaced.
    fn begin_cpu_area_scene(&mut self, area: kurbo::Rect) -> OuterScene {
        let size = (area.width() as u16, area.height() as u16);
        let scene: Box<dyn IVelloSceneSink> = Box::new(VelloCpuSceneSink::single_threaded(size.0, size.1));
        let sink = match self.sink.replace(scene) {
            Some(sink) => sink,
            None => panic!("The drawing context has been disposed"),
        };
        let outer = OuterScene { sink, origin: self.sink_origin, open_clips: self.open_clips, area: size };
        self.sink_origin += Vec2::new(area.x0, area.y0);
        self.open_clips = 0;
        outer
    }

    /// Ends a shader effect: its content `scene`, whose top left pixel is at
    /// `position` of the scene the effect was pushed in, drawn through the
    /// pass of the effect on the device of `device`, or through its CPU
    /// reference; the result composed with the opacity in effect when the
    /// effect was pushed. An effect without a CPU reference (an
    /// application's) draws its content unchanged in the CPU mode, reported
    /// once.
    fn end_shader_effect(
        &mut self,
        mut scene: Box<dyn IVelloSceneSink>,
        position: Vec2,
        device: Option<DeviceLayer>,
        shader: ShaderEffectFrame,
    ) {
        self.current_opacity = shader.inherited_opacity;
        // As a bitmap of the result would be drawn: with the opacity in effect.
        let alpha = ((255.0 * self.current_opacity) as u8) as f32 / 255.0;
        if let Some(layer) = device {
            #[cfg(any(feature = "hybrid", feature = "gpu"))]
            {
                self.end_device_shader_effect(scene, layer, &shader, alpha);
                return;
            }
            #[cfg(not(any(feature = "hybrid", feature = "gpu")))]
            match layer {}
        }

        note_cpu_layer();
        let (width, height) = (scene.width(), scene.height());
        crate::perf::count(crate::perf::Phase::EffectAsImage, u64::from(width) * u64::from(height) * 4);
        let mut rgba = vec![0u8; width as usize * height as usize * 4];
        scene.render_to_pixels(&mut rgba);
        if !shader.effect.cpu_reference(&mut rgba, width as usize, height as usize, f64::from(shader.scale)) {
            // An application's effect without a reference: the content
            // unchanged (the pixels are as they were drawn).
            shader.effect.report_unhandled("Vello");
        }
        let brush = VelloSceneBrush::Image(VelloSceneImage {
            image: to_image(rgba, PixelSize::new(width as i32, height as i32)),
            x_extend: peniko::Extend::Pad,
            y_extend: peniko::Extend::Pad,
            quality: peniko::ImageQuality::Low,
            alpha,
        });
        self.draw_brush_at_pixels(brush, position.x, position.y, f64::from(width), f64::from(height));
    }

    /// Ends a shader effect drawn on the device: the content rendered into a
    /// texture of the pool, the pass of the effect, and its result painted
    /// over the part of the area on the scene, one texel per pixel; the
    /// content unchanged should the pass fail.
    #[cfg(any(feature = "hybrid", feature = "gpu"))]
    fn end_device_shader_effect(
        &mut self,
        scene: Box<dyn IVelloSceneSink>,
        layer: DeviceLayer,
        shader: &ShaderEffectFrame,
        alpha: f32,
    ) {
        use crate::gpu::effect_passes::{self, LayerArea, ShaderArea};
        let Some(content) = Self::render_device_scene(scene, &layer) else {
            return;
        };
        let area = LayerArea { width: layer.width, height: layer.height };
        let shader_area = ShaderArea {
            origin: [(layer.x - shader.area.x0) as f32, (layer.y - shader.area.y0) as f32],
            size: shader.size,
            scale: shader.scale,
        };
        let result = effect_passes::shader_effect_texture(&layer.device, &content, area, &shader.effect, shader_area);
        // The content is the pool's again once the pass that reads it is
        // submitted.
        let texture = result.unwrap_or(content);
        self.paint_device_layer(&layer, texture, alpha, BlendMode::default());
    }
}

impl IDrawingContextImplWithEffects for DrawingContextImpl {
    fn push_effect(&mut self, clip_rect: Option<Rect>, effect: &dyn IEffect) {
        // The luminance mask is computed from the pixels of the content: by
        // the colour matrix pass on the device in a GPU mode and on the
        // WebGL2 context of the canvas in the hybrid mode of a web page, in a
        // scene of the processor otherwise.
        if effect.as_any().is::<ferroui_rendering_contracts::media::ImmutableLuminanceToAlphaEffect>() {
            #[cfg(any(feature = "hybrid", feature = "gpu"))]
            if let Some(layer) = self.device_layer(clip_rect) {
                let outer = self.enter_device_scene(&layer);
                self.sink().push_layer(BlendMode::default(), 1.0);
                self.effect_stack.push(EffectFrame {
                    cropped: clip_rect.is_some(),
                    outer: Some(outer),
                    luminance_to_alpha: true,
                    device: Some(layer),
                    web_gl: None,
                    shader: None,
                });
                self.save(SavedKind::Effect);
                if let Some(rect) = clip_rect {
                    self.push_clip(rect);
                }
                return;
            }
            #[cfg(feature = "hybrid-webgl")]
            if let Some(layer) = self.web_gl_layer(clip_rect, crate::web_gl::LayerProgram::ColorMatrix) {
                let outer = self.enter_web_gl_scene();
                self.sink().push_layer(BlendMode::default(), 1.0);
                self.effect_stack.push(EffectFrame {
                    cropped: clip_rect.is_some(),
                    outer: Some(outer),
                    luminance_to_alpha: true,
                    device: None,
                    web_gl: Some(layer),
                    shader: None,
                });
                self.save(SavedKind::Effect);
                if let Some(rect) = clip_rect {
                    self.push_clip(rect);
                }
                return;
            }
            let outer = self.begin_effect_scene(clip_rect, &VelloSceneFilter::Blur { std_deviation: 0.0 }, true);
            self.sink().push_layer(BlendMode::default(), 1.0);
            self.effect_stack.push(EffectFrame {
                cropped: clip_rect.is_some(),
                outer: Some(outer),
                luminance_to_alpha: true,
                device: None,
                web_gl: None,
                shader: None,
            });
            self.save(SavedKind::Effect);
            if let Some(rect) = clip_rect {
                self.push_clip(rect);
            }
            return;
        }
        // A runtime shader effect (#455, E5).
        if let Some(custom) = effect.as_custom_effect() {
            if custom.has_shader() && self.push_shader_effect(clip_rect, custom) {
                return;
            }
        }
        let Some(filter) = self.create_effect(effect) else {
            // An effect that changes nothing is a layer.
            self.sink().push_layer(BlendMode::default(), 1.0);
            self.effect_stack.push(EffectFrame {
                cropped: false,
                outer: None,
                luminance_to_alpha: false,
                device: None,
                web_gl: None,
                shader: None,
            });
            self.save(SavedKind::Effect);
            return;
        };

        #[cfg(feature = "gpu")]
        if self.push_compute_filter(clip_rect, filter) {
            return;
        }

        let outer =
            if self.draws_effects_in_the_scene() { None } else { Some(self.begin_effect_scene(clip_rect, &filter, false)) };

        let transform = self.device_transform();
        self.sink().push_filter_layer(&filter, transform);
        self.effect_stack.push(EffectFrame {
            cropped: clip_rect.is_some(),
            outer,
            luminance_to_alpha: false,
            device: None,
            web_gl: None,
            shader: None,
        });
        self.save(SavedKind::Effect);

        // The clip rectangle bounds the layer of the effect: Skia draws no
        // more of the content of a filtered layer than its bounds hold, so
        // the content is cut to them before it is filtered.
        if let Some(clip_rect) = clip_rect {
            self.push_clip(clip_rect);
        }
    }

    fn pop_effect(&mut self) {
        let cropped = self.effect_stack.last().unwrap_or_else(|| panic!("The effect stack is empty")).cropped;

        if cropped {
            self.restore();
        }
        self.restore();
    }
}

/// A layer with an effect that is pushed: what is drawn inside it is
/// recorded into a scene of its own, which is rendered and changed by the
/// operation when it is popped, and composed into the scene the layer was
/// pushed in: on the device when `device` is set, on the processor
/// otherwise.
pub(super) struct ColorMatrixFrame {
    outer: OuterScene,
    operation: LayerOperation,
    device: Option<DeviceLayer>,
    /// On the WebGL2 context of the canvas when set.
    web_gl: Option<WebGlLayer>,
}

/// What a layer does to its content.
enum LayerOperation {
    /// A colour matrix layer.
    Matrix { matrix: ColorMatrix, alpha_mode: ColorMatrixAlphaMode },
    /// A multiply layer of factors (on the processor): the factors
    /// stretched over `bounds` (in the coordinates of the context);
    /// `scene_to_local` maps the pixels of the scene of the layer to those
    /// coordinates.
    Multiply { factors: MultiplyLayerFactors, bounds: Rect, scene_to_local: Affine },
    /// A multiply layer of the lights evaluated at each pixel (on the
    /// device or the WebGL2 context); `scene_to_local` as for `Multiply`.
    #[cfg_attr(not(any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl")), allow(dead_code))]
    LightingMultiply { lighting: LightingParameters, scene_to_local: Affine },
    /// A matrix convolution.
    Convolve(ConvolveMatrix),
}

/// A pixel operation that is pushed (on the device or the WebGL2 context):
/// each source is recorded into a scene of the device (of the canvas) and
/// rendered into a texture of the pool, which the pass of the operation
/// combines into what the sources before it made.
#[cfg_attr(not(any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl")), allow(dead_code))]
pub(super) struct PixelOperationFrame {
    operation: PixelOperation,
    route: PixelOperationRoute,
    /// Maps the pixels of the scenes of the sources to the coordinates of
    /// the context.
    scene_to_local: Affine,
    /// The scene the operation was pushed in, while a source is recorded.
    outer: Option<OuterScene>,
    /// The opacity in effect when the operation was pushed, restored when
    /// it is popped.
    inherited_opacity: f64,
}

/// Where a pixel operation is drawn, with what the sources so far made.
/// (No variant in a build without a GPU route: nothing pushes one.)
#[cfg_attr(not(any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl")), allow(dead_code))]
enum PixelOperationRoute {
    /// On the device.
    #[cfg(any(feature = "hybrid", feature = "gpu"))]
    Device { layer: DeviceLayer, result: Option<LayerTexture> },
    /// On the WebGL2 context of the canvas.
    #[cfg(feature = "hybrid-webgl")]
    WebGl { layer: WebGlLayer, result: Option<WebGlLayerTexture> },
}

impl DrawingContextImpl {
    /// Replaces the scene of the context by one of the CPU renderer that
    /// covers `bounds` (in the coordinates of the context), cut to the
    /// target, and returns the scene that was replaced.
    fn begin_cpu_scene(&mut self, bounds: Rect) -> OuterScene {
        let (width, height) = (self.sink().width(), self.sink().height());
        let whole = kurbo::Rect::new(0.0, 0.0, width as f64, height as f64);
        let transform = self.device_transform();
        let device = (transform * rect_path(bounds)).bounding_box().expand().intersect(whole);
        let (x0, y0) = (device.x0.clamp(0.0, whole.x1 - 1.0), device.y0.clamp(0.0, whole.y1 - 1.0));
        let device = kurbo::Rect::new(x0, y0, device.x1.clamp(x0 + 1.0, whole.x1), device.y1.clamp(y0 + 1.0, whole.y1));
        let area = (device.width() as u16, device.height() as u16);

        let scene: Box<dyn IVelloSceneSink> = Box::new(VelloCpuSceneSink::single_threaded(area.0, area.1));
        let sink = match self.sink.replace(scene) {
            Some(sink) => sink,
            None => panic!("The drawing context has been disposed"),
        };
        let outer = OuterScene { sink, origin: self.sink_origin, open_clips: self.open_clips, area };
        self.sink_origin += Vec2::new(device.x0, device.y0);
        self.open_clips = 0;
        outer
    }

    /// Pushes a layer with `operation` over `bounds`: on the device in a GPU
    /// mode and on the WebGL2 context of the canvas in the hybrid mode of a
    /// web page (but a multiply layer of factors), on the processor
    /// otherwise.
    fn push_operation_layer(&mut self, bounds: Rect, operation: LayerOperation) {
        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        if !matches!(operation, LayerOperation::Multiply { .. }) {
            if let Some(layer) = self.device_layer(Some(bounds)) {
                let outer = self.enter_device_scene(&layer);
                self.color_matrix_stack.push(ColorMatrixFrame { outer, operation, device: Some(layer), web_gl: None });
                self.save(SavedKind::ColorMatrix);
                // Nothing outside the bounds is kept.
                self.push_clip(bounds);
                return;
            }
        }
        #[cfg(feature = "hybrid-webgl")]
        if let Some(program) = operation.web_gl_program() {
            if let Some(layer) = self.web_gl_layer(Some(bounds), program) {
                let outer = self.enter_web_gl_scene();
                self.color_matrix_stack.push(ColorMatrixFrame { outer, operation, device: None, web_gl: Some(layer) });
                self.save(SavedKind::ColorMatrix);
                // Nothing outside the bounds is kept.
                self.push_clip(bounds);
                return;
            }
        }
        let outer = self.begin_cpu_scene(bounds);
        self.color_matrix_stack.push(ColorMatrixFrame { outer, operation, device: None, web_gl: None });
        self.save(SavedKind::ColorMatrix);
        // Nothing outside the bounds is kept.
        self.push_clip(bounds);
    }

    /// Ends the innermost layer with an effect: its scene is rendered,
    /// changed by its operation and drawn into the scene it was pushed in.
    pub(super) fn end_color_matrix(&mut self) {
        let frame = self.color_matrix_stack.pop().unwrap_or_else(|| panic!("The colour matrix stack is empty"));
        let position = self.sink_origin - frame.outer.origin;
        let mut scene = self.leave_scene(frame.outer);

        if let Some(layer) = frame.web_gl {
            #[cfg(feature = "hybrid-webgl")]
            {
                self.end_web_gl_layer(scene, layer, &frame.operation);
                return;
            }
            #[cfg(not(feature = "hybrid-webgl"))]
            match layer {}
        }

        if let Some(layer) = frame.device {
            #[cfg(any(feature = "hybrid", feature = "gpu"))]
            {
                self.end_device_layer(scene, layer, &frame.operation);
                return;
            }
            #[cfg(not(any(feature = "hybrid", feature = "gpu")))]
            match layer {}
        }

        note_cpu_layer();
        let (width, height) = (scene.width(), scene.height());
        crate::perf::count(crate::perf::Phase::EffectAsImage, u64::from(width) * u64::from(height) * 4);
        let mut rgba = vec![0u8; width as usize * height as usize * 4];
        scene.render_to_pixels(&mut rgba);
        match &frame.operation {
            LayerOperation::Matrix { matrix, alpha_mode } => matrix.apply_to_rgba8(&mut rgba, *alpha_mode),
            LayerOperation::Multiply { factors, bounds, scene_to_local } => {
                let (bounds, scene_to_local) = (*bounds, *scene_to_local);
                factors.apply_to_premultiplied_rgba8(&mut rgba, width as usize, |x, y| {
                    let local = scene_to_local * kurbo::Point::new(x, y);
                    let (u, v) = ((local.x - bounds.x) / bounds.width, (local.y - bounds.y) / bounds.height);
                    ((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)).then_some((u, v))
                });
            }
            // Pushed on the device only.
            LayerOperation::LightingMultiply { .. } => {}
            LayerOperation::Convolve(convolution) => {
                convolution.apply_to_premultiplied_rgba8(&mut rgba, width as usize, height as usize)
            }
        }
        let image = to_image(rgba, PixelSize::new(width as i32, height as i32));
        self.draw_image_at_pixels(image, position.x, position.y);
    }

    /// Ends the source of a pixel operation that is recorded: its scene is
    /// rendered into a texture of the pool, which is the result of the
    /// operation when it is the first source, and is combined into the
    /// result by the pass of the operation otherwise.
    #[cfg(any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl"))]
    pub(super) fn end_pixel_source(&mut self) {
        let Some(mut frame) = self.pixel_operation_stack.pop() else {
            panic!("The pixel operation stack is empty");
        };
        let Some(outer) = frame.outer.take() else {
            panic!("No source of the pixel operation is open");
        };
        let scene = self.leave_scene(outer);
        let (operation, scene_to_local) = (&frame.operation, frame.scene_to_local);
        match &mut frame.route {
            #[cfg(any(feature = "hybrid", feature = "gpu"))]
            PixelOperationRoute::Device { layer, result } => {
                Self::end_device_pixel_source(scene, layer, result, operation, scene_to_local)
            }
            #[cfg(feature = "hybrid-webgl")]
            PixelOperationRoute::WebGl { layer, result } => {
                Self::end_web_gl_pixel_source(scene, layer, result, operation, scene_to_local)
            }
        }
        self.pixel_operation_stack.push(frame);
    }
}

/// The lights the uniform block of the lighting programs holds.
#[cfg(feature = "hybrid-webgl")]
fn blocks_max_lights() -> usize {
    crate::effect_uniforms::MAX_LIGHTS
}

impl LayerOperation {
    /// The program of the WebGL2 context that draws the operation; `None` for a multiply layer
    /// of factors (drawn on the processor).
    #[cfg(feature = "hybrid-webgl")]
    fn web_gl_program(&self) -> Option<crate::web_gl::LayerProgram> {
        use crate::web_gl::LayerProgram;
        match self {
            LayerOperation::Matrix { .. } => Some(LayerProgram::ColorMatrix),
            LayerOperation::LightingMultiply { lighting, .. } => Some(if lighting.lights.len() > blocks_max_lights() {
                LayerProgram::ManyLightMultiply
            } else {
                LayerProgram::LightMultiply
            }),
            LayerOperation::Convolve(_) => Some(LayerProgram::Convolution),
            LayerOperation::Multiply { .. } => Some(LayerProgram::MultiplyFactors),
        }
    }
}

/// The route of the WebGL2 context (gpu-rendering.md, "Vello", step 3, #623).
#[cfg(feature = "hybrid-webgl")]
impl DrawingContextImpl {
    /// A layer drawn by `program` over `bounds` (the whole canvas for `None`) on the WebGL2
    /// context of the canvas: when the scene of the context belongs to the canvas (not a scene of
    /// the CPU renderer inside it), its pixels are those of the canvas, the program compiled, and
    /// some of the area is on the canvas.
    fn web_gl_layer(&mut self, bounds: Option<Rect>, program: crate::web_gl::LayerProgram) -> Option<WebGlLayer> {
        let gpu = self.scene().web_gl_gpu()?;
        if self.sink_origin != Vec2::ZERO || !gpu.prepare(program) {
            return None;
        }
        let (width, height) = (f64::from(self.sink().width()), f64::from(self.sink().height()));
        let whole = kurbo::Rect::new(0.0, 0.0, width, height);
        let (bounds, transform, area) = match bounds {
            Some(bounds) => {
                let transform = self.device_transform();
                (bounds, transform, (transform * rect_path(bounds)).bounding_box().expand().intersect(whole))
            }
            None => (Rect::new(0.0, 0.0, width, height), Affine::IDENTITY, whole),
        };
        if !(area.width() >= 1.0 && area.height() >= 1.0) {
            return None;
        }
        Some(WebGlLayer {
            gpu,
            x: area.x0 as u32,
            y: area.y0 as u32,
            width: area.width() as u32,
            height: area.height() as u32,
            bounds,
            transform,
        })
    }

    /// Replaces the scene of the context by a scene of the canvas for the content of a layer, of
    /// the size of the canvas and in its pixels, and returns the scene that was replaced.
    fn enter_web_gl_scene(&mut self) -> OuterScene {
        let (width, height) = (self.sink().width(), self.sink().height());
        let Some(gpu) = self.scene().web_gl_gpu() else {
            panic!("The scene of the context does not belong to a WebGL2 context");
        };
        let scene = gpu.take_effect_sink(width, height);
        let sink = match self.sink.replace(scene) {
            Some(sink) => sink,
            None => panic!("The drawing context has been disposed"),
        };
        let outer = OuterScene { sink, origin: self.sink_origin, open_clips: self.open_clips, area: (width, height) };
        self.open_clips = 0;
        outer
    }

    /// Renders the scene of the content of `layer` and copies its area into a texture of the
    /// pool (its first row the bottom one of the area), and returns the scene to the context pool:
    /// what it painted with is the pool's again. `None`, logged, should the render fail.
    fn render_web_gl_scene(
        mut scene: Box<dyn IVelloSceneSink>,
        layer: &WebGlLayer,
    ) -> Option<std::rc::Rc<crate::web_gl::VelloWebGlTexture>> {
        let rendered = scene.render_to_web_gl_texture((layer.x, layer.y, layer.width, layer.height));
        layer.gpu.return_effect_sink(scene);
        rendered.map_err(|error| crate::web_gl::log_render_failure(&error)).ok()
    }

    /// Paints `texture`, the result of `layer`, over its bounds in the scene of the context, one
    /// texel per pixel of its area, with the opacity `alpha` and `blend_mode`; `bottom_up` when
    /// its first row is the bottom one of the area (the content as copied, which is then turned
    /// upright by the transform of the paint).
    fn paint_web_gl_layer(
        &mut self,
        layer: &WebGlLayer,
        (texture, bottom_up): WebGlLayerTexture,
        alpha: f32,
        blend_mode: BlendMode,
    ) {
        let size = (layer.width, layer.height);
        let mut texture_transform =
            layer.transform.inverse() * Affine::translate((f64::from(layer.x), f64::from(layer.y)));
        if bottom_up {
            // The row `v` of the texture is the row `height - v` of the area.
            texture_transform *= Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, f64::from(layer.height)]);
        }
        let krect = crate::vello_extensions::to_kurbo_rect(layer.bounds);
        let sink = self.sink();
        let (place, quality) = (texture_transform, peniko::ImageQuality::Low);
        sink.fill_rect_with_web_gl_texture(krect, layer.transform, &texture, size, place, alpha, blend_mode, quality);
    }

    /// Ends a layer drawn on the WebGL2 context: its content rendered and copied into a texture
    /// of the pool, the pass of its operation, and the result painted over its bounds in the
    /// scene the layer was pushed in (the order of the commands of the context).
    fn end_web_gl_layer(&mut self, scene: Box<dyn IVelloSceneSink>, layer: WebGlLayer, operation: &LayerOperation) {
        use crate::effect_uniforms as blocks;
        use crate::web_gl::LayerProgram;
        let size = (layer.width, layer.height);
        if let LayerOperation::Multiply { factors, bounds, scene_to_local } = operation {
            self.end_web_gl_multiply(scene, layer, factors, *bounds, *scene_to_local);
            return;
        }
        let (program, uniforms) = match operation {
            LayerOperation::Matrix { matrix, alpha_mode } => {
                (LayerProgram::ColorMatrix, Some(blocks::color_matrix(matrix, *alpha_mode, size)))
            }
            LayerOperation::LightingMultiply { lighting, scene_to_local } => {
                // The pass evaluates the lights at the pixels of the area, from its top left.
                let to_local = *scene_to_local * Affine::translate((f64::from(layer.x), f64::from(layer.y)));
                if lighting.lights.len() > blocks::MAX_LIGHTS {
                    let lights = blocks::many_light_multiply(lighting, size, to_local);
                    if !layer.gpu.write_light_rows(&lights.rows) {
                        crate::web_gl::log_render_failure("the context did not take the lights");
                        return;
                    }
                    (LayerProgram::ManyLightMultiply, Some(lights.head.to_vec()))
                } else {
                    (LayerProgram::LightMultiply, blocks::light_multiply(lighting, size, to_local))
                }
            }
            LayerOperation::Convolve(convolution) => {
                (LayerProgram::Convolution, Some(blocks::convolution(convolution, size)))
            }
            // Ended above.
            LayerOperation::Multiply { .. } => return,
        };
        let Some(uniforms) = uniforms else {
            return;
        };
        let Some(content) = Self::render_web_gl_scene(scene, &layer) else {
            return;
        };
        match layer.gpu.layer_texture(program, &[(&content, true)], size, &uniforms) {
            Ok(Some(texture)) => self.paint_web_gl_layer(&layer, (texture, false), 1.0, BlendMode::default()),
            // The program was there when the layer was pushed.
            Ok(None) => {}
            Err(error) => crate::web_gl::log_render_failure(&error),
        }
    }

    /// The lights of `lighting` evaluated per pixel on the WebGL2 context into a texture of the
    /// pool, which the scene paints the area with, one texel per pixel, with the opacity and the
    /// bitmap blending mode in effect. `false` leaves it to the compositor's light map: a scene
    /// that is not the canvas's, more lights than the program holds, or a program that did not
    /// compile.
    fn draw_lighting_on_web_gl(&mut self, rect: Rect, lighting: &ferroui_rendering_contracts::platform::LightingParameters) -> bool {
        use crate::effect_uniforms::{self as blocks, LightingOutput};
        use crate::web_gl::LayerProgram;
        let Some(gpu) = self.scene().web_gl_gpu() else {
            return false;
        };
        let many = lighting.lights.len() > blocks::MAX_LIGHTS;
        let program = if many { LayerProgram::ManyLightFill } else { LayerProgram::LightFill };
        if self.sink_origin != Vec2::ZERO || !gpu.holds_lights(lighting.lights.len()) || !gpu.prepare(program) {
            return false;
        }
        let transform = self.device_transform();
        let m = transform.as_coeffs();
        let matrix = ferroui_rendering_contracts::Matrix::new(m[0], m[1], m[2], m[3], m[4], m[5]);
        let viewport = PixelSize::new(self.scene().width() as i32, self.scene().height() as i32);
        let Some(region) = ferroui_rendering_contracts::platform::EffectRasterRegion::new(rect, matrix, viewport) else {
            return true;
        };
        let (x0, y0) = (region.origin.x as f64, region.origin.y as f64);
        let size = (region.size.width as u32, region.size.height as u32);
        let origin = (x0 as u32, y0 as u32);
        let uniforms = if many {
            let lights = blocks::many_lighting(lighting, LightingOutput::Light, origin, transform.inverse());
            if !gpu.write_light_rows(&lights.rows) {
                return false;
            }
            lights.head.to_vec()
        } else {
            blocks::lighting(lighting, LightingOutput::Light, origin, transform.inverse())
        };
        let texture = match gpu.layer_texture(program, &[], size, &uniforms) {
            Ok(Some(texture)) => texture,
            Ok(None) => return false,
            Err(error) => {
                crate::web_gl::log_render_failure(&error);
                return false;
            }
        };
        // As a bitmap of the light map would be drawn: with the opacity and the blending mode in
        // effect, one texel per device pixel.
        let alpha = ((255.0 * self.current_opacity) as u8) as f32 / 255.0;
        let blend = crate::vello_extensions::to_blend_mode(self.render_options.bitmap_blending_mode);
        let place = transform.inverse() * Affine::translate((x0, y0));
        let (krect, quality) = (crate::vello_extensions::to_kurbo_rect(rect), peniko::ImageQuality::Low);
        self.sink().fill_rect_with_web_gl_texture(krect, transform, &texture, size, place, alpha, blend, quality);
        true
    }

    /// Ends a multiply layer on the context: the content rendered, the samples of the factors
    /// uploaded, and the pass of the two painted over the bounds of the layer.
    fn end_web_gl_multiply(
        &mut self,
        scene: Box<dyn IVelloSceneSink>,
        layer: WebGlLayer,
        factors: &MultiplyLayerFactors,
        bounds: Rect,
        scene_to_local: Affine,
    ) {
        use crate::effect_uniforms as blocks;
        use crate::web_gl::LayerProgram;
        let size = (layer.width, layer.height);
        let Some(content) = Self::render_web_gl_scene(scene, &layer) else {
            return;
        };
        let (width, height, samples, scale) = blocks::factor_samples(factors);
        let texture = match layer.gpu.pixels_texture(width, height, samples) {
            Ok(texture) => texture,
            Err(error) => {
                crate::web_gl::log_render_failure(&error);
                return;
            }
        };
        // The pass works in the pixels of the area, from its top left.
        let to_local = scene_to_local * Affine::translate((f64::from(layer.x), f64::from(layer.y)));
        let to_unit = blocks::factors_to_unit(bounds, to_local);
        let uniforms = blocks::multiply_factors((width, height, scale), to_unit, size);
        let inputs = [(&content, true), (&texture, false)];
        match layer.gpu.layer_texture(LayerProgram::MultiplyFactors, &inputs, size, &uniforms) {
            Ok(Some(result)) => self.paint_web_gl_layer(&layer, (result, false), 1.0, BlendMode::default()),
            // The program was there when the layer was pushed.
            Ok(None) => {}
            Err(error) => crate::web_gl::log_render_failure(&error),
        }
    }

    /// Draws the frame of a producer from its texture of the context of the scene, as an image
    /// is drawn: the source rectangle onto the destination with the opacity, the sampling and the
    /// blending mode in effect. On a scene of another context or of the CPU it draws nothing:
    /// a frame has no path through memory.
    pub(super) fn draw_web_gl_frame(
        &mut self,
        frame: &crate::web_gl::VelloWebGlFrameBitmap,
        opacity: f64,
        source_rect: Rect,
        dest_rect: Rect,
    ) {
        if source_rect.width <= 0.0 || source_rect.height <= 0.0 || dest_rect.width <= 0.0 || dest_rect.height <= 0.0 {
            return;
        }
        let Some(gpu) = self.scene().web_gl_gpu() else {
            return;
        };
        let Some((texture, size)) = frame.texture(&gpu) else {
            return;
        };
        let texture_transform = Affine::translate((dest_rect.x, dest_rect.y))
            * Affine::scale_non_uniform(dest_rect.width / source_rect.width, dest_rect.height / source_rect.height)
            * Affine::translate((-source_rect.x, -source_rect.y));
        let is_upscaling = dest_rect.width > source_rect.width || dest_rect.height > source_rect.height;
        let (quality, _) =
            crate::vello_extensions::to_sampling(self.render_options.bitmap_interpolation_mode, is_upscaling);
        let alpha = ((255.0 * opacity * self.current_opacity) as u8) as f32 / 255.0;
        let blend = crate::vello_extensions::to_blend_mode(self.render_options.bitmap_blending_mode);
        let (krect, transform) = (crate::vello_extensions::to_kurbo_rect(dest_rect), self.device_transform());
        let place = texture_transform;
        self.sink().fill_rect_with_web_gl_texture(krect, transform, &texture, size, place, alpha, blend, quality);
    }

    /// Ends a shader effect drawn on the WebGL2 context: the content rendered and copied into a
    /// texture of the pool, turned upright, the program of the effect, and the result painted over
    /// the part of the area on the canvas with the opacity in effect. The content unchanged
    /// should the pass fail.
    fn end_web_gl_shader_effect(
        &mut self,
        scene: Box<dyn IVelloSceneSink>,
        layer: WebGlLayer,
        shader: ShaderEffectFrame,
    ) {
        self.current_opacity = shader.inherited_opacity;
        // As a bitmap of the result would be drawn: with the opacity in effect.
        let alpha = ((255.0 * self.current_opacity) as u8) as f32 / 255.0;
        let Some(copied) = Self::render_web_gl_scene(scene, &layer) else {
            return;
        };
        let area = (layer.width, layer.height);
        let content = match layer.gpu.upright_texture(&copied, area) {
            Ok(content) => content,
            Err(error) => {
                crate::web_gl::log_render_failure(&error);
                self.paint_web_gl_layer(&layer, (copied, true), alpha, BlendMode::default());
                return;
            }
        };
        let origin = [(f64::from(layer.x) - shader.area.x0) as f32, (f64::from(layer.y) - shader.area.y0) as f32];
        let result = layer.gpu.shader_effect_texture(&shader.effect, &content, area, origin, shader.size, shader.scale);
        let texture = match result {
            Ok(Some(texture)) => texture,
            Ok(None) => content,
            Err(error) => {
                crate::web_gl::log_render_failure(&error);
                content
            }
        };
        self.paint_web_gl_layer(&layer, (texture, false), alpha, BlendMode::default());
    }

    /// Ends the source of a pixel operation drawn on the WebGL2 context: its scene rendered and
    /// copied into a texture of the pool, which becomes `result` or is combined into it by the
    /// pass of the operation.
    fn end_web_gl_pixel_source(
        scene: Box<dyn IVelloSceneSink>,
        layer: &WebGlLayer,
        result: &mut Option<WebGlLayerTexture>,
        operation: &PixelOperation,
        scene_to_local: Affine,
    ) {
        use crate::web_gl::LayerProgram;
        let source = Self::render_web_gl_scene(scene, layer);
        *result = match (result.take(), source) {
            (Some((destination, bottom_up)), Some(source)) => {
                let size = (layer.width, layer.height);
                // The grid of `Dissolve` is placed from the top left of the area.
                let to_local = scene_to_local * Affine::translate((f64::from(layer.x), f64::from(layer.y)));
                let combined = crate::effect_uniforms::pixel_operation(operation, size, to_local).and_then(|uniforms| {
                    let inputs = [(&destination, bottom_up), (&source, true)];
                    match layer.gpu.layer_texture(LayerProgram::PixelOperation, &inputs, size, &uniforms) {
                        Ok(combined) => combined,
                        Err(error) => {
                            crate::web_gl::log_render_failure(&error);
                            None
                        }
                    }
                });
                // What the sources before made, should the pass fail.
                Some(combined.map_or((destination, bottom_up), |combined| (combined, false)))
            }
            (destination, source) => destination.or(source.map(|source| (source, true))),
        };
    }
}

/// The blur and drop shadow effects of the compute mode, whose renderer has no filter layers: the
/// content is recorded into a layer of the device and goes through the Gaussian of
/// `gpu/shadow_blur.rs` (#1146).
#[cfg(feature = "gpu")]
impl DrawingContextImpl {
    /// Pushes `filter` as a layer of the device in the compute mode. `false` in any other scene.
    fn push_compute_filter(&mut self, clip_rect: Option<Rect>, filter: VelloSceneFilter) -> bool {
        if self.scene().rendering_mode() != crate::VelloRenderingMode::Gpu {
            return false;
        }
        let (std_deviation, offset) = match filter {
            VelloSceneFilter::Blur { std_deviation } => (f64::from(std_deviation), 0.0),
            VelloSceneFilter::DropShadow { dx, dy, std_deviation, .. } => {
                (f64::from(std_deviation), f64::from(dx.abs().max(dy.abs())))
            }
        };
        // What the filter makes of the clip reaches beyond it.
        let reach = super::box_shadows::BLUR_REACH * std_deviation + offset;
        let area = clip_rect.map(|rect| rect.inflate(reach));
        let Some(mut layer) = self.device_layer(area) else {
            return false;
        };
        let [a, b, c, d, _, _] = self.device_transform().as_coeffs();
        layer.filter = Some((filter, [a, b, c, d]));
        let outer = self.enter_device_scene(&layer);
        self.sink().push_layer(BlendMode::default(), 1.0);
        self.effect_stack.push(EffectFrame {
            cropped: clip_rect.is_some(),
            outer: Some(outer),
            luminance_to_alpha: false,
            device: Some(layer),
            web_gl: None,
            shader: None,
        });
        self.save(SavedKind::Effect);
        if let Some(rect) = clip_rect {
            self.push_clip(rect);
        }
        true
    }

    /// Ends a filter of the compute mode: the content rendered, blurred and painted into the
    /// scene the layer was pushed in, over the shadow of the content for a drop shadow.
    fn end_compute_filter(&mut self, scene: Box<dyn IVelloSceneSink>, layer: DeviceLayer) {
        use crate::gpu::shadow_blur::blurred_content;
        let Some((filter, [a, b, c, d])) = layer.filter else {
            return;
        };
        let (scale_x, scale_y) = (a.hypot(b), c.hypot(d));
        let Some(content) = Self::render_device_scene(scene, &layer) else {
            return;
        };
        match filter {
            VelloSceneFilter::Blur { std_deviation } => {
                let deviation = f64::from(std_deviation);
                let blurred = blurred_content(&layer.device, &content, (deviation * scale_x, deviation * scale_y), None);
                self.paint_compute_layer(&layer, blurred, (0.0, 0.0));
            }
            VelloSceneFilter::DropShadow { dx, dy, std_deviation, color } => {
                let deviation = f64::from(std_deviation);
                let [red, green, blue, alpha] = color.components;
                let tint = [red * alpha, green * alpha, blue * alpha, alpha];
                let deviations = (deviation * scale_x, deviation * scale_y);
                let shadow = blurred_content(&layer.device, &content, deviations, Some(tint));
                // The offset turns with the content, and moves by whole pixels as in the filter
                // of the CPU renderer.
                let (dx, dy) = (f64::from(dx), f64::from(dy));
                let offset = ((a * dx + c * dy).round(), (b * dx + d * dy).round());
                self.paint_compute_layer(&layer, shadow, offset);
                self.paint_compute_layer(&layer, content, (0.0, 0.0));
            }
        }
    }

    /// Paints a texture of the layer one texel per pixel at `offset` from its area, over what of
    /// the area it covers.
    fn paint_compute_layer(&mut self, layer: &DeviceLayer, texture: LayerTexture, offset: (f64, f64)) {
        use crate::scene::{VelloSceneBrush, VelloScenePaint, VelloSceneTexture};
        let (x, y) = (layer.x + offset.0, layer.y + offset.1);
        let (width, height) = (f64::from(layer.width), f64::from(layer.height));
        let area = kurbo::Rect::new(layer.x, layer.y, layer.x + width, layer.y + height)
            .intersect(kurbo::Rect::new(x, y, x + width, y + height));
        if area.width() <= 0.0 || area.height() <= 0.0 {
            return;
        }
        let paint = VelloScenePaint {
            brush: VelloSceneBrush::Texture(VelloSceneTexture {
                texture,
                x_extend: peniko::Extend::Pad,
                y_extend: peniko::Extend::Pad,
                quality: peniko::ImageQuality::Low,
                alpha: 1.0,
            }),
            transform: Affine::translate((x, y)),
        };
        let path = rect_path(Rect::new(area.x0, area.y0, area.width(), area.height()));
        let anti_alias = self.edge_anti_alias(false);
        self.sink().fill(&path, peniko::Fill::NonZero, Affine::IDENTITY, &paint, BlendMode::default(), anti_alias);
    }
}

/// The route of the device (gpu-rendering.md, "Vello", step 2).
#[cfg(any(feature = "hybrid", feature = "gpu"))]
impl DrawingContextImpl {
    /// The device a layer with an effect is drawn on: the device of the
    /// scene of the context, when the scene is drawn there and paints with
    /// its textures (the hybrid and GPU modes); `None` in the CPU mode and
    /// inside a scene of the CPU renderer.
    fn layer_device(&mut self) -> Option<std::sync::Arc<crate::gpu::VelloWgpuDevice>> {
        let scene = self.scene();
        if !scene.capabilities().device_textures {
            return None;
        }
        scene.device().cloned()
    }

    /// A layer of the device over `bounds` (in the coordinates of the
    /// context; the whole scene for `None`), cut to the scene, when the
    /// scene of the context is drawn on a device.
    fn device_layer(&mut self, bounds: Option<Rect>) -> Option<DeviceLayer> {
        let device = self.layer_device()?;
        // The scene to draw into: what the target held is under the layer.
        let (width, height) = (f64::from(self.sink().width()), f64::from(self.sink().height()));
        let whole = kurbo::Rect::new(0.0, 0.0, width, height);
        let transform = self.device_transform();
        let area = match bounds {
            Some(bounds) => (transform * rect_path(bounds)).bounding_box().expand().intersect(whole),
            None => whole,
        };
        // An area has at least a pixel.
        let (x0, y0) = (area.x0.clamp(0.0, whole.x1 - 1.0), area.y0.clamp(0.0, whole.y1 - 1.0));
        let area = kurbo::Rect::new(x0, y0, area.x1.clamp(x0 + 1.0, whole.x1), area.y1.clamp(y0 + 1.0, whole.y1));
        let (area_width, area_height) = (area.width() as u32, area.height() as u32);
        let (scene_width, scene_height) = crate::gpu::effect_passes::pooled_size(&device, area_width, area_height);
        let limit = u32::from(u16::MAX);
        Some(DeviceLayer {
            device,
            x: area.x0,
            y: area.y0,
            width: area_width,
            height: area_height,
            scene_width: scene_width.min(limit) as u16,
            scene_height: scene_height.min(limit) as u16,
            #[cfg(feature = "gpu")]
            filter: None,
            bounds: bounds.map(|bounds| (bounds, transform)),
        })
    }

    /// Replaces the scene of the context by a scene of the device for the
    /// content of `layer`, and returns the scene that was replaced.
    fn enter_device_scene(&mut self, layer: &DeviceLayer) -> OuterScene {
        // The hybrid renderer where it is built; the compute renderer of a build without it.
        #[cfg(feature = "hybrid")]
        let scene: Box<dyn IVelloSceneSink> =
            Box::new(crate::scene::VelloHybridSceneSink::new(layer.device.clone(), layer.scene_width, layer.scene_height));
        #[cfg(not(feature = "hybrid"))]
        let scene: Box<dyn IVelloSceneSink> =
            Box::new(crate::scene::VelloGpuSceneSink::new(layer.device.clone(), layer.scene_width, layer.scene_height));
        let sink = match self.sink.replace(scene) {
            Some(sink) => sink,
            None => panic!("The drawing context has been disposed"),
        };
        let area = (layer.width.min(u32::from(u16::MAX)) as u16, layer.height.min(u32::from(u16::MAX)) as u16);
        let outer = OuterScene { sink, origin: self.sink_origin, open_clips: self.open_clips, area };
        self.sink_origin += Vec2::new(layer.x, layer.y);
        self.open_clips = 0;
        outer
    }

    /// Renders the scene of the content of `layer` into a texture of the
    /// pool, and drops the scene: what it painted with is released once its
    /// render is submitted.
    fn render_device_scene(mut scene: Box<dyn IVelloSceneSink>, layer: &DeviceLayer) -> Option<LayerTexture> {
        let texture = crate::gpu::effect_passes::pooled_texture(
            &layer.device,
            u32::from(scene.width()),
            u32::from(scene.height()),
        );
        let rendered = scene.render_to_texture(&crate::gpu::VelloGpuTexture { texture: texture.texture() });
        drop(scene);
        match rendered {
            Ok(()) => Some(texture),
            Err(error) => {
                crate::gpu::log_render_failure("hybrid", &error);
                None
            }
        }
    }

    /// Paints the result of a layer into the scene it was pushed in, one
    /// texel per pixel of its area: over its bounds, or the whole area.
    fn paint_device_layer(&mut self, layer: &DeviceLayer, texture: LayerTexture, alpha: f32, blend_mode: BlendMode) {
        use crate::scene::{VelloSceneBrush, VelloScenePaint, VelloSceneTexture};
        let brush = VelloSceneBrush::Texture(VelloSceneTexture {
            texture,
            x_extend: peniko::Extend::Pad,
            y_extend: peniko::Extend::Pad,
            quality: peniko::ImageQuality::Low,
            alpha,
        });
        match layer.bounds {
            Some((bounds, transform)) => {
                let paint = VelloScenePaint { brush, transform: transform.inverse() * Affine::translate((layer.x, layer.y)) };
                // The edges of the clip of the content: not anti-aliased.
                let anti_alias = self.edge_anti_alias(false);
                self.sink().fill(&rect_path(bounds), peniko::Fill::NonZero, transform, &paint, blend_mode, anti_alias);
            }
            None => {
                let path = rect_path(Rect::new(layer.x, layer.y, f64::from(layer.width), f64::from(layer.height)));
                let paint = VelloScenePaint { brush, transform: Affine::translate((layer.x, layer.y)) };
                let anti_alias = self.edge_anti_alias(false);
                self.sink().fill(&path, peniko::Fill::NonZero, Affine::IDENTITY, &paint, blend_mode, anti_alias);
            }
        }
    }

    /// Ends a layer drawn on the device: the content rendered into a texture
    /// of the pool, the pass of the operation, and its result painted into
    /// the scene the layer was pushed in (the order of the queue).
    fn end_device_layer(&mut self, scene: Box<dyn IVelloSceneSink>, layer: DeviceLayer, operation: &LayerOperation) {
        use crate::gpu::effect_passes::{self, LayerArea};
        let Some(content) = Self::render_device_scene(scene, &layer) else {
            return;
        };
        let area = LayerArea { width: layer.width, height: layer.height };
        let device = &layer.device;
        let result = match operation {
            LayerOperation::Matrix { matrix, alpha_mode } => {
                effect_passes::color_matrix_texture(device, &content, area, matrix, *alpha_mode)
            }
            LayerOperation::LightingMultiply { lighting, scene_to_local } => {
                effect_passes::light_multiply_texture(device, &content, area, lighting, *scene_to_local)
            }
            LayerOperation::Convolve(convolution) => {
                effect_passes::convolution_texture(device, &content, area, convolution)
            }
            LayerOperation::Multiply { factors, bounds, scene_to_local } => {
                let to_unit = crate::effect_uniforms::factors_to_unit(*bounds, *scene_to_local);
                effect_passes::multiply_factors_texture(device, &content, area, factors, to_unit)
            }
        };
        // The content is the pool's again: the pass that reads it is
        // submitted.
        drop(content);
        if let Some(result) = result {
            self.paint_device_layer(&layer, result, 1.0, BlendMode::default());
        }
    }

    /// Ends the source of a pixel operation drawn on the device: its scene
    /// rendered into a texture of the pool, which becomes `result` or is
    /// combined into it by the pass of the operation.
    fn end_device_pixel_source(
        scene: Box<dyn IVelloSceneSink>,
        layer: &DeviceLayer,
        result: &mut Option<LayerTexture>,
        operation: &PixelOperation,
        scene_to_local: Affine,
    ) {
        use crate::gpu::effect_passes::{self, LayerArea};
        let source = Self::render_device_scene(scene, layer);
        let area = LayerArea { width: layer.width, height: layer.height };
        *result = match (result.take(), source) {
            (Some(destination), Some(source)) => {
                let combined = effect_passes::pixel_operation_texture(
                    &layer.device,
                    &destination,
                    &source,
                    area,
                    operation,
                    scene_to_local,
                );
                // What the sources before made, should the pass fail.
                Some(combined.unwrap_or(destination))
            }
            (destination, source) => destination.or(source),
        };
    }
}

impl ferroui_rendering_contracts::platform::IDrawingContextImplWithLayerEffects for DrawingContextImpl {
    fn push_blend_layer(&mut self, _bounds: Rect, mode: ferroui_rendering_contracts::media::imaging::BitmapBlendingMode) {
        let blend =
            if self.sink().capabilities().blend_layers { crate::vello_extensions::to_blend_mode(mode) } else { BlendMode::default() };
        self.sink().push_layer(blend, 1.0);
        self.save(SavedKind::Layer);
    }

    fn pop_blend_layer(&mut self) {
        self.restore();
    }

    /// On the device in a GPU mode (the colour matrix pass of
    /// `gpu/effect_passes.rs`), on the processor otherwise: vello 0.3 has
    /// no colour matrix filter (`vello_common` leaves `ColorMatrix`
    /// unimplemented).
    fn push_color_matrix_layer(&mut self, bounds: Rect, matrix: &ColorMatrix, alpha_mode: ColorMatrixAlphaMode) {
        self.push_operation_layer(bounds, LayerOperation::Matrix { matrix: *matrix, alpha_mode });
    }

    fn pop_color_matrix_layer(&mut self) {
        // The clip, then the layer.
        self.restore();
        self.restore();
    }

    /// The factors are an image of the processor (the light map of the compositor, for more
    /// lights than a drawing context evaluates). In a GPU mode and on the WebGL2 context of the
    /// canvas they are uploaded and a pass multiplies the content by them, because vello has no
    /// blend mode that multiplies the colour and keeps the alpha of what is under it; the CPU
    /// mode and a scene of the CPU renderer apply them to its pixels. The lit visuals of a GPU
    /// mode take [`push_lighting_multiply_layer`](Self::push_lighting_multiply_layer).
    fn push_multiply_layer(&mut self, bounds: Rect, factors: &MultiplyLayerFactors) {
        #[allow(unused_labels)]
        let entered: Option<(OuterScene, Option<DeviceLayer>, Option<WebGlLayer>)> = 'entered: {
            #[cfg(any(feature = "hybrid", feature = "gpu"))]
            if let Some(layer) = self.device_layer(Some(bounds)) {
                break 'entered Some((self.enter_device_scene(&layer), Some(layer), None));
            }
            #[cfg(feature = "hybrid-webgl")]
            if let Some(layer) = self.web_gl_layer(Some(bounds), crate::web_gl::LayerProgram::MultiplyFactors) {
                break 'entered Some((self.enter_web_gl_scene(), None, Some(layer)));
            }
            None
        };
        let (outer, device, web_gl) = match entered {
            Some(entered) => entered,
            None => (self.begin_cpu_scene(bounds), None, None),
        };
        let scene_to_local = self.device_transform().inverse();
        self.color_matrix_stack.push(ColorMatrixFrame {
            outer,
            operation: LayerOperation::Multiply { factors: factors.clone(), bounds, scene_to_local },
            device,
            web_gl,
        });
        self.save(SavedKind::ColorMatrix);
        self.push_clip(bounds);
    }

    fn pop_multiply_layer(&mut self) {
        self.restore();
        self.restore();
    }

    /// On the device in a GPU mode (the convolution pass of
    /// `gpu/effect_passes.rs`), by the CPU reference
    /// (`ConvolveMatrix::apply_to_premultiplied_rgba8`) otherwise.
    fn push_convolve_matrix_layer(&mut self, bounds: Rect, convolution: &ConvolveMatrix) {
        self.push_operation_layer(bounds, LayerOperation::Convolve(*convolution));
    }

    fn pop_convolve_matrix_layer(&mut self) {
        self.restore();
        self.restore();
    }

    /// The renderer's own lighting programs evaluate any number of lights in the GPU modes and on
    /// WebGL2 (#1158): a draw it cannot make on the device returns `false`, and the compositor's
    /// light map draws it, as in the CPU mode.
    #[cfg(any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl"))]
    fn evaluates_lighting(&mut self, _lighting: &LightingParameters) -> bool {
        true
    }

    /// In a GPU mode: the content is recorded into a scene of the device,
    /// and the light multiply pass of `gpu/effect_passes.rs` multiplies it
    /// by the lights it evaluates at each pixel; in the hybrid mode of a web
    /// page the same on the WebGL2 context of the canvas
    /// (`web_gl/layer_programs.rs`). The CPU mode and a scene of the CPU
    /// renderer leave it to the compositor's light map
    /// (`push_multiply_layer`).
    #[cfg(any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl"))]
    fn push_lighting_multiply_layer(&mut self, bounds: Rect, lighting: &LightingParameters) -> bool {
        let entered = 'entered: {
            #[cfg(any(feature = "hybrid", feature = "gpu"))]
            if let Some(layer) = self.device_layer(Some(bounds)) {
                if !crate::gpu::effect_passes::holds_lights(&layer.device, lighting.lights.len()) {
                    break 'entered None;
                }
                break 'entered Some((self.enter_device_scene(&layer), Some(layer), None));
            }
            #[cfg(feature = "hybrid-webgl")]
            {
                use crate::web_gl::LayerProgram;
                let many = lighting.lights.len() > crate::effect_uniforms::MAX_LIGHTS;
                let program = if many { LayerProgram::ManyLightMultiply } else { LayerProgram::LightMultiply };
                let held = self.scene().web_gl_gpu().is_none_or(|gpu| gpu.holds_lights(lighting.lights.len()));
                if held {
                    if let Some(layer) = self.web_gl_layer(Some(bounds), program) {
                        break 'entered Some((self.enter_web_gl_scene(), None, Some(layer)));
                    }
                }
            }
            None
        };
        let lights = lighting.lights.len() as u64;
        let Some((outer, device, web_gl)) = entered else {
            crate::perf::count(crate::perf::Phase::LightingLeftToCompositor, lights);
            return false;
        };
        crate::perf::count(crate::perf::Phase::LightingOnDevice, lights);
        let scene_to_local = self.device_transform().inverse();
        self.color_matrix_stack.push(ColorMatrixFrame {
            outer,
            operation: LayerOperation::LightingMultiply { lighting: lighting.clone(), scene_to_local },
            device,
            web_gl,
        });
        self.save(SavedKind::ColorMatrix);
        self.push_clip(bounds);
        true
    }

    /// In a GPU mode: each source is recorded into a scene of the device
    /// and rendered into a texture of the pool, and the pixel operation
    /// pass of `gpu/effect_passes.rs` combines it into what the sources
    /// before it made; the result is composed when the operation is popped.
    /// In the hybrid mode of a web page the same on the WebGL2 context of
    /// the canvas (`web_gl/layer_programs.rs`). The CPU mode and a scene of
    /// the CPU renderer leave it to the compositor's pixels.
    #[cfg(any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl"))]
    fn push_pixel_operation(&mut self, bounds: Rect, operation: &PixelOperation) -> bool {
        if let PixelOperation::Blend { noise_grid, .. } = operation {
            if noise_grid.width <= 0.0 || noise_grid.height <= 0.0 {
                return false;
            }
        }
        let entered = 'entered: {
            #[cfg(any(feature = "hybrid", feature = "gpu"))]
            if let Some(layer) = self.device_layer(Some(bounds)) {
                let outer = self.enter_device_scene(&layer);
                break 'entered Some((outer, PixelOperationRoute::Device { layer, result: None }));
            }
            #[cfg(feature = "hybrid-webgl")]
            if let Some(layer) = self.web_gl_layer(Some(bounds), crate::web_gl::LayerProgram::PixelOperation) {
                let outer = self.enter_web_gl_scene();
                break 'entered Some((outer, PixelOperationRoute::WebGl { layer, result: None }));
            }
            None
        };
        let Some((outer, route)) = entered else {
            return false;
        };
        let scene_to_local = self.device_transform().inverse();
        // The sources are drawn with full opacity; the result is composed
        // with the opacity in effect.
        let inherited_opacity = self.current_opacity;
        self.current_opacity = 1.0;
        self.pixel_operation_stack.push(PixelOperationFrame {
            operation: *operation,
            route,
            scene_to_local,
            outer: Some(outer),
            inherited_opacity,
        });
        self.save(SavedKind::PixelSource);
        // Nothing outside the bounds is kept (an offset of the arithmetic
        // composite would show everywhere else).
        self.push_clip(bounds);
        true
    }

    #[cfg(any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl"))]
    fn next_pixel_operation_source(&mut self) {
        // The clip and the source before.
        self.restore();
        self.restore();
        let Some(frame) = self.pixel_operation_stack.last() else {
            panic!("The pixel operation stack is empty");
        };
        // The scene of the next source, and the bounds that cut it.
        let next: (Option<OuterScene>, Option<Rect>) = match &frame.route {
            #[cfg(any(feature = "hybrid", feature = "gpu"))]
            PixelOperationRoute::Device { layer, .. } => {
                let layer = layer.clone();
                (Some(self.enter_device_scene(&layer)), layer.bounds.map(|(bounds, _)| bounds))
            }
            #[cfg(feature = "hybrid-webgl")]
            PixelOperationRoute::WebGl { layer, .. } => {
                let bounds = layer.bounds;
                (Some(self.enter_web_gl_scene()), Some(bounds))
            }
        };
        let (outer, bounds) = next;
        if let Some(frame) = self.pixel_operation_stack.last_mut() {
            frame.outer = outer;
        }
        self.save(SavedKind::PixelSource);
        if let Some(bounds) = bounds {
            self.push_clip(bounds);
        }
    }

    #[cfg(any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl"))]
    fn pop_pixel_operation(&mut self) {
        // The clip and the last source.
        self.restore();
        self.restore();
        let Some(frame) = self.pixel_operation_stack.pop() else {
            panic!("The pixel operation stack is empty");
        };
        self.current_opacity = frame.inherited_opacity;
        // As a bitmap of the result would be drawn: with the opacity and the
        // bitmap blending mode in effect.
        let alpha = ((255.0 * self.current_opacity) as u8) as f32 / 255.0;
        let blend_mode = crate::vello_extensions::to_blend_mode(self.render_options.bitmap_blending_mode);
        match frame.route {
            #[cfg(any(feature = "hybrid", feature = "gpu"))]
            PixelOperationRoute::Device { layer, result } => {
                if let Some(result) = result {
                    self.paint_device_layer(&layer, result, alpha, blend_mode);
                }
            }
            #[cfg(feature = "hybrid-webgl")]
            PixelOperationRoute::WebGl { layer, result } => {
                if let Some(result) = result {
                    self.paint_web_gl_layer(&layer, result, alpha, blend_mode);
                }
            }
        }
    }

    /// On the WebGL2 context of the canvas, by the lighting fill program.
    #[cfg(all(feature = "hybrid-webgl", not(any(feature = "hybrid", feature = "gpu"))))]
    fn draw_lighting(&mut self, rect: Rect, lighting: &ferroui_rendering_contracts::platform::LightingParameters) -> bool {
        count_lighting(self.draw_lighting_on_web_gl(rect, lighting), lighting)
    }

    /// In a GPU mode, the lights are evaluated per pixel by a render pass of
    /// the device into a texture the scene paints the area with
    /// (`gpu/effect_passes.rs`); on WebGL2 by the same program on the context; the CPU mode and a
    /// scene of the CPU renderer (inside a layer drawn on the processor) leave it to the
    /// compositor's light map.
    #[cfg(any(feature = "hybrid", feature = "gpu"))]
    fn draw_lighting(&mut self, rect: Rect, lighting: &ferroui_rendering_contracts::platform::LightingParameters) -> bool {
        let drawn = self.draw_lighting_on_device(rect, lighting);
        count_lighting(drawn, lighting)
    }
}

/// Scene lighting on the device or the WebGL2 context of the canvas, for the counting
/// [`draw_lighting`](ferroui_rendering_contracts::platform::IDrawingContextImplWithLayerEffects::draw_lighting).
impl DrawingContextImpl {
    #[cfg(any(feature = "hybrid", feature = "gpu"))]
    fn draw_lighting_on_device(&mut self, rect: Rect, lighting: &ferroui_rendering_contracts::platform::LightingParameters) -> bool {
        #[cfg(feature = "hybrid-webgl")]
        if self.scene().web_gl_gpu().is_some() {
            return self.draw_lighting_on_web_gl(rect, lighting);
        }
        use crate::scene::{VelloSceneBrush, VelloScenePaint, VelloSceneTexture};
        let device = {
            let scene = self.scene();
            if !scene.capabilities().device_textures {
                return false;
            }
            match scene.device() {
                Some(device) => device.clone(),
                None => return false,
            }
        };
        if !crate::gpu::effect_passes::holds_lights(&device, lighting.lights.len()) {
            return false;
        }
        let transform = self.device_transform();
        let m=transform.as_coeffs();
        let matrix=ferroui_rendering_contracts::Matrix::new(m[0],m[1],m[2],m[3],m[4],m[5]);
        let viewport=PixelSize::new(self.scene().width() as i32,self.scene().height() as i32);
        let Some(region)=ferroui_rendering_contracts::platform::EffectRasterRegion::new(rect,matrix,viewport) else {return true;};
        let (x0,y0)=(region.origin.x as f64,region.origin.y as f64);
        let Some(texture) = crate::gpu::effect_passes::lighting_texture(
            &device,
            region.size.width as u32,
            region.size.height as u32,
            (x0 as u32, y0 as u32),
            transform.inverse(),
            lighting,
            crate::gpu::effect_passes::LightingOutput::Light,
        ) else {
            return false;
        };
        // As a bitmap of the light map would be drawn: with the opacity and
        // the bitmap blending mode in effect, one texel per device pixel.
        let alpha = ((255.0 * self.current_opacity) as u8) as f32 / 255.0;
        let brush = VelloSceneBrush::Texture(VelloSceneTexture {
            texture,
            x_extend: peniko::Extend::Pad,
            y_extend: peniko::Extend::Pad,
            quality: peniko::ImageQuality::Low,
            alpha,
        });
        let paint = VelloScenePaint { brush, transform: transform.inverse() * Affine::translate((x0, y0)) };
        let blend_mode = crate::vello_extensions::to_blend_mode(self.render_options.bitmap_blending_mode);
        let anti_alias = self.anti_alias();
        self.sink().fill(&rect_path(rect), peniko::Fill::NonZero, transform, &paint, blend_mode, anti_alias);
        true
    }
}

/// Counts scene lighting a drawing context evaluated, or left to the compositor's light map
/// (`perf`, #1158), and passes the answer on.
#[cfg(any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl"))]
fn count_lighting(drawn: bool, lighting: &LightingParameters) -> bool {
    let phase = if drawn { crate::perf::Phase::LightingOnDevice } else { crate::perf::Phase::LightingLeftToCompositor };
    crate::perf::count(phase, lighting.lights.len() as u64);
    drawn
}
