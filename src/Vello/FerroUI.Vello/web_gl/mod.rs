//! The hybrid mode in a web page: the WebGL2 renderer of `vello_gpu` over
//! the WebGL2 context of a canvas.
//!
//! Built with the feature `hybrid-webgl` of the crate, without `wgpu`:
//! `vello_gpu` draws through the bindings of `web-sys`, which the browser
//! platform of the port links on `wasm32-unknown-emscripten`
//! (`docs/porting/vello-backend.md`, section 12, for why this renderer and
//! not `wgpu` over WebGL).
//!
//! What corresponds to what in the Skia backend, which draws to the same
//! canvas with Ganesh over the OpenGL contracts (`gpu/open_gl` there):
//!
//! | Skia | here |
//! |---|---|
//! | `GlSkiaGpu` over an `IGlContext` | [`VelloWebGlGpu`] over an `IGlContext` that also hands out its canvas ([`IWebGlCanvasFeature`]) |
//! | `GlRenderTarget` over an `IGlPlatformSurfaceRenderTarget` | [`VelloWebGlRenderTarget`] over the same |
//! | a session whose surface wraps the framebuffer of the canvas | a scene ([`VelloWebGlSceneSink`](crate::scene::VelloWebGlSceneSink)) rendered into the drawing buffer of the canvas when the drawing context is disposed |
//!
//! Everything here belongs to the thread that draws to the canvas: the
//! thread of the page, or the render worker the canvas was transferred to.
//! Nothing is `Send`.
//!
//! Step 3 of the GPU route (docs/porting/gpu-rendering.md, #623): a scene paints with textures
//! of the context ([`VelloWebGlTexture`], `frame_textures.rs`), and a layer with an effect is
//! drawn on the context: its content rendered and copied into a texture of the pool, passed
//! through a program of `layer_programs.rs` into another, which the scene the layer was pushed
//! in paints with. The shader effects run their GLSL ES 3.0, translated at build time
//! (`shader_programs.rs`).

mod external_objects;
mod frame_textures;
mod layer_programs;
#[cfg(feature = "media3d")]
mod scene3d;
mod shader_programs;
pub(crate) mod shadow_programs;

pub use external_objects::{VelloWebGlExternalObjectsFeature, VelloWebGlFrameBitmap};
pub use frame_textures::VelloWebGlTexture;
use frame_textures::TexturePool;
pub(crate) use layer_programs::{LayerProgram, PassInput};
use layer_programs::LayerPrograms;
use shader_programs::ShaderPrograms;

use crate::drawing_context_impl::{CreateInfo, DrawingContextImpl, VelloBackdrop};
use crate::helpers::pixel_format_helper::scene_size;
use crate::image_memory::{
    AtlasAlloc, ShelfAtlas, VtS3FifoPolicy, INACTIVE_MAIN_MAX_BYTES, INACTIVE_SMALL_MAX_BYTES,
};
use crate::scene::image_textures::{collect_retired_blob_ids, rgba_bytes, RetiredBlobs};
use crate::scene::{VelloScenePixelRect, VelloWebGlSceneSink};
use crate::vello_options::VelloRenderingMode;
use crate::vello_platform::VelloPlatform;
use ferroui_rendering_contracts::logging::{LogArea, LogEventLevel, Logger};
use ferroui_rendering_contracts::media::effects::ImmutableCustomEffect;
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::{
    IDrawingContextImpl, IOptionalFeatureProvider, IPlatformGraphicsContext, IRenderTarget, MemoryTrimLevel,
    PlatformRenderTargetState, RenderTargetDrawingContextProperties, RenderTargetProperties, RenderTargetSceneInfo,
};
use ferroui_opengl::gl_consts::{GL_COLOR_ATTACHMENT0, GL_READ_FRAMEBUFFER, GL_TEXTURE_2D};
use ferroui_opengl::surfaces::{try_get_gl_surface, IGlPlatformSurfaceRenderTarget};
use ferroui_opengl::IGlContext;
use peniko::color::AlphaColor;
use peniko::ImageData;
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use vello_gpu::{RenderSettings, RenderSize, Resources, Scene, TextureId, WebGlRenderer, WebGlTextureBindings};
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, WebGl2RenderingContext, WebGlTexture};

pub use ferroui_opengl::features::IWebGlCanvasFeature;

/// Placement returned when a WebGL2 image is uploaded/pinned into a scene.
#[derive(Clone, Copy)]
pub(crate) struct WebGlImagePlacement {
    pub texture_id: u64,
    pub x0: u16,
    pub y0: u16,
}

enum WebGlImageStorage {
    Atlas(AtlasAlloc),
    Dedicated(WebGlTexture),
}

struct WebGlImageEntry {
    storage: WebGlImageStorage,
    bytes: u64,
    pin_count: usize,
    retired: bool,
}

/// What the renderer keeps on the context between frames.
struct WebGlState {
    renderer: WebGlRenderer,
    /// The caches of the renderer: the glyphs and the image atlas.
    resources: Resources,
    /// Whether each `(font_id, font_index)` has bitmap strikes, cached so
    /// `draw_glyph_run` does not re-parse the OpenType table per run.
    bitmap_strikes: HashMap<(u64, u32), bool>,
    /// Shelf-atlas pages and dedicated image textures bounded by VT-S3-FIFO.
    images: HashMap<u64, WebGlImageEntry>,
    atlas: ShelfAtlas,
    atlas_pages: HashMap<u64, WebGlTexture>,
    policy: VtS3FifoPolicy,
    evict_scratch: Vec<u64>,
    retired_seen: u64,
    render_count: u64,
    /// The textures scenes paint with that were written on the context.
    textures: TexturePool,
    /// Recycled offscreen layer/effect scenes so effect passes do not allocate
    /// and drop a fresh `vello_gpu::Scene` on every frame.
    recycled_effect_sinks: Vec<Box<dyn crate::scene::IVelloSceneSink>>,
    /// The programs of the layers with an effect, compiled when first needed.
    programs: LayerPrograms,
    /// The programs of the shader effects, compiled when first needed.
    shaders: ShaderPrograms,
    /// The blurred box shadows of the last frames.
    shadows: shadow_programs::ShadowCache,
    /// The GL executor of 3D scenes and its kept outputs, made when a scene is first drawn.
    #[cfg(feature = "media3d")]
    scenes: scene3d::WebGlScenes,
}

impl WebGlState {
    fn destroy_entry(&mut self, gl: &WebGl2RenderingContext, id: u64, entry: WebGlImageEntry) {
        self.policy.remove(id);
        match entry.storage {
            WebGlImageStorage::Dedicated(tex) => gl.delete_texture(Some(&tex)),
            WebGlImageStorage::Atlas(alloc) => {
                if let Some(empty_page_id) = self.atlas.free(alloc) {
                    if let Some(page_tex) = self.atlas_pages.remove(&empty_page_id) {
                        gl.delete_texture(Some(&page_tex));
                    }
                }
            }
        }
    }

    fn release_retired_unpinned(&mut self, gl: &WebGl2RenderingContext) {
        match collect_retired_blob_ids(&mut self.retired_seen) {
            RetiredBlobs::None => {}
            RetiredBlobs::Ids(ids) => {
                for id in ids {
                    let action = self.images.get_mut(&id).map(|e| {
                        if e.pin_count == 0 {
                            true
                        } else {
                            e.retired = true;
                            false
                        }
                    });
                    if action == Some(true) {
                        if let Some(entry) = self.images.remove(&id) {
                            self.destroy_entry(gl, id, entry);
                        }
                    }
                }
            }
            RetiredBlobs::Overflow => {
                let mut removable = Vec::new();
                for (&id, entry) in self.images.iter_mut() {
                    if entry.pin_count == 0 {
                        removable.push(id);
                    } else {
                        entry.retired = true;
                    }
                }
                for id in removable {
                    if let Some(entry) = self.images.remove(&id) {
                        self.destroy_entry(gl, id, entry);
                    }
                }
            }
        }
    }

