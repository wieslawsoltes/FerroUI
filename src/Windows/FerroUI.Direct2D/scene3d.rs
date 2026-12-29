//! 3D scene rendering for `ferroui-direct2d` (`Viewport3D`, #608, #2327).
//!
//! Executes [`Scene3DSnapshot`] on Direct3D 11 sharing the Direct2D hardware device using
//! `ferroui-render3d`'s single WGSL shader translated to HLSL Shader Model 5.0 at build time
//! (`ferroui_render3d::shader::hlsl`), then wraps the output `ID3D11Texture2D` zero-copy as an
//! `ID2D1Bitmap1` for composition into Direct2D. If D3D11 GPU execution fails, falls back to the
//! shared CPU reference (`ferroui_render3d::cpu`), counted and reported once via
//! [`ferroui_render3d::report_scene_drawn_on_cpu`].

use crate::bitmap::Bitmap;
use crate::ffi::{self, Owned, Scene3DDrawDesc};
use ferroui_rendering_contracts::logging::{LogArea, LogEventLevel, Logger};
use ferroui_rendering_contracts::platform::{AlphaFormat, PixelFormat, SharedBitmapImpl};
use ferroui_rendering_contracts::rendering::scene3d::{
    MeshData, Scene3DMaterialLayer, Scene3DModel, Scene3DSnapshot,
};
use ferroui_rendering_contracts::{Matrix, PixelSize, Rect, Vector};
use ferroui_render3d::brush::{
    scene_texture_inputs, texture_coordinate_bounds, BrushShader, BrushTextureIdentity,
    BrushTextureKey, BrushTextureSource, DeviceBitmap, MaterialBrush, BRUSH_UNIFORMS_STRIDE,
};
use ferroui_render3d::cpu::CpuRenderOptions;
use ferroui_render3d::shader::{hlsl, samples_texture, write_mesh};
use ferroui_render3d::uniforms::{
    DrawUniforms, Face, FrameUniforms, LayerKind, Std140, DRAW_UNIFORMS_STRIDE,
};
use ferroui_render3d::{report_scene_drawn_on_cpu, scene_pixel_size, Scene3DOutputCache};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::CString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

const CAPACITY: usize = 8;
const LIFETIME: u64 = 240;
const MAX_TEXTURE_SIDE: u32 = 8192;
const DRAW_STRIDE: usize = DRAW_UNIFORMS_STRIDE;
const BRUSH_STRIDE: usize = BRUSH_UNIFORMS_STRIDE;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Direct2DScene3DCounters {
    pub scenes_drawn_on_gpu: u64,
    pub cached_output_frames: u64,
    pub gpu_renders: u64,
    pub contexts_created: u64,
    pub mesh_uploads: u64,
    pub textures_uploaded: u64,
    pub textures_on_device: u64,
    pub targets_created: u64,
    pub buffers_created: u64,
    pub uniform_bytes: u64,
}

ferroui_rendering_contracts::ferro_thread_local! {
    static CPU_OUTPUTS: RefCell<Scene3DOutputCache<Bitmap>> = RefCell::new(Scene3DOutputCache::new());
    static GPU_STATE: RefCell<Option<D3D11SceneState>> = const { RefCell::new(None) };
    static COUNTERS: Cell<Direct2DScene3DCounters> = const { Cell::new(Direct2DScene3DCounters {
        scenes_drawn_on_gpu: 0,
        cached_output_frames: 0,
        gpu_renders: 0,
        contexts_created: 0,
        mesh_uploads: 0,
        textures_uploaded: 0,
        textures_on_device: 0,
        targets_created: 0,
        buffers_created: 0,
        uniform_bytes: 0,
    }) };
}

static FAILURE_REPORTED: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
pub(crate) fn counters() -> Direct2DScene3DCounters {
    COUNTERS.with(Cell::get)
}

fn count(change: impl FnOnce(&mut Direct2DScene3DCounters)) {
    COUNTERS.with(|c| {
        let mut value = c.get();
        change(&mut value);
        c.set(value);
    });
}

fn report_failure(reason: &str) {
    if FAILURE_REPORTED.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(logger) = Logger::try_get(LogEventLevel::Error, LogArea::VISUAL) {
        logger.log_with_values(
            None,
            "The Direct2D backend draws 3D scenes (Viewport3D) with the CPU reference on this \
             D3D11 device: {Reason} (docs/porting/media3d.md).",
            &[&reason],
        );
    }
}

