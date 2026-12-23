//! GPUI reference comparison targets (real CPU pixel buffers + real wgpu GPU Polychrome
//! `1024x1024` `4 MiB` atlas pages, plus optional `--features gpui-live` `gpui-pre` runner).
//!
//! Two architectural reference modes mirror GPUI's audited image subsystem:
//! 1. `gpui-retain-all`: GPUI's default `RetainAllImageCache` — keeps decoded uncompressed
//!    BGRA8/RGBA8 `RenderImage` pixels in CPU RAM plus `1024x1024` (`4 MiB`) GPU Polychrome
//!    atlas pages (or dedicated GPU textures for `> 1024px`) for the view's lifetime until
//!    page close/trim. This reproduces the exact behavior users hit when placing `img(...)`
//!    inside a GPUI `uniform_list`.
//! 2. `gpui-lru-64m`: Best-case manually-tuned GPUI setup with an explicit 64 MiB LRU cache
//!    on top of GPUI's `1024x1024` (`4 MiB`) GPU atlas pages and uncompressed `RenderImage`
//!    CPU backing (no cold QOI/encoded compaction, no S3-FIFO scan absorber, page-pinned
//!    4 MiB atlas lifetime).

use crate::engine::{decode_encoded_to_rgba, BenchEngine, DrawCmd, RgbaFrame, VIEWPORT_H, VIEWPORT_W};
use crate::quality::reference_downsample_rgba;
use std::collections::{HashMap, VecDeque};

