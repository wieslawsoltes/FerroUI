//! What it takes to make an element for .NET and to let go of it. It measures, and tests nothing: called by `tests::on_the_ui_thread` of the
//! crate with `--include-ignored`.

use crate::managed::tests::class;
use crate::managed::{ferro_avalonia_make, Made};
use ferroui_base::{FerroObject, Ref, TypeInfo};
use ferroui_capi::{ferro_init, FERRO_OK};
use std::ffi::c_void;
use std::hint::black_box;
use std::mem::size_of;
use std::time::Instant;

const ELEMENTS: usize = 1024;
/// As .NET asks for them, and lets go of them.
const BATCH: usize = 64;

/// The least time for one of the elements, in nanoseconds, of many rounds.
fn least(mut round: impl FnMut()) -> f64 {
    let time = |round: &mut dyn FnMut()| {
        let from = Instant::now();
        round();
        from.elapsed().as_nanos() as f64 / ELEMENTS as f64
    };
    (0..300).map(|_| time(&mut round)).fold(f64::MAX, f64::min)
}

/// Makes and releases as .NET does: the least time for each of the two.
fn as_net(class: *const TypeInfo) -> (f64, f64) {
    let mut made: Vec<Made> = Vec::with_capacity(ELEMENTS);
    let (mut making, mut releasing) = (f64::MAX, f64::MAX);
    for _ in 0..300 {
        let from = Instant::now();
        for batch in 0..ELEMENTS / BATCH {
            // SAFETY: the vector has room for all of them.
            assert_eq!(unsafe { ferro_avalonia_make(class, BATCH as i32, made.as_mut_ptr().add(batch * BATCH)) }, BATCH as i32);
        }
        // SAFETY: they are written.
        unsafe { made.set_len(ELEMENTS) };
        for (at, made) in made.iter().enumerate() {
            made.take(Made::data(at));
        }
        making = making.min(from.elapsed().as_nanos() as f64 / ELEMENTS as f64);
        let from = Instant::now();
        for (batch, made) in made.chunks(BATCH).enumerate() {
            let handles: [_; BATCH] = std::array::from_fn(|at| made[at].handle());
            let peers: [_; BATCH] = std::array::from_fn(|at| Made::data(batch * BATCH + at));
            // SAFETY: as many of both.
            assert_eq!(unsafe { crate::ferro_avalonia_batch_release(handles.as_ptr(), peers.as_ptr(), BATCH as i64) }, BATCH as i64);
        }
        releasing = releasing.min(from.elapsed().as_nanos() as f64 / ELEMENTS as f64);
        made.clear();
    }
    (making, releasing)
}

impl Made {
    fn data(at: usize) -> *mut c_void {
        ((at + 1) * 16) as *mut c_void
    }
}

pub(crate) fn times_of_an_element() {
    assert_eq!(ferro_init(), FERRO_OK);
    let mut all: Vec<Ref<FerroObject>> = Vec::with_capacity(ELEMENTS);
    let classes = [
        ("Border", size_of::<ferroui_controls::Border>()),
        ("Panel", size_of::<ferroui_controls::Panel>()),
        ("TextBlock", size_of::<ferroui_controls::TextBlock>()),
        ("ContentControl", size_of::<ferroui_controls::ContentControl>()),
        ("Button", size_of::<ferroui_controls::Button>()),
    ];
    for (name, size) in classes {
        // SAFETY: a type of FerroUI.
        let type_info = unsafe { &*crate::managed::tests::type_named(name) };
        let make = type_info.default_constructor().unwrap();
        let alone = least(|| {
            all.extend((0..ELEMENTS).map(|_| black_box(make())));
            all.clear();
        });
        let (making, releasing) = as_net(class(name, 0));
        println!("{name:<16} {:>5} bytes   made and dropped {alone:6.1} ns   for .NET {making:6.1} ns, released {releasing:6.1} ns", size);
    }
    let mut blocks: Vec<Box<[u8; 1100]>> = Vec::with_capacity(ELEMENTS);
    println!("a block of 1100 bytes {:6.1} ns", least(|| {
        blocks.extend((0..ELEMENTS).map(|_| black_box(Box::new([0_u8; 1100]))));
        blocks.clear();
    }));
}
