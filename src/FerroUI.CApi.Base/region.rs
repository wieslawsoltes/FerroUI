//! Area-gated C ABI slice helpers for [`PixelRegion`] (#2495, #2118, #2260).
//!
//! Compiled only when the optional `region` feature of `ferroui-capi-base`
//! (`area-region` on `ferroui-capi-app`) is selected, so applications and
//! manifests that do not use region rectangle-slice extraction link +0 B of
//! this module. Standard `PixelRegion` value/boolean/query exports are
//! generated in `crate::generated`.

use crate::memory::{self, FerroSlice};
use crate::opaque;
use ferroui_base::{PixelRect, PixelRegion};
use ferroui_capi::shim::{
    self, FerroHandle, FerroStatus, FERRO_BUFFER_TOO_SMALL, FERRO_INVALID_ARGUMENT,
    FERRO_NULL_POINTER,
};

/// C ABI value layout for a device-pixel rectangle (`PixelRect`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FerroRegionPixelRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl From<PixelRect> for FerroRegionPixelRect {
    #[inline]
    fn from(r: PixelRect) -> Self {
        Self {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    }
}

impl From<FerroRegionPixelRect> for PixelRect {
    #[inline]
    fn from(r: FerroRegionPixelRect) -> Self {
        Self::new(r.x, r.y, r.width, r.height)
    }
}

/// Union (`A ∪ B`).
pub const FERRO_PIXEL_REGION_OP_UNION: i32 = 0;
/// Intersection (`A ∩ B`).
pub const FERRO_PIXEL_REGION_OP_INTERSECT: i32 = 1;
/// Difference (`A \ B`).
pub const FERRO_PIXEL_REGION_OP_DIFFERENCE: i32 = 2;
/// Symmetric difference (`A △ B`).
pub const FERRO_PIXEL_REGION_OP_XOR: i32 = 3;

/// Allocates an empty [`PixelRegion`] opaque handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_pixel_region_create(out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out)? };
        out.set(opaque::insert(PixelRegion::new()));
        Ok(())
    })
}

/// Copies the canonical debanded rectangles into a caller-provided buffer
/// (two-call form: pass `buffer = NULL, capacity = 0` to query `count`).
#[no_mangle]
pub unsafe extern "C" fn ferro_pixel_region_rects(
    handle: FerroHandle,
    buffer: *mut FerroRegionPixelRect,
    capacity: i64,
    count_out: *mut i64,
) -> FerroStatus {
    shim::run(|| {
        let count_out = unsafe { shim::out(count_out)? };
        let capacity = shim::index(capacity)?;
        if buffer.is_null() && capacity > 0 {
            return Err(shim::fault(FERRO_NULL_POINTER, "buffer pointer is NULL"));
        }
        opaque::with::<PixelRegion, _>(handle, |region| {
            let needed = region.rect_count();
            count_out.set(shim::count(needed));
            if needed > capacity {
                return Err(shim::fault(
                    FERRO_BUFFER_TOO_SMALL,
                    "buffer capacity is smaller than the region rectangle count",
                ));
            }
            if needed > 0 {
                if (buffer as usize) % std::mem::align_of::<FerroRegionPixelRect>() != 0 {
                    return Err(shim::fault(
                        FERRO_INVALID_ARGUMENT,
                        "buffer pointer is not aligned for FerroRegionPixelRect",
                    ));
                }
                let Some(byte_len) = needed.checked_mul(std::mem::size_of::<FerroRegionPixelRect>())
                else {
                    return Err(shim::fault(
                        FERRO_INVALID_ARGUMENT,
                        "buffer byte length overflows usize",
                    ));
                };
                if byte_len > isize::MAX as usize {
                    return Err(shim::fault(
                        FERRO_INVALID_ARGUMENT,
                        "buffer byte length exceeds isize::MAX",
                    ));
                }
                let dst = unsafe { std::slice::from_raw_parts_mut(buffer, needed) };
                for (slot, rect) in dst.iter_mut().zip(region.rects()) {
                    *slot = FerroRegionPixelRect::from(rect);
                }
            }
            Ok(())
        })
    })
}