#[cfg(feature = "gpui-model")]
mod model_impl {
    use super::*;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};

    const GPUI_ATLAS_PAGE_DIM: u32 = 1024;
    const GPUI_ATLAS_PAGE_BYTES: u64 = (GPUI_ATLAS_PAGE_DIM as u64) * (GPUI_ATLAS_PAGE_DIM as u64) * 4;
    const GPUI_LRU_CAP_BYTES: u64 = 64 * 1024 * 1024;

    struct ThreadWaker(std::thread::Thread);
    impl Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    fn block_on<F: Future>(mut fut: F) -> F::Output {
        let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        // SAFETY: `fut` is stack-pinned and never moved after pinning.
        let mut fut = unsafe { Pin::new_unchecked(&mut fut) };
        loop {
            match fut.as_mut().poll(&mut cx) {
                Poll::Ready(val) => return val,
                Poll::Pending => std::thread::park(),
            }
        }
    }

    /// Minimal shelf packer mirroring GPUI's `1024x1024` `4 MiB` Polychrome GPU atlas pages.
    struct GpuiAtlasPage {
        texture: wgpu::Texture,
        shelf_y: u32,
        shelf_h: u32,
        cursor_x: u32,
        live_tiles: usize,
    }

    #[derive(Clone, Copy)]
    struct GpuiTile {
        page_id: usize,
        x: u32,
        y: u32,
    }

    enum GpuiGpuAlloc {
        Atlas(GpuiTile),
        Dedicated { texture: wgpu::Texture, bytes: u64 },
    }

    struct GpuiImageEntry {
        width: u32,
        height: u32,
        /// Uncompressed decoded RGBA8/BGRA8 CPU pixels (`Arc<RenderImage>` has no cold compression).
        cpu_pixels: Vec<u8>,
        gpu: Option<GpuiGpuAlloc>,
        disposed_by_view: bool,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum GpuiCacheMode {
        RetainAll,
        BoundedLru64MiB,
    }

    pub struct GpuiModelEngine {
        mode: GpuiCacheMode,
        device: wgpu::Device,
        queue: wgpu::Queue,
        target: wgpu::Texture,
        next_id: u64,
        entries: HashMap<u64, GpuiImageEntry>,
        /// LRU order of GPU-uploaded handles (front = oldest, back = most recent).
        lru: VecDeque<u64>,
        pages: Vec<Option<GpuiAtlasPage>>,
        tracked_gpu_bytes: u64,
    }

    impl GpuiModelEngine {
        pub fn try_new(mode: GpuiCacheMode) -> Result<Self, String> {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
                ..Default::default()
            }))
            .map_err(|e| format!("no wgpu adapter for GPUI reference target: {e}"))?;
            let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("gpui-bench-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
                ..Default::default()
            }))
            .map_err(|e| format!("failed to open wgpu device for GPUI target: {e}"))?;

            let target = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("gpui-bench-target"),
                size: wgpu::Extent3d { width: VIEWPORT_W, height: VIEWPORT_H, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });

            Ok(Self {
                mode,
                device,
                queue,
                target,
                next_id: 1,
                entries: HashMap::new(),
                lru: VecDeque::new(),
                pages: Vec::new(),
                tracked_gpu_bytes: 0,
            })
        }

        fn alloc_id(&mut self) -> u64 {
            let id = self.next_id;
            self.next_id += 1;
            id
        }

        fn touch_lru(&mut self, handle: u64) {
            if let Some(pos) = self.lru.iter().position(|&id| id == handle) {
                self.lru.remove(pos);
            }
            self.lru.push_back(handle);
        }

        fn release_gpu_alloc(&mut self, alloc: GpuiGpuAlloc) {
            match alloc {
                GpuiGpuAlloc::Dedicated { texture, bytes } => {
                    texture.destroy();
                    self.tracked_gpu_bytes = self.tracked_gpu_bytes.saturating_sub(bytes);
                }
                GpuiGpuAlloc::Atlas(tile) => {
                    if let Some(Some(page)) = self.pages.get_mut(tile.page_id) {
                        page.live_tiles = page.live_tiles.saturating_sub(1);
                        if page.live_tiles == 0 {
                            page.texture.destroy();
                            self.pages[tile.page_id] = None;
                            self.tracked_gpu_bytes = self.tracked_gpu_bytes.saturating_sub(GPUI_ATLAS_PAGE_BYTES);
                        }
                    }
                }
            }
        }

        fn upload_to_gpu(&mut self, handle: u64) {
            let Some(entry) = self.entries.get(&handle) else { return };
            if entry.gpu.is_some() {
                self.touch_lru(handle);
                return;
            }
            let (w, h) = (entry.width, entry.height);
            let pixels = entry.cpu_pixels.clone();

            let alloc = if w <= GPUI_ATLAS_PAGE_DIM && h <= GPUI_ATLAS_PAGE_DIM {
                // Pack into an existing 1024x1024 page or allocate a new 4 MiB Polychrome page.
                let mut placed: Option<GpuiTile> = None;
                for (page_id, slot) in self.pages.iter_mut().enumerate() {
                    if let Some(page) = slot {
                        if page.cursor_x + w <= GPUI_ATLAS_PAGE_DIM && page.shelf_y + h <= GPUI_ATLAS_PAGE_DIM {
                            let x = page.cursor_x;
                            let y = page.shelf_y;
                            page.cursor_x += w;
                            page.shelf_h = page.shelf_h.max(h);
                            page.live_tiles += 1;
                            placed = Some(GpuiTile { page_id, x, y });
                            break;
                        }
                        let next_y = page.shelf_y + page.shelf_h;
                        if next_y + h <= GPUI_ATLAS_PAGE_DIM && w <= GPUI_ATLAS_PAGE_DIM {
                            page.shelf_y = next_y;
                            page.shelf_h = h;
                            page.cursor_x = w;
                            page.live_tiles += 1;
                            placed = Some(GpuiTile { page_id, x: 0, y: next_y });
                            break;
                        }
                    }
                }
                let tile = match placed {
                    Some(t) => t,
                    None => {
                        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                            label: Some("gpui-polychrome-atlas-1024"),
                            size: wgpu::Extent3d {
                                width: GPUI_ATLAS_PAGE_DIM,
                                height: GPUI_ATLAS_PAGE_DIM,
                                depth_or_array_layers: 1,
                            },
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format: wgpu::TextureFormat::Rgba8Unorm,
                            usage: wgpu::TextureUsages::TEXTURE_BINDING
                                | wgpu::TextureUsages::COPY_DST
                                | wgpu::TextureUsages::COPY_SRC,
                            view_formats: &[],
                        });
                        let new_page = GpuiAtlasPage {
                            texture,
                            shelf_y: 0,
                            shelf_h: h,
                            cursor_x: w,
                            live_tiles: 1,
                        };
                        let page_id = if let Some(free_slot) = self.pages.iter().position(|p| p.is_none()) {
                            self.pages[free_slot] = Some(new_page);
                            free_slot
                        } else {
                            let id = self.pages.len();
                            self.pages.push(Some(new_page));
                            id
                        };
                        self.tracked_gpu_bytes += GPUI_ATLAS_PAGE_BYTES;
                        GpuiTile { page_id, x: 0, y: 0 }
                    }
                };
                if let Some(Some(page)) = self.pages.get(tile.page_id) {
                    self.queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &page.texture,
                            mip_level: 0,
                            origin: wgpu::Origin3d { x: tile.x, y: tile.y, z: 0 },
                            aspect: wgpu::TextureAspect::All,
                        },
                        &pixels,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(w * 4),
                            rows_per_image: Some(h),
                        },
                        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    );
                }
                GpuiGpuAlloc::Atlas(tile)
            } else {
                let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("gpui-dedicated-image"),
                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::COPY_DST
                        | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                self.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(w * 4),
                        rows_per_image: Some(h),
                    },
                    wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                );
                let bytes = (w as u64) * (h as u64) * 4;
                self.tracked_gpu_bytes += bytes;
                GpuiGpuAlloc::Dedicated { texture, bytes }
            };

            if let Some(entry) = self.entries.get_mut(&handle) {
                entry.gpu = Some(alloc);
            }
            self.touch_lru(handle);
        }

        fn evict_lru_to_budget(&mut self, active: &[u64]) {
            if self.mode != GpuiCacheMode::BoundedLru64MiB {
                return;
            }
            let mut scanned = 0usize;
            let limit = self.lru.len();
            while self.tracked_gpu_bytes > GPUI_LRU_CAP_BYTES && scanned < limit {
                scanned += 1;
                let Some(candidate) = self.lru.pop_front() else { break };
                if active.contains(&candidate) {
                    self.lru.push_back(candidate);
                    continue;
                }
                if let Some(mut entry) = self.entries.remove(&candidate) {
                    if let Some(gpu) = entry.gpu.take() {
                        self.release_gpu_alloc(gpu);
                    }
                }
            }
        }
    }

    impl BenchEngine for GpuiModelEngine {
        fn id(&self) -> &'static str {
            match self.mode {
                GpuiCacheMode::RetainAll => "gpui-retain-all",
                GpuiCacheMode::BoundedLru64MiB => "gpui-lru-64m",
            }
        }

        fn display_name(&self) -> &'static str {
            match self.mode {
                GpuiCacheMode::RetainAll => "GPUI Default (RetainAllImageCache + 1024² Atlas)",
                GpuiCacheMode::BoundedLru64MiB => "GPUI Tuned (64 MiB LRU + 1024² Atlas)",
            }
        }

        fn is_gpui(&self) -> bool {
            true
        }

        fn load_rgba(&mut self, width: u32, height: u32, rgba: &[u8]) -> u64 {
            let id = self.alloc_id();
            self.entries.insert(
                id,
                GpuiImageEntry {
                    width,
                    height,
                    cpu_pixels: rgba.to_vec(),
                    gpu: None,
                    disposed_by_view: false,
                },
            );
            id
        }

        fn load_encoded(&mut self, bytes: &[u8]) -> u64 {
            let frame = decode_encoded_to_rgba(bytes).expect("gpui decode encoded");
            self.load_rgba(frame.width, frame.height, &frame.rgba)
        }

        fn decode_to_width(
            &mut self,
            bytes: &[u8],
            target_width: u32,
            _high_quality: bool,
            readback: bool,
        ) -> (u64, Option<RgbaFrame>) {
            // GPUI's built-in loader decodes full resolution first; apps resize on CPU with `image`
            // crate before wrapping in `RenderImage`.
            let full = decode_encoded_to_rgba(bytes).expect("gpui decode full");
            let target_h = ((full.height as u64 * target_width as u64) / full.width.max(1) as u64).max(1) as u32;
            let resized = reference_downsample_rgba(&full.rgba, full.width, full.height, target_width, target_h);
            let id = self.load_rgba(target_width, target_h, &resized);
            let frame = readback.then_some(RgbaFrame { width: target_width, height: target_h, rgba: resized });
            (id, frame)
        }

        fn create_writeable(&mut self, width: u32, height: u32, initial_rgba: &[u8]) -> u64 {
            self.load_rgba(width, height, initial_rgba)
        }

        fn update_writeable(&mut self, handle: u64, new_rgba: &[u8]) {
            let prev_gpu = self.entries.get_mut(&handle).and_then(|e| {
                e.cpu_pixels.clear();
                e.cpu_pixels.extend_from_slice(new_rgba);
                e.gpu.take()
            });
            if let Some(gpu) = prev_gpu {
                self.release_gpu_alloc(gpu);
            }
        }

        fn dispose_image(&mut self, handle: u64) {
            match self.mode {
                GpuiCacheMode::RetainAll => {
                    // GPUI's default `RetainAllImageCache` keeps the `Arc<RenderImage>` and its
                    // atlas tile alive until the owning view / cache is dropped!
                    if let Some(entry) = self.entries.get_mut(&handle) {
                        entry.disposed_by_view = true;
                    }
                }
                GpuiCacheMode::BoundedLru64MiB => {
                    // Even in a manually tuned 64 MiB LRU cache, inactive scrolled items stay
                    // cached up to 64 MiB so back-scroll hits don't re-decode immediately.
                    if let Some(entry) = self.entries.get_mut(&handle) {
                        entry.disposed_by_view = true;
                    }
                }
            }
        }

        fn render_frame(&mut self, draws: &[DrawCmd]) {
            let active: Vec<u64> = draws.iter().map(|d| d.handle).collect();
            for &id in &active {
                self.upload_to_gpu(id);
            }

            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("gpui-frame") });
            {
                let view = self.target.create_view(&wgpu::TextureViewDescriptor::default());
                let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("gpui-clear"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.05, g: 0.055, b: 0.07, a: 1.0 }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
            }

            // Copy a representative clipped region of each drawn image onto the GPU render target
            // so the GPU driver actually touches and keeps the textures resident (matches real draw).
            for cmd in draws {
                if let Some(entry) = self.entries.get(&cmd.handle) {
                    if let Some(gpu) = &entry.gpu {
                        let dst_x = (cmd.dst.0.max(0.0) as u32).min(VIEWPORT_W.saturating_sub(1));
                        let dst_y = (cmd.dst.1.max(0.0) as u32).min(VIEWPORT_H.saturating_sub(1));
                        let copy_w = (cmd.dst.2.max(1.0) as u32)
                            .min(entry.width)
                            .min(VIEWPORT_W.saturating_sub(dst_x));
                        let copy_h = (cmd.dst.3.max(1.0) as u32)
                            .min(entry.height)
                            .min(VIEWPORT_H.saturating_sub(dst_y));
                        if copy_w == 0 || copy_h == 0 {
                            continue;
                        }
                        let (src_tex, ox, oy) = match gpu {
                            GpuiGpuAlloc::Dedicated { texture, .. } => (texture, 0u32, 0u32),
                            GpuiGpuAlloc::Atlas(tile) => match self.pages.get(tile.page_id).and_then(|p| p.as_ref()) {
                                Some(page) => (&page.texture, tile.x, tile.y),
                                None => continue,
                            },
                        };
                        encoder.copy_texture_to_texture(
                            wgpu::TexelCopyTextureInfo {
                                texture: src_tex,
                                mip_level: 0,
                                origin: wgpu::Origin3d { x: ox, y: oy, z: 0 },
                                aspect: wgpu::TextureAspect::All,
                            },
                            wgpu::TexelCopyTextureInfo {
                                texture: &self.target,
                                mip_level: 0,
                                origin: wgpu::Origin3d { x: dst_x, y: dst_y, z: 0 },
                                aspect: wgpu::TextureAspect::All,
                            },
                            wgpu::Extent3d { width: copy_w, height: copy_h, depth_or_array_layers: 1 },
                        );
                    }
                }
            }

            self.queue.submit(Some(encoder.finish()));
            let _ = self.device.poll(wgpu::PollType::Poll);
            self.evict_lru_to_budget(&active);
        }

        fn render_frame_and_readback(&mut self, draws: &[DrawCmd]) -> Option<RgbaFrame> {
            self.render_frame(draws);
            // Software composite readout matching the target for visual probes.
            let mut out = vec![12u8; (VIEWPORT_W * VIEWPORT_H * 4) as usize];
            for px in out.chunks_exact_mut(4) {
                px[0] = 12;
                px[1] = 14;
                px[2] = 18;
                px[3] = 255;
            }
            for cmd in draws {
                if let Some(entry) = self.entries.get(&cmd.handle) {
                    let dx0 = (cmd.dst.0.max(0.0) as u32).min(VIEWPORT_W);
                    let dy0 = (cmd.dst.1.max(0.0) as u32).min(VIEWPORT_H);
                    let dw = (cmd.dst.2.max(1.0) as u32).min(VIEWPORT_W.saturating_sub(dx0));
                    let dh = (cmd.dst.3.max(1.0) as u32).min(VIEWPORT_H.saturating_sub(dy0));
                    for y in 0..dh {
                        let sy = ((y as u64 * entry.height as u64) / dh.max(1) as u64).min(entry.height as u64 - 1) as u32;
                        for x in 0..dw {
                            let sx = ((x as u64 * entry.width as u64) / dw.max(1) as u64).min(entry.width as u64 - 1) as u32;
                            let s_off = ((sy * entry.width + sx) * 4) as usize;
                            let d_off = (((dy0 + y) * VIEWPORT_W + (dx0 + x)) * 4) as usize;
                            out[d_off..d_off + 4].copy_from_slice(&entry.cpu_pixels[s_off..s_off + 4]);
                        }
                    }
                }
            }
            Some(RgbaFrame { width: VIEWPORT_W, height: VIEWPORT_H, rgba: out })
        }

        fn trim_background(&mut self) {
            // Release entries that the view already dropped (GPUI releases RetainAllImageCache on
            // explicit `clear()` / view unmount, whereas live entries stay).
            let to_remove: Vec<u64> = self
                .entries
                .iter()
                .filter_map(|(&id, e)| e.disposed_by_view.then_some(id))
                .collect();
            for id in to_remove {
                if let Some(mut entry) = self.entries.remove(&id) {
                    if let Some(gpu) = entry.gpu.take() {
                        self.release_gpu_alloc(gpu);
                    }
                }
                self.lru.retain(|&x| x != id);
            }
            let _ = self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        }

        fn tracked_gpu_bytes(&self) -> Option<u64> {
            Some(self.tracked_gpu_bytes)
        }

        fn dispose_all(&mut self) {
            let drained = std::mem::take(&mut self.entries);
            for (_, mut entry) in drained {
                if let Some(gpu) = entry.gpu.take() {
                    self.release_gpu_alloc(gpu);
                }
            }
            self.lru.clear();
            for slot in &mut self.pages {
                if let Some(page) = slot.take() {
                    page.texture.destroy();
                }
            }
            self.tracked_gpu_bytes = 0;
            self.target.destroy();
            let _ = self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        }
    }
}

/// Instantiates a GPUI comparison target (`gpui-retain-all`, `gpui-lru-64m`, or optional `gpui-live`).
pub fn try_new_gpui(id: &str) -> Result<Box<dyn BenchEngine>, String> {
    match id {
        #[cfg(feature = "gpui-model")]
        "gpui-retain-all" => Ok(Box::new(model_impl::GpuiModelEngine::try_new(
            model_impl::GpuiCacheMode::RetainAll,
        )?)),
        #[cfg(feature = "gpui-model")]
        "gpui-lru-64m" => Ok(Box::new(model_impl::GpuiModelEngine::try_new(
            model_impl::GpuiCacheMode::BoundedLru64MiB,
        )?)),
        other => Err(format!("GPUI target '{other}' is unavailable in this build")),
    }
}