struct CachedMesh {
    handle: Option<Owned>,
    index_count: u32,
    texture_bounds: Rect,
    last_used: u64,
}

struct CachedTexture {
    identity: BrushTextureIdentity,
    handle: Owned,
    last_used: u64,
}

struct OutputSlot {
    scene: Weak<Scene3DSnapshot>,
    generations: (u64, u64, u64),
    size: (u32, u32),
    scale_bits: u64,
    antialiased: bool,
    inputs: u64,
    origin: (i32, i32),
    output: Owned,
    output_size: (u32, u32),
    last_used: u64,
    drawn_at_epoch: Option<u64>,
}

impl OutputSlot {
    fn is_pending(&self, epoch: u64) -> bool {
        self.drawn_at_epoch.is_some_and(|drawn| drawn == epoch)
    }
}

struct D3D11Executor {
    context: Owned,
    meshes: HashMap<(u64, u64), CachedMesh>,
    textures: HashMap<BrushTextureKey, CachedTexture>,
    refused_textures: HashMap<BrushTextureKey, u64>,
    renders: u64,
    vertex_scratch: Vec<u8>,
    index_scratch: Vec<u32>,
    frame_scratch: Vec<u8>,
    draw_scratch: Vec<u8>,
    brush_scratch: Vec<u8>,
    draw_descs: Vec<Scene3DDrawDesc>,
}

impl D3D11Executor {
    fn new() -> Result<Self, String> {
        let source = CString::new(hlsl::SOURCE).map_err(|e| e.to_string())?;
        let vs_main = CString::new(hlsl::VERTEX_FUNCTION).map_err(|e| e.to_string())?;
        let ps_solid = CString::new(hlsl::FRAGMENT_FUNCTION).map_err(|e| e.to_string())?;
        let ps_gradient = CString::new(hlsl::GRADIENT_FRAGMENT_FUNCTION).map_err(|e| e.to_string())?;
        let ps_gradient_tex =
            CString::new(hlsl::GRADIENT_TEXTURE_FRAGMENT_FUNCTION).map_err(|e| e.to_string())?;
        let ps_image = CString::new(hlsl::IMAGE_FRAGMENT_FUNCTION).map_err(|e| e.to_string())?;
        let vs_resolve = CString::new(hlsl::RESOLVE_VERTEX_FUNCTION).map_err(|e| e.to_string())?;
        let ps_resolve = CString::new(hlsl::RESOLVE_FRAGMENT_FUNCTION).map_err(|e| e.to_string())?;
        let mut msaa = 1u32;
        let mut error = [0u8; 4096];
        let raw = unsafe {
            ffi::d2_scene3d_create(
                source.as_ptr(),
                vs_main.as_ptr(),
                ps_solid.as_ptr(),
                ps_gradient.as_ptr(),
                ps_gradient_tex.as_ptr(),
                ps_image.as_ptr(),
                vs_resolve.as_ptr(),
                ps_resolve.as_ptr(),
                &mut msaa,
                error.as_mut_ptr(),
                error.len(),
            )
        };
        let Some(context) = (unsafe { Owned::try_new(raw) }) else {
            let end = error.iter().position(|&b| b == 0).unwrap_or(error.len());
            let detail = String::from_utf8_lossy(&error[..end]).into_owned();
            return Err(if detail.is_empty() {
                "D3D11 3D scene context creation failed".to_owned()
            } else {
                detail
            });
        };
        count(|c| c.contexts_created += 1);
        Ok(Self {
            context,
            meshes: HashMap::new(),
            textures: HashMap::new(),
            refused_textures: HashMap::new(),
            renders: 0,
            vertex_scratch: Vec::new(),
            index_scratch: Vec::new(),
            frame_scratch: Vec::new(),
            draw_scratch: Vec::new(),
            brush_scratch: Vec::new(),
            draw_descs: Vec::new(),
        })
    }

    fn trim_caches(&mut self) {
        self.meshes.clear();
        self.textures.clear();
        self.refused_textures.clear();
        unsafe {
            ffi::d2_scene3d_trim(self.context.0);
        }
    }

    fn create_output(&self, width: u32, height: u32) -> Option<Owned> {
        let (w, h) = (width.max(1), height.max(1));
        let raw = unsafe { ffi::d2_scene3d_create_output(self.context.0, w, h) };
        unsafe { Owned::try_new(raw) }
    }

