//! Writable inputs retain their declared CPU format. A private premultiplied GPU
//! image is refreshed only when a lock commits changes; drawing never reads it back.
//! A language binding locks the memory itself, and the image follows when it is drawn next.
use crate::{bitmap::Bitmap, ffi};
use ferroui_rendering_contracts::{
    media::imaging::{BitmapEncoderOptions, BitmapMemory},
    platform::*,
    PixelSize, Vector,
};
use std::{
    any::Any,
    cell::RefCell,
    io::{self, Write},
    rc::Rc,
    sync::{
        atomic::{AtomicBool, AtomicI32, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
};

struct Inner {
    bitmap: Bitmap,
    memory: Mutex<BitmapMemory>,
    locked: AtomicBool,
    held: HeldPixels,
    version: AtomicI32,
    format: PixelFormat,
    alpha: AlphaFormat,
    stride: i32,
}
#[derive(Clone)]
pub struct WriteableBitmap(Arc<Inner>);
impl WriteableBitmap {
    pub fn new(size: PixelSize, dpi: Vector, format: PixelFormat, alpha: AlphaFormat) -> Self {
        assert!(
            matches!(
                format,
                PixelFormat::BGRA8888 | PixelFormat::RGBA8888 | PixelFormat::RGB565
            ),
            "Unsupported Direct2D writable format"
        );
        let alpha = if format.has_alpha() {
            alpha
        } else {
            AlphaFormat::Opaque
        };
        let memory = BitmapMemory::new(format, alpha, size);
        let stride = memory.row_bytes();
        let bitmap = Bitmap::new(size, dpi);
        if alpha == AlphaFormat::Opaque {
            bitmap.context(|c| unsafe {
                ffi::d2_clear(c, size.width as f64, size.height as f64, 0., 0., 0., 1.)
            });
        }
        Self(Arc::new(Inner {
            bitmap,
            memory: Mutex::new(memory),
            locked: AtomicBool::new(false),
            held: HeldPixels::default(),
            version: AtomicI32::new(0),
            format,
            alpha,
            stride,
        }))
    }
    /// The image that is drawn, with the pixels as they are now.
    pub fn bitmap(&self) -> &Bitmap {
        let _held = self.0.held.enter();
        if self.0.held.were_written() {
            self.refresh(&self.memory());
        }
        &self.0.bitmap
    }
    fn memory(&self) -> MutexGuard<'_, BitmapMemory> {
        self.0.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn refresh(&self, memory: &BitmapMemory) {
        // The memory of a disposed bitmap has gone.
        if memory.data().is_empty() {
            return;
        }
        let size = self.pixel_size();
        let stride = size.width * 4;
        let mut rgba = vec![0; stride as usize * size.height as usize];
        memory.copy_to_rgba(AlphaFormat::Premul, &mut rgba, stride);
        for p in rgba.chunks_exact_mut(4) {
            p.swap(0, 2);
        }
        self.0.bitmap.write(&rgba);
    }
}
impl IBitmapImpl for WriteableBitmap {
    fn dpi(&self) -> Vector {
        self.0.bitmap.dpi()
    }
    fn pixel_size(&self) -> PixelSize {
        self.0.bitmap.pixel_size()
    }
    fn version(&self) -> i32 {
        self.0
            .version
            .load(Ordering::Acquire)
            .wrapping_add(self.0.held.version())
    }
    fn save(&self, stream: &mut dyn Write, options: &BitmapEncoderOptions) -> io::Result<()> {
        self.bitmap().save(stream, options)
    }
    fn dispose(&self) {
        self.memory().dispose();
        self.0.bitmap.dispose();
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_readable_bitmap(&self) -> Option<&dyn IReadableBitmapImpl> {
        Some(self)
    }
}
impl IReadableBitmapImpl for WriteableBitmap {
    fn format(&self) -> Option<PixelFormat> {
        Some(self.0.format)
    }
    fn alpha_format(&self) -> Option<AlphaFormat> {
        Some(self.0.alpha)
    }
    fn lock(&self) -> Rc<dyn ILockedFramebuffer> {
        let held = self.0.held.enter();
        assert!(
            !self.0.locked.swap(true, Ordering::Acquire),
            "Direct2D writable bitmap is already locked"
        );
        let original = self.memory().data().to_vec();
        Rc::new(Framebuffer {
            owner: self.clone(),
            original,
            held: RefCell::new(Some(held)),
            lent: LentPixels::default(),
        })
    }
    ferroui_rendering_contracts::pixels_stay!(0.held);
}
impl IWriteableBitmapImpl for WriteableBitmap {}
/// The memory of the bitmap for one lock, and what was in it before.
struct Framebuffer {
    owner: WriteableBitmap,
    original: Vec<u8>,
    held: RefCell<Option<Held>>,
    lent: LentPixels,
}
impl ILockedFramebuffer for Framebuffer {
    fn address(&self) -> *mut u8 {
        assert!(self.held.borrow().is_some());
        self.lent
            .address()
            .unwrap_or_else(|| self.owner.memory().data_mut().as_mut_ptr())
    }
    fn with_data(&self, f: &mut dyn FnMut(&mut [u8])) {
        assert!(self.held.borrow().is_some());
        self.lent.lend(self.owner.memory().data_mut(), f);
    }
    fn size(&self) -> PixelSize {
        self.owner.pixel_size()
    }
    fn row_bytes(&self) -> i32 {
        self.owner.0.stride
    }
    fn dpi(&self) -> Vector {
        self.owner.dpi()
    }
    fn format(&self) -> PixelFormat {
        self.owner.0.format
    }
    fn alpha_format(&self) -> AlphaFormat {
        self.owner.0.alpha
    }
    fn dispose(&self) {
        let Some(_held) = self.held.take() else {
            return;
        };
        let memory = self.owner.memory();
        if memory.data() != self.original {
            self.owner.refresh(&memory);
            self.owner.0.version.fetch_add(1, Ordering::Release);
        }
        drop(memory);
        self.owner.0.locked.store(false, Ordering::Release);
    }
}
impl Drop for Framebuffer {
    fn drop(&mut self) {
        self.dispose();
    }
}
