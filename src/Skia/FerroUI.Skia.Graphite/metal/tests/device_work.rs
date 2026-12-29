//! What a frame asks of the Metal device, counted where Metal is asked: the render passes with what
//! each of them reads into and writes out of the tiles, the command buffers that are committed, and
//! the textures and buffers that are made.
//!
//! None of it is in the pixels of a frame, and Skia reports none of it, so the methods it calls are
//! replaced once for the process by ones that note the call and go on to Metal's. What is noted is told
//! apart by the command queue (each test has its own) and, for what the device makes, by the thread.

use super::{sel, send, Id, Sel, TestMetalDevice};
use std::cell::Cell;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, Once, PoisonError};

#[link(name = "objc")]
extern "C" {
    fn object_getClass(object: Id) -> Id;
    fn class_getInstanceMethod(class: Id, selector: Sel) -> Id;
    fn method_getImplementation(method: Id) -> *const c_void;
    fn method_setImplementation(method: Id, implementation: *const c_void) -> *const c_void;
    fn objc_autoreleasePoolPush() -> Id;
    fn objc_autoreleasePoolPop(pool: Id);
}

/// What a render pass does with the pixels its target had when it begins (`MTLLoadAction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Load {
    /// Nothing: they are not read.
    DontCare,
    /// All of them are read into the tiles.
    Load,
    /// They are cleared without being read.
    Clear,
}

/// One render pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pass {
    /// The texture it draws onto (or resolves its samples onto).
    pub texture: usize,
    pub width: usize,
    pub height: usize,
    pub samples: usize,
    pub load: Load,
}

/// What was asked of a device.
#[derive(Debug, Default)]
pub(super) struct Work {
    pub passes: Vec<Pass>,
    /// The times the device was asked to copy: between textures, or from a buffer onto a texture.
    pub copies: usize,
    /// The command buffers committed.
    pub commits: usize,
    /// The textures made, in pixels.
    pub textures: Vec<(usize, usize)>,
    /// The buffers made, in bytes.
    pub buffers: Vec<usize>,
    /// How long the GPU ran the command buffers committed, in seconds (`GPUEndTime` less
    /// `GPUStartTime`): a time, so for a report and not for an assertion.
    pub gpu_seconds: f64,
}

/// What is noted of a queue that is watched.
#[derive(Default)]
struct Watched {
    queue: usize,
    passes: Vec<Pass>,
    copies: usize,
    /// The command buffers committed, each with a reference of its own.
    committed: Vec<usize>,
}

/// The original implementations.
static ENCODER: AtomicUsize = AtomicUsize::new(0);
static COPIER: AtomicUsize = AtomicUsize::new(0);
static COMMIT: AtomicUsize = AtomicUsize::new(0);
static TEXTURE: AtomicUsize = AtomicUsize::new(0);
static BUFFER: AtomicUsize = AtomicUsize::new(0);

/// The passes and the commits of the queues that are watched.
static QUEUES: Mutex<Vec<Watched>> = Mutex::new(Vec::new());

ferroui_rendering_contracts::ferro_thread_local! {
    /// What the device made for this thread while it is watched.
    static MADE: Cell<Option<(Vec<(usize, usize)>, Vec<usize>)>> = const { Cell::new(None) };
}

/// `[object selector]` returning an integer.
///
/// # Safety
/// `object` is a valid object that answers the selector with an `NSUInteger`.
unsafe fn number(object: Id, name: &'static [u8]) -> usize {
    // SAFETY: an `NSUInteger` is returned in the register a pointer is.
    unsafe { send(object, sel(name)) as usize }
}

fn note(command_buffer: Id, note: impl FnOnce(&mut Watched)) {
    // SAFETY: a command buffer has the queue it was made by.
    let queue = unsafe { number(command_buffer, b"commandQueue\0") };
    let mut queues = QUEUES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(watched) = queues.iter_mut().find(|watched| watched.queue == queue) {
        note(watched);
    }
}

