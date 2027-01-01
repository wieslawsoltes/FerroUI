//! Files that are broken, by accident or on purpose. They must neither stop the program nor take
//! long or much memory.

use crate::build::*;
use crate::describe::parse;
use ferroui_metafile::{Picture, RoughFonts};
use ferroui_render::Renderer;
use std::time::{Duration, Instant};

const OPAQUE_RED: u32 = 0xFFFF_0000;

/// Numbers that look random and are the same in every run.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }
}

fn wmf() -> Vec<u8> {
    let table = [0, 0xFF_0000, 0xFF00, 0xFF];
    let scans = [0, 6, 0, 0, 0, 1, 0, 0, 0, 0, 0, 2, 10, 20, 30, 40, 2];
    Wmf::new(100, 100)
        .pen(1, 1, RED)
        .brush(2, BLUE, 3)
        .font(-20, 300, 204, "Arial")
        .bytes(0x06FF, &words(&scans))
        .bytes(
            0x0142,
            &[
                words(&[5, 0]),
                Dib::new(8, 8, 8, 1, &table, &[8, 1, 0, 0, 8, 2, 0, 1]).packed(),
            ]
            .concat(),
        )
        .select(0)
        .select(1)
        .select(2)
        .record(0x001E, &[])
        .record(0x012C, &[3])
        .rectangle(0, 0, 60, 60)
        .record(0x0817, &[0, 50, 50, 100, 100, 100, 0, 0])
        .record(0x0538, &[2, 3, 2, 0, 0, 10, 0, 0, 10, 20, 20, 30, 40])
        .record(0x0127, &[-1])
        .text(50, 50, b"Text")
        .ext_text([10, 10], 6, Some([0, 0, 50, 50]), b"abc", &[9, 8, 7])
        .stretch_dib(
            SRCAND,
            &Dib::new(3, 2, 4, 2, &table, &[3, 0x12, 0, 0, 3, 0x30, 0, 1]),
            [0, 0, 3, 2],
            [0, 0, 50, 50],
        )
        .stretch_dib(SRCPAINT, &Dib::red_and_blue(), [0, 0, 2, 1], [0, 0, 50, 50])
        .record(
            0x0B23,
            &[
                0x20, 0xCC, 1, 9, 0, 0, 10, 90, 0, 0, 0, 9, 1, 4, 0x101, -0x7FAB, 0,
            ],
        )
        .build()
}

fn emf() -> Vec<u8> {
    let curve = [longs(&[0; 4]), longs(&[3]), words(&[0, 50, 50, 50, 50, 0])].concat();
    Emf::new(1, 1)
        .record(17, &[8])
        .record(9, &[96, 96])
        .record(11, &[96, 96])
        .pen(1, 2, 1, RED)
        .brush(2, BLUE)
        .font(3, -20, 450, "Arial")
        .record(59, &[])
        .record(27, &[10, 10])
        .bytes(88, &curve)
        .record(61, &[])
        .record(60, &[])
        .record(63, &[0; 4])
        .record(30, &[5, 5, 90, 90])
        .record(8, &[0, 0, 0, 0, 2, 4, 2, 2, 0, 0, 20, 0, 20, 30, 40, 50])
        .text([10, 40], 6, [0, 0, 50, 50], &utf16("abc"), &[12, 9, 9])
        .stretch_blt(
            114,
            0x0180_0000,
            &Dib::new(2, 1, 32, 0, &[], &[9; 8]),
            [0, 0, 2, 1],
            [0, 0, 9, 9],
        )
        .stretch_blt(
            77,
            SRCINVERT,
            &Dib::red_and_blue(),
            [0, 0, 2, 1],
            [0, 0, 9, 9],
        )
        .build()
}

