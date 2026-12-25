//! Safe vs. raw-pointer scanline sweep benchmarks for [`PixelRegion`] against
//! Skia's `SkRegion` across three FerroUI frame workloads (#2494):
//!
//! 1. **1-8 dirty rects**: typical incremental UI frame updates (zero heap allocation).
//! 2. **32-128 scattered TreeDataGrid cell rects**: multi-cell live updates.
//! 3. **256+ overlapping R-Tree draw-op rects sliced against 1-4 NativeControlHost
//!    bounds**: overlay slicing / occlusion subtraction workloads.

use crate::harness::Registry;
use ferroui_base::{PixelPoint, PixelRect, PixelRegion, PixelRegionOp};
use skia_safe::region::RegionOp;
use skia_safe::{IRect, Region};
use std::cell::RefCell;
use std::hint::black_box;

struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Self(seed)
    }
    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 32) as u32
    }
    fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.next_u32() % (hi - lo) as u32) as i32
    }
}

pub struct PixelRegionBenchmark {
    // Workload (a): 8 dirty rects split into two 4-rect regions + batch list
    dirty8_rects: Vec<PixelRect>,
    dirty8_a: PixelRegion,
    dirty8_b: PixelRegion,
    // Workload (b): 128 scattered TreeDataGrid cell rects
    grid128_rects: Vec<PixelRect>,
    grid128_a: PixelRegion,
    grid128_b: PixelRegion,
    grid128_queries: Vec<PixelPoint>,
    // Workload (c): 256 overlapping R-Tree draw-op rects sliced against 4 NativeControlHost bounds
    rtree256_rects: Vec<PixelRect>,
    rtree256_region: PixelRegion,
    hosts4_region: PixelRegion,
    // Skia reference operands
    skia_grid128_a: Region,
    skia_grid128_b: Region,
    skia_rtree256: Region,
    skia_hosts4: Region,
    // Reusable scratch output to measure steady-state scanline sweep throughput
    scratch: RefCell<PixelRegion>,
    skia_scratch: RefCell<Region>,
}

impl PixelRegionBenchmark {
    pub fn new() -> Self {
        let mut rng = Lcg::new(0x00F3_0010_2494_0001);

        // (a) 8 scattered dirty rects in a 1920x1080 viewport.
        let mut dirty8_rects = Vec::with_capacity(8);
        for i in 0..8 {
            let x = (i * 220 + 20) % 1800;
            let y = (i * 130 + 16) % 980;
            dirty8_rects.push(PixelRect::new(x, y, 64, 28));
        }
        let dirty8_a = PixelRegion::from_rects(&dirty8_rects[..4]);
        let dirty8_b = PixelRegion::from_rects(&dirty8_rects[4..]);

        // (b) 128 scattered TreeDataGrid cells across a 40x16 virtual grid.
        let mut grid128_rects = Vec::with_capacity(128);
        for _ in 0..128 {
            let col = rng.range(0, 16);
            let row = rng.range(0, 40);
            grid128_rects.push(PixelRect::new(col * 110 + 4, row * 26 + 2, 102, 22));
        }
        let grid128_a = PixelRegion::from_rects(&grid128_rects[..64]);
        let grid128_b = PixelRegion::from_rects(&grid128_rects[64..]);
        let mut grid128_queries = Vec::with_capacity(64);
        for _ in 0..64 {
            grid128_queries.push(PixelPoint::new(rng.range(0, 1800), rng.range(0, 1080)));
        }

        // (c) 256 overlapping R-Tree draw-op rects + 4 NativeControlHost rects.
        let mut rtree256_rects = Vec::with_capacity(256);
        for _ in 0..256 {
            let x = rng.range(0, 1600);
            let y = rng.range(0, 900);
            let w = rng.range(24, 240);
            let h = rng.range(16, 120);
            rtree256_rects.push(PixelRect::new(x, y, w, h));
        }
        let rtree256_region = PixelRegion::from_rects(&rtree256_rects);
        let hosts4_rects = [
            PixelRect::new(60, 80, 720, 420),
            PixelRect::new(840, 80, 760, 420),
            PixelRect::new(60, 540, 720, 400),
            PixelRect::new(840, 540, 760, 400),
        ];
        let hosts4_region = PixelRegion::from_rects(&hosts4_rects);

        let to_skia = |reg: &PixelRegion| {
            let irects: Vec<IRect> = reg
                .ltrb_rects()
                .map(|r| IRect::new(r.left, r.top, r.right, r.bottom))
                .collect();
            let mut r = Region::new();
            r.set_rects(&irects);
            r
        };

        let skia_grid128_a = to_skia(&grid128_a);
        let skia_grid128_b = to_skia(&grid128_b);
        let skia_rtree256 = to_skia(&rtree256_region);
        let skia_hosts4 = to_skia(&hosts4_region);

        Self {
            dirty8_rects,
            dirty8_a,
            dirty8_b,
            grid128_rects,
            grid128_a,
            grid128_b,
            grid128_queries,
            rtree256_rects,
            rtree256_region,
            hosts4_region,
            skia_grid128_a,
            skia_grid128_b,
            skia_rtree256,
            skia_hosts4,
            scratch: RefCell::new(PixelRegion::new()),
            skia_scratch: RefCell::new(Region::new()),
        }
    }

