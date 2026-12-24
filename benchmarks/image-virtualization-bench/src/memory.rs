//! Cross-platform physical memory & GPU VRAM telemetry.
//!
//! - **Linux**: parses `/proc/self/smaps_rollup` (`Pss`, `Rss`, `Private_Dirty`) and
//!   `/proc/self/status` (`VmRSS`, `VmHWM`) for true physical memory footprint.
//! - **macOS**: queries Mach `task_info(TASK_VM_INFO)` (`phys_footprint`, `resident_size`,
//!   `ledger_phys_footprint_peak`) and `MTLCreateSystemDefaultDevice().currentAllocatedSize`.
//! - **Windows**: queries `K32GetProcessMemoryInfo` (`WorkingSetSize`, `PeakWorkingSetSize`,
//!   `PagefileUsage`).

use serde::{Deserialize, Serialize};

/// Process physical memory snapshot in MiB.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct MemSnapshot {
    /// Primary physical footprint metric:
    /// - macOS: `phys_footprint` (Apple's unified CPU+GPU physical ledger)
    /// - Linux: `PSS` from `/proc/self/smaps_rollup` (falls back to `VmRSS`)
    /// - Windows: `PrivateUsage` / `PagefileUsage`
    pub phys_mib: f64,
    /// Resident Set Size (`VmRSS` / `resident_size` / `WorkingSetSize`).
    pub rss_mib: f64,
    /// OS-reported peak physical footprint / high-water mark (`VmHWM` / `ledger_phys_footprint_peak`).
    pub os_peak_mib: f64,
    /// Explicit GPU device allocation (`MTLDevice.currentAllocatedSize` on macOS,
    /// or tracked GPU image cache bytes when OS GPU query is unavailable).
    pub gpu_mib: f64,
}

impl MemSnapshot {
    /// Returns the delta above `baseline`, clamped at 0.0.
    pub fn delta_above(&self, baseline: &MemSnapshot) -> MemSnapshot {
        MemSnapshot {
            phys_mib: (self.phys_mib - baseline.phys_mib).max(0.0),
            rss_mib: (self.rss_mib - baseline.rss_mib).max(0.0),
            os_peak_mib: (self.os_peak_mib - baseline.os_peak_mib).max(0.0),
            gpu_mib: (self.gpu_mib - baseline.gpu_mib).max(0.0),
        }
    }
}

/// Platform memory probe handle.
pub struct MemoryProbe {
    #[cfg(target_os = "macos")]
    mtl_device: *mut std::ffi::c_void,
}

impl MemoryProbe {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "macos")]
            mtl_device: macos::system_metal_device(),
        }
    }

    /// Runs `f` inside an Objective-C `@autoreleasepool` on macOS (no-op elsewhere) so Metal
    /// command buffers and temporary objects release immediately at frame end.
    pub fn frame_scope<R>(&self, f: impl FnOnce() -> R) -> R {
        #[cfg(target_os = "macos")]
        {
            macos::autorelease_pool(f)
        }
        #[cfg(not(target_os = "macos"))]
        {
            f()
        }
    }

    /// Captures a live OS memory snapshot; `tracked_gpu_bytes` supplements GPU VRAM when the OS
    /// does not expose a unified `MTLDevice.currentAllocatedSize` counter.
    pub fn capture(&self, tracked_gpu_bytes: Option<u64>) -> MemSnapshot {
        #[cfg(target_os = "macos")]
        {
            let mut snap = macos::capture(self.mtl_device);
            if snap.gpu_mib <= 0.0 {
                if let Some(bytes) = tracked_gpu_bytes {
                    snap.gpu_mib = bytes as f64 / (1024.0 * 1024.0);
                }
            }
            snap
        }
        #[cfg(target_os = "linux")]
        {
            linux::capture(tracked_gpu_bytes)
        }
        #[cfg(windows)]
        {
            windows_impl::capture(tracked_gpu_bytes)
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
        {
            MemSnapshot {
                gpu_mib: tracked_gpu_bytes.unwrap_or(0) as f64 / (1024.0 * 1024.0),
                ..Default::default()
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::MemSnapshot;

    fn parse_kb_field(content: &str, prefix: &str) -> Option<u64> {
        for line in content.lines() {
            if let Some(rest) = line.strip_prefix(prefix) {
                let value = rest.split_whitespace().next()?.parse::<u64>().ok()?;
                return Some(value);
            }
        }
        None
    }

    pub fn capture(tracked_gpu_bytes: Option<u64>) -> MemSnapshot {
        let mut pss_kb = None;
        let mut rss_kb = None;
        if let Ok(smaps) = std::fs::read_to_string("/proc/self/smaps_rollup") {
            pss_kb = parse_kb_field(&smaps, "Pss:");
            rss_kb = parse_kb_field(&smaps, "Rss:");
        }
        let mut hwm_kb = None;
        if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
            if rss_kb.is_none() {
                rss_kb = parse_kb_field(&status, "VmRSS:");
            }
            hwm_kb = parse_kb_field(&status, "VmHWM:");
        }
        let rss_mib = rss_kb.unwrap_or(0) as f64 / 1024.0;
        let phys_mib = pss_kb.map(|k| k as f64 / 1024.0).unwrap_or(rss_mib);
        let os_peak_mib = hwm_kb.map(|k| k as f64 / 1024.0).unwrap_or(rss_mib);
        let gpu_mib = tracked_gpu_bytes.unwrap_or(0) as f64 / (1024.0 * 1024.0);
        MemSnapshot { phys_mib, rss_mib, os_peak_mib, gpu_mib }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::MemSnapshot;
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

    pub fn system_metal_device() -> *mut c_void {
        unsafe { MTLCreateSystemDefaultDevice() }
    }

    fn metal_allocated_bytes(device: *mut c_void) -> u64 {
        if device.is_null() {
            return 0;
        }
        unsafe {
            let sel = sel_registerName(c"currentAllocatedSize".as_ptr());
            let f: unsafe extern "C" fn(*mut c_void, *const c_void) -> u64 =
                std::mem::transmute(objc_msgSend as *const ());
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
            os_peak_mib: info.ledger_phys_footprint_peak.max(info.phys_footprint as i64) as f64 / MIB,
            gpu_mib: mtl as f64 / MIB,
        }
    }
}

#[cfg(windows)]
mod windows_impl {
    use super::MemSnapshot;
    use std::ffi::c_void;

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

    pub fn capture(tracked_gpu_bytes: Option<u64>) -> MemSnapshot {
        let mut counters = ProcessMemoryCountersEx {
            cb: std::mem::size_of::<ProcessMemoryCountersEx>() as u32,
            ..Default::default()
        };
        unsafe {
            let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb);
        }
        const MIB: f64 = 1024.0 * 1024.0;
        MemSnapshot {
            phys_mib: counters.private_usage.max(counters.pagefile_usage) as f64 / MIB,
            rss_mib: counters.working_set_size as f64 / MIB,
            os_peak_mib: counters.peak_working_set_size as f64 / MIB,
            gpu_mib: tracked_gpu_bytes.unwrap_or(0) as f64 / MIB,
        }
    }
}