fn emf_plus() -> Vec<u8> {
    let path = [
        longs(&[3, 0x5000]),
        words(&[10, 10, 50, 10, 50, 40]),
        vec![1, 0, 2, 1],
    ]
    .concat();
    let sized = [longs(&[path.len() as i32 + 4, VERSION]), path.clone()].concat();
    let nodes = [
        longs(&[2, 4, 0x1000_0000]),
        floats(&[0.0, 0.0, 60.0, 60.0]),
        longs(&[0x1000_0001]),
        sized,
    ]
    .concat();
    let corners = floats(&[0.0, 0.0, 50.0, 0.0, 50.0, 50.0]);
    let center = [
        longs(&[3, 0, 4, OPAQUE_RED as i32]),
        floats(&[25.0, 25.0]),
        longs(&[1, -1, 3]),
    ]
    .concat();
    let bitmap = [longs(&[1, 2, 1, 8, 0x26_200A, 0]), vec![7; 8]].concat();
    let inner = [
        longs(&[2, 3, 0]),
        Emf::new(1, 1).rectangle(0, 0, 9, 9).build(),
    ]
    .concat();
    let image = [
        longs(&[0, 2]),
        floats(&[0.0, 0.0, 2.0, 1.0, 10.0, 20.0, 40.0, 30.0]),
    ]
    .concat();
    let text = [
        longs(&[OPAQUE_RED as i32, 9, 7]),
        floats(&[0.0, 0.0, 40.0, 40.0]),
        utf16("one two"),
    ]
    .concat();
    let caps = [longs(&[0x14, 0x11, 3])].concat();
    let records = Plus::header(true)
        .object(kind::PATH | 1, &path)
        .object(kind::REGION | 2, &nodes)
        .object(kind::BRUSH | 3, &[center, corners].concat())
        .object(kind::IMAGE | 4, &bitmap)
        .object(kind::IMAGE | 5, &inner)
        .font(6, 20.0, "Arial")
        .pen(7, OPAQUE_RED, 3.0, 2 | 4 | 0x20, &caps)
        .record(0x4025, 0, &longs(&[1]))
        .record(0x4034, 2, &[])
        .record(0x4014, 1, &longs(&[3]))
        .record(0x4026, 0, &longs(&[1]))
        .record(0x4015, 1, &longs(&[7]))
        .record(
            0x400D,
            0x4007,
            &[longs(&[3]), words(&[10, 10, 60, 10, 60, 60])].concat(),
        )
        .record(0x401A, 4, &image)
        .record(0x401A, 5, &image)
        .record(0x401C, 0x8006, &text);
    Emf::new(1, 1).plus(&records).build()
}

/// Reads a file, and draws it as well with a renderer.
fn read(data: &[u8], renderer: Option<&Renderer>) {
    let Some(picture) = Picture::parse(data, &RoughFonts) else {
        return;
    };
    if let Some(renderer) = renderer {
        let scene = picture.to_scene(&**renderer.render_interface());
        let target = renderer.create_offscreen(64, 64);
        target.draw(|canvas| scene.draw_to(canvas.raw_context()));
    }
}

#[test]
fn the_files_of_the_tests_are_whole() {
    assert!(parse(&wmf()).operations.len() > 10);
    assert!(parse(&emf()).operations.len() > 5);
    assert_eq!(parse(&emf_plus()).operations.len(), 8);
}

#[test]
fn files_may_end_anywhere() {
    for data in [wmf(), emf(), emf_plus()] {
        for length in 0..data.len() {
            read(&data[..length], None);
        }
    }
}

#[test]
fn files_may_have_wrong_bytes() {
    const VALUES: [u8; 8] = [0, 1, 2, 0x7F, 0x80, 0xFE, 0xFF, 0x40];
    let renderer = Renderer::new().unwrap();
    let mut random = Random(0x1234_5678_9ABC_DEF1);
    for data in [wmf(), emf(), emf_plus()] {
        // One wrong byte after the other.
        for index in 0..data.len() {
            for value in [0, 0x7F, 0xFF] {
                let mut broken = data.clone();
                broken[index] = value;
                read(&broken, None);
            }
        }
        // Several of them, of which some are drawn.
        for round in 0..3000 {
            let mut broken = data.clone();
            for _ in 0..1 + random.below(6) {
                let index = random.below(broken.len());
                let value = VALUES[random.below(VALUES.len())];
                match random.below(4) {
                    0 => broken[index] = random.next() as u8,
                    1 => broken[index] ^= 1 << random.below(8),
                    2 => {
                        let end = (index + 4).min(broken.len());
                        broken[index..end].fill(value);
                    }
                    _ => broken[index] = value,
                }
            }
            read(&broken, (round % 20 == 0).then_some(&renderer));
        }
        // Parts in another order.
        for _ in 0..500 {
            let (from, to) = (random.below(data.len()), random.below(data.len()));
            let length = random.below(64).min(data.len() - from.max(to));
            let mut broken = data.clone();
            broken.copy_within(from..from + length, to);
            read(&broken, None);
        }
    }
}