    pub fn dirty8_from_rects(&self) {
        let r = PixelRegion::from_rects(black_box(&self.dirty8_rects));
        black_box(r.rect_count());
    }

    pub fn dirty8_union_safe(&self) {
        let mut out = self.scratch.borrow_mut();
        self.dirty8_a
            .op_into_safe(&self.dirty8_b, PixelRegionOp::Union, &mut out);
        black_box(out.rect_count());
    }

    pub fn dirty8_union_raw_ptr(&self) {
        let mut out = self.scratch.borrow_mut();
        self.dirty8_a
            .op_into_raw_ptr(&self.dirty8_b, PixelRegionOp::Union, &mut out);
        black_box(out.rect_count());
    }

    pub fn grid128_from_rects(&self) {
        let r = PixelRegion::from_rects(black_box(&self.grid128_rects));
        black_box(r.rect_count());
    }

    pub fn grid128_union_safe(&self) {
        let mut out = self.scratch.borrow_mut();
        self.grid128_a
            .op_into_safe(&self.grid128_b, PixelRegionOp::Union, &mut out);
        black_box(out.rect_count());
    }

    pub fn grid128_union_raw_ptr(&self) {
        let mut out = self.scratch.borrow_mut();
        self.grid128_a
            .op_into_raw_ptr(&self.grid128_b, PixelRegionOp::Union, &mut out);
        black_box(out.rect_count());
    }

    pub fn grid128_union_skia(&self) {
        let mut out = self.skia_scratch.borrow_mut();
        out.set_region(&self.skia_grid128_a);
        out.op_region(&self.skia_grid128_b, RegionOp::Union);
        black_box(out.is_empty());
    }

    pub fn grid128_contains_point(&self) {
        let mut hits = 0usize;
        for &pt in &self.grid128_queries {
            if self.grid128_a.contains_point(pt) {
                hits += 1;
            }
        }
        black_box(hits);
    }

    pub fn rtree256_from_rects(&self) {
        let r = PixelRegion::from_rects(black_box(&self.rtree256_rects));
        black_box(r.rect_count());
    }

    pub fn rtree256_slice_safe(&self) {
        let mut out = self.scratch.borrow_mut();
        self.rtree256_region.op_into_safe(
            &self.hosts4_region,
            PixelRegionOp::Intersect,
            &mut out,
        );
        black_box(out.rect_count());
        self.rtree256_region.op_into_safe(
            &self.hosts4_region,
            PixelRegionOp::Difference,
            &mut out,
        );
        black_box(out.rect_count());
    }

    pub fn rtree256_slice_raw_ptr(&self) {
        let mut out = self.scratch.borrow_mut();
        self.rtree256_region.op_into_raw_ptr(
            &self.hosts4_region,
            PixelRegionOp::Intersect,
            &mut out,
        );
        black_box(out.rect_count());
        self.rtree256_region.op_into_raw_ptr(
            &self.hosts4_region,
            PixelRegionOp::Difference,
            &mut out,
        );
        black_box(out.rect_count());
    }

    pub fn rtree256_slice_skia(&self) {
        let mut out = self.skia_scratch.borrow_mut();
        out.set_region(&self.skia_rtree256);
        out.op_region(&self.skia_hosts4, RegionOp::Intersect);
        black_box(out.is_empty());
        out.set_region(&self.skia_rtree256);
        out.op_region(&self.skia_hosts4, RegionOp::Difference);
        black_box(out.is_empty());
    }
}

pub fn register(registry: &mut Registry) {
    let mut class = registry.class("base", "PixelRegionBenchmark");
    class.benchmark("dirty8_from_rects", "", PixelRegionBenchmark::new, |b| {
        b.dirty8_from_rects()
    });
    class
        .benchmark("dirty8_union_safe", "", PixelRegionBenchmark::new, |b| {
            b.dirty8_union_safe()
        })
        .baseline();
    class.benchmark("dirty8_union_raw_ptr", "", PixelRegionBenchmark::new, |b| {
        b.dirty8_union_raw_ptr()
    });
    class.benchmark("grid128_from_rects", "", PixelRegionBenchmark::new, |b| {
        b.grid128_from_rects()
    });
    class.benchmark("grid128_union_safe", "", PixelRegionBenchmark::new, |b| {
        b.grid128_union_safe()
    });
    class.benchmark("grid128_union_raw_ptr", "", PixelRegionBenchmark::new, |b| {
        b.grid128_union_raw_ptr()
    });
    class.benchmark("grid128_union_skia", "", PixelRegionBenchmark::new, |b| {
        b.grid128_union_skia()
    });
    class.benchmark("grid128_contains_point", "", PixelRegionBenchmark::new, |b| {
        b.grid128_contains_point()
    });
    class.benchmark("rtree256_from_rects", "", PixelRegionBenchmark::new, |b| {
        b.rtree256_from_rects()
    });
    class.benchmark("rtree256_slice_safe", "", PixelRegionBenchmark::new, |b| {
        b.rtree256_slice_safe()
    });
    class.benchmark(
        "rtree256_slice_raw_ptr",
        "",
        PixelRegionBenchmark::new,
        |b| b.rtree256_slice_raw_ptr(),
    );
    class.benchmark("rtree256_slice_skia", "", PixelRegionBenchmark::new, |b| {
        b.rtree256_slice_skia()
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn pixel_region_benchmark() {
        crate::harness::smoke_class(super::register, "PixelRegionBenchmark");
    }
}
