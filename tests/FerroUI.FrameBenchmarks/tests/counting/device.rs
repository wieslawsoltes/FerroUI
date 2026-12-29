//! What the GPU did for the frames that are measured (`GATE_SURFACE=metal`): how long it ran the
//! command buffers of the process, how many there were, and how many render passes they had. The
//! time the render thread waits for the device says it only in part: the wait also has the time in
//! which the device did something else, or in which the system did not run the thread again.
//!
//! Metal says of a command buffer when the device began and ended it, and nobody hands the command
//! buffers of a renderer out. So the method that commits one is replaced once for the process by one
//! that asks to be told when the device is done with it, and then goes on to Metal's. What that costs
//! is the same for every program: a call when a command buffer is committed, and one, on a thread of
//! Metal, when it is done.

use std::time::Duration;

/// What the device did between [`begin`] and [`Watch::end`].
pub struct DeviceWork {
    /// The time in which it ran at least one command buffer.
    busy: Duration,
    commits: u64,
    passes: u64,
}

impl DeviceWork {
    /// The fields of the line of the gate, for one of so many frames.
    pub fn fields(&self, frames: u32) -> String {
        let per_frame = |count: f64| count / f64::from(frames.max(1));
        format!(
            ",\"device_ms_per_frame\":{:.4},\"device_commits_per_frame\":{:.3},\"device_passes_per_frame\":{:.3}",
            per_frame(self.busy.as_secs_f64() * 1000.0),
            per_frame(self.commits as f64),
            per_frame(self.passes as f64)
        )
    }
}

/// The device is watched from [`begin`] on.
pub struct Watch(());

/// Watches the device, before the frames that are measured. Nothing where the window is not drawn with
/// Metal. A process that has shown no window yet must not be watched: the device would be made here
/// and not by its first window.
pub fn begin() -> Option<Watch> {
    (super::surface() == "metal").then(|| {
        system::watch();
        Watch(())
    })
}

impl Watch {
    /// Waits until the device is done with all it was given, and tells what it did.
    pub fn end(self) -> DeviceWork {
        system::end()
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::DeviceWork;
    use std::ffi::{c_char, c_void, CStr};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Condvar, Mutex, MutexGuard, Once, OnceLock, PoisonError};
    use std::time::Duration;