/// Reads a hostile file. The time is long enough for a slow machine, and far shorter than what the
/// file asks for.
fn read_in_time(data: &[u8]) -> Picture {
    let start = Instant::now();
    let picture = parse(data);
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
    picture
}

#[test]
fn large_sizes_take_no_memory() {
    // A bitmap of 30,000 x 30,000 pixels without any of them.
    let huge = Dib::new(30_000, 30_000, 1, 0, &[0, 0xFF_FFFF], &[0; 8]);
    let file = Wmf::new(100, 100).stretch_dib(SRCCOPY, &huge, [0, 0, 100, 100], [0, 0, 100, 100]);
    assert!(read_in_time(&file.build()).operations.is_empty());
    let image = [
        longs(&[1, 30_000, 30_000, 120_000, 0x26_200A, 0]),
        vec![0; 64],
    ]
    .concat();
    let records = Plus::header(false).object(kind::IMAGE | 1, &image);
    read_in_time(&Emf::new(1, 1).plus(&records).build());
    // Small ones that are large together: every one has the pixels for a megabyte of data.
    let mut file = Wmf::new(100, 100);
    let dib = Dib::new(1000, 1000, 1, 0, &[0, 0xFF_FFFF], &[0; 8]);
    for _ in 0..2000 {
        file = file.stretch_dib(SRCCOPY, &dib, [0, 0, 1000, 1000], [0, 0, 100, 100]);
    }
    assert!(read_in_time(&file.build()).operations.len() < 50);
}

#[test]
fn pictures_in_a_picture_share_what_it_may_take() {
    let dib = Dib::new(250, 250, 1, 0, &[0, 0xFF_FFFF], &[0; 8]);
    let inner = Emf::new(1, 1)
        .stretch_blt(77, SRCCOPY, &dib, [0, 0, 250, 250], [0, 0, 9, 9])
        .build();
    let image = [longs(&[2, 3, inner.len() as i32]), inner].concat();
    let place = [
        longs(&[0, 2]),
        floats(&[0.0, 0.0, 96.0, 96.0, 0.0, 0.0, 96.0, 96.0]),
    ]
    .concat();
    let mut records = Plus::header(false);
    for _ in 0..2000 {
        records = records
            .object(kind::IMAGE | 1, &image)
            .record(0x401A, 1, &place);
    }
    let data = Emf::new(1, 1).plus(&records).build();
    let picture = read_in_time(&data);
    let images = picture
        .operations
        .iter()
        .map(|operation| match &operation.drawing {
            ferroui_metafile::Drawing::Picture { picture, .. } => picture.operations.len(),
            _ => 0,
        });
    // 62,500 pixels for each of them, and 128 for every byte of the file at most.
    assert!(images.sum::<usize>() * 62_500 <= data.len() * 128);
}