    fn evict_all_unpinned(&mut self, gl: &WebGl2RenderingContext) {
        let removable: Vec<u64> = self
            .images
            .iter()
            .filter_map(|(&id, e)| (e.pin_count == 0).then_some(id))
            .collect();
        for id in removable {
            if let Some(entry) = self.images.remove(&id) {
                self.destroy_entry(gl, id, entry);
            }
        }
    }

    fn evict_policy(&mut self, gl: &WebGl2RenderingContext, render_count: u64) {
        self.evict_scratch.clear();
        let images_ref = &self.images;
        self.policy.end_render_and_collect_evictions(
            render_count,
            |id| images_ref.get(&id).is_some_and(|e| e.pin_count > 0),
            &mut self.evict_scratch,
        );
        let victims = std::mem::take(&mut self.evict_scratch);
        for id in victims {
            let can_remove = self.images.get(&id).is_some_and(|e| e.pin_count == 0);
            if can_remove {
                if let Some(entry) = self.images.remove(&id) {
                    self.destroy_entry(gl, id, entry);
                }
            }
        }
        self.evict_scratch = Vec::new();
    }
}

/// The WebGL2 context of a canvas as the Vello backend draws with it: what
/// `GlSkiaGpu` is to the Skia backend.
pub struct VelloWebGlGpu {
    graphics_context: Rc<dyn IPlatformGraphicsContext>,
    gl_context: Rc<dyn IGlContext>,
    gl: WebGl2RenderingContext,
    max_texture_size: u32,
    /// `None` once the GPU is disposed: the context draws nothing more.
    state: RefCell<Option<WebGlState>>,
    /// Names this GPU among those of the process: the frame bitmaps of its pool say which.
    identity: u64,
    /// The feature that imports the frames of producers, made when first asked for.
    external_objects: RefCell<Option<Rc<VelloWebGlExternalObjectsFeature>>>,
    /// The framebuffer of the OpenGL contracts a frame is read through; 0 until the first frame.
    frame_read_framebuffer: Cell<i32>,
}

/// The identity of the next GPU.
static NEXT_GPU: AtomicU64 = AtomicU64::new(1);

impl VelloWebGlGpu {
    /// The GPU of a graphics context that is the WebGL2 context of a
    /// canvas; `None` for a context that is not one (it has no
    /// [`IWebGlCanvasFeature`] or no `IGlContext`).
    ///
    /// Compiles and links the shaders of the renderer before it returns.
    ///
    /// # Errors
    /// The reason the renderer gave for not taking the context: the canvas
    /// has no WebGL2 context, the context was created with anti-aliasing
    /// or with a depth buffer of less than 24 bits, a shader did not
    /// compile.
    pub fn try_new(graphics_context: &Rc<dyn IPlatformGraphicsContext>) -> Option<Result<Rc<Self>, String>> {
        let features: &dyn IOptionalFeatureProvider = &**graphics_context;
        let canvas = features.try_get::<dyn IWebGlCanvasFeature>()?.canvas();
        let gl_context = features.try_get::<dyn IGlContext>()?;

        // The renderer asks the canvas for its WebGL2 context, and a canvas
        // that has one returns it whatever the options of the call are: the
        // context the platform created, with the attributes it created it
        // with. `getContext` is a member of both kinds of canvas with the
        // same arguments, and the binding calls it by name.
        let canvas: &HtmlCanvasElement = canvas.unchecked_ref();
        let (renderer, resources) = match WebGlRenderer::new_with(canvas, RenderSettings::default(), true) {
            Ok(created) => created,
            Err(error) => return Some(Err(error.to_string())),
        };

        let gl = renderer.gl_context().clone();
        let max_texture_size = gl
            .get_parameter(WebGl2RenderingContext::MAX_TEXTURE_SIZE)
            .ok()
            .and_then(|size| size.as_f64())
            .map_or(0, |size| size as u32);

        Some(Ok(Rc::new(Self {
            graphics_context: graphics_context.clone(),
            gl_context,
            gl,
            max_texture_size,
            state: RefCell::new(Some(WebGlState {
                renderer,
                resources,
                bitmap_strikes: HashMap::new(),
                images: HashMap::new(),
                atlas: ShelfAtlas::new(),
                atlas_pages: HashMap::new(),
                policy: VtS3FifoPolicy::new(INACTIVE_SMALL_MAX_BYTES, INACTIVE_MAIN_MAX_BYTES),
                evict_scratch: Vec::new(),
                retired_seen: 0,
                render_count: 0,
                textures: TexturePool::default(),
                recycled_effect_sinks: Vec::new(),
                programs: LayerPrograms::default(),
                shaders: ShaderPrograms::default(),
                shadows: shadow_programs::ShadowCache::default(),
                #[cfg(feature = "media3d")]
                scenes: scene3d::WebGlScenes::default(),
            })),
            identity: NEXT_GPU.fetch_add(1, Ordering::Relaxed),
            external_objects: RefCell::new(None),
            frame_read_framebuffer: Cell::new(0),
        })))
    }

    /// Returns whether `blob_id` is already cached in WebGL2 VRAM.
    pub(crate) fn has_cached_image(&self, blob_id: u64) -> bool {
        self.state
            .borrow()
            .as_ref()
            .is_some_and(|s| s.images.contains_key(&blob_id))
    }

    /// Uploads (into `ShelfAtlas` for `<= 512` tiles or zero-copy padded dedicated texture for
    /// `> 512`) and pins `image` on this WebGL2 context, returning its texture placement.
    pub(crate) fn ensure_image_uploaded_and_pin(&self, image: &ImageData) -> Option<WebGlImagePlacement> {
        if self.is_context_lost() {
            return None;
        }
        let mut state_guard = self.state.borrow_mut();
        let state = state_guard.as_mut()?;
        let gl = &self.gl;
        state.release_retired_unpinned(gl);

        let id = image.data.id();
        if let Some(entry) = state.images.get_mut(&id) {
            entry.pin_count += 1;
            return Some(match &entry.storage {
                WebGlImageStorage::Atlas(alloc) => WebGlImagePlacement {
                    texture_id: alloc.page_texture_id(),
                    x0: alloc.x as u16,
                    y0: alloc.y as u16,
                },
                WebGlImageStorage::Dedicated(_) => WebGlImagePlacement { texture_id: id, x0: 0, y0: 0 },
            });
        }

        let (w, h) = (image.width, image.height);
        let src = premultiplied_rgba(image);
        let entry = if ShelfAtlas::can_pack(w, h, self.max_texture_size) {
            if let Some((alloc, new_page_dim)) = state.atlas.allocate(w, h, self.max_texture_size) {
                if let Some(dim) = new_page_dim {
                    match self.create_atlas_page_texture(dim) {
                        Ok(tex) => {
                            state.atlas_pages.insert(alloc.page_id, tex);
                        }
                        Err(_) => {
                            let _ = state.atlas.free(alloc);
                            let tex = self.create_image_texture(image).ok()?;
                            let pad_w = if w > 0 && w < u32::from(u16::MAX) && w < self.max_texture_size { w + 1 } else { w };
                            let pad_h = if h > 0 && h < u32::from(u16::MAX) && h < self.max_texture_size { h + 1 } else { h };
                            let bytes = rgba_bytes(pad_w, pad_h);
                            let entry = WebGlImageEntry {
                                storage: WebGlImageStorage::Dedicated(tex),
                                bytes,
                                pin_count: 1,
                                retired: false,
                            };
                            state.images.insert(id, entry);
                            let next_render = state.render_count.saturating_add(1);
                            state.policy.touch_active(id, bytes, next_render);
                            return Some(WebGlImagePlacement { texture_id: id, x0: 0, y0: 0 });
                        }
                    }
                }
                if let Some(page_tex) = state.atlas_pages.get(&alloc.page_id) {
                    let _ = self.write_atlas_tile_with_halo(page_tex, alloc.x, alloc.y, w, h, &src);
                }
                WebGlImageEntry {
                    storage: WebGlImageStorage::Atlas(alloc),
                    bytes: rgba_bytes(w + 2, h + 2),
                    pin_count: 1,
                    retired: false,
                }
            } else {
                let tex = self.create_image_texture(image).ok()?;
                let pad_w = if w > 0 && w < u32::from(u16::MAX) && w < self.max_texture_size { w + 1 } else { w };
                let pad_h = if h > 0 && h < u32::from(u16::MAX) && h < self.max_texture_size { h + 1 } else { h };
                WebGlImageEntry {
                    storage: WebGlImageStorage::Dedicated(tex),
                    bytes: rgba_bytes(pad_w, pad_h),
                    pin_count: 1,
                    retired: false,
                }
            }
        } else {
            let tex = self.create_image_texture(image).ok()?;
            let pad_w = if w > 0 && w < u32::from(u16::MAX) && w < self.max_texture_size { w + 1 } else { w };
            let pad_h = if h > 0 && h < u32::from(u16::MAX) && h < self.max_texture_size { h + 1 } else { h };
            WebGlImageEntry {
                storage: WebGlImageStorage::Dedicated(tex),
                bytes: rgba_bytes(pad_w, pad_h),
                pin_count: 1,
                retired: false,
            }
        };

        let placement = match &entry.storage {
            WebGlImageStorage::Atlas(alloc) => WebGlImagePlacement {
                texture_id: alloc.page_texture_id(),
                x0: alloc.x as u16,
                y0: alloc.y as u16,
            },
            WebGlImageStorage::Dedicated(_) => WebGlImagePlacement { texture_id: id, x0: 0, y0: 0 },
        };
        let bytes = entry.bytes;
        state.images.insert(id, entry);
        let next_render = state.render_count.saturating_add(1);
        state.policy.touch_active(id, bytes, next_render);
        Some(placement)
    }

