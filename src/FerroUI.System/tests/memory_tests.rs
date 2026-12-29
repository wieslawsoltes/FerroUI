use super::*;

fn layout(size: usize, align: usize) -> Layout {
    Layout::from_size_align(size, align).unwrap()
}

#[test]
fn every_size_has_a_list_it_fits_into() {
    for size in 1..=LARGEST {
        let (list, rounded) = list_of(layout(size, 8)).unwrap();
        assert!(rounded.size() >= size && rounded.size() < size + STEP && rounded.size() == (list + 1) * STEP);
    }
    assert!(list_of(layout(LARGEST + 1, 8)).is_none() && list_of(layout(64, 64)).is_none());
}

#[test]
fn blocks_that_wait_have_a_limit() {
    let pool = ThreadMemory::<FirstThread>::new();
    let mut blocks = vec![[0_u64; 256]; LIMIT / LARGEST + 1];
    let last = LARGEST / STEP - 1;
    let places: Vec<*mut u8> = blocks.iter_mut().map(|block| block.as_mut_ptr().cast()).collect();
    // SAFETY: the blocks are this vector's, and as large as the list says.
    assert!(places[1..].iter().all(|block| unsafe { pool.keep(last, *block) }) && !unsafe { pool.keep(last, places[0]) });
    assert!(pool.take(0).is_none());
    // The last one first.
    assert!(places[1..].iter().rev().all(|block| pool.take(last) == Some(*block)) && pool.take(last).is_none());
    assert_eq!(pool.waiting.get(), 0);
}

/// The thread of the test alone keeps blocks.
struct Here;

static HERE: AtomicUsize = AtomicUsize::new(0);

// SAFETY: one test sets the number, to that of its own thread.
unsafe impl Owner for Here {
    fn is_here() -> bool {
        HERE.load(Ordering::Relaxed) == thread_token()
    }
}

static MEMORY: ThreadMemory<Here> = ThreadMemory::new();

#[test]
fn memory_keeps_what_is_in_it() {
    HERE.store(thread_token(), Ordering::Relaxed);
    let fill = |block: *mut u8, size: usize, with: u8| (0..size).for_each(|at| unsafe { block.add(at).write(with ^ at as u8) });
    let is_filled = |block: *mut u8, size: usize, with: u8| (0..size).all(|at| unsafe { block.add(at).read() } == with ^ at as u8);
    let mut alive: Vec<(usize, Layout, u8)> = Vec::new();
    let mut chance = 9_u64;
    let mut next = |end: usize| {
        chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        (chance >> 33) as usize % end
    };
    for round in 0..20_000 {
        let (what, size) = (next(5), [1, 8, 40, 200, 1100, 2040, 2100, 9000][next(8)] + next(30));
        // SAFETY: each block is used with the layout it was given for, until it is freed.
        unsafe {
            if what < 2 || alive.is_empty() {
                let layout = layout(size, [1, 8, 16, 64][next(4)]);
                let block = if what == 0 { MEMORY.alloc_zeroed(layout) } else { MEMORY.alloc(layout) };
                assert!(!block.is_null() && block as usize % layout.align() == 0);
                assert!(what != 0 || (0..size).all(|at| block.add(at).read() == 0));
                assert!(alive.iter().all(|(other, taken, _)| *other + taken.size() <= block as usize || block as usize + size <= *other));
                fill(block, size, round as u8);
                alive.push((block as usize, layout, round as u8));
                continue;
            }
            let at = next(alive.len());
            let (block, before, with) = alive.swap_remove(at);
            let block = block as *mut u8;
            assert!(is_filled(block, before.size(), with));
            match what {
                2 if alive.len() < 300 => {
                    let block = MEMORY.realloc(block, before, size);
                    assert!(is_filled(block, size.min(before.size()), with));
                    fill(block, size, with);
                    alive.push((block as usize, layout(size, before.align()), with));
                }
                // Another thread frees it, and what it makes itself is freed here.
                3 => {
                    let block = block as usize;
                    let made = std::thread::spawn(move || {
                        MEMORY.dealloc(block as *mut u8, before);
                        MEMORY.alloc(layout(size, 8)) as usize
                    });
                    MEMORY.dealloc(made.join().unwrap() as *mut u8, layout(size, 8));
                }
                _ => MEMORY.dealloc(block, before),
            }
        }
    }
    for (block, layout, with) in alive {
        // SAFETY: as above.
        unsafe {
            assert!(is_filled(block as *mut u8, layout.size(), with));
            MEMORY.dealloc(block as *mut u8, layout);
        }
    }
}

#[test]
fn the_first_thread_that_asks_is_the_owner() {
    let is_first = FirstThread::is_here();
    assert_eq!(is_first, FirstThread::is_here());
    let other = std::thread::spawn(FirstThread::is_here).join().unwrap();
    assert!(!(is_first && other));
}

/// Every thread is the owner: for memory that one test has for itself.
struct Whoever;

// SAFETY: the memory below is reached by the thread of its test alone.
unsafe impl Owner for Whoever {
    fn is_here() -> bool {
        true
    }
}

#[test]
fn a_size_has_a_block_after_one_was_freed() {
    let pool = ThreadMemory::<Whoever>::new();
    // One that never waits is never missed.
    assert!(!pool.has(1) && !pool.has(40) && !pool.has(LARGEST) && pool.has(LARGEST + 1));
    // SAFETY: each block is freed with the layout it was given for.
    unsafe {
        let block = pool.alloc(layout(40, 8));
        assert!(!pool.has(40));
        pool.dealloc(block, layout(40, 8));
        assert!(!pool.has(32) && pool.has(33) && pool.has(48) && !pool.has(49));
        let again = pool.alloc(layout(48, 8));
        assert!(again == block && !pool.has(40));
        System.dealloc(again, layout(48, 16));
    }
}
