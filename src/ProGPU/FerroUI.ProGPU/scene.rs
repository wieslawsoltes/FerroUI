//! The retained scene: the owned builder over the engine's C ABI and the stream it builds
//! (docs/porting/progpu-backend.md, sections 1 and 2.3).

use crate::font::FontFace;
use progpu_native_sys::progpu::*;
use progpu_native_sys::scene_builder::*;
use std::ffi::c_void;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// No resource (`PROGPU_NATIVE_SCENE_NO_INDEX`).
pub(crate) const NO_INDEX: u32 = PROGPU_NATIVE_SCENE_NO_INDEX as u32;

static NEXT_SCENE_ID: AtomicU64 = AtomicU64::new(1);

/// A scene identifier no other scene of the process has.
pub(crate) fn next_scene_id() -> u64 {
    NEXT_SCENE_ID.fetch_add(1, Ordering::Relaxed)
}

/// The scene identifier and the generation in the header of a built stream.
pub(crate) fn stream_identity(stream: &[u8]) -> (u64, u64) {
    let word = |offset: usize| stream.get(offset..offset + 8).map_or(0, |bytes| u64::from_le_bytes(bytes.try_into().unwrap()));
    (word(24), word(32))
}


/// A builder call the builder refused (its `scene_build_error`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneBuildError {
    /// The name of the call.
    pub call: &'static str,
    /// The builder's error code.
    pub code: u32,
}

impl fmt::Display for SceneBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the scene builder refused {} (error {})", self.call, self.code)
    }
}

impl std::error::Error for SceneBuildError {}

/// The retained scene builder of the engine, owned. Every scene has an identifier of its own;
/// its generation advances when its content changes.
pub struct SceneBuilder {
    raw: *mut progpu_native_scene_builder,
    scene_id: u64,
    generation: u64,
    stream: Vec<u8>,
    /// The commands recorded in the generation.
    commands: u32,
    /// Whether the generation holds what the engine does not draw in a group (`groups.rs`): a
    /// clear of the target, or a clip mask of a geometry or of an axis-aligned rectangle.
    outside_groups: bool,
    /// The faces the glyph keys of the generation name: held so that the outlines of a face
    /// stay with the engines for as long as a scene that draws them can be rendered.
    faces: Vec<Arc<FontFace>>,
}

impl SceneBuilder {
    /// A builder of a new scene, at its first generation.
    pub fn new() -> Self {
        let scene_id = next_scene_id();
        // SAFETY: creates an owned builder; released in `drop`.
        let raw = unsafe { progpu_native_scene_builder_create(scene_id, 1) };
        assert!(!raw.is_null(), "the scene builder could not be allocated");
        Self { raw, scene_id, generation: 1, stream: Vec::new(), commands: 0, outside_groups: false, faces: Vec::new() }
    }

    /// The identifier of the scene.
    pub fn scene_id(&self) -> u64 {
        self.scene_id
    }

