//! Import committed shm and linux-dmabuf buffers into compositor-owned storage.
//! A client's shm pool is never referenced by the UI or render threads; release
//! follows the checked copy. DMA-BUF buffers preserve a duplicated prime fd for
//! zero-copy fullscreen DRM/KMS direct scanout while supplying linear-mapped or
//! sized fallback pixels for overlay composition.
use super::{DmaBufSurface, Pixels};
use smithay::{
    backend::allocator::{
        dmabuf::{Dmabuf, DmabufMappingMode, DmabufSyncFlags},
        Buffer as AllocatorBuffer, Fourcc, Modifier,
    },
    reexports::wayland_server::{
        protocol::{wl_buffer::WlBuffer, wl_shm},
        Resource,
    },
    utils::{Buffer, Point, Size, Transform},
    wayland::{dmabuf::get_dmabuf, shm::with_buffer_contents},
};
use std::sync::Arc;

pub(super) struct ImportedBuffer {
    pub pixels: Arc<Pixels>,
    pub opaque: bool,
    pub dmabuf: Option<Arc<DmaBufSurface>>,
}

pub(super) fn read(buffer: &WlBuffer, revision: u64) -> Option<ImportedBuffer> {
    let result = with_buffer_contents(buffer, |pool, length, data| {
        let width = usize::try_from(data.width).ok()?;
        let height = usize::try_from(data.height).ok()?;
        let stride = usize::try_from(data.stride).ok()?;
        let offset = usize::try_from(data.offset).ok()?;
        let row = width.checked_mul(4)?;
        let bytes = row.checked_mul(height)?;
        if bytes == 0
            || bytes > 128 * 1024 * 1024
            || stride < row
            || offset
                .checked_add(stride.checked_mul(height - 1)?)?
                .checked_add(row)?
                > length
        {
            return None;
        }
        let opaque = match data.format {
            wl_shm::Format::Argb8888 => false,
            wl_shm::Format::Xrgb8888 => true,
            _ => return None,
        };
        let mut pixels = vec![0; bytes];
        for (y, dst) in pixels.chunks_exact_mut(row).enumerate() {
            // SAFETY: every row is checked against the mapped pool, Smithay guards
            // SIGBUS on truncated pools, and the destination is private allocation.
            unsafe {
                std::ptr::copy_nonoverlapping(pool.add(offset + y * stride), dst.as_mut_ptr(), row)
            };
        }
        if cfg!(target_endian = "big") {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.reverse();
            }
        }
        if opaque {
            for alpha in pixels[3..].iter_mut().step_by(4) {
                *alpha = 255;
            }
        }
        Some(ImportedBuffer {
            pixels: Arc::new(Pixels {
                width: data.width,
                height: data.height,
                bytes: pixels,
                revision,
            }),
            opaque,
            dmabuf: None,
        })
    });
    match result {
        Ok(Some(imported)) => Some(imported),
        Ok(None) => {
            buffer.post_error(
                wl_shm::Error::InvalidStride,
                "Unsupported or oversized shm buffer",
            );
            None
        }
        Err(_) => read_dmabuf(buffer, revision),
    }
}

fn read_dmabuf(buffer: &WlBuffer, revision: u64) -> Option<ImportedBuffer> {
    let dmabuf = get_dmabuf(buffer).ok()?;
    let size = dmabuf.size();
    let width = u32::try_from(size.w).ok()?;
    let height = u32::try_from(size.h).ok()?;
    if width == 0 || height == 0 || dmabuf.num_planes() == 0 {
        return None;
    }

    let fmt = dmabuf.format();
    let (opaque, swap_rb) = match fmt.code {
        Fourcc::Xrgb8888 => (true, false),
        Fourcc::Argb8888 => (false, false),
        Fourcc::Xbgr8888 => (true, true),
        Fourcc::Abgr8888 => (false, true),
        _ => return None,
    };

    let fd = dmabuf.handles().next()?.try_clone_to_owned().ok()?;
    let stride = dmabuf.strides().next()?;
    let offset = dmabuf.offsets().next()?;
    let row = (width as usize).checked_mul(4)?;
    let total = row.checked_mul(height as usize)?;
    if total == 0 || total > 128 * 1024 * 1024 || (stride as usize) < row {
        return None;
    }

    let fallback_pixels = copy_linear_dmabuf_pixels(dmabuf, width, height, stride, opaque, swap_rb, revision)
        .unwrap_or_else(|| {
            // Non-mappable or GPU-tiled DMA-BUF: allocate a valid opaque fallback
            // surface for overlay composition while keeping the prime fd intact for
            // zero-copy DRM/KMS direct scanout.
            let mut bytes = vec![0u8; total];
            if opaque {
                for alpha in bytes[3..].iter_mut().step_by(4) {
                    *alpha = 255;
                }
            }
            Arc::new(Pixels {
                width: size.w,
                height: size.h,
                bytes,
                revision,
            })
        });

    // Single-plane non-Y-inverted buffers can scan out directly on the KMS primary plane.
    let descriptor = (!dmabuf.y_inverted() && dmabuf.num_planes() == 1).then(|| {
        Arc::new(DmaBufSurface {
            fd: Arc::new(fd),
            width,
            height,
            stride,
            offset,
            drm_format: fmt.code as u32,
            modifier: u64::from(fmt.modifier),
            revision,
        })
    });

    Some(ImportedBuffer {
        pixels: fallback_pixels,
        opaque,
        dmabuf: descriptor,
    })
}