#[test]
fn many_drawings_of_one_thing_end() {
    // A picture with many lines that is drawn many times.
    let points: Vec<i16> = (0..20_000).map(|index| (index * 37 % 90) as i16).collect();
    let lines = [
        longs(&[0, 0, 0, 0, points.len() as i32 / 2]),
        words(&points),
    ]
    .concat();
    let inner = Emf::new(1, 1).bytes(87, &lines).build();
    let image = [longs(&[2, 3, inner.len() as i32]), inner].concat();
    let place = [
        longs(&[0, 2]),
        floats(&[0.0, 0.0, 96.0, 96.0, 0.0, 0.0, 96.0, 96.0]),
    ]
    .concat();
    let mut records = Plus::header(false).object(kind::IMAGE | 1, &image);
    for _ in 0..50_000 {
        records = records.record(0x401A, 1, &place);
    }
    assert!(
        read_in_time(&Emf::new(1, 1).plus(&records).build())
            .operations
            .len()
            < 20_000
    );
    // Texts that all have the same long string.
    let count = 2_000;
    let fixed = 40 + 40 * count;
    let mut parameters = [
        longs(&[0, 0, 0, 0, 2]),
        floats(&[1.0, 1.0]),
        longs(&[count]),
    ]
    .concat();
    for _ in 0..count {
        parameters.extend(longs(&[0, 0, 100_000, fixed, 0, 0, 0, 0, 0, 0]));
    }
    parameters.extend(vec![b'a'; 200_000]);
    assert!(
        read_in_time(&Emf::new(1, 1).bytes(97, &parameters).build())
            .operations
            .len()
            < 1_000
    );
}

#[test]
fn clips_do_not_grow_without_end() {
    // Holes that cut all the rectangles there are.
    let mut file = Emf::new(1, 1);
    for index in 0..20_000 {
        let at = index * 7 % 96;
        file = if index % 2 == 0 {
            file.record(29, &[at, 0, at + 1, 96])
        } else {
            file.record(29, &[0, at, 96, at + 1])
        };
        file = file.rectangle(0, 0, 9, 9);
    }
    read_in_time(&file.build());
    // Regions of circles in one another.
    let circle = [
        longs(&[2, 0x4000]),
        words(&[10, 10, 50, 40]),
        vec![0, 1, 0, 0],
    ]
    .concat();
    let mut records = Plus::header(false).object(kind::PATH | 1, &circle);
    for index in 0..20_000_u16 {
        records = records
            .record(0x4033, 1 | (2 + index % 3) << 8, &[])
            .fill_rect(OPAQUE_RED, [0.0, 0.0, 9.0, 9.0]);
    }
    let picture = read_in_time(&Emf::new(1, 1).plus(&records).build());
    assert!(!picture.operations.is_empty());
    // Nodes of a region in one another.
    let nodes = [longs(&[2]), longs(&vec![1; 100_000])].concat();
    let records = Plus::header(false)
        .object(kind::REGION | 2, &nodes)
        .record(0x4034, 2, &[]);
    read_in_time(
        &Emf::new(1, 1)
            .plus(&records.fill_rect(OPAQUE_RED, [0.0, 0.0, 9.0, 9.0]))
            .build(),
    );
}

#[test]
fn records_may_not_reach_into_others() {
    // Each record says that all the others are a part of it.
    let mut records = Plus::header(false);
    for _ in 0..200_000 {
        records = records.sized(0x400C, 0xC000, usize::MAX >> 33, &[]);
    }
    assert!(read_in_time(&Emf::new(1, 1).plus(&records).build())
        .operations
        .is_empty());
}

#[test]
fn lines_with_countless_dashes_are_solid() {
    let file = Wmf::placed([0, 0, 100, 100], 96)
        .record(0x020C, &[1, 1])
        .pen(2, 0, RED)
        .select(0);
    let picture = parse(&file.record(0x0213, &[30_000, 30_000]).build());
    for operation in &picture.operations {
        let ferroui_metafile::Drawing::Stroke { stroke, .. } = &operation.drawing else {
            panic!("no line")
        };
        assert!(stroke.dashes.is_empty());
    }
}

#[test]
fn states_are_not_saved_without_end() {
    let mut file = Wmf::new(10, 10);
    for _ in 0..100_000 {
        file = file.record(0x001E, &[]);
    }
    read_in_time(
        &file
            .record(0x0127, &[i16::MIN])
            .record(0x0127, &[i16::MAX])
            .rectangle(0, 0, 9, 9)
            .build(),
    );
}