    fn mesh(&mut self, mesh: &MeshData) -> Result<(ffi::Ptr, u32, Rect), String> {
        let key = (mesh.id, mesh.version);
        let renders = self.renders;
        if let Some(cached) = self.meshes.get_mut(&key) {
            cached.last_used = renders;
            let ptr = cached.handle.as_ref().map_or(std::ptr::null_mut(), |h| h.0);
            return Ok((ptr, cached.index_count, cached.texture_bounds));
        }
        if let Some(old) = self
            .meshes
            .iter()
            .find(|(&(id, _), kept)| id == mesh.id && kept.last_used != renders)
            .map(|(&k, _)| k)
        {
            self.meshes.remove(&old);
        }
        self.vertex_scratch.clear();
        self.index_scratch.clear();
        let index_count = write_mesh(mesh, &mut self.vertex_scratch, &mut self.index_scratch) as u32;
        let handle = if index_count == 0 || self.vertex_scratch.is_empty() {
            None
        } else {
            let raw = unsafe {
                ffi::d2_scene3d_create_mesh(
                    self.context.0,
                    self.vertex_scratch.as_ptr(),
                    self.vertex_scratch.len(),
                    self.index_scratch.as_ptr(),
                    self.index_scratch.len(),
                )
            };
            let Some(owned) = (unsafe { Owned::try_new(raw) }) else {
                return Err("D3D11 mesh buffer allocation failed".to_owned());
            };
            count(|c| {
                c.mesh_uploads += 1;
                c.buffers_created += 2;
            });
            Some(owned)
        };
        let texture_bounds = texture_coordinate_bounds(mesh);
        let ptr = handle.as_ref().map_or(std::ptr::null_mut(), |h| h.0);
        self.meshes.insert(
            key,
            CachedMesh { handle, index_count, texture_bounds, last_used: renders },
        );
        Ok((ptr, index_count, texture_bounds))
    }

    fn brush_texture(&mut self, source: &BrushTextureSource) -> Option<ffi::Ptr> {
        let key = source.key();
        let renders = self.renders;
        if let Some(cached) = self.textures.get_mut(&key) {
            cached.last_used = renders;
            return Some(cached.handle.0);
        }
        if let Some(bitmap) = source.bitmap() {
            if let Some(shared) = bitmap
                .as_any()
                .downcast_ref::<crate::external_objects::SharedFrameBitmap>()
            {
                if let Some(converted) = shared.bitmap() {
                    let raw = converted.context(|surf| unsafe {
                        ffi::d2_scene3d_texture_from_surface(self.context.0, surf)
                    });
                    if let Some(owned) = unsafe { Owned::try_new(raw) } {
                        let ptr = owned.0;
                        self.textures.insert(
                            key,
                            CachedTexture {
                                identity: source.identity(),
                                handle: owned,
                                last_used: renders,
                            },
                        );
                        count(|c| c.textures_on_device += 1);
                        return Some(ptr);
                    }
                }
            }
        }
        if let Some(last) = self.refused_textures.get_mut(&key) {
            *last = renders;
            return None;
        }
        let Some(texels) = source.texels().filter(|t| {
            let side = 1..=MAX_TEXTURE_SIDE;
            side.contains(&t.width) && side.contains(&t.height)
        }) else {
            self.refused_textures.insert(key, renders);
            return None;
        };
        if matches!(key, BrushTextureKey::Image { .. } | BrushTextureKey::Content { .. }) {
            self.textures.retain(|other, kept| {
                kept.last_used == renders
                    || !match (other, key) {
                        (
                            BrushTextureKey::Image { identity: a, .. },
                            BrushTextureKey::Image { identity: b, .. },
                        ) => *a == b,
                        (
                            BrushTextureKey::Content { id: a, .. },
                            BrushTextureKey::Content { id: b, .. },
                        ) => *a == b,
                        _ => false,
                    }
            });
        }
        let raw = unsafe {
            ffi::d2_scene3d_create_texture(
                self.context.0,
                texels.width,
                texels.height,
                texels.rgba.as_ptr(),
                texels.rgba.len(),
            )
        };
        let Some(owned) = (unsafe { Owned::try_new(raw) }) else {
            self.refused_textures.insert(key, renders);
            return None;
        };
        let ptr = owned.0;
        self.textures.insert(
            key,
            CachedTexture { identity: source.identity(), handle: owned, last_used: renders },
        );
        count(|c| c.textures_uploaded += 1);
        Some(ptr)
    }