/// `-[MTLCommandBuffer renderCommandEncoderWithDescriptor:]`.
unsafe extern "C" fn encoder(this: Id, selector: Sel, descriptor: Id) -> Id {
    // SAFETY: the descriptor of a render pass, whose first colour attachment always answers; the
    // original takes what this was called with.
    unsafe {
        let at: unsafe extern "C" fn(Id, Sel, usize) -> Id =
            std::mem::transmute(super::objc_msgSend as unsafe extern "C" fn());
        let attachments = send(descriptor, sel(b"colorAttachments\0"));
        let color = at(attachments, sel(b"objectAtIndexedSubscript:\0"), 0);
        let drawn = send(color, sel(b"texture\0"));
        if !drawn.is_null() {
            let resolved = send(color, sel(b"resolveTexture\0"));
            let target = if resolved.is_null() { drawn } else { resolved };
            let pass = Pass {
                texture: target as usize,
                width: number(target, b"width\0"),
                height: number(target, b"height\0"),
                samples: number(drawn, b"sampleCount\0"),
                load: match number(color, b"loadAction\0") {
                    1 => Load::Load,
                    2 => Load::Clear,
                    _ => Load::DontCare,
                },
            };
            note(this, |watched| watched.passes.push(pass));
        }
        let original: unsafe extern "C" fn(Id, Sel, Id) -> Id = std::mem::transmute(ENCODER.load(Ordering::Acquire));
        original(this, selector, descriptor)
    }
}

/// `-[MTLCommandBuffer blitCommandEncoder]`.
unsafe extern "C" fn copier(this: Id, selector: Sel) -> Id {
    note(this, |watched| watched.copies += 1);
    // SAFETY: the original takes what this was called with.
    unsafe {
        let original: unsafe extern "C" fn(Id, Sel) -> Id = std::mem::transmute(COPIER.load(Ordering::Acquire));
        original(this, selector)
    }
}

/// `-[MTLCommandBuffer commit]`.
unsafe extern "C" fn commit(this: Id, selector: Sel) {
    note(this, |watched| {
        // SAFETY: a command buffer is an object; `finish` gives the reference back.
        unsafe { send(this, sel(b"retain\0")) };
        watched.committed.push(this as usize);
    });
    // SAFETY: the original takes what this was called with.
    unsafe {
        let original: unsafe extern "C" fn(Id, Sel) = std::mem::transmute(COMMIT.load(Ordering::Acquire));
        original(this, selector);
    }
}

fn made(note: impl FnOnce(&mut Vec<(usize, usize)>, &mut Vec<usize>)) {
    // The methods are replaced for every thread, also for one that is ending: a compositor that a thread keeps until
    // then draws what it holds once more, when the values of the thread are partly gone. Such a thread counts nothing.
    let _ = MADE.try_with(|made| {
        if let Some((mut textures, mut buffers)) = made.take() {
            note(&mut textures, &mut buffers);
            made.set(Some((textures, buffers)));
        }
    });
}

/// `-[MTLDevice newTextureWithDescriptor:]`.
unsafe extern "C" fn texture(this: Id, selector: Sel, descriptor: Id) -> Id {
    // SAFETY: the descriptor of a texture; the original takes what this was called with.
    unsafe {
        let size = (number(descriptor, b"width\0"), number(descriptor, b"height\0"));
        made(|textures, _| textures.push(size));
        let original: unsafe extern "C" fn(Id, Sel, Id) -> Id = std::mem::transmute(TEXTURE.load(Ordering::Acquire));
        original(this, selector, descriptor)
    }
}

/// `-[MTLDevice newBufferWithLength:options:]`.
unsafe extern "C" fn buffer(this: Id, selector: Sel, length: usize, options: usize) -> Id {
    made(|_, buffers| buffers.push(length));
    // SAFETY: the original takes what this was called with.
    unsafe {
        let original: unsafe extern "C" fn(Id, Sel, usize, usize) -> Id =
            std::mem::transmute(BUFFER.load(Ordering::Acquire));
        original(this, selector, length, options)
    }
}