    pub(crate) fn unpin_images(&self, ids: impl IntoIterator<Item = u64>) {
        let mut state_guard = self.state.borrow_mut();
        let Some(state) = state_guard.as_mut() else {
            return;
        };
        let gl = &self.gl;
        for id in ids {
            let destroy = state.images.get_mut(&id).is_some_and(|entry| {
                entry.pin_count = entry.pin_count.saturating_sub(1);
                entry.pin_count == 0 && entry.retired
            });
            if destroy {
                if let Some(entry) = state.images.remove(&id) {
                    state.destroy_entry(gl, id, entry);
                }
            }
        }
        state.release_retired_unpinned(gl);
    }

    /// The graphics context of the platform this GPU draws with.
    pub fn platform_graphics_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        self.graphics_context.clone()
    }

    /// Whether the browser took the context away. A lost context draws
    /// nothing; frames are left out while it is lost.
    pub fn is_context_lost(&self) -> bool {
        self.gl.is_context_lost()
    }

    /// The render target of the first of the surfaces that is the canvas of
    /// a WebGL context.
    pub fn try_create_render_target(
        self: &Rc<Self>,
        surfaces: &[Arc<dyn IPlatformRenderSurface>],
        rendering_modes: &[VelloRenderingMode],
    ) -> Option<Rc<dyn IRenderTarget>> {
        self.try_create_render_target_with_opacity_save_layer(surfaces, rendering_modes, None)
    }

    /// Variant of [`Self::try_create_render_target`] that threads an explicit
    /// `use_opacity_save_layer` setting into created render targets.
    pub fn try_create_render_target_with_opacity_save_layer(
        self: &Rc<Self>,
        surfaces: &[Arc<dyn IPlatformRenderSurface>],
        rendering_modes: &[VelloRenderingMode],
        use_opacity_save_layer: Option<bool>,
    ) -> Option<Rc<dyn IRenderTarget>> {
        for surface in surfaces {
            if let Some(gl_surface) = try_get_gl_surface(&**surface) {
                let target = gl_surface.create_gl_render_target(&self.gl_context);
                return Some(Rc::new(VelloWebGlRenderTarget {
                    gpu: self.clone(),
                    target: RefCell::new(Some(target)),
                    rendering_modes: rendering_modes.to_vec(),
                    use_opacity_save_layer: use_opacity_save_layer.unwrap_or(false),
                    recycled_sink: Rc::new(RefCell::new(None)),
                    retained_frame: Rc::new(RefCell::new(None)),
                }));
            }
        }

        None
    }

    /// Whether a render target can be created for one of the surfaces now.
    pub fn is_ready_to_create_render_target(&self, surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> bool {
        for surface in surfaces {
            if try_get_gl_surface(&**surface).is_some() {
                return surface.is_ready();
            }
        }

        false
    }

    /// Trims WebGL2 image caches, layer texture pools, shadow caches, and dropped effect images.
    pub fn trim_memory(&self, level: MemoryTrimLevel) {
        if self.is_context_lost() {
            return;
        }
        external_objects::release_retired();
        let mut state = self.state.borrow_mut();
        let Some(state) = state.as_mut() else {
            return;
        };
        let gl = &self.gl;
        state.release_retired_unpinned(gl);
        state.shaders.release_dropped_images(gl);
        match level {
            MemoryTrimLevel::Idle => {
                state.evict_policy(gl, state.render_count);
                state.textures.trim(gl, 2);
            }
            MemoryTrimLevel::Background | MemoryTrimLevel::Critical => {
                state.evict_all_unpinned(gl);
                state.shadows.clear();
                state.textures.trim_unheld(gl);
            }
        }
    }

    /// Releases what the renderer keeps on the context: its programs and
    /// textures, and the textures of images. The caller has made the
    /// context current, as the compositor does before it releases a backend
    /// context.
    pub fn dispose(&self) {
        let framebuffer = self.frame_read_framebuffer.replace(0);
        if framebuffer != 0 {
            self.gl_context.gl_interface().delete_framebuffer(framebuffer);
        }
        if let Some(mut state) = self.state.borrow_mut().take() {
            for (_, entry) in state.images.drain() {
                if let WebGlImageStorage::Dedicated(tex) = entry.storage {
                    self.gl.delete_texture(Some(&tex));
                }
            }
            for (_, page_tex) in state.atlas_pages.drain() {
                self.gl.delete_texture(Some(&page_tex));
            }
            state.atlas.clear();
            state.policy.clear();
            state.shadows.clear();
            state.textures.dispose(&self.gl);
            state.programs.dispose(&self.gl);
            state.shaders.dispose(&self.gl);
            #[cfg(feature = "media3d")]
            state.scenes.dispose(&self.gl_context);
        }
    }

    /// Runs `with` on the caches of the renderer and its bitmap-strike cache,
    /// where the glyphs of a scene are prepared. Does nothing once the GPU is disposed.
    pub(crate) fn with_glyph_resources(&self, with: impl FnOnce(&mut Resources, &mut HashMap<(u64, u32), bool>)) {
        if let Some(state) = self.state.borrow_mut().as_mut() {
            with(&mut state.resources, &mut state.bitmap_strikes);
        }
    }

    /// Takes a recycled WebGL scene sink matching `(width, height)`, or creates a new one.
    pub(crate) fn take_effect_sink(
        self: &Rc<Self>,
        width: u16,
        height: u16,
    ) -> Box<dyn crate::scene::IVelloSceneSink> {
        if let Some(state) = self.state.borrow_mut().as_mut() {
            if let Some(pos) = state
                .recycled_effect_sinks
                .iter()
                .position(|sink| sink.width() == width && sink.height() == height)
            {
                let mut sink = state.recycled_effect_sinks.swap_remove(pos);
                sink.reset();
                return sink;
            }
        }
        Box::new(VelloWebGlSceneSink::new(self.clone(), width, height))
    }

    /// Returns a WebGL scene sink to the per-context effect pool (up to 4 sinks).
    pub(crate) fn return_effect_sink(&self, mut sink: Box<dyn crate::scene::IVelloSceneSink>) {
        if let Some(state) = self.state.borrow_mut().as_mut() {
            if state.recycled_effect_sinks.len() < 4 {
                sink.reset();
                state.recycled_effect_sinks.push(sink);
            }
        }
    }

    /// Renders a scene into the drawing buffer of the canvas, replacing
    /// what it held. `pinned_images` are the GPU-resident images bound by the scene,
    /// and `textures` the textures of the context it paints with.
    pub(crate) fn render(
        &self,
        scene: &Scene,
        pinned_images: &HashMap<u64, WebGlImagePlacement>,
        textures: &[Rc<VelloWebGlTexture>],
    ) -> Result<(), String> {
        if self.is_context_lost() {
            return Err("the WebGL context of the canvas is lost".to_string());
        }

        external_objects::release_retired();
        let mut state = self.state.borrow_mut();
        let Some(state) = state.as_mut() else {
            return Err("the renderer of the canvas has been released".to_string());
        };
        let gl = &self.gl;
        state.release_retired_unpinned(gl);
        state.shaders.release_dropped_images(gl);
        state.render_count += 1;
        let render_count = state.render_count;

        let mut bindings = WebGlTextureBindings::new();
        for (&id, &placement) in pinned_images {
            if let Some(entry) = state.images.get(&id) {
                let bytes = entry.bytes;
                let tex = match &entry.storage {
                    WebGlImageStorage::Atlas(alloc) => state.atlas_pages.get(&alloc.page_id).cloned(),
                    WebGlImageStorage::Dedicated(tex) => Some(tex.clone()),
                };
                if let Some(tex) = tex {
                    bindings.insert(TextureId(placement.texture_id), tex);
                }
                state.policy.touch_active(id, bytes, render_count);
            }
        }
        for texture in textures {
            bindings.insert(texture.id, texture.texture.clone());
        }

        let result = state.renderer.render(
            scene,
            &mut state.resources,
            &RenderSize { width: scene.width(), height: scene.height() },
            &bindings,
            AlphaColor::TRANSPARENT,
        );

        state.evict_policy(gl, render_count);

        result.map_err(|error| error.to_string())
    }

    /// A texture of the pool for an area of `width` by `height` pixels (its size is a size of the
    /// pool, at least the area).
    pub(crate) fn acquire_texture(&self, width: u32, height: u32) -> Result<Rc<VelloWebGlTexture>, String> {
        let (width, height) = frame_textures::pooled_size(width, height, self.max_texture_size);
        let mut state = self.state.borrow_mut();
        let state = state.as_mut().ok_or("the renderer of the canvas has been released")?;
        state.textures.acquire(&self.gl, width, height)
    }

    /// Renders the scene of the content of a layer, which has the size of the drawing buffer,
    /// into the drawing buffer, and copies the pixels of `area` (`x`, `y`, `width`, `height`, from
    /// the top left of the canvas) into a texture of the pool, its first row the top one of the
    /// area. The drawing buffer holds nothing of the frame: the scene of the frame is rendered
    /// after its layers and clears it.
    pub(crate) fn render_to_texture(
        &self,
        scene: &Scene,
        pinned_images: &HashMap<u64, WebGlImagePlacement>,
        textures: &[Rc<VelloWebGlTexture>],
        area: (u32, u32, u32, u32),
    ) -> Result<Rc<VelloWebGlTexture>, String> {
        self.render(scene, pinned_images, textures)?;
        let (x, y, width, height) = area;
        let copied = self.acquire_texture(width, height)?;
        let gl = &self.gl;
        // The rows of the drawing buffer count from its bottom. The copy keeps them in that order,
        // so the first row of the texture is the bottom one of the area; the passes that read it
        // turn it upright (`layer_programs.rs`).
        let bottom = gl.drawing_buffer_height() - (y + height) as i32;
        gl.bind_framebuffer(WebGl2RenderingContext::READ_FRAMEBUFFER, None);
        gl.active_texture(WebGl2RenderingContext::TEXTURE0);
        gl.bind_texture(WebGl2RenderingContext::TEXTURE_2D, Some(&copied.texture));
        gl.copy_tex_sub_image_2d(
            WebGl2RenderingContext::TEXTURE_2D,
            0,
            0,
            0,
            x as i32,
            bottom,
            width as i32,
            height as i32,
        );
        gl.bind_texture(WebGl2RenderingContext::TEXTURE_2D, None);
        Ok(copied)
    }

    /// Whether a layer that `program` draws can be drawn on the context: the program compiled
    /// (now, the first time).
    pub(crate) fn prepare(&self, program: LayerProgram) -> bool {
        match self.state.borrow_mut().as_mut() {
            Some(state) => state.programs.prepare(&self.gl, program),
            None => false,
        }
    }

    /// The pass of `program` on the context: its `uniforms` (`effect_uniforms.rs`) over the `area`
    /// (width, height) of the content of a layer in `inputs` (textures of the pool, each with
    /// whether its first row is the bottom one of the area, as
    /// [`render_to_texture`](Self::render_to_texture) leaves it), into a texture of the pool,
    /// upright. `None` when the program is not there (it did not compile: the layer is drawn on
    /// the processor) or the inputs do not fit it.
    pub(crate) fn layer_texture(
        &self,
        program: LayerProgram,
        inputs: &[PassInput<'_>],
        area: (u32, u32),
        uniforms: &[f32],
    ) -> Result<Option<Rc<VelloWebGlTexture>>, String> {
        let mut state = self.state.borrow_mut();
        let state = state.as_mut().ok_or("the renderer of the canvas has been released")?;
        let (width, height) = frame_textures::pooled_size(area.0, area.1, self.max_texture_size);
        let target = state.textures.acquire(&self.gl, width, height)?;
        let drawn = state.programs.pass(&self.gl, program, inputs, &target, area, uniforms);
        Ok(drawn.then_some(target))
    }

    /// The texture of a 3D scene drawn at `size` pixels on the context, with the scene at its top
    /// left (`scene3d.rs`). `None` when the context cannot draw it: the CPU reference draws it.
    #[cfg(feature = "media3d")]
    pub(crate) fn scene_texture(
        &self,
        scene: &Arc<ferroui_rendering_contracts::rendering::scene3d::Scene3DSnapshot>,
        size: (u32, u32),
        scale: f64,
        antialiased: bool,
        origin: (i32, i32),
    ) -> Option<(Rc<VelloWebGlTexture>, (u32, u32))> {
        if self.is_context_lost() {
            return None;
        }
        let mut state = self.state.borrow_mut();
        let WebGlState { scenes, textures, .. } = state.as_mut()?;
        let limit = self.max_texture_size;
        let gpu = self.identity;
        scenes.scene_texture(&self.gl, &self.gl_context, textures, limit, gpu, scene, size, scale, antialiased, origin)
    }

    /// The blurred shadow of `key` this context kept.
    pub(crate) fn kept_shadow(
        &self,
        key: &crate::drawing_context_impl::box_shadows::ShadowKey,
    ) -> Option<shadow_programs::WebGlBlurredShape> {
        self.state.borrow_mut().as_mut()?.shadows.get(key)
    }

    /// Keeps a blurred shadow for the next frames.
    pub(crate) fn keep_shadow(
        &self,
        key: crate::drawing_context_impl::box_shadows::ShadowKey,
        shadow: shadow_programs::WebGlBlurredShape,
    ) {
        if let Some(state) = self.state.borrow_mut().as_mut() {
            state.shadows.insert(key, shadow);
        }
    }

    /// What names this GPU: the frame bitmaps of its pool carry it.
    pub(crate) fn identity(&self) -> u64 {
        self.identity
    }

    /// The feature that imports the frames of producers (#575, `external_objects.rs`); `None` for
    /// a context that takes none.
    pub(crate) fn external_objects(self: &Rc<Self>) -> Option<Rc<VelloWebGlExternalObjectsFeature>> {
        let mut feature = self.external_objects.borrow_mut();
        if feature.is_none() {
            let weak = Rc::downgrade(self);
            *feature = VelloWebGlExternalObjectsFeature::new(weak, self.gl_context.clone()).map(Rc::new);
        }
        feature.clone()
    }

    /// The texture `name` of the context (a name of the OpenGL contracts, RGBA8) copied on the GPU
    /// into a texture of the pool, its first row the top one of the frame; `bottom_up` when the
    /// first row of `name` is the bottom one.
    pub(crate) fn copy_frame_texture(
        &self,
        name: u32,
        (width, height): (u32, u32),
        bottom_up: bool,
    ) -> Result<Rc<VelloWebGlTexture>, String> {
        external_objects::release_retired();
        let copy = self.acquire_texture(width, height)?;
        let current = self.gl_context.ensure_current();
        let interface = self.gl_context.gl_interface();
        if self.frame_read_framebuffer.get() == 0 {
            self.frame_read_framebuffer.set(interface.gen_framebuffer());
        }
        let gl = &self.gl;
        gl.disable(WebGl2RenderingContext::SCISSOR_TEST);
        interface.bind_framebuffer(GL_READ_FRAMEBUFFER, self.frame_read_framebuffer.get());
        interface.framebuffer_texture_2d(GL_READ_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, name as i32, 0);
        gl.bind_framebuffer(WebGl2RenderingContext::DRAW_FRAMEBUFFER, Some(&copy.framebuffer));
        let (width, height) = (width as i32, height as i32);
        let (top, bottom) = if bottom_up { (height, 0) } else { (0, height) };
        gl.blit_framebuffer(
            0,
            0,
            width,
            height,
            0,
            top,
            width,
            bottom,
            WebGl2RenderingContext::COLOR_BUFFER_BIT,
            WebGl2RenderingContext::NEAREST,
        );
        interface.framebuffer_texture_2d(GL_READ_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, 0, 0);
        gl.bind_framebuffer(WebGl2RenderingContext::READ_FRAMEBUFFER, None);
        gl.bind_framebuffer(WebGl2RenderingContext::DRAW_FRAMEBUFFER, None);
        current.dispose();
        Ok(copy)
    }

    /// Whether the shader effect `effect` is drawn on the context: it has GLSL stages, its own or
    /// the library's, and its program compiled (now, the first time).
    pub(crate) fn prepare_shader(&self, effect: &ImmutableCustomEffect) -> bool {
        match self.state.borrow_mut().as_mut() {
            Some(state) => state.shaders.prepare(&self.gl, effect),
            None => false,
        }
    }

    /// The content `copied` as [`render_to_texture`](Self::render_to_texture) leaves it, its first
    /// row the bottom one of `area` (width, height), in a texture of the pool with its first row
    /// the top one: what the program of a shader effect reads by texel.
    pub(crate) fn upright_texture(
        &self,
        copied: &Rc<VelloWebGlTexture>,
        (width, height): (u32, u32),
    ) -> Result<Rc<VelloWebGlTexture>, String> {
        let upright = self.acquire_texture(width, height)?;
        let gl = &self.gl;
        gl.disable(WebGl2RenderingContext::SCISSOR_TEST);
        gl.bind_framebuffer(WebGl2RenderingContext::READ_FRAMEBUFFER, Some(&copied.framebuffer));
        gl.bind_framebuffer(WebGl2RenderingContext::DRAW_FRAMEBUFFER, Some(&upright.framebuffer));
        let (width, height) = (width as i32, height as i32);
        gl.blit_framebuffer(
            0,
            0,
            width,
            height,
            0,
            height,
            width,
            0,
            WebGl2RenderingContext::COLOR_BUFFER_BIT,
            WebGl2RenderingContext::NEAREST,
        );
        gl.bind_framebuffer(WebGl2RenderingContext::READ_FRAMEBUFFER, None);
        gl.bind_framebuffer(WebGl2RenderingContext::DRAW_FRAMEBUFFER, None);
        Ok(upright)
    }

    /// Whether the image of the lights of the context holds `lights` rows (#1158).
    pub(crate) fn holds_lights(&self, lights: usize) -> bool {
        lights <= self.max_texture_size as usize
    }

    /// Writes the lights the many-lights programs read next (#1158).
    pub(crate) fn write_light_rows(&self, rows: &[f32]) -> bool {
        match self.state.borrow_mut().as_mut() {
            Some(state) => state.programs.write_light_rows(&self.gl, rows, self.max_texture_size),
            None => false,
        }
    }

    /// The pass of the shader effect `effect` over `content` (upright, holding `area` pixels whose
    /// top left is `origin` of the area of the effect, of `size` pixels at `scale`) into a texture
    /// of the pool. `None` when its program is not there or its uniforms do not match it.
    pub(crate) fn shader_effect_texture(
        &self,
        effect: &ImmutableCustomEffect,
        content: &Rc<VelloWebGlTexture>,
        area: (u32, u32),
        origin: [f32; 2],
        size: [f32; 2],
        scale: f32,
    ) -> Result<Option<Rc<VelloWebGlTexture>>, String> {
        let mut state = self.state.borrow_mut();
        let state = state.as_mut().ok_or("the renderer of the canvas has been released")?;
        let (width, height) = frame_textures::pooled_size(area.0, area.1, self.max_texture_size);
        let target = state.textures.acquire(&self.gl, width, height)?;
        let drawn = state.shaders.pass(&self.gl, effect, content, &target, area, origin, size, scale);
        Ok(drawn.then_some(target))
    }

    /// Blits the default WebGL2 canvas drawing buffer (`(0, 0)..(width, height)`)
    /// into `target.framebuffer` on the GPU without CPU readback.
    pub(crate) fn blit_canvas_to_texture(&self, target: &VelloWebGlTexture, (width, height): (u16, u16)) {
        let gl = &self.gl;
        gl.disable(WebGl2RenderingContext::SCISSOR_TEST);
        gl.bind_framebuffer(WebGl2RenderingContext::READ_FRAMEBUFFER, None);
        gl.bind_framebuffer(WebGl2RenderingContext::DRAW_FRAMEBUFFER, Some(&target.framebuffer));
        let (w, h) = (i32::from(width), i32::from(height));
        gl.blit_framebuffer(
            0,
            0,
            w,
            h,
            0,
            0,
            w,
            h,
            WebGl2RenderingContext::COLOR_BUFFER_BIT,
            WebGl2RenderingContext::NEAREST,
        );
        gl.bind_framebuffer(WebGl2RenderingContext::DRAW_FRAMEBUFFER, None);
    }

    /// Blits `source.framebuffer` (`(0, 0)..(width, height)`) directly to the
    /// default WebGL2 canvas drawing buffer.
    pub(crate) fn blit_texture_to_canvas(&self, source: &VelloWebGlTexture, (width, height): (u16, u16)) {
        let gl = &self.gl;
        gl.disable(WebGl2RenderingContext::SCISSOR_TEST);
        gl.bind_framebuffer(WebGl2RenderingContext::READ_FRAMEBUFFER, Some(&source.framebuffer));
        gl.bind_framebuffer(WebGl2RenderingContext::DRAW_FRAMEBUFFER, None);
        let (w, h) = (i32::from(width), i32::from(height));
        gl.blit_framebuffer(
            0,
            0,
            w,
            h,
            0,
            0,
            w,
            h,
            WebGl2RenderingContext::COLOR_BUFFER_BIT,
            WebGl2RenderingContext::NEAREST,
        );
        gl.bind_framebuffer(WebGl2RenderingContext::READ_FRAMEBUFFER, None);
    }

    /// Blits each dirty pixel rectangle from the default WebGL2 canvas into
    /// `retained.framebuffer`, then presents the complete `retained` texture
    /// back to the canvas drawing buffer in a single GPU-to-GPU pass.
    pub(crate) fn blit_dirty_rects_and_present(
        &self,
        retained: &VelloWebGlTexture,
        (width, height): (u16, u16),
        cleared: &[VelloScenePixelRect],
    ) {
        let gl = &self.gl;
        gl.disable(WebGl2RenderingContext::SCISSOR_TEST);
        let (w, h) = (i32::from(width), i32::from(height));
        if !cleared.is_empty() {
            gl.bind_framebuffer(WebGl2RenderingContext::READ_FRAMEBUFFER, None);
            gl.bind_framebuffer(WebGl2RenderingContext::DRAW_FRAMEBUFFER, Some(&retained.framebuffer));
            for rect in cleared {
                let x0 = i32::from(rect.x0.min(width));
                let x1 = i32::from(rect.x1.min(width));
                let by0 = h - i32::from(rect.y1.min(height));
                let by1 = h - i32::from(rect.y0.min(height));
                if x1 > x0 && by1 > by0 {
                    gl.blit_framebuffer(
                        x0,
                        by0,
                        x1,
                        by1,
                        x0,
                        by0,
                        x1,
                        by1,
                        WebGl2RenderingContext::COLOR_BUFFER_BIT,
                        WebGl2RenderingContext::NEAREST,
                    );
                }
            }
        }
        gl.bind_framebuffer(WebGl2RenderingContext::READ_FRAMEBUFFER, Some(&retained.framebuffer));
        gl.bind_framebuffer(WebGl2RenderingContext::DRAW_FRAMEBUFFER, None);
        gl.blit_framebuffer(
            0,
            0,
            w,
            h,
            0,
            0,
            w,
            h,
            WebGl2RenderingContext::COLOR_BUFFER_BIT,
            WebGl2RenderingContext::NEAREST,
        );
        gl.bind_framebuffer(WebGl2RenderingContext::READ_FRAMEBUFFER, None);
        gl.bind_framebuffer(WebGl2RenderingContext::DRAW_FRAMEBUFFER, None);
    }

    /// Clears `rects` (top-down canvas coordinates) to transparent inside
    /// `target.framebuffer`.
    pub(crate) fn clear_texture_rects(
        &self,
        target: &VelloWebGlTexture,
        (width, height): (u16, u16),
        rects: &[VelloScenePixelRect],
    ) {
        if rects.is_empty() {
            return;
        }
        let gl = &self.gl;
        gl.bind_framebuffer(WebGl2RenderingContext::DRAW_FRAMEBUFFER, Some(&target.framebuffer));
        gl.enable(WebGl2RenderingContext::SCISSOR_TEST);
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        let h = i32::from(height);
        for rect in rects {
            let x0 = i32::from(rect.x0.min(width));
            let x1 = i32::from(rect.x1.min(width));
            let by0 = h - i32::from(rect.y1.min(height));
            let by1 = h - i32::from(rect.y0.min(height));
            if x1 > x0 && by1 > by0 {
                gl.scissor(x0, by0, x1 - x0, by1 - by0);
                gl.clear(WebGl2RenderingContext::COLOR_BUFFER_BIT);
            }
        }
        gl.bind_framebuffer(WebGl2RenderingContext::DRAW_FRAMEBUFFER, None);
        gl.disable(WebGl2RenderingContext::SCISSOR_TEST);
    }

    /// Lets go of the textures of the pool that the frames no longer use, beyond a few of each
    /// size.
    pub(crate) fn trim_textures(&self) {
        if let Some(state) = self.state.borrow_mut().as_mut() {
            state.textures.trim(&self.gl, 4);
        }
    }

    /// A texture of the pool with `rgba` (`width` by `height` pixels, row by row from the top, the
    /// first row the first of the texture) at its top left: what a pass reads as an image of its
    /// own. The texture is the pool's again once it is dropped.
    pub(crate) fn pixels_texture(&self, width: u32, height: u32, rgba: &[u8]) -> Result<Rc<VelloWebGlTexture>, String> {
        if width == 0 || height == 0 || width.max(height) > self.max_texture_size {
            return Err(format!("{width}x{height} pixels do not fit a texture of the context"));
        }
        let bytes = width as usize * height as usize * 4;
        let pixels = rgba.get(..bytes).ok_or("the pixels do not fill their size")?;
        let mut state = self.state.borrow_mut();
        let state = state.as_mut().ok_or("the renderer of the canvas has been released")?;
        let (texture_width, texture_height) = frame_textures::pooled_size(width, height, self.max_texture_size);
        let target = state.textures.acquire(&self.gl, texture_width, texture_height)?;
        let gl = &self.gl;
        gl.active_texture(WebGl2RenderingContext::TEXTURE0);
        gl.bind_texture(WebGl2RenderingContext::TEXTURE_2D, Some(&target.texture));
        let uploaded = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
            WebGl2RenderingContext::TEXTURE_2D,
            0,
            0,
            0,
            width as i32,
            height as i32,
            WebGl2RenderingContext::RGBA,
            WebGl2RenderingContext::UNSIGNED_BYTE,
            Some(pixels),
        );
        gl.bind_texture(WebGl2RenderingContext::TEXTURE_2D, None);
        uploaded.map_err(|_| "the context did not take the pixels".to_string())?;
        Ok(target)
    }

    /// Maximum 2D texture dimension supported by this WebGL2 context.
    pub(crate) fn max_texture_size(&self) -> u32 {
        self.max_texture_size
    }

    fn create_atlas_page_texture(&self, dim: u32) -> Result<WebGlTexture, String> {
        let gl = &self.gl;
        let texture = gl.create_texture().ok_or("the context did not create an atlas texture")?;
        gl.active_texture(WebGl2RenderingContext::TEXTURE0);
        gl.bind_texture(WebGl2RenderingContext::TEXTURE_2D, Some(&texture));
        for (name, value) in [
            (WebGl2RenderingContext::TEXTURE_MIN_FILTER, WebGl2RenderingContext::NEAREST),
            (WebGl2RenderingContext::TEXTURE_MAG_FILTER, WebGl2RenderingContext::NEAREST),
            (WebGl2RenderingContext::TEXTURE_WRAP_S, WebGl2RenderingContext::CLAMP_TO_EDGE),
            (WebGl2RenderingContext::TEXTURE_WRAP_T, WebGl2RenderingContext::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameteri(WebGl2RenderingContext::TEXTURE_2D, name, value as i32);
        }
        gl.tex_storage_2d(
            WebGl2RenderingContext::TEXTURE_2D,
            1,
            WebGl2RenderingContext::RGBA8,
            dim as i32,
            dim as i32,
        );
        gl.bind_texture(WebGl2RenderingContext::TEXTURE_2D, None);
        Ok(texture)
    }

    fn write_atlas_tile_with_halo(
        &self,
        page: &WebGlTexture,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        rgba: &[u8],
    ) -> Result<(), String> {
        let row_bytes = (w as usize) * 4;
        if w == 0 || h == 0 || rgba.len() < row_bytes * (h as usize) {
            return Ok(());
        }
        let gl = &self.gl;
        gl.active_texture(WebGl2RenderingContext::TEXTURE0);
        gl.bind_texture(WebGl2RenderingContext::TEXTURE_2D, Some(page));
        gl.pixel_storei(WebGl2RenderingContext::UNPACK_ALIGNMENT, 1);

        // 1. Main interior `w x h` directly from `rgba` (zero full-tile copy).
        let main_res = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
            WebGl2RenderingContext::TEXTURE_2D,
            0,
            x as i32,
            y as i32,
            w as i32,
            h as i32,
            WebGl2RenderingContext::RGBA,
            WebGl2RenderingContext::UNSIGNED_BYTE,
            Some(&rgba[..row_bytes * (h as usize)]),
        );

        // 2. Top & bottom 1px extruded rows `(w+2) x 1`.
        let mut row_strip = Vec::with_capacity((w as usize + 2) * 4);
        let first_row = &rgba[..row_bytes];
        row_strip.extend_from_slice(&first_row[..4]);
        row_strip.extend_from_slice(first_row);
        row_strip.extend_from_slice(&first_row[row_bytes - 4..row_bytes]);
        let _ = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
            WebGl2RenderingContext::TEXTURE_2D,
            0,
            (x - 1) as i32,
            (y - 1) as i32,
            (w + 2) as i32,
            1,
            WebGl2RenderingContext::RGBA,
            WebGl2RenderingContext::UNSIGNED_BYTE,
            Some(&row_strip),
        );

        let last_row = &rgba[(h as usize - 1) * row_bytes..h as usize * row_bytes];
        row_strip.clear();
        row_strip.extend_from_slice(&last_row[..4]);
        row_strip.extend_from_slice(last_row);
        row_strip.extend_from_slice(&last_row[row_bytes - 4..row_bytes]);
        let _ = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
            WebGl2RenderingContext::TEXTURE_2D,
            0,
            (x - 1) as i32,
            (y + h) as i32,
            (w + 2) as i32,
            1,
            WebGl2RenderingContext::RGBA,
            WebGl2RenderingContext::UNSIGNED_BYTE,
            Some(&row_strip),
        );

        // 3. Left & right 1px extruded columns `1 x h`.
        let mut col_strip = Vec::with_capacity((h as usize) * 4);
        for row in 0..h as usize {
            let off = row * row_bytes;
            col_strip.extend_from_slice(&rgba[off..off + 4]);
        }
        let _ = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
            WebGl2RenderingContext::TEXTURE_2D,
            0,
            (x - 1) as i32,
            y as i32,
            1,
            h as i32,
            WebGl2RenderingContext::RGBA,
            WebGl2RenderingContext::UNSIGNED_BYTE,
            Some(&col_strip),
        );

        col_strip.clear();
        for row in 0..h as usize {
            let off = (row + 1) * row_bytes - 4;
            col_strip.extend_from_slice(&rgba[off..off + 4]);
        }
        let _ = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
            WebGl2RenderingContext::TEXTURE_2D,
            0,
            (x + w) as i32,
            y as i32,
            1,
            h as i32,
            WebGl2RenderingContext::RGBA,
            WebGl2RenderingContext::UNSIGNED_BYTE,
            Some(&col_strip),
        );

        gl.bind_texture(WebGl2RenderingContext::TEXTURE_2D, None);
        main_res.map_err(|error| format!("the pixels of an atlas tile were not taken by the context: {error:?}"))
    }

    /// A texture of the context with the pixels of an image, premultiplied,
    /// as the renderer samples a bound texture: by texel, level 0 alone.
    ///
    /// Duplicates the last column and row via `tex_sub_image_2d` (zero full-image WASM linear
    /// memory copy) when within `max_texture_size` and `u16::MAX` so `Extend::Pad`
    /// bilinear/bicubic sampling in `vello_gpu_shaders 0.3` reaches the full far-edge color (#2323).
    fn create_image_texture(&self, image: &ImageData) -> Result<WebGlTexture, String> {
        if image.width == 0 || image.height == 0 || image.width.max(image.height) > self.max_texture_size {
            return Err(format!(
                "an image of {}x{} pixels does not fit a texture of the context (at most {} in a direction)",
                image.width, image.height, self.max_texture_size
            ));
        }

        let gl = &self.gl;
        let texture = gl.create_texture().ok_or("the context did not create a texture")?;
        let src = premultiplied_rgba(image);
        let (w, h) = (image.width, image.height);
        let pad_w = if w < u32::from(u16::MAX) && w < self.max_texture_size { w + 1 } else { w };
        let pad_h = if h < u32::from(u16::MAX) && h < self.max_texture_size { h + 1 } else { h };

        gl.active_texture(WebGl2RenderingContext::TEXTURE0);
        gl.bind_texture(WebGl2RenderingContext::TEXTURE_2D, Some(&texture));
        for (name, value) in [
            (WebGl2RenderingContext::TEXTURE_MIN_FILTER, WebGl2RenderingContext::NEAREST),
            (WebGl2RenderingContext::TEXTURE_MAG_FILTER, WebGl2RenderingContext::NEAREST),
            (WebGl2RenderingContext::TEXTURE_WRAP_S, WebGl2RenderingContext::CLAMP_TO_EDGE),
            (WebGl2RenderingContext::TEXTURE_WRAP_T, WebGl2RenderingContext::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameteri(WebGl2RenderingContext::TEXTURE_2D, name, value as i32);
        }
        gl.tex_storage_2d(
            WebGl2RenderingContext::TEXTURE_2D,
            1,
            WebGl2RenderingContext::RGBA8,
            pad_w as i32,
            pad_h as i32,
        );
        gl.pixel_storei(WebGl2RenderingContext::UNPACK_ALIGNMENT, 1);

        let row_bytes = (w as usize) * 4;
        let uploaded = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
            WebGl2RenderingContext::TEXTURE_2D,
            0,
            0,
            0,
            w as i32,
            h as i32,
            WebGl2RenderingContext::RGBA,
            WebGl2RenderingContext::UNSIGNED_BYTE,
            Some(&src[..row_bytes * (h as usize)]),
        );
        if uploaded.is_ok() {
            if pad_w > w {
                let mut right_col = Vec::with_capacity((h as usize) * 4);
                for row in 0..h as usize {
                    let off = (row + 1) * row_bytes - 4;
                    right_col.extend_from_slice(&src[off..off + 4]);
                }
                let _ = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
                    WebGl2RenderingContext::TEXTURE_2D,
                    0,
                    w as i32,
                    0,
                    1,
                    h as i32,
                    WebGl2RenderingContext::RGBA,
                    WebGl2RenderingContext::UNSIGNED_BYTE,
                    Some(&right_col),
                );
            }
            if pad_h > h {
                let last_row = &src[(h as usize - 1) * row_bytes..h as usize * row_bytes];
                let mut bottom_row = Vec::with_capacity((pad_w as usize) * 4);
                bottom_row.extend_from_slice(last_row);
                if pad_w > w {
                    bottom_row.extend_from_slice(&last_row[row_bytes - 4..row_bytes]);
                }
                let _ = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
                    WebGl2RenderingContext::TEXTURE_2D,
                    0,
                    0,
                    h as i32,
                    pad_w as i32,
                    1,
                    WebGl2RenderingContext::RGBA,
                    WebGl2RenderingContext::UNSIGNED_BYTE,
                    Some(&bottom_row),
                );
            }
        }
        gl.bind_texture(WebGl2RenderingContext::TEXTURE_2D, None);

        match uploaded {
            Ok(()) => Ok(texture),
            Err(error) => {
                gl.delete_texture(Some(&texture));
                Err(format!("the pixels of an image were not taken by the context: {error:?}"))
            }
        }
    }
}