/// Returns the canonical debanded rectangles as a zero-copy [`FerroSlice`] view
/// (release with [`crate::ferro_slice_release`]).
#[no_mangle]
pub unsafe extern "C" fn ferro_pixel_region_rects_view(
    handle: FerroHandle,
    out: *mut FerroSlice,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out)? };
        let items: Vec<FerroRegionPixelRect> = opaque::with::<PixelRegion, _>(handle, |region| {
            Ok(region.rects().map(FerroRegionPixelRect::from).collect())
        })?;
        memory::view(items, out)
    })
}

/// Releases a [`PixelRegion`] opaque handle, rejecting handles of other types.
#[no_mangle]
pub unsafe extern "C" fn ferro_pixel_region_release(handle: FerroHandle) -> FerroStatus {
    shim::run(|| {
        opaque::with::<PixelRegion, _>(handle, |_| Ok(()))?;
        let status = opaque::ferro_opaque_release(handle);
        if status == 0 {
            Ok(())
        } else {
            Err(shim::fault(status, "failed to release PixelRegion handle"))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ferro_pixel_region_add_rect, ferro_pixel_region_contains_xy, ferro_pixel_region_from_rects,
        ferro_pixel_region_is_empty, ferro_pixel_region_op, ferro_slice_release,
        FerroBasePixelRect,
    };
    use ferroui_capi::FERRO_OK;

    #[test]
    fn region_c_abi_roundtrip_and_views() {
        unsafe {
            let input = [
                FerroBasePixelRect {
                    x: 0,
                    y: 0,
                    width: 20,
                    height: 10,
                },
                FerroBasePixelRect {
                    x: 20,
                    y: 0,
                    width: 20,
                    height: 10,
                },
            ];
            let mut h_a = 0;
            assert_eq!(
                ferro_pixel_region_from_rects(input.as_ptr(), input.len() as i64, &mut h_a),
                FERRO_OK
            );

            let mut h_b = 0;
            assert_eq!(ferro_pixel_region_create(&mut h_b), FERRO_OK);
            assert_eq!(
                ferro_pixel_region_add_rect(
                    h_b,
                    FerroBasePixelRect {
                        x: 10,
                        y: 0,
                        width: 20,
                        height: 10,
                    }
                ),
                FERRO_OK
            );

            let mut h_diff = 0;
            assert_eq!(
                ferro_pixel_region_op(h_a, h_b, FERRO_PIXEL_REGION_OP_DIFFERENCE, &mut h_diff),
                FERRO_OK
            );

            let mut empty = true;
            assert_eq!(ferro_pixel_region_is_empty(h_diff, &mut empty), FERRO_OK);
            assert!(!empty);

            let mut contains = false;
            assert_eq!(
                ferro_pixel_region_contains_xy(h_diff, 5, 5, &mut contains),
                FERRO_OK
            );
            assert!(contains);
            assert_eq!(
                ferro_pixel_region_contains_xy(h_diff, 15, 5, &mut contains),
                FERRO_OK
            );
            assert!(!contains);

            // Two-call buffer extraction
            let mut count = 0;
            assert_eq!(
                ferro_pixel_region_rects(h_diff, std::ptr::null_mut(), 0, &mut count),
                FERRO_BUFFER_TOO_SMALL
            );
            assert_eq!(count, 2);
            let mut buf = [FerroRegionPixelRect {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
            }; 2];
            assert_eq!(
                ferro_pixel_region_rects(h_diff, buf.as_mut_ptr(), 2, &mut count),
                FERRO_OK
            );
            assert_eq!(
                buf,
                [
                    FerroRegionPixelRect {
                        x: 0,
                        y: 0,
                        width: 10,
                        height: 10
                    },
                    FerroRegionPixelRect {
                        x: 30,
                        y: 0,
                        width: 10,
                        height: 10
                    },
                ]
            );

            // Zero-copy view extraction
            let mut view = FerroSlice {
                data: std::ptr::null(),
                count: 0,
                item_size: 0,
                token: 0,
            };
            assert_eq!(ferro_pixel_region_rects_view(h_diff, &mut view), FERRO_OK);
            assert_eq!(view.count, 2);
            assert_eq!(ferro_slice_release(view.token), FERRO_OK);

            assert_eq!(ferro_pixel_region_release(h_diff), FERRO_OK);
            assert_eq!(ferro_pixel_region_release(h_b), FERRO_OK);
            assert_eq!(ferro_pixel_region_release(h_a), FERRO_OK);
        }
    }
}