    fn add_draws(
        &mut self,
        model: &Scene3DModel,
        layers: &[Scene3DMaterialLayer],
        face: Face,
        mesh_ptr: ffi::Ptr,
        index_count: u32,
        texture_bounds: Rect,
    ) {
        let depth_layer = layers
            .iter()
            .position(|layer| LayerKind::of(layer.kind) == LayerKind::Diffuse)
            .unwrap_or(0);
        for (index, layer) in layers.iter().enumerate() {
            let (uniforms, _) = DrawUniforms::of(model, layer, face);
            let sampling = |bitmap: &SharedBitmapImpl| {
                if bitmap
                    .as_any()
                    .is::<crate::external_objects::SharedFrameBitmap>()
                {
                    DeviceBitmap::Stored
                } else {
                    DeviceBitmap::NotOnDevice
                }
            };
            let mut brush = MaterialBrush::of_with(layer.brush.as_ref(), texture_bounds, &sampling);
            let mut texture_ptr = std::ptr::null_mut();
            if let Some(source) = brush.texture().cloned() {
                if let Some(ptr) = self.brush_texture(&source) {
                    texture_ptr = ptr;
                } else {
                    brush = brush.to_unsampled();
                }
            }
            if brush.is_unsampled() {
                ferroui_render3d::report_layer_with_unsampled_brush();
            }
            let draw_index = self.draw_descs.len() as u32;
            let start = self.draw_scratch.len();
            uniforms.write_std140(&mut self.draw_scratch);
            self.draw_scratch.resize(start + DRAW_STRIDE, 0);
            let start = self.brush_scratch.len();
            brush.uniforms().write_std140(&mut self.brush_scratch);
            self.brush_scratch.resize(start + BRUSH_STRIDE, 0);

            let brush_code = match brush.shader() {
                BrushShader::Solid => 0,
                BrushShader::Gradient => 1,
                BrushShader::GradientTexture => 2,
                BrushShader::Image => 3,
                _ => 0,
            };
            let blend_code = if uniforms.kind() == LayerKind::Diffuse { 0 } else { 1 };
            let face_code = match face {
                Face::Front => 0,
                Face::Back => 1,
            };
            let _ = samples_texture(brush.shader());
            self.draw_descs.push(Scene3DDrawDesc {
                mesh: mesh_ptr,
                texture: texture_ptr,
                index_count,
                blend: blend_code,
                face: face_code,
                depth_write: u32::from(index == depth_layer),
                brush: brush_code,
                draw_index,
            });
        }
    }

    fn render(
        &mut self,
        scene: &Scene3DSnapshot,
        output: &Owned,
        size: (u32, u32),
        antialiased: bool,
    ) -> Result<(), String> {
        self.renders += 1;
        let renders = self.renders;
        let frame = FrameUniforms::of(scene);
        self.draw_descs.clear();
        self.draw_scratch.clear();
        self.brush_scratch.clear();
        self.frame_scratch.clear();

        if let Some(frame) = &frame {
            frame.write_std140(&mut self.frame_scratch);
            for model in &scene.models {
                if model.front.is_empty() && model.back.is_empty() {
                    continue;
                }
                let (mesh_ptr, index_count, texture_bounds) = self.mesh(&model.mesh)?;
                if index_count == 0 || mesh_ptr.is_null() {
                    continue;
                }
                for (face, layers) in [(Face::Front, &model.front), (Face::Back, &model.back)] {
                    self.add_draws(model, layers, face, mesh_ptr, index_count, texture_bounds);
                }
            }
        }

        let additive = self.draw_descs.iter().any(|d| d.blend == 1);
        self.meshes.retain(|_, m| renders - m.last_used < LIFETIME);
        self.textures
            .retain(|_, t| t.identity.is_alive() && renders - t.last_used < LIFETIME);
        self.refused_textures.retain(|_, last| renders - *last < LIFETIME);

        let mut targets_created = 0u32;
        let mut buffers_created = 0u32;
        let ok = unsafe {
            ffi::d2_scene3d_render(
                self.context.0,
                output.0,
                size.0,
                size.1,
                i32::from(antialiased),
                i32::from(additive),
                if self.frame_scratch.is_empty() {
                    std::ptr::null()
                } else {
                    self.frame_scratch.as_ptr()
                },
                self.frame_scratch.len(),
                if self.draw_scratch.is_empty() {
                    std::ptr::null()
                } else {
                    self.draw_scratch.as_ptr()
                },
                self.draw_scratch.len(),
                DRAW_STRIDE,
                if self.brush_scratch.is_empty() {
                    std::ptr::null()
                } else {
                    self.brush_scratch.as_ptr()
                },
                self.brush_scratch.len(),
                BRUSH_STRIDE,
                if self.draw_descs.is_empty() {
                    std::ptr::null()
                } else {
                    self.draw_descs.as_ptr()
                },
                self.draw_descs.len(),
                &mut targets_created,
                &mut buffers_created,
            )
        };
        if ok == 0 {
            return Err("D3D11 3D scene render pass failed".to_owned());
        }
        let uniform_bytes =
            (self.frame_scratch.len() + self.draw_scratch.len() + self.brush_scratch.len()) as u64;
        count(|c| {
            c.targets_created += u64::from(targets_created);
            c.buffers_created += u64::from(buffers_created);
            c.uniform_bytes += uniform_bytes;
        });
        Ok(())
    }
}