    /// The generation of the content being recorded.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    fn check(&mut self, call: &'static str, ok: i32) -> Result<(), SceneBuildError> {
        if ok != 0 {
            match call {
                "clear_target" | "add_vector_clip_mask" | "add_axis_aligned_clip_mask" => {
                    self.outside_groups = true;
                    self.commands += u32::from(call == "clear_target");
                }
                "save" | "restore" | "push_layer" | "pop_layer" | "draw_analytic" | "draw_paths" | "draw_strokes" | "draw_image"
                | "draw_glyph_run" => self.commands += 1,
                _ => {}
            }
            Ok(())
        } else {
            // SAFETY: the builder is alive.
            Err(SceneBuildError { call, code: unsafe { progpu_native_scene_builder_last_error(self.raw) } })
        }
    }

    /// Starts recording the next generation of the scene: everything recorded before is dropped.
    pub fn begin_generation(&mut self) -> Result<(), SceneBuildError> {
        self.generation += 1;
        self.faces.clear();
        self.commands = 0;
        self.outside_groups = false;
        // SAFETY: the builder is alive.
        let ok = unsafe { progpu_native_scene_builder_reset(self.raw, self.scene_id, self.generation) };
        self.check("reset", ok)
    }

    /// Replaces the target with `color` (through the current clip).
    pub fn clear_target(&mut self, color: progpu_native_color) -> Result<(), SceneBuildError> {
        // SAFETY: the builder is alive.
        let ok = unsafe { progpu_native_scene_builder_clear_target(self.raw, color) };
        self.check("clear_target", ok)
    }

    /// Adds a solid brush; returns its index.
    pub fn add_solid_brush(&mut self, color: progpu_native_color, opacity: f32) -> Result<u32, SceneBuildError> {
        let mut index = 0;
        // SAFETY: the builder is alive; `index` is written by the call.
        let ok = unsafe { progpu_native_scene_builder_add_solid_brush(self.raw, color, opacity, &mut index) };
        self.check("add_solid_brush", ok).map(|()| index)
    }

    /// Adds a brush with its gradient stops; returns its index.
    pub fn add_brush(
        &mut self,
        brush: &progpu_native_scene_brush,
        stops: &[progpu_native_scene_gradient_stop],
    ) -> Result<u32, SceneBuildError> {
        let mut index = 0;
        // SAFETY: the spans are borrowed for the call.
        let ok = unsafe { progpu_native_scene_builder_add_brush(self.raw, brush, stops.as_ptr(), stops.len(), &mut index) };
        self.check("add_brush", ok).map(|()| index)
    }

    /// Adds a state (transform, opacity, clip); returns its resource index.
    pub fn add_state(&mut self, state: &progpu_native_scene_state) -> Result<u32, SceneBuildError> {
        let mut index = 0;
        // SAFETY: the builder is alive; `index` is written by the call.
        let ok = unsafe { progpu_native_scene_builder_add_state(self.raw, state, &mut index) };
        self.check("add_state", ok).map(|()| index)
    }

    /// Opens a scope with the state of `state_index`.
    pub fn save(&mut self, state_index: u32) -> Result<(), SceneBuildError> {
        // SAFETY: the builder is alive.
        let ok = unsafe { progpu_native_scene_builder_save(self.raw, state_index) };
        self.check("save", ok)
    }

    /// Closes the scope opened last.
    pub fn restore(&mut self) -> Result<(), SceneBuildError> {
        // SAFETY: the builder is alive.
        let ok = unsafe { progpu_native_scene_builder_restore(self.raw) };
        self.check("restore", ok)
    }

    /// Opens a layer.
    pub fn push_layer(&mut self, layer: &progpu_native_scene_layer) -> Result<(), SceneBuildError> {
        // SAFETY: the builder is alive.
        let ok = unsafe { progpu_native_scene_builder_push_layer(self.raw, layer) };
        self.check("push_layer", ok)
    }

    /// Closes the layer opened last.
    pub fn pop_layer(&mut self) -> Result<(), SceneBuildError> {
        // SAFETY: the builder is alive.
        let ok = unsafe { progpu_native_scene_builder_pop_layer(self.raw) };
        self.check("pop_layer", ok)
    }

    /// Adds an axis-aligned clip mask; returns its resource index.
    pub fn add_axis_aligned_clip_mask(&mut self, bounds: progpu_native_image_rect) -> Result<u32, SceneBuildError> {
        let mut index = 0;
        // SAFETY: the builder is alive; `index` is written by the call.
        let ok = unsafe { progpu_native_scene_builder_add_axis_aligned_clip_mask(self.raw, bounds, &mut index) };
        self.check("add_axis_aligned_clip_mask", ok).map(|()| index)
    }

    /// Adds a rounded-rectangle mask; returns its resource index.
    pub fn add_rounded_rectangle_mask(&mut self, mask: &progpu_native_scene_layer_mask) -> Result<u32, SceneBuildError> {
        let mut index = 0;
        // SAFETY: the builder is alive; `index` is written by the call.
        let ok = unsafe { progpu_native_scene_builder_add_rounded_rectangle_mask(self.raw, mask, &mut index) };
        self.check("add_rounded_rectangle_mask", ok).map(|()| index)
    }

    /// Adds the mask of two to four rounded-rectangle masks that all apply (clips nested in each
    /// other); returns its resource index. Like its masks, the chain has no texture.
    pub fn add_analytic_mask_chain(&mut self, masks: &[progpu_native_scene_layer_mask]) -> Result<u32, SceneBuildError> {
        let mut index = 0;
        // SAFETY: the builder is alive; the span is borrowed for the call; `index` is written by it.
        let ok = unsafe { progpu_native_scene_builder_add_analytic_mask_chain(self.raw, masks.as_ptr(), masks.len(), &mut index) };
        self.check("add_analytic_mask_chain", ok).map(|()| index)
    }

    /// Adds a vector clip mask of paths; returns its resource index.
    pub fn add_vector_clip_mask(
        &mut self,
        paths: &[progpu_native_scene_clip_path],
        segments: &[progpu_native_path_segment],
        opacity: f32,
    ) -> Result<u32, SceneBuildError> {
        let mut index = 0;
        // SAFETY: the spans are borrowed for the call.
        let ok = unsafe {
            progpu_native_scene_builder_add_vector_clip_mask(
                self.raw,
                paths.as_ptr(),
                paths.len(),
                segments.as_ptr(),
                segments.len(),
                opacity,
                &mut index,
            )
        };
        self.check("add_vector_clip_mask", ok).map(|()| index)
    }

    /// Adds the opacity mask of a brush (#442): the alpha of `mask.brush` over `mask.bounds`
    /// (local coordinates, mapped to the target by `mask.transform`), rasterized on the GPU;
    /// `stops` are the gradient stops of the brush. Returns its resource index.
    pub fn add_brush_mask(
        &mut self,
        mask: &progpu_native_scene_layer_brush_mask,
        stops: &[progpu_native_scene_gradient_stop],
    ) -> Result<u32, SceneBuildError> {
        let mut index = 0;
        // SAFETY: the record and the span are borrowed for the call; `index` is written by it.
        let ok = unsafe { progpu_native_scene_builder_add_brush_mask(self.raw, mask, stops.as_ptr(), stops.len(), &mut index) };
        self.check("add_brush_mask", ok).map(|()| index)
    }

    /// Adds a chain of group effects (blurs, drop shadows) a layer applies to its content before
    /// it is composed; `revision` (not 0) names the parameters. Returns its resource index.
    pub fn add_effect_chain(&mut self, effects: &[progpu_native_group_effect], revision: u32) -> Result<u32, SceneBuildError> {
        let mut index = 0;
        // SAFETY: the span is borrowed for the call; `index` is written by it.
        let ok = unsafe { progpu_native_scene_builder_add_effect_chain(self.raw, effects.as_ptr(), effects.len(), revision, &mut index) };
        self.check("add_effect_chain", ok).map(|()| index)
    }

    /// Draws analytic primitives (rectangles, rounded rectangles, ellipses, their strokes).
    pub fn draw_analytic(
        &mut self,
        primitives: &[progpu_native_analytic_primitive],
        brush_indices: &[u32],
        bounds: progpu_native_image_rect,
        state_index: u32,
    ) -> Result<(), SceneBuildError> {
        // SAFETY: the spans are borrowed for the call.
        let ok = unsafe {
            progpu_native_scene_builder_draw_analytic(
                self.raw,
                primitives.as_ptr(),
                primitives.len(),
                brush_indices.as_ptr(),
                brush_indices.len(),
                bounds,
                state_index,
            )
        };
        self.check("draw_analytic", ok)
    }

    /// Fills paths.
    pub fn draw_paths(
        &mut self,
        paths: &[progpu_native_scene_path_fill],
        segments: &[progpu_native_path_segment],
        brush_indices: &[u32],
        bounds: progpu_native_image_rect,
        state_index: u32,
    ) -> Result<(), SceneBuildError> {
        // SAFETY: the spans are borrowed for the call.
        let ok = unsafe {
            progpu_native_scene_builder_draw_paths(
                self.raw,
                paths.as_ptr(),
                paths.len(),
                segments.as_ptr(),
                segments.len(),
                brush_indices.as_ptr(),
                brush_indices.len(),
                bounds,
                state_index,
            )
        };
        self.check("draw_paths", ok)
    }

    /// Strokes figures.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_strokes(
        &mut self,
        strokes: &[progpu_native_scene_stroke],
        points: &[progpu_native_point],
        doubles: &[f64],
        brush_indices: &[u32],
        bounds: progpu_native_image_rect,
        state_index: u32,
    ) -> Result<(), SceneBuildError> {
        // SAFETY: the spans are borrowed for the call.
        let ok = unsafe {
            progpu_native_scene_builder_draw_strokes(
                self.raw,
                strokes.as_ptr(),
                strokes.len(),
                points.as_ptr(),
                points.len(),
                doubles.as_ptr(),
                doubles.len(),
                brush_indices.as_ptr(),
                brush_indices.len(),
                bounds,
                state_index,
            )
        };
        self.check("draw_strokes", ok)
    }

    /// Adds an image of pixels (four bytes per pixel, `RGBA` or `BGRA` with `bgra`), copied into
    /// the scene.
    pub fn add_pixel_image(&mut self, width: u32, height: u32, row_bytes: u32, pixels: &[u8], bgra: bool) -> Result<u32, SceneBuildError> {
        let mut index = NO_INDEX;
        // SAFETY: the pixels are borrowed for the call.
        let ok = unsafe {
            if bgra {
                progpu_native_scene_builder_add_bgra8_image(self.raw, width, height, row_bytes, pixels.as_ptr() as *const c_void, pixels.len(), &mut index)
            } else {
                progpu_native_scene_builder_add_rgba8_image(self.raw, width, height, row_bytes, pixels.as_ptr() as *const c_void, pixels.len(), &mut index)
            }
        };
        self.check("add_image", ok)?;
        Ok(index)
    }

    /// Adds an image the engine samples from a same-device texture view bound outside the stream
    /// (`ProGpuEngine::bind_external_images`). Returns the index of the image and the identity
    /// of its resource, an identifier and a generation: the view is bound under that pair.
    ///
    /// The identity is the one the builder gives every resource, the position of the resource
    /// in the scene and the generation of the scene. The engine holds a scene to both: the
    /// identifiers of a scene ascend with its resources, and the generation of an identifier
    /// never goes back from one generation of the scene to the next.
    pub fn add_external_image(&mut self, width: u32, height: u32) -> Result<(u32, u64, u64), SceneBuildError> {
        let mut index = NO_INDEX;
        // SAFETY: the builder is alive.
        let ok = unsafe { progpu_native_scene_builder_add_external_image(self.raw, width, height, &mut index) };
        self.check("add_external_image", ok)?;
        Ok((index, u64::from(index) + 1, self.generation))
    }

    /// Draws an image resource.
    pub fn draw_image(
        &mut self,
        image_index: u32,
        image: &progpu_native_scene_image_draw,
        bounds: progpu_native_image_rect,
        state_index: u32,
    ) -> Result<(), SceneBuildError> {
        // SAFETY: the record is borrowed for the call.
        let ok = unsafe { progpu_native_scene_builder_draw_image(self.raw, image_index, image, bounds, state_index, std::ptr::null()) };
        self.check("draw_image", ok)
    }

    /// Adds glyph outlines (design units, Y up) with the scale and the horizontal phase each is
    /// rasterized at; several outlines may share a range of `segments`. Returns the index of
    /// the resource.
    pub fn add_glyph_outlines(
        &mut self,
        outlines: &[progpu_native_scene_glyph_outline],
        segments: &[progpu_native_path_segment],
    ) -> Result<u32, SceneBuildError> {
        let mut index = NO_INDEX;
        // SAFETY: the spans are borrowed for the call.
        let ok = unsafe {
            progpu_native_scene_builder_add_glyph_outlines(self.raw, outlines.as_ptr(), outlines.len(), segments.as_ptr(), segments.len(), &mut index)
        };
        self.check("add_glyph_outlines", ok).map(|()| index)
    }

    /// Adds a glyph resource that names outlines the engine holds (the outline log) instead of
    /// carrying them: for every glyph and phase of a run the key of its outline, its raster
    /// scale and its subpixel phase. `face` is the face of the outlines. Returns the index of
    /// the resource.
    pub(crate) fn add_glyph_keys(&mut self, face: &Arc<FontFace>, keys: &[progpu_native_scene_glyph_key]) -> Result<u32, SceneBuildError> {
        let mut index = NO_INDEX;
        // SAFETY: the span is borrowed for the call.
        let ok = unsafe { progpu_native_scene_builder_add_glyph_keys(self.raw, keys.as_ptr(), keys.len(), &mut index) };
        self.check("add_glyph_keys", ok)?;
        // The runs of a frame are of a few faces, and runs of one face follow each other.
        if !self.faces.iter().rev().any(|held| Arc::ptr_eq(held, face)) {
            self.faces.push(face.clone());
        }
        Ok(index)
    }

    /// Adds a text style (a colour, a rendering mode and a coverage transfer); returns its
    /// index. The builder gives equal styles one index.
    pub fn add_text_style(&mut self, style: &progpu_native_scene_text_style) -> Result<u32, SceneBuildError> {
        let mut index = NO_INDEX;
        // SAFETY: the record is borrowed for the call.
        let ok = unsafe { progpu_native_scene_builder_add_text_style(self.raw, style, &mut index) };
        self.check("add_text_style", ok).map(|()| index)
    }

    /// Draws glyphs of a glyph outline resource with a text style.
    pub fn draw_glyph_run(
        &mut self,
        glyph_resource_index: u32,
        glyphs: &[progpu_native_positioned_glyph],
        bounds: progpu_native_image_rect,
        state_index: u32,
        text_style_index: u32,
    ) -> Result<(), SceneBuildError> {
        // SAFETY: the span is borrowed for the call.
        let ok = unsafe {
            progpu_native_scene_builder_draw_glyph_run(self.raw, glyph_resource_index, glyphs.as_ptr(), glyphs.len(), bounds, state_index, text_style_index)
        };
        self.check("draw_glyph_run", ok)
    }

    /// The commands recorded in the generation.
    pub(crate) fn command_count(&self) -> u32 {
        self.commands
    }

    /// Whether the generation holds what the engine does not draw in a group.
    pub(crate) fn outside_groups(&self) -> bool {
        self.outside_groups
    }

    /// The faces the glyph keys of the generation name, taken from the builder: for a stream
    /// that is drawn after the builder records its next generation.
    pub(crate) fn take_faces(&mut self) -> Vec<Arc<FontFace>> {
        std::mem::take(&mut self.faces)
    }

    /// Builds the stream of what was recorded into the builder's buffer (reused across
    /// generations) and returns it.
    pub fn build(&mut self) -> Result<&[u8], SceneBuildError> {
        // SAFETY: the builder is alive; the buffer is sized to the stream before the call.
        unsafe {
            let size = progpu_native_scene_builder_required_stream_size(self.raw);
            self.stream.resize(size, 0);
            let mut written = 0usize;
            let ok = progpu_native_scene_builder_build_into(
                self.raw,
                self.stream.as_mut_ptr() as *mut c_void,
                self.stream.len(),
                &mut written,
            );
            self.check("build_into", ok)?;
            self.stream.truncate(written);
        }
        Ok(&self.stream)
    }

    /// The identity transform of the engine.
    pub fn identity_transform() -> progpu_native_affine_2d {
        // SAFETY: a pure function of the ABI.
        unsafe { progpu_native_scene_builder_identity_transform() }
    }

    /// The identity state of the engine.
    pub fn identity_state() -> progpu_native_scene_state {
        // SAFETY: a pure function of the ABI.
        unsafe { progpu_native_scene_builder_identity_state() }
    }
}

impl Default for SceneBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for SceneBuilder {
    fn drop(&mut self) {
        // SAFETY: the builder is owned here.
        unsafe { progpu_native_scene_builder_destroy(self.raw) };
    }
}