    type Id = *mut c_void;
    type Sel = *const c_void;

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_msgSend();
        fn sel_registerName(name: *const c_char) -> Sel;
        fn object_getClass(object: Id) -> Id;
        fn class_getInstanceMethod(class: Id, selector: Sel) -> Id;
        fn method_getImplementation(method: Id) -> *const c_void;
        fn method_setImplementation(method: Id, implementation: *const c_void) -> *const c_void;
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
    }

    #[link(name = "Metal", kind = "framework")]
    unsafe extern "C" {
        fn MTLCreateSystemDefaultDevice() -> Id;
    }

    unsafe extern "C" {
        /// The class of a block that captures nothing (the runtime of blocks, a part of the system).
        static _NSConcreteGlobalBlock: [*const c_void; 32];
    }

    /// A block that captures nothing and takes a command buffer, as the compiler of C lays it out.
    #[repr(C)]
    struct Block {
        class: *const c_void,
        flags: i32,
        reserved: i32,
        invoke: unsafe extern "C" fn(*const Block, Id),
        descriptor: *const Descriptor,
    }

    #[repr(C)]
    struct Descriptor {
        reserved: usize,
        size: usize,
    }

    /// The flag of a block that lives as long as the process: copying and releasing it does nothing.
    const IS_GLOBAL: i32 = 1 << 28;

    /// The status of a command buffer the device has run (`MTLCommandBufferStatusCompleted`).
    const COMPLETED: usize = 4;

    /// How long the device may take for what it was given last.
    const LONGEST_WAIT: Duration = Duration::from_secs(20);

    #[derive(Default)]
    struct Noted {
        is_watched: bool,
        commits: u64,
        passes: u64,
        /// The command buffers the device is not done with.
        running: u64,
        failed: u64,
        /// When the device began and ended each command buffer, in seconds.
        spans: Vec<(f64, f64)>,
    }

    static NOTED: Mutex<Noted> =
        Mutex::new(Noted { is_watched: false, commits: 0, passes: 0, running: 0, failed: 0, spans: Vec::new() });
    static DONE: Condvar = Condvar::new();

    /// The methods as they were.
    static COMMIT: AtomicUsize = AtomicUsize::new(0);
    static RENDER_PASS: AtomicUsize = AtomicUsize::new(0);

    fn noted() -> MutexGuard<'static, Noted> {
        NOTED.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn sel(name: &CStr) -> Sel {
        // SAFETY: the name ends with a zero.
        unsafe { sel_registerName(name.as_ptr()) }
    }

    /// `[object selector]`, for a method that returns an object or a whole number.
    ///
    /// # Safety
    /// `object` answers the selector, which takes nothing.
    unsafe fn send(object: Id, selector: Sel) -> Id {
        // SAFETY: the entry of every message is called with the signature of the method it reaches.
        unsafe {
            let send: unsafe extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            send(object, selector)
        }
    }

    /// `[object selector]`, for a method that returns a time in seconds.
    ///
    /// # Safety
    /// `object` answers the selector, which takes nothing.
    unsafe fn seconds(object: Id, selector: Sel) -> f64 {
        // SAFETY: as in `send`.
        unsafe {
            let send: unsafe extern "C" fn(Id, Sel) -> f64 = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            send(object, selector)
        }
    }

    /// The device is done with a command buffer.
    unsafe extern "C" fn done(_block: *const Block, command_buffer: Id) {
        // SAFETY: a command buffer that has ended says how, and when it began and ended.
        let (status, span) = unsafe {
            let status = send(command_buffer, sel(c"status")) as usize;
            (status, (seconds(command_buffer, sel(c"GPUStartTime")), seconds(command_buffer, sel(c"GPUEndTime"))))
        };
        let mut noted = noted();
        noted.running -= 1;
        noted.failed += u64::from(status != COMPLETED);
        noted.spans.push(span);
        drop(noted);
        DONE.notify_all();
    }

    /// The address of the block that calls [`done`].
    fn when_done() -> Id {
        static BLOCK: OnceLock<usize> = OnceLock::new();
        let block = BLOCK.get_or_init(|| {
            let descriptor = Box::leak(Box::new(Descriptor { reserved: 0, size: size_of::<Block>() }));
            let block = Box::leak(Box::new(Block {
                class: (&raw const _NSConcreteGlobalBlock).cast(),
                flags: IS_GLOBAL,
                reserved: 0,
                invoke: done,
                descriptor,
            }));
            std::ptr::from_mut(block) as usize
        });
        *block as Id
    }

    /// `-[MTLCommandBuffer commit]`.
    unsafe extern "C" fn commit(this: Id, selector: Sel) {
        let is_watched = {
            let mut noted = noted();
            if noted.is_watched {
                noted.commits += 1;
                noted.running += 1;
            }
            noted.is_watched
        };
        // SAFETY: a command buffer that is not committed takes a block for its end; the method as it
        // was takes what this one was called with.
        unsafe {
            if is_watched {
                let add: unsafe extern "C" fn(Id, Sel, Id) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                add(this, sel(c"addCompletedHandler:"), when_done());
            }
            let original: unsafe extern "C" fn(Id, Sel) = std::mem::transmute(COMMIT.load(Ordering::Acquire));
            original(this, selector);
        }
    }

    /// `-[MTLCommandBuffer renderCommandEncoderWithDescriptor:]`.
    unsafe extern "C" fn render_pass(this: Id, selector: Sel, descriptor: Id) -> Id {
        noted().passes += 1;
        // SAFETY: the method as it was takes what this one was called with.
        unsafe {
            let original: unsafe extern "C" fn(Id, Sel, Id) -> Id = std::mem::transmute(RENDER_PASS.load(Ordering::Acquire));
            original(this, selector, descriptor)
        }
    }

    /// Replaces the two methods, once for the process: the command buffers of a device are of one class.
    fn replace_methods() {
        static REPLACED: Once = Once::new();
        REPLACED.call_once(|| {
            // SAFETY: objects of Metal, which are released or left to the pool; each method is replaced by a
            // function of its own signature that calls the one it replaces, which is stored before a call
            // can reach the new one.
            unsafe {
                let pool = objc_autoreleasePoolPush();
                let device = MTLCreateSystemDefaultDevice();
                assert!(!device.is_null(), "GATE_SURFACE=metal needs a Metal device");
                let queue = send(device, sel(c"newCommandQueue"));
                let command_buffer = send(queue, sel(c"commandBuffer"));
                let replace = |name: &CStr, by: *const c_void, original: &AtomicUsize| {
                    let method = class_getInstanceMethod(object_getClass(command_buffer), sel(name));
                    assert!(!method.is_null(), "a command buffer has the method {name:?}");
                    original.store(method_getImplementation(method) as usize, Ordering::Release);
                    method_setImplementation(method, by);
                };
                replace(c"commit", commit as *const c_void, &COMMIT);
                replace(c"renderCommandEncoderWithDescriptor:", render_pass as *const c_void, &RENDER_PASS);
                objc_autoreleasePoolPop(pool);
                send(queue, sel(c"release"));
                send(device, sel(c"release"));
            }
        });
    }

    pub fn watch() {
        replace_methods();
        *noted() = Noted { is_watched: true, spans: Vec::with_capacity(4096), ..Noted::default() };
    }

    pub fn end() -> DeviceWork {
        let mut noted = noted();
        noted.is_watched = false;
        let (mut noted, waited) = DONE
            .wait_timeout_while(noted, LONGEST_WAIT, |noted| noted.running > 0)
            .unwrap_or_else(PoisonError::into_inner);
        assert!(!waited.timed_out(), "the device is not done with {} command buffers", noted.running);
        assert_eq!(noted.failed, 0, "the device failed to run a command buffer");
        assert!(noted.commits > 0, "no command buffer was committed: the frames were not drawn on this device");
        DeviceWork { busy: covered(std::mem::take(&mut noted.spans)), commits: noted.commits, passes: noted.passes }
    }

    /// The time that is in at least one of the spans: the device runs parts of two command buffers at once.
    fn covered(mut spans: Vec<(f64, f64)>) -> Duration {
        spans.sort_unstable_by(|one, other| one.0.total_cmp(&other.0));
        let (mut busy, mut until) = (0.0, f64::MIN);
        for (began, ended) in spans {
            if ended > until {
                busy += ended - began.max(until);
                until = ended;
            }
        }
        Duration::from_secs_f64(busy)
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    use super::DeviceWork;

    pub fn watch() {}

    pub fn end() -> DeviceWork {
        unreachable!("only a window on Metal is watched")
    }
}