struct D3D11SceneState {
    generation: u64,
    executor: Result<D3D11Executor, String>,
    slots: Vec<OutputSlot>,
    clock: u64,
}

pub(crate) fn trim_caches() {
    let _ = CPU_OUTPUTS.try_with(|outputs| outputs.borrow_mut().clear());
    let _ = GPU_STATE.try_with(|state| {
        if let Some(entry) = state.borrow_mut().as_mut() {
            entry.slots.clear();
            if let Ok(executor) = &mut entry.executor {
                executor.trim_caches();
            }
        }
    });
}

pub(crate) fn draw_scene_3d(
    target: &Bitmap,
    device: Matrix,
    bounds: Rect,
    antialiased: bool,
    scene: &Arc<Scene3DSnapshot>,
) -> bool {
    let (size, scale) = scene_pixel_size(bounds, (device.m11, device.m12), (device.m21, device.m22));
    let x = device.m11 * bounds.x + device.m21 * bounds.y + device.m31;
    let y = device.m12 * bounds.x + device.m22 * bounds.y + device.m32;
    let origin = (x.round() as i32, y.round() as i32);
    if draw_on_d3d11(target, bounds, scene, size, scale, antialiased, origin) {
        return true;
    }
    report_scene_drawn_on_cpu("Direct2D (D3D11)");
    draw_on_cpu(target, bounds, scene, size, scale, antialiased)
}

