//! Multi-backend image handling, GPU VRAM lifecycle, and virtualized scrolling stress harness.
//!
//! Runs each backend in an isolated child subprocess so macOS `phys_footprint`, Linux PSS/RSS,
//! Windows private working set, and Metal `MTLDevice.currentAllocatedSize` measurements are
//! completely isolated and apples-to-apples. Supports Metal offscreen on macOS and Vulkan
//! `VK_EXT_headless_surface` offscreen across macOS, Linux, and Windows (#2412).
//!
//! Run with:
//! ```sh
//! cargo run --release \
//!   -p ferroui-render-backends-comparison --features progpu,progpu-rust \
//!   --example image_gpu_memory_harness
//! ```

use ferroui_base::media::imaging::BitmapInterpolationMode;
use ferroui_base::media::{Color, RenderOptions};
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{
    AlphaFormat, IPlatformGraphicsContext, IPlatformRenderInterface, IPlatformRenderInterfaceContext, IRenderTarget,
    MemoryTrimLevel, PixelFormat, RenderTargetSceneInfo, SharedBitmapImpl,
};
use ferroui_base::rendering::composition::drawing::RenderDataStream;
use ferroui_base::rendering::composition::CompositionTransparencyLevel;
use ferroui_base::utilities::RefCountable;
use ferroui_base::{PixelSize, Rect, Vector};
use ferroui_vello::{VelloOptions, VelloRenderingMode};
use std::collections::VecDeque;
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

#[cfg(target_os = "macos")]
mod mac_diag {
    use std::ffi::c_void;

    const TASK_VM_INFO: i32 = 22;

    #[repr(C)]
    #[derive(Default)]
    struct TaskVmInfoData {
        virtual_size: u64,
        region_count: i32,
        page_size: i32,
        resident_size: u64,
        resident_size_peak: u64,
        device: u64,
        device_peak: u64,
        internal: u64,
        internal_peak: u64,
        external: u64,
        external_peak: u64,
        reusable: u64,
        reusable_peak: u64,
        purgeable_volatile_pmap: u64,
        purgeable_volatile_resident: u64,
        purgeable_volatile_virtual: u64,
        compressed: u64,
        compressed_peak: u64,
        compressed_lifetime: u64,
        phys_footprint: u64,
        min_address: u64,
        max_address: u64,
        ledger_phys_footprint_peak: i64,
        ledger_purgeable_nonvolatile: i64,
        ledger_purgeable_novolatile_compressed: i64,
        ledger_purgeable_volatile: i64,
        ledger_purgeable_volatile_compressed: i64,
        ledger_tag_network_nonvolatile: i64,
        ledger_tag_network_nonvolatile_compressed: i64,
        ledger_tag_network_volatile: i64,
        ledger_tag_network_volatile_compressed: i64,
        ledger_tag_media_footprint: i64,
        ledger_tag_media_footprint_compressed: i64,
        ledger_tag_graphics_footprint: i64,
        ledger_tag_graphics_footprint_compressed: i64,
        ledger_tag_neural_footprint: i64,
        ledger_tag_neural_footprint_compressed: i64,
        limit_bytes_remaining: u64,
        decompressions: i32,
        ledger_swapins: i64,
        ledger_tag_neural_nofootprint_total: i64,
        ledger_tag_neural_nofootprint_compressed: i64,
    }

    #[link(name = "System")]
    unsafe extern "C" {
        fn mach_task_self() -> u32;
        fn task_info(target_task: u32, flavor: i32, info: *mut TaskVmInfoData, count: *mut u32) -> i32;
    }

    #[link(name = "Metal", kind = "framework")]
    unsafe extern "C" {
        fn MTLCreateSystemDefaultDevice() -> *mut c_void;
    }

    #[link(name = "objc")]
    unsafe extern "C" {
        fn sel_registerName(name: *const i8) -> *const c_void;
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
        fn objc_msgSend();
    }

    pub struct MemSnapshot {
        pub phys_mib: f64,
        pub rss_mib: f64,
        pub mtl_mib: f64,
    }

    pub fn system_metal_device() -> *mut c_void {
        unsafe { MTLCreateSystemDefaultDevice() }
    }