fn copy_linear_dmabuf_pixels(
    dmabuf: &Dmabuf,
    width: u32,
    height: u32,
    stride: u32,
    opaque: bool,
    swap_rb: bool,
    revision: u64,
) -> Option<Arc<Pixels>> {
    let modifier = dmabuf.format().modifier;
    if modifier != Modifier::Linear && modifier != Modifier::Invalid {
        return None;
    }
    let w = width as usize;
    let h = height as usize;
    let row = w.checked_mul(4)?;
    let total = row.checked_mul(h)?;
    if total == 0 || total > 128 * 1024 * 1024 {
        return None;
    }
    let stride = stride as usize;
    let required = stride.checked_mul(h.saturating_sub(1))?.checked_add(row)?;

    let mapping = dmabuf.map_plane(0, DmabufMappingMode::READ).ok()?;
    if mapping.ptr().is_null() || mapping.length() < required {
        return None;
    }

    let _ = dmabuf.sync_plane(0, DmabufSyncFlags::START | DmabufSyncFlags::READ);
    // SAFETY: `map_plane` succeeded with `READ`, `ptr` is non-null, `mapping.length() >= required`,
    // and we hold `mapping` alive while copying into private `pixels` storage.
    let mapped = unsafe { std::slice::from_raw_parts(mapping.ptr().cast::<u8>(), required) };
    let y_inverted = dmabuf.y_inverted();
    let mut pixels = vec![0u8; total];
    for y in 0..h {
        let src_y = if y_inverted { h - 1 - y } else { y };
        let src_row = &mapped[src_y * stride..src_y * stride + row];
        let dst_row = &mut pixels[y * row..(y + 1) * row];
        if !swap_rb {
            dst_row.copy_from_slice(src_row);
        } else {
            for x in 0..w {
                let i = x * 4;
                dst_row[i] = src_row[i + 2];
                dst_row[i + 1] = src_row[i + 1];
                dst_row[i + 2] = src_row[i];
                dst_row[i + 3] = src_row[i + 3];
            }
        }
        if opaque {
            for alpha in dst_row[3..].iter_mut().step_by(4) {
                *alpha = 255;
            }
        }
    }
    let _ = dmabuf.sync_plane(0, DmabufSyncFlags::END | DmabufSyncFlags::READ);

    Some(Arc::new(Pixels {
        width: width as i32,
        height: height as i32,
        bytes: pixels,
        revision,
    }))
}

pub(super) fn oriented(source: &Arc<Pixels>, transform: Transform, revision: u64) -> Arc<Pixels> {
    if transform == Transform::Normal {
        return source.clone();
    }
    // wl_surface.set_buffer_transform describes the transform the client
    // applied when drawing. Undo it to produce logical surface orientation.
    let transform = transform.invert();
    let size: Size<i32, Buffer> = (source.width, source.height).into();
    let target = transform.transform_size(size);
    // Transforming pixel centers is equivalent to transforming integer sample
    // indices within a rectangle whose maximum coordinates are (w-1,h-1).
    let bounds = Size::from((size.w - 1, size.h - 1));
    let mut bytes = vec![0; source.bytes.len()];
    for y in 0..size.h {
        for x in 0..size.w {
            let point = transform.transform_point_in(Point::<i32, Buffer>::from((x, y)), &bounds);
            let dst = (point.y as usize * target.w as usize + point.x as usize) * 4;
            let src = (y as usize * size.w as usize + x as usize) * 4;
            bytes[dst..dst + 4].copy_from_slice(&source.bytes[src..src + 4]);
        }
    }
    Arc::new(Pixels {
        width: target.w,
        height: target.h,
        bytes,
        revision,
    })
}