fn draw_on_d3d11(
    target: &Bitmap,
    bounds: Rect,
    scene: &Arc<Scene3DSnapshot>,
    size: PixelSize,
    scale: f64,
    antialiased: bool,
    origin: (i32, i32),
) -> bool {
    let generation = crate::device_generation();
    if generation == 0 {
        return false;
    }
    let size = (size.width.max(1) as u32, size.height.max(1) as u32);
    let scale_bits = scale.to_bits();
    let generations = scene.generations();
    let inputs = scene_texture_inputs(scene);

    GPU_STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let needs_init = match guard.as_ref() {
            Some(entry) => entry.generation != generation,
            None => true,
        };
        if needs_init {
            let executor = D3D11Executor::new();
            if let Err(reason) = &executor {
                report_failure(reason);
            }
            *guard = Some(D3D11SceneState {
                generation,
                executor,
                slots: Vec::new(),
                clock: 0,
            });
        }
        let entry = guard.as_mut().expect("D3D11SceneState initialized");
        let Ok(executor) = &mut entry.executor else {
            return false;
        };
        entry.clock += 1;
        let clock = entry.clock;
        let epoch = unsafe { ffi::d2_scene3d_epoch() };

        let same_scene = |slot: &OutputSlot| std::ptr::eq(slot.scene.as_ptr(), Arc::as_ptr(scene));
        if let Some(slot) = entry.slots.iter_mut().find(|slot| {
            same_scene(slot)
                && slot.generations == generations
                && slot.size == size
                && slot.scale_bits == scale_bits
                && slot.antialiased == antialiased
                && slot.inputs == inputs
        }) {
            slot.last_used = clock;
            slot.drawn_at_epoch = Some(epoch);
            let output = slot.output.0;
            target.context(|surface| unsafe {
                ffi::d2_scene3d_draw_output(
                    surface,
                    output,
                    0.0,
                    0.0,
                    f64::from(size.0),
                    f64::from(size.1),
                    bounds.x,
                    bounds.y,
                    bounds.width,
                    bounds.height,
                    1.0,
                );
            });
            count(|c| {
                c.cached_output_frames += 1;
                c.scenes_drawn_on_gpu += 1;
            });
            return true;
        }

        let gone = |slot: &OutputSlot| slot.scene.strong_count() == 0;
        let same_viewport = |slot: &OutputSlot| slot.origin == origin && slot.size == size;
        let free = |slot: &OutputSlot| !slot.is_pending(epoch);
        let chosen = entry
            .slots
            .iter()
            .position(|slot| free(slot) && same_viewport(slot) && (gone(slot) || same_scene(slot)))
            .or_else(|| entry.slots.iter().position(|slot| free(slot) && same_viewport(slot)))
            .or_else(|| {
                if entry.slots.len() < CAPACITY {
                    None
                } else {
                    entry
                        .slots
                        .iter()
                        .enumerate()
                        .filter(|(_, slot)| free(slot))
                        .min_by_key(|(_, slot)| slot.last_used)
                        .map(|(index, _)| index)
                }
            });

        let slot = match chosen {
            Some(index) => {
                let slot = &mut entry.slots[index];
                if slot.output_size.0 < size.0 || slot.output_size.1 < size.1 {
                    let Some(output) = executor.create_output(size.0, size.1) else {
                        return false;
                    };
                    slot.output = output;
                    slot.output_size = size;
                }
                slot
            }
            None => {
                let Some(output) = executor.create_output(size.0, size.1) else {
                    return false;
                };
                entry.slots.push(OutputSlot {
                    scene: Weak::new(),
                    generations: (0, 0, 0),
                    size: (0, 0),
                    scale_bits: 0,
                    antialiased: false,
                    inputs: 0,
                    origin: (0, 0),
                    output,
                    output_size: size,
                    last_used: 0,
                    drawn_at_epoch: None,
                });
                entry.slots.last_mut().expect("pushed output slot")
            }
        };

        if let Err(reason) = executor.render(scene, &slot.output, size, antialiased) {
            report_failure(&reason);
            entry.executor = Err(reason);
            return false;
        }

        let current_epoch = unsafe { ffi::d2_scene3d_epoch() };
        slot.scene = Arc::downgrade(scene);
        slot.generations = generations;
        slot.size = size;
        slot.scale_bits = scale_bits;
        slot.antialiased = antialiased;
        slot.inputs = inputs;
        slot.origin = origin;
        slot.last_used = clock;
        slot.drawn_at_epoch = Some(current_epoch);

        let output = slot.output.0;
        target.context(|surface| unsafe {
            ffi::d2_scene3d_draw_output(
                surface,
                output,
                0.0,
                0.0,
                f64::from(size.0),
                f64::from(size.1),
                bounds.x,
                bounds.y,
                bounds.width,
                bounds.height,
                1.0,
            );
        });
        count(|c| {
            c.scenes_drawn_on_gpu += 1;
            c.gpu_renders += 1;
        });
        true
    })
}

fn draw_on_cpu(
    target: &Bitmap,
    bounds: Rect,
    scene: &Arc<Scene3DSnapshot>,
    size: PixelSize,
    scale: f64,
    antialiased: bool,
) -> bool {
    let options = CpuRenderOptions { antialiased };
    let bitmap = CPU_OUTPUTS.with(|outputs| {
        outputs.borrow_mut().get_or_render(scene, size, scale, options, |image| {
            let w = image.width as i32;
            let h = image.height as i32;
            if w <= 0 || h <= 0 {
                return None;
            }
            Some(Bitmap::from_pixels(
                PixelFormat::RGBA8888,
                AlphaFormat::Premul,
                &image.rgba,
                PixelSize::new(w, h),
                Vector::new(96.0, 96.0),
                w * 4,
            ))
        })
    });
    let Some(bitmap) = bitmap else {
        return false;
    };
    let pixel_size = ferroui_rendering_contracts::platform::IBitmapImpl::pixel_size(&bitmap);
    let src = Rect::new(0.0, 0.0, pixel_size.width as f64, pixel_size.height as f64);
    bitmap.draw_to(target, src, bounds, 1.0);
    true
}

#[cfg(test)]
#[path = "scene3d_tests.rs"]
mod tests;