/// The pixels of an image as premultiplied RGBA, the form the renderer
/// samples. (The function of the same name of the sinks over `wgpu`, which
/// are not compiled where this one is.)
fn premultiplied_rgba(image: &ImageData) -> Cow<'_, [u8]> {
    let data = image.data.data();
    let swap = matches!(image.format, peniko::ImageFormat::Bgra8);
    let premultiply = matches!(image.alpha_type, peniko::ImageAlphaType::Alpha);

    if !swap && !premultiply {
        return Cow::Borrowed(data);
    }

    let mut rgba = data.to_vec();
    for pixel in rgba.chunks_exact_mut(4) {
        if swap {
            pixel.swap(0, 2);
        }
        if premultiply {
            let alpha = u32::from(pixel[3]);
            if alpha != 255 {
                for channel in &mut pixel[..3] {
                    *channel = ((u32::from(*channel) * alpha + 127) / 255) as u8;
                }
            }
        }
    }
    Cow::Owned(rgba)
}

/// Computes `source_region` extent for `vello_gpu_shaders 0.3` external textures (#2323).
pub(crate) fn hybrid_pad_extent(
    len: u32,
    max_dim: u32,
    extend: peniko::Extend,
    quality: peniko::ImageQuality,
) -> u16 {
    let can_pad = len > 0 && len < u32::from(u16::MAX) && len < max_dim;
    let padded = if can_pad && extend == peniko::Extend::Pad && quality != peniko::ImageQuality::Low {
        len + 1
    } else {
        len
    };
    padded.min(u32::from(u16::MAX)) as u16
}

