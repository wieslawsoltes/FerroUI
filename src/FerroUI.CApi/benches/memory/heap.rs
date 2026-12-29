//! The allocator of the benchmark: it counts what the thread allocates, and while a census runs it keeps for every
//! block the calls that asked for it, so that each byte an element holds has an owner.
//!
//! The calls are read from the frame records of the stack, which allocates nothing. The tables of the census are made by
//! the system allocator, so the census does not count itself.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};

/// The calls kept for a block, the innermost first.
const DEPTH: usize = 28;
const SITES: usize = 1 << 16;
const BLOCKS: usize = 1 << 21;

#[derive(Clone, Copy, Default, Debug)]
pub struct Counts {
    /// All blocks asked for so far; one that grew counts again.
    pub made: u64,
    pub blocks: i64,
    pub bytes: i64,
    /// The bytes the allocator of the system keeps for these blocks.
    pub kept: i64,
}

impl Counts {
    pub fn since(self, before: Counts) -> Counts {
        Counts {
            made: self.made - before.made,
            blocks: self.blocks - before.blocks,
            bytes: self.bytes - before.bytes,
            kept: self.kept - before.kept,
        }
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Site {
    /// Zero in the first is a place nobody took.
    frames: [usize; DEPTH],
    made: u64,
    blocks: i64,
    bytes: i64,
    kept: i64,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Block {
    pointer: usize,
    size: u32,
    kept: u32,
    site: usize,
}

struct Census {
    sites: *mut Site,
    blocks: *mut Block,
    lost: u64,
}

thread_local! {
    static COUNTS: Cell<Counts> = const { Cell::new(Counts { made: 0, blocks: 0, bytes: 0, kept: 0 }) };
    static KEPT: Cell<bool> = const { Cell::new(false) };
    static CENSUS: RefCell<Census> =
        const { RefCell::new(Census { sites: std::ptr::null_mut(), blocks: std::ptr::null_mut(), lost: 0 }) };
}

#[cfg(target_vendor = "apple")]
fn kept_size(pointer: *mut u8, _size: usize) -> usize {
    unsafe extern "C" {
        fn malloc_size(pointer: *const std::ffi::c_void) -> usize;
    }
    // SAFETY: the pointer is of a block of the system allocator that is not freed.
    unsafe { malloc_size(pointer.cast()) }
}

/// Elsewhere the steps of 16 bytes most allocators have.
#[cfg(not(target_vendor = "apple"))]
fn kept_size(_pointer: *mut u8, size: usize) -> usize {
    size.next_multiple_of(16)
}

/// The return addresses that led here, the innermost first: a frame record is the address of the caller's record and
/// the return address.
#[cfg(all(target_arch = "aarch64", target_vendor = "apple"))]
#[inline(always)]
fn frames() -> [usize; DEPTH] {
    let mut frames = [0; DEPTH];
    let mut record: *const usize;
    // SAFETY: reads the frame pointer register and nothing else.
    unsafe { std::arch::asm!("mov {}, x29", out(reg) record, options(nomem, nostack, preserves_flags)) };
    for frame in &mut frames {
        if record.is_null() || !(record as usize).is_multiple_of(std::mem::align_of::<usize>()) {
            break;
        }
        // SAFETY: every function of this platform that calls another one has a frame record, and their chain ends in a
        // null record; each is read only after the one that points to it, towards the base of the stack.
        let (caller, address) = unsafe { (*record as *const usize, *record.add(1)) };
        if address == 0 {
            break;
        }
        *frame = address;
        if caller <= record {
            break;
        }
        record = caller;
    }
    frames
}

#[cfg(not(all(target_arch = "aarch64", target_vendor = "apple")))]
#[inline(always)]
fn frames() -> [usize; DEPTH] {
    let mut frames = [0; DEPTH];
    frames[0] = 1;
    frames
}

fn home(pointer: usize) -> usize {
    ((pointer as u64 >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - BLOCKS.trailing_zeros())) as usize
}

impl Census {
    fn insert(&mut self, pointer: usize, size: usize, kept: usize, frames: &[usize; DEPTH]) {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for frame in frames {
            hash = (hash ^ *frame as u64).wrapping_mul(0x0100_0000_01b3);
        }
        let mut index = (hash ^ (hash >> 29)) as usize & (SITES - 1);
        // SAFETY: the tables have `SITES` and `BLOCKS` entries and every index is masked to them.
        unsafe {
            let mut looked = 0;
            let site = loop {
                let site = &mut *self.sites.add(index);
                if site.frames[0] == 0 {
                    site.frames = *frames;
                }
                if site.frames == *frames {
                    break site;
                }
                looked += 1;
                if looked == SITES {
                    self.lost += 1;
                    return;
                }
                index = (index + 1) & (SITES - 1);
            };
            site.made += 1;
            site.blocks += 1;
            site.bytes += size as i64;
            site.kept += kept as i64;
            let mut entry = home(pointer);
            while (*self.blocks.add(entry)).pointer != 0 {
                entry = (entry + 1) & (BLOCKS - 1);
            }
            *self.blocks.add(entry) = Block { pointer, size: size as u32, kept: kept as u32, site: index };
        }
    }

    fn remove(&mut self, pointer: usize) {
        // SAFETY: as in `insert`.
        unsafe {
            let mut entry = home(pointer);
            let block = loop {
                let block = *self.blocks.add(entry);
                if block.pointer == 0 {
                    return;
                }
                if block.pointer == pointer {
                    break block;
                }
                entry = (entry + 1) & (BLOCKS - 1);
            };
            let site = &mut *self.sites.add(block.site);
            site.blocks -= 1;
            site.bytes -= i64::from(block.size);
            site.kept -= i64::from(block.kept);
            // The entries after it move back over the gap, each as far as its home allows.
            let (mut gap, mut next) = (entry, (entry + 1) & (BLOCKS - 1));
            loop {
                let moved = *self.blocks.add(next);
                if moved.pointer == 0 {
                    break;
                }
                let from_home = next.wrapping_sub(home(moved.pointer)) & (BLOCKS - 1);
                if from_home >= (next.wrapping_sub(gap) & (BLOCKS - 1)) {
                    *self.blocks.add(gap) = moved;
                    gap = next;
                }
                next = (next + 1) & (BLOCKS - 1);
            }
            (*self.blocks.add(gap)).pointer = 0;
        }
    }
}

struct Counting;

#[inline(always)]
fn allocated(pointer: *mut u8, size: usize) {
    if pointer.is_null() {
        return;
    }
    let kept = kept_size(pointer, size);
    let _ = COUNTS.try_with(|counts| {
        let mut all = counts.get();
        all.made += 1;
        all.blocks += 1;
        all.bytes += size as i64;
        all.kept += kept as i64;
        counts.set(all);
    });
    if KEPT.try_with(Cell::get).unwrap_or(false) {
        let frames = frames();
        let _ = CENSUS.try_with(|census| census.borrow_mut().insert(pointer as usize, size, kept, &frames));
    }
}

#[inline(always)]
fn freed(pointer: *mut u8, size: usize) {
    let kept = kept_size(pointer, size);
    let _ = COUNTS.try_with(|counts| {
        let mut all = counts.get();
        all.blocks -= 1;
        all.bytes -= size as i64;
        all.kept -= kept as i64;
        counts.set(all);
    });
    if KEPT.try_with(Cell::get).unwrap_or(false) {
        let _ = CENSUS.try_with(|census| census.borrow_mut().remove(pointer as usize));
    }
}

// SAFETY: every call goes to the system allocator as it came; what is counted beside it allocates nothing.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller upholds the contract.
        let pointer = unsafe { System.alloc(layout) };
        allocated(pointer, layout.size());
        pointer
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller upholds the contract.
        let pointer = unsafe { System.alloc_zeroed(layout) };
        allocated(pointer, layout.size());
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        freed(pointer, layout.size());
        // SAFETY: the caller upholds the contract.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        freed(pointer, layout.size());
        // SAFETY: the caller upholds the contract.
        let pointer = unsafe { System.realloc(pointer, layout, size) };
        allocated(pointer, size);
        pointer
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

pub fn counts() -> Counts {
    COUNTS.with(Cell::get)
}

/// Begins a census: every block from now on is kept with its calls.
pub fn begin() {
    CENSUS.with(|census| {
        let mut census = census.borrow_mut();
        let sites = Layout::array::<Site>(SITES).expect("a layout");
        let blocks = Layout::array::<Block>(BLOCKS).expect("a layout");
        // SAFETY: neither layout is empty; zeroed entries are free ones, and the tables of the census before have the
        // same layouts.
        unsafe {
            if !census.sites.is_null() {
                System.dealloc(census.sites.cast(), sites);
                System.dealloc(census.blocks.cast(), blocks);
            }
            census.sites = System.alloc_zeroed(sites).cast();
            census.blocks = System.alloc_zeroed(blocks).cast();
        }
        census.lost = 0;
    });
    KEPT.set(true);
}

pub fn end() {
    KEPT.set(false);
}

/// Goes on with the census that [`end`] stopped.
pub fn resume() {
    KEPT.set(true);
}

/// The places that hold blocks now or made some, the most bytes first: a line `site <bytes> <kept> <blocks> <made>
/// <calls ...>` for each.
pub fn write_sites(out: &mut dyn std::io::Write) {
    let running = KEPT.replace(false);
    CENSUS.with(|census| {
        let census = census.borrow();
        let mut sites: Vec<Site> = (0..SITES)
            // SAFETY: the table has `SITES` entries.
            .map(|index| unsafe { *census.sites.add(index) })
            .filter(|site| site.frames[0] != 0 && site.made != 0)
            .collect();
        sites.sort_by_key(|site| std::cmp::Reverse(site.bytes));
        for site in &sites {
            write!(out, "site {} {} {} {}", site.bytes, site.kept, site.blocks, site.made).expect("written");
            for frame in site.frames.iter().take_while(|frame| **frame != 0) {
                write!(out, " {frame:#x}").expect("written");
            }
            writeln!(out).expect("written");
        }
        if census.lost != 0 {
            writeln!(out, "lost {}", census.lost).expect("written");
        }
    });
    KEPT.set(running);
}

/// The address the program is loaded at, against which `atos` reads the calls.
#[cfg(target_vendor = "apple")]
pub fn image_address() -> usize {
    unsafe extern "C" {
        fn _dyld_get_image_header(image_index: u32) -> *const std::ffi::c_void;
    }
    // SAFETY: the first image is the program.
    unsafe { _dyld_get_image_header(0) as usize }
}

#[cfg(not(target_vendor = "apple"))]
pub fn image_address() -> usize {
    0
}