    pub fn metal_allocated_bytes(device: *mut c_void) -> u64 {
        if device.is_null() {
            return 0;
        }
        unsafe {
            let sel = sel_registerName(c"currentAllocatedSize".as_ptr());
            let f: unsafe extern "C" fn(*mut c_void, *const c_void) -> u64 = std::mem::transmute(objc_msgSend as *const ());
            f(device, sel)
        }
    }

    pub fn autorelease_pool<R>(f: impl FnOnce() -> R) -> R {
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let result = f();
            objc_autoreleasePoolPop(pool);
            result
        }
    }

    pub fn capture(mtl_device: *mut c_void) -> MemSnapshot {
        let mut info = TaskVmInfoData::default();
        let mut count = (std::mem::size_of::<TaskVmInfoData>() / std::mem::size_of::<u32>()) as u32;
        unsafe {
            let kr = task_info(mach_task_self(), TASK_VM_INFO, &mut info, &mut count);
            if kr != 0 {
                count = 42;
                let _ = task_info(mach_task_self(), TASK_VM_INFO, &mut info, &mut count);
            }
        }
        let mtl = metal_allocated_bytes(mtl_device);
        const MIB: f64 = 1024.0 * 1024.0;
        MemSnapshot {
            phys_mib: info.phys_footprint as f64 / MIB,
            rss_mib: info.resident_size as f64 / MIB,
            mtl_mib: mtl as f64 / MIB,
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod mac_diag {
    use std::ffi::c_void;
    pub struct MemSnapshot {
        pub phys_mib: f64,
        pub rss_mib: f64,
        pub mtl_mib: f64,
    }
    pub fn system_metal_device() -> *mut c_void {
        std::ptr::null_mut()
    }
    pub fn autorelease_pool<R>(f: impl FnOnce() -> R) -> R {
        f()
    }

    #[cfg(target_os = "linux")]
    fn parse_kb(content: &str, prefix: &str) -> Option<u64> {
        content
            .lines()
            .find_map(|line| line.strip_prefix(prefix)?.split_whitespace().next()?.parse::<u64>().ok())
    }

    #[cfg(target_os = "linux")]
    pub fn capture(_: *mut c_void) -> MemSnapshot {
        let mut pss_kb = None;
        let mut rss_kb = None;
        if let Ok(smaps) = std::fs::read_to_string("/proc/self/smaps_rollup") {
            pss_kb = parse_kb(&smaps, "Pss:");
            rss_kb = parse_kb(&smaps, "Rss:");
        }
        if rss_kb.is_none() {
            if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
                rss_kb = parse_kb(&status, "VmRSS:");
            }
        }
        let rss_mib = rss_kb.unwrap_or(0) as f64 / 1024.0;
        let phys_mib = pss_kb.map(|kb| kb as f64 / 1024.0).unwrap_or(rss_mib);
        MemSnapshot { phys_mib, rss_mib, mtl_mib: 0.0 }
    }

    #[cfg(windows)]
    pub fn capture(_: *mut c_void) -> MemSnapshot {
        #[repr(C)]
        #[derive(Default)]
        struct ProcessMemoryCountersEx {
            cb: u32,
            page_fault_count: u32,
            peak_working_set_size: usize,
            working_set_size: usize,
            quota_peak_paged_pool_usage: usize,
            quota_paged_pool_usage: usize,
            quota_peak_non_paged_pool_usage: usize,
            quota_non_paged_pool_usage: usize,
            pagefile_usage: usize,
            peak_pagefile_usage: usize,
            private_usage: usize,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut c_void;
            fn K32GetProcessMemoryInfo(process: *mut c_void, ppsmem: *mut ProcessMemoryCountersEx, cb: u32) -> i32;
        }
        let mut c = ProcessMemoryCountersEx {
            cb: std::mem::size_of::<ProcessMemoryCountersEx>() as u32,
            ..Default::default()
        };
        unsafe {
            let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb);
        }
        const MIB: f64 = 1024.0 * 1024.0;
        MemSnapshot {
            phys_mib: c.private_usage.max(c.pagefile_usage) as f64 / MIB,
            rss_mib: c.working_set_size as f64 / MIB,
            mtl_mib: 0.0,
        }
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    pub fn capture(_: *mut c_void) -> MemSnapshot {
        MemSnapshot { phys_mib: 0.0, rss_mib: 0.0, mtl_mib: 0.0 }
    }
}

fn print_snap(label: &str, s: &mac_diag::MemSnapshot) {
    println!(
        "  {label:<48} | phys={:7.1} MiB | rss={:7.1} MiB | mtl={:7.1} MiB",
        s.phys_mib, s.rss_mib, s.mtl_mib
    );
}

fn make_rgba_bitmap(
    iface: &dyn IPlatformRenderInterface,
    width: i32,
    height: i32,
    seed: u32,
) -> Arc<SharedBitmapImpl> {
    let stride = width * 4;
    let mut data = vec![0u8; (stride * height) as usize];
    let r = ((seed * 37) & 0xFF) as u8;
    let g = ((seed * 73) & 0xFF) as u8;
    let b = ((seed * 19) & 0xFF) as u8;
    // Touch every 4 KiB page so OS commits real physical pages.
    for i in (0..data.len()).step_by(1024) {
        data[i] = r ^ (i as u8);
        if i + 3 < data.len() {
            data[i + 1] = g;
            data[i + 2] = b;
            data[i + 3] = 255;
        }
    }
    iface.load_bitmap_from_pixels(
        PixelFormat::RGBA8888,
        AlphaFormat::Premul,
        &data,
        PixelSize::new(width, height),
        Vector::new(96.0, 96.0),
        stride,
    )
}

struct HarnessBackend {
    name: &'static str,
    iface: Rc<dyn IPlatformRenderInterface>,
    context: Rc<dyn IPlatformRenderInterfaceContext>,
    target: Rc<dyn IRenderTarget>,
    scene_info: RenderTargetSceneInfo,
    // Kept alive for the duration of the backend run when using OffscreenVulkanGraphics.
    _vulkan_graphics: Option<Arc<ferroui_vulkan::offscreen::OffscreenVulkanGraphics>>,
}

fn create_vulkan_skia_backend(
    label: &'static str,
    skia_vulkan_mode: &str,
    size: PixelSize,
    scene_info: RenderTargetSceneInfo,
) -> Option<HarnessBackend> {
    use ferroui_base::platform::IPlatformGraphics;
    use ferroui_vulkan::offscreen::{OffscreenFramePresentation, OffscreenVulkanGraphics, OffscreenVulkanSurface};

    let graphics = match OffscreenVulkanGraphics::try_new_with_reason() {
        Ok(graphics) => graphics,
        Err(reason) => {
            eprintln!("Vulkan offscreen unavailable for {label}: {reason}");
            return None;
        }
    };
    // SAFETY: called inside isolated single-threaded child harness process before Skia GPU context init.
    unsafe { std::env::set_var("FERROUI_SKIA_VULKAN", skia_vulkan_mode) };
    let iface: Rc<dyn IPlatformRenderInterface> = Rc::new(ferroui_skia::PlatformRenderInterface::default());
    let vk_context: Rc<dyn IPlatformGraphicsContext> = graphics.create_context();
    let context = iface.create_backend_context(Some(vk_context));
    let surface: Arc<dyn IPlatformRenderSurface> =
        OffscreenVulkanSurface::with_presentation(size, 1.0, OffscreenFramePresentation::Drawn, None);
    let target = context.create_render_target(&[surface]);
    Some(HarnessBackend {
        name: label,
        iface,
        context,
        target,
        scene_info,
        _vulkan_graphics: Some(graphics),
    })
}

fn create_layer_backend(
    label: &'static str,
    iface: Rc<dyn IPlatformRenderInterface>,
    size: PixelSize,
    scene_info: RenderTargetSceneInfo,
) -> HarnessBackend {
    let context = iface.create_backend_context(None);
    let layer = context.create_offscreen_render_target(size, Vector::new(1.0, 1.0), true);
    let target: Rc<dyn IRenderTarget> = Rc::new(LayerRenderTarget(layer));
    HarnessBackend { name: label, iface, context, target, scene_info, _vulkan_graphics: None }
}

#[cfg(target_os = "macos")]
fn create_backend(name: &str) -> Option<HarnessBackend> {
    use ferroui_metal::offscreen::{OffscreenFramePresentation, OffscreenMetalDevice, OffscreenMetalSurface};

    let size = PixelSize::new(1280, 720);
    let scene_info = RenderTargetSceneInfo::new(size, 1.0, CompositionTransparencyLevel::None);

    match name {
        "skia-vulkan-graphite" => {
            return create_vulkan_skia_backend("Skia Graphite (Vulkan)", "graphite", size, scene_info);
        }
        "skia-vulkan-ganesh" => {
            return create_vulkan_skia_backend("Skia Ganesh (Vulkan)", "ganesh", size, scene_info);
        }
        "skia-raster" => {
            return Some(create_layer_backend(
                "Skia Raster (CPU)",
                Rc::new(ferroui_skia::PlatformRenderInterface::default()),
                size,
                scene_info,
            ));
        }
        _ => {}
    }

    let (label, iface, use_metal_device): (&'static str, Rc<dyn IPlatformRenderInterface>, bool) = match name {
        "skia-graphite" => ("Skia Graphite (Metal)", Rc::new(ferroui_skia::PlatformRenderInterface::default()), true),
        "vello-hybrid" => (
            "Vello Hybrid (wgpu Metal)",
            Rc::new(ferroui_vello::PlatformRenderInterface::new(VelloOptions::with_rendering_mode(
                VelloRenderingMode::Hybrid,
            ))),
            true,
        ),
        "vello-gpu" => (
            "Vello GPU (wgpu Metal)",
            Rc::new(ferroui_vello::PlatformRenderInterface::new(VelloOptions::with_rendering_mode(
                VelloRenderingMode::Gpu,
            ))),
            true,
        ),
        "vello-cpu" => (
            "Vello CPU",
            Rc::new(ferroui_vello::PlatformRenderInterface::new(VelloOptions::with_rendering_mode(
                VelloRenderingMode::Cpu,
            ))),
            false,
        ),
        #[cfg(feature = "progpu")]
        "progpu" => ("ProGPU C++ Native (Metal)", Rc::new(ferroui_progpu::ProGpuPlatformRenderInterface::new()), true),
        #[cfg(feature = "progpu-rust")]
        "progpu-rust" => {
            ("ProGPU.Rust (wgpu31 Metal)", Rc::new(ferroui_progpu_rust::ProGpuPlatformRenderInterface::new()), true)
        }
        _ => return None,
    };

    if !use_metal_device {
        return Some(create_layer_backend(label, iface, size, scene_info));
    }

    let device = OffscreenMetalDevice::try_new()?;
    let graphics: Rc<dyn IPlatformGraphicsContext> = device;
    let context = iface.create_backend_context(Some(graphics));
    let surface: Arc<dyn IPlatformRenderSurface> =
        OffscreenMetalSurface::new(size, 1.0, OffscreenFramePresentation::Drawn, None);
    let target = context.create_render_target(&[surface]);
    Some(HarnessBackend { name: label, iface, context, target, scene_info, _vulkan_graphics: None })
}

#[cfg(not(target_os = "macos"))]
fn create_backend(name: &str) -> Option<HarnessBackend> {
    let size = PixelSize::new(1280, 720);
    let scene_info = RenderTargetSceneInfo::new(size, 1.0, CompositionTransparencyLevel::None);

    match name {
        "skia-graphite" | "skia-vulkan-graphite" => {
            create_vulkan_skia_backend("Skia Graphite (Vulkan)", "graphite", size, scene_info)
        }
        "skia-ganesh" | "skia-vulkan-ganesh" => {
            create_vulkan_skia_backend("Skia Ganesh (Vulkan)", "ganesh", size, scene_info)
        }
        "skia-raster" => Some(create_layer_backend(
            "Skia Raster (CPU)",
            Rc::new(ferroui_skia::PlatformRenderInterface::default()),
            size,
            scene_info,
        )),
        "vello-hybrid" => Some(create_layer_backend(
            "Vello Hybrid (wgpu)",
            Rc::new(ferroui_vello::PlatformRenderInterface::new(VelloOptions::with_rendering_mode(
                VelloRenderingMode::Hybrid,
            ))),
            size,
            scene_info,
        )),
        "vello-gpu" => Some(create_layer_backend(
            "Vello GPU (wgpu)",
            Rc::new(ferroui_vello::PlatformRenderInterface::new(VelloOptions::with_rendering_mode(
                VelloRenderingMode::Gpu,
            ))),
            size,
            scene_info,
        )),
        "vello-cpu" => Some(create_layer_backend(
            "Vello CPU",
            Rc::new(ferroui_vello::PlatformRenderInterface::new(VelloOptions::with_rendering_mode(
                VelloRenderingMode::Cpu,
            ))),
            size,
            scene_info,
        )),
        #[cfg(feature = "progpu")]
        "progpu" => Some(create_layer_backend(
            "ProGPU C++ Native",
            Rc::new(ferroui_progpu::ProGpuPlatformRenderInterface::new()),
            size,
            scene_info,
        )),
        #[cfg(feature = "progpu-rust")]
        "progpu-rust" => Some(create_layer_backend(
            "ProGPU.Rust (wgpu31)",
            Rc::new(ferroui_progpu_rust::ProGpuPlatformRenderInterface::new()),
            size,
            scene_info,
        )),
        _ => None,
    }
}

struct LayerRenderTarget(Rc<dyn ferroui_base::platform::IDrawingContextLayerImpl>);

impl IRenderTarget for LayerRenderTarget {
    fn properties(&self) -> ferroui_base::platform::RenderTargetProperties {
        ferroui_base::platform::RenderTargetProperties::default()
    }

    fn create_drawing_context(
        &self,
        _scene_info: &RenderTargetSceneInfo,
    ) -> (Box<dyn ferroui_base::platform::IDrawingContextImpl>, ferroui_base::platform::RenderTargetDrawingContextProperties)
    {
        (self.0.create_drawing_context(), Default::default())
    }

    fn dispose(&self) {
        self.0.dispose();
    }
}

fn draw_empty_frames(b: &HarnessBackend, count: usize) {
    for _ in 0..count {
        mac_diag::autorelease_pool(|| {
            let (mut dc, _) = b.target.create_drawing_context(&b.scene_info);
            dc.clear(Color::from_rgb(0, 0, 0));
            dc.dispose();
        });
    }
}

fn run_backend_suite(name: &str) {
    let Some(b) = create_backend(name) else {
        eprintln!("Backend '{name}' unavailable or not built.");
        return;
    };

    {
        let mtl = mac_diag::system_metal_device();
        println!("=== BACKEND: {} ===", b.name);
        draw_empty_frames(&b, 2);
        print_snap("Baseline (after 2 warmup frames)", &mac_diag::capture(mtl));

        // --- Scenario A: 120 x 1024x1024 (480 MiB) Draw (HighQuality downscale) -> Dispose + Drop -> Empty frames ---
        println!("  [A] 120 x 1024x1024 (480 MiB) HighQuality downscale -> Dispose + Drop:");
        let mut live: Vec<Arc<SharedBitmapImpl>> = Vec::with_capacity(120);
        let mut opts_hq = RenderOptions::default();
        opts_hq.bitmap_interpolation_mode = BitmapInterpolationMode::HighQuality;

        let t_load = Instant::now();
        for i in 0..120u32 {
            let bmp = make_rgba_bitmap(&*b.iface, 1024, 1024, i + 1);
            mac_diag::autorelease_pool(|| {
                let (mut dc, _) = b.target.create_drawing_context(&b.scene_info);
                dc.clear(Color::from_rgb(0, 0, 0));
                dc.push_render_options(opts_hq);
                dc.draw_bitmap(&*bmp, 1.0, Rect::new(0.0, 0.0, 1024.0, 1024.0), Rect::new(0.0, 0.0, 256.0, 256.0));
                dc.pop_render_options();
                dc.dispose();
            });
            live.push(bmp);
        }
        println!("    120 load+draw frames: {:.2} ms/frame", t_load.elapsed().as_secs_f64() * 1000.0 / 120.0);
        print_snap("A1: All 120 images drawn & alive (HQ)", &mac_diag::capture(mtl));

        for bmp in live.drain(..) {
            bmp.dispose();
            drop(bmp);
        }
        print_snap("A2: Immediately after dispose()+drop() all 120", &mac_diag::capture(mtl));

        draw_empty_frames(&b, 10);
        print_snap("A3: After 10 empty frames", &mac_diag::capture(mtl));

        draw_empty_frames(&b, 120);
        print_snap("A4: After 130 total empty frames", &mac_diag::capture(mtl));

        b.context.trim_memory(MemoryTrimLevel::Background);
        draw_empty_frames(&b, 2);
        print_snap("A5: After trim_memory(Background)", &mac_diag::capture(mtl));

        // --- Scenario B: Virtualized Scroll (12 visible x 1024x1024 = 48 MiB active, 120 scroll steps) ---
        println!("  [B] Virtualized Scroll (12 visible x 1024x1024 = 48 MiB working set, 120 scroll steps, LowQuality):");
        let mut opts_lq = RenderOptions::default();
        opts_lq.bitmap_interpolation_mode = BitmapInterpolationMode::LowQuality;

        let mut window: VecDeque<Arc<SharedBitmapImpl>> = VecDeque::with_capacity(12);
        for i in 0..12u32 {
            window.push_back(make_rgba_bitmap(&*b.iface, 1024, 1024, 1000 + i));
        }

        // Steady 20 frames on same 12 visible images
        let t_steady = Instant::now();
        for _ in 0..20 {
            mac_diag::autorelease_pool(|| {
                let (mut dc, _) = b.target.create_drawing_context(&b.scene_info);
                dc.clear(Color::from_rgb(0, 0, 0));
                dc.push_render_options(opts_lq);
                for (idx, bmp) in window.iter().enumerate() {
                    let x = (idx % 4) as f64 * 320.0;
                    let y = (idx / 4) as f64 * 240.0;
                    dc.draw_bitmap(&**bmp, 1.0, Rect::new(0.0, 0.0, 1024.0, 1024.0), Rect::new(x, y, 320.0, 240.0));
                }
                dc.pop_render_options();
                dc.dispose();
            });
        }
        let steady_ms = t_steady.elapsed().as_secs_f64() * 1000.0 / 20.0;

        // Scroll 120 steps (drop 1 leaving, load 1 entering)
        let t_scroll = Instant::now();
        for step in 0..120u32 {
            if let Some(old) = window.pop_front() {
                old.dispose();
                drop(old);
            }
            window.push_back(make_rgba_bitmap(&*b.iface, 1024, 1024, 2000 + step));
            mac_diag::autorelease_pool(|| {
                let (mut dc, _) = b.target.create_drawing_context(&b.scene_info);
                dc.clear(Color::from_rgb(0, 0, 0));
                dc.push_render_options(opts_lq);
                for (idx, bmp) in window.iter().enumerate() {
                    let x = (idx % 4) as f64 * 320.0;
                    let y = (idx / 4) as f64 * 240.0;
                    dc.draw_bitmap(&**bmp, 1.0, Rect::new(0.0, 0.0, 1024.0, 1024.0), Rect::new(x, y, 320.0, 240.0));
                }
                dc.pop_render_options();
                dc.dispose();
            });
        }
        let scroll_ms = t_scroll.elapsed().as_secs_f64() * 1000.0 / 120.0;
        println!("    Steady 20f: {steady_ms:.2} ms/frame | Scroll 120 steps: {scroll_ms:.2} ms/step");
        print_snap("B1: End of scroll (12 live)", &mac_diag::capture(mtl));

        while let Some(old) = window.pop_front() {
            old.dispose();
            drop(old);
        }
        draw_empty_frames(&b, 5);
        print_snap("B2: After closing page (0 live + 5 empty f)", &mac_diag::capture(mtl));

        // --- Scenario C: >128 Simultaneous Visible Images (140 x 256x256 = 35 MiB total) ---
        println!("  [C] >128 Simultaneous Visible Images (140 x 256x256 = 35 MiB, 15 steady frames):");
        let mut grid: Vec<Arc<SharedBitmapImpl>> = Vec::with_capacity(140);
        for i in 0..140u32 {
            grid.push(make_rgba_bitmap(&*b.iface, 256, 256, 5000 + i));
        }
        // Frame 0 (cold upload)
        let t_cold = Instant::now();
        mac_diag::autorelease_pool(|| {
            let (mut dc, _) = b.target.create_drawing_context(&b.scene_info);
            dc.clear(Color::from_rgb(0, 0, 0));
            dc.push_render_options(opts_lq);
            for (idx, bmp) in grid.iter().enumerate() {
                let x = (idx % 14) as f64 * 90.0;
                let y = (idx / 14) as f64 * 70.0;
                dc.draw_bitmap(&**bmp, 1.0, Rect::new(0.0, 0.0, 256.0, 256.0), Rect::new(x, y, 88.0, 68.0));
            }
            dc.pop_render_options();
            dc.dispose();
        });
        let cold_ms = t_cold.elapsed().as_secs_f64() * 1000.0;

        // Frames 1..15 (steady state — tests 128-slot cliff thrashing!)
        let t_hot = Instant::now();
        for _ in 0..15 {
            mac_diag::autorelease_pool(|| {
                let (mut dc, _) = b.target.create_drawing_context(&b.scene_info);
                dc.clear(Color::from_rgb(0, 0, 0));
                dc.push_render_options(opts_lq);
                for (idx, bmp) in grid.iter().enumerate() {
                    let x = (idx % 14) as f64 * 90.0;
                    let y = (idx / 14) as f64 * 70.0;
                    dc.draw_bitmap(&**bmp, 1.0, Rect::new(0.0, 0.0, 256.0, 256.0), Rect::new(x, y, 88.0, 68.0));
                }
                dc.pop_render_options();
                dc.dispose();
            });
        }
        let hot_ms = t_hot.elapsed().as_secs_f64() * 1000.0 / 15.0;
        println!("    140 images: cold={cold_ms:.2} ms | steady(15f)={hot_ms:.2} ms/frame");
        print_snap("C1: 140 images alive after 15 steady frames", &mac_diag::capture(mtl));

        for bmp in grid.drain(..) {
            bmp.dispose();
            drop(bmp);
        }
        draw_empty_frames(&b, 5);
        print_snap("C2: After dropping 140 images + 5 empty f", &mac_diag::capture(mtl));

        b.target.dispose();
        b.context.dispose();
        drop(b);
        print_snap("After context.dispose() + drop", &mac_diag::capture(mtl));
        println!();
    }
}

fn run_core_composition_checks() {
    println!("=== CORE COMPOSITION & RENDER DATA CHECKS ===");
    let skia = ferroui_skia::PlatformRenderInterface::default();
    let raw = make_rgba_bitmap(&skia, 64, 64, 42);
    let raw_clone = raw.clone();
    let rc_bmp = RefCountable::create(raw, move || raw_clone.dispose());

    let mut s1 = RenderDataStream::new();
    s1.draw_bitmap(Some(rc_bmp.clone_ref()), 1.0, Rect::new(0.0, 0.0, 64.0, 64.0), Rect::new(0.0, 0.0, 64.0, 64.0));
    s1.draw_bitmap(Some(rc_bmp.clone_ref()), 1.0, Rect::new(0.0, 0.0, 64.0, 64.0), Rect::new(64.0, 0.0, 64.0, 64.0));
    let dedup_count = s1.resource_count();
    println!("  [Core-1] 2x draw_bitmap with SAME Bitmap -> RenderDataStream.resource_count() = {dedup_count} (expected 1 when deduplicated)");
    println!();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--backend" {
        run_backend_suite(&args[2]);
        return;
    }

    println!("=========================================================================");
    println!("FERROUI MULTI-BACKEND IMAGE & GPU MEMORY STRESS HARNESS");
    println!("=========================================================================");
    run_core_composition_checks();

    let exe = std::env::current_exe().expect("current_exe");
    let backends = [
        "skia-graphite",
        #[cfg(not(target_os = "macos"))]
        "skia-ganesh",
        "vello-hybrid",
        "vello-gpu",
        "vello-cpu",
        #[cfg(feature = "progpu")]
        "progpu",
        #[cfg(feature = "progpu-rust")]
        "progpu-rust",
    ];
    for backend in backends {
        let status = Command::new(&exe)
            .args(["--backend", backend])
            .status()
            .expect("spawn child backend harness");
        if !status.success() {
            eprintln!("Backend '{backend}' exited with status {status}");
        }
    }
}