/// Logs a scene that the renderer could not draw.
pub(crate) fn log_render_failure(error: &str) {
    if let Some(logger) = Logger::try_get(LogEventLevel::Error, LogArea::VISUAL) {
        logger.log_with_values(
            None,
            "The hybrid mode of the Vello backend could not render a scene to its canvas: {Error}",
            &[&error],
        );
    }
}

/// The render target of the canvas of a WebGL2 context: every frame is a
/// session of the platform, during which a scene is recorded and then
/// rendered into the drawing buffer of the canvas.
pub struct VelloWebGlRenderTarget {
    gpu: Rc<VelloWebGlGpu>,
    target: RefCell<Option<Rc<dyn IGlPlatformSurfaceRenderTarget>>>,
    rendering_modes: Vec<VelloRenderingMode>,
    use_opacity_save_layer: bool,
    recycled_sink: Rc<RefCell<Option<Box<dyn crate::scene::IVelloSceneSink>>>>,
    /// Previous presented frame retained on the GPU so dirty-rect updates only
    /// re-record and rasterize changed tiles instead of the entire scene.
    retained_frame: Rc<RefCell<Option<(Rc<VelloWebGlTexture>, u16, u16)>>>,
}

impl IRenderTarget for VelloWebGlRenderTarget {
    fn properties(&self) -> RenderTargetProperties {
        // The scene is recorded for the canvas itself: the compositor draws
        // the visuals into this target, not into a layer that would then be
        // drawn as one image (a layer of this backend is pixels in memory,
        // drawn by the CPU mode: with it the GPU would draw one textured
        // rectangle a frame). The drawing buffer holds nothing of the frame
        // before, which the properties of each drawing context say, so
        // every frame is drawn whole.
        RenderTargetProperties {
            retains_previous_frame_contents: true,
            is_suitable_for_direct_rendering: true,
            ..Default::default()
        }
    }