/// Replaces the methods, once for the process: every device and queue of the tests is of one class.
fn replace_methods(device: &TestMetalDevice) {
    static REPLACED: Once = Once::new();
    REPLACED.call_once(|| {
        // SAFETY: each method is replaced by a function of its own signature that calls the one it
        // replaces, which is stored before a call can reach the new one.
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let replace = |object: Id, name: &'static [u8], by: *const c_void, original: &AtomicUsize| {
                let method = class_getInstanceMethod(object_getClass(object), sel(name));
                assert!(!method.is_null(), "Metal has the method");
                original.store(method_getImplementation(method) as usize, Ordering::Release);
                method_setImplementation(method, by);
            };
            let command_buffer = send(device.queue, sel(b"commandBuffer\0"));
            replace(command_buffer, b"renderCommandEncoderWithDescriptor:\0", encoder as *const c_void, &ENCODER);
            replace(command_buffer, b"blitCommandEncoder\0", copier as *const c_void, &COPIER);
            replace(command_buffer, b"commit\0", commit as *const c_void, &COMMIT);
            replace(device.device, b"newTextureWithDescriptor:\0", texture as *const c_void, &TEXTURE);
            replace(device.device, b"newBufferWithLength:options:\0", buffer as *const c_void, &BUFFER);
            objc_autoreleasePoolPop(pool);
        }
    });
}

/// Waits for the command buffers and tells how long the GPU ran them.
fn finish(committed: &[usize]) -> f64 {
    let mut seconds = 0.0;
    for buffer in committed {
        let buffer = *buffer as Id;
        // SAFETY: a committed command buffer, of which `commit` took the reference that is given back.
        unsafe {
            let time: unsafe extern "C" fn(Id, Sel) -> f64 =
                std::mem::transmute(super::objc_msgSend as unsafe extern "C" fn());
            send(buffer, sel(b"waitUntilCompleted\0"));
            seconds += time(buffer, sel(b"GPUEndTime\0")) - time(buffer, sel(b"GPUStartTime\0"));
            send(buffer, sel(b"release\0"));
        }
    }
    seconds
}

/// Runs `work` and tells what was asked of the device: by the command buffers of its queue, on any
/// thread, and by this thread for textures and buffers.
pub(super) fn count(device: &TestMetalDevice, work: impl FnOnce()) -> Work {
    replace_methods(device);
    let queue = device.queue as usize;
    QUEUES.lock().unwrap_or_else(PoisonError::into_inner).push(Watched { queue, ..Default::default() });
    MADE.with(|made| made.set(Some(Default::default())));
    work();
    let (textures, buffers) = MADE.with(Cell::take).unwrap_or_default();
    let watched = {
        let mut queues = QUEUES.lock().unwrap_or_else(PoisonError::into_inner);
        let at = queues.iter().position(|watched| watched.queue == queue).expect("the queue is watched");
        queues.swap_remove(at)
    };
    Work {
        passes: watched.passes,
        copies: watched.copies,
        commits: watched.committed.len(),
        textures,
        buffers,
        gpu_seconds: finish(&watched.committed),
    }
}

/// Asks its device for a buffer when it goes.
struct LastBuffer {
    device: Rc<TestMetalDevice>,
    made: std::sync::mpsc::Sender<bool>,
}

impl Drop for LastBuffer {
    fn drop(&mut self) {
        // SAFETY: the device is held; the method is called with its signature, and the reference to the buffer is given
        // back.
        unsafe {
            let make: unsafe extern "C" fn(Id, Sel, usize, usize) -> Id =
                std::mem::transmute(super::objc_msgSend as unsafe extern "C" fn());
            let buffer = make(self.device.device, sel(b"newBufferWithLength:options:\0"), 16, 0);
            self.made.send(!buffer.is_null()).expect("the test waits for it");
            send(buffer, sel(b"release\0"));
        }
    }
}

#[test]
fn a_thread_that_counted_uses_the_device_while_it_ends() {
    ferroui_base::ferro_thread_local! {
        static LAST: Cell<Option<LastBuffer>> = const { Cell::new(None) };
    }
    let (sender, made) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let Some(device) = TestMetalDevice::try_new() else {
            eprintln!("skipped: no Metal device available");
            return;
        };
        // The values of a thread go in the order opposite to the one in which they were first used: this one goes after
        // the counts.
        LAST.set(Some(LastBuffer { device: device.clone(), made: sender }));
        let work = count(&device, || ());
        assert!(work.buffers.is_empty());
    })
    .join()
    .expect("the thread ends");
    assert_ne!(made.recv(), Ok(false), "the device made the buffer");
}