    fn create_drawing_context(
        &self,
        scene_info: &RenderTargetSceneInfo,
    ) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
        self.try_create_drawing_context(scene_info).unwrap_or_else(|error| panic!("{error}"))
    }

    fn try_create_drawing_context(
        &self,
        scene_info: &RenderTargetSceneInfo,
    ) -> Result<
        (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties),
        ferroui_rendering_contracts::platform::RenderTargetError,
    > {
        let Some(target) = self.target.borrow().clone() else {
            return Err(ferroui_rendering_contracts::RenderTargetCorruptedError::new_with_message(
                "VelloWebGlRenderTarget has been disposed",
            )
            .into());
        };
        let state = target.state();
        if state.is_corrupted {
            return Err(ferroui_rendering_contracts::RenderTargetCorruptedError::new().into());
        }
        if !state.is_ready {
            return Err(ferroui_rendering_contracts::RenderTargetNotReadyError::new().into());
        }
        // A frame of the counters of the backend (`perf`), as on the other targets: without it the
        // canvas of a page counted no frame, and what a frame counted was never reported (#1139).
        let frame_start = crate::perf::frame_start();

        // The session gives the canvas the size the view has at this
        // moment; the scene is made for that size.
        let session = target.try_begin_draw(scene_info)?;
        let scaling = session.scaling();

        if session.is_y_flipped() {
            session.dispose();
            return Err(ferroui_rendering_contracts::RenderTargetCorruptedError::new_with_message(
                "The Vello backend does not draw to an OpenGL surface whose origin is its bottom-left corner",
            )
            .into());
        }

        let session_size = session.size();
        if session_size.width <= 0 || session_size.height <= 0 {
            session.dispose();
            return Err(ferroui_rendering_contracts::RenderTargetNotReadyError::new().into());
        }

        let (width, height) = scene_size(session_size);
        let has_retained = {
            let mut slot = self.retained_frame.borrow_mut();
            let matches = slot.as_ref().is_some_and(|(_, w, h)| *w == width && *h == height);
            if !matches {
                *slot = None;
            }
            matches
        };
        let sink: Box<dyn crate::scene::IVelloSceneSink> = match self.recycled_sink.borrow_mut().take() {
            Some(mut cached) if cached.width() == width && cached.height() == height => {
                cached.reset();
                cached
            }
            _ => Box::new(VelloWebGlSceneSink::with_retained_frame(
                self.gpu.clone(),
                width,
                height,
                self.retained_frame.clone(),
            )),
        };

        let backdrop = has_retained.then(|| VelloBackdrop {
            composes_over_target: true,
            brush: Box::new(|| None),
        });

        let create_info = CreateInfo {
            sink,
            backdrop,
            on_finished: Box::new(|sink| {
                // A scene that was not drawn leaves the canvas as it is
                // (a lost context, an intermediate texture that could not
                // be had): the frame is left out, and logged.
                if let Err(error) = sink.render_to_canvas() {
                    log_render_failure(&error);
                }
            }),
            scale_drawing_to_dpi: false,
            dpi: VelloPlatform::default_dpi() * scaling,
            rendering_modes: self.rendering_modes.clone(),
        };

        let recycled_slot = self.recycled_sink.clone();
        // Disposing the session ends the frame: the browser presents the
        // drawing buffer when the thread returns to it.
        let context = DrawingContextImpl::new_with_opacity_save_layer(
            create_info,
            vec![Box::new(move || {
                {
                    let _perf = crate::perf::scope(crate::perf::Phase::Present, 0);
                    session.dispose();
                }
                crate::perf::frame_end(frame_start, "canvas", u32::from(width), u32::from(height));
            })],
            self.use_opacity_save_layer,
        )
        .with_sink_recycler(Box::new(move |sink| {
            *recycled_slot.borrow_mut() = Some(sink);
        }));

        Ok((Box::new(context), RenderTargetDrawingContextProperties { previous_frame_is_retained: has_retained }))
    }

    fn platform_render_target_state(&self) -> PlatformRenderTargetState {
        match &*self.target.borrow() {
            Some(target) => target.state(),
            None => PlatformRenderTargetState::DISPOSED,
        }
    }

    fn dispose(&self) {
        self.recycled_sink.borrow_mut().take();
        self.retained_frame.borrow_mut().take();
        if let Some(target) = self.target.borrow_mut().take() {
            target.dispose();
        }
    }
}
