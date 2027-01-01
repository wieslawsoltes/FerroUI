//! EMF+ records, in the comments of enhanced metafiles.

use crate::build::*;
use crate::describe::{describe, parse, pixels};
use ferroui_drawingml::geometry::PathCommand;
use ferroui_metafile::{Advance, Cap, Drawing, Join, Outline, Paint, Repeat, Stroke};

const SAVE: u16 = 0x4025;
const RESTORE: u16 = 0x4026;
const DRAW_LINES: u16 = 0x400D;
const DRAW_PATH: u16 = 0x4015;
/// Coordinates are 16-bit integers.
const COMPRESSED: u16 = 0x4000;

const OPAQUE_RED: u32 = 0xFFFF_0000;
const OPAQUE_BLUE: u32 = 0xFF00_00FF;

fn file(records: &Plus) -> Vec<u8> {
    Emf::new(1, 1).plus(records).build()
}

fn plus() -> Plus {
    Plus::header(false)
}

/// The only line of a file.
fn line_of(records: &Plus) -> (Outline, Stroke) {
    let picture = parse(&file(records));
    let Drawing::Stroke { outline, stroke } = &picture.operations[0].drawing else {
        panic!("no line")
    };
    ((**outline).clone(), (**stroke).clone())
}

/// A path of points and the kinds of them, without the version in front.
fn path(points: &[[f32; 2]], kinds: &[u8]) -> Vec<u8> {
    [
        longs(&[points.len() as i32, 0]),
        floats(points.as_flattened()),
        kinds.to_vec(),
    ]
    .concat()
}

fn triangle() -> Vec<u8> {
    path(&[[10.0, 10.0], [50.0, 10.0], [50.0, 40.0]], &[0, 1, 0x81])
}

/// Data with the version and its size in front.
fn sized(data: &[u8]) -> Vec<u8> {
    let padded = (data.len() + 4).next_multiple_of(4);
    let mut all = longs(&[padded as i32, VERSION]);
    all.extend(data);
    all.resize(padded + 4, 0);
    all
}

#[test]
fn the_records_of_emf_plus_take_over() {
    let picture = plus().fill_rect(OPAQUE_RED, [10.0, 20.0, 30.0, 40.0]);
    let dual = Emf::new(1, 1)
        .no_pen()
        .plus(&picture)
        .rectangle(10, 20, 40, 60);
    assert_eq!(describe(&dual.build()), ["fill ff0000 10,20 30x40"]);
    // EMF records draw between a record that asks for it and the next one of EMF+.
    let between = Emf::new(1, 1)
        .no_pen()
        .plus(&picture.clone().record(0x4004, 0, &[]))
        .rectangle(0, 0, 9, 9)
        .plus(&Plus::default().fill_rect(OPAQUE_BLUE, [1.0, 1.0, 2.0, 2.0]))
        .rectangle(0, 0, 9, 9)
        .plus(&Plus::default().record(0x4002, 0, &[]));
    let expected = [
        "fill ff0000 10,20 30x40",
        "fill ffffff 0,0 9x9",
        "fill 0000ff 1,1 2x2",
    ];
    assert_eq!(describe(&between.build()), expected);
    // The state of the device goes on while nothing is drawn.
    let state = Emf::new(1, 1)
        .plus(&plus())
        .no_pen()
        .brush(1, GREEN)
        .plus(&Plus::default().record(0x4004, 0, &[]));
    assert_eq!(
        describe(&state.rectangle(0, 0, 9, 9).build()),
        ["fill 00ff00 0,0 9x9"]
    );
}

#[test]
fn shapes_are_filled() {
    let brush = longs(&[OPAQUE_RED as i32]);
    let fill = |kind, flags: u16, rest: &[u8]| {
        describe(&file(&plus().record(
            kind,
            0x8000 | flags,
            &[&brush, rest].concat(),
        )))
    };
    let short = [longs(&[2]), words(&[1, 2, 3, 4, 10, 20, 30, 40])].concat();
    assert_eq!(fill(0x400A, COMPRESSED, &short), ["fill ff0000 1,2 39x58"]);
    let points = floats(&[0.0, 0.0, 20.0, 0.0, 20.0, 30.0]);
    assert_eq!(
        fill(0x400C, 0, &[longs(&[3]), points.clone()].concat()),
        ["fill ff0000 0,0 20x30"]
    );
    // Points as distances of one or two bytes: 20 to the right, 30 down, 100 to the left.
    let relative = [longs(&[4]), vec![50, 0, 20, 0, 0, 30, 0xFF, 0x9C, 0]].concat();
    assert_eq!(fill(0x400C, 0x800, &relative), ["fill ff0000 -30,0 100x30"]);
    let area = floats(&[10.0, 10.0, 40.0, 40.0]);
    assert_eq!(fill(0x400E, 0, &area), ["fill ff0000 10,10 40x40"]);
    // A quarter from the right down: here the angles go with the clock.
    assert_eq!(
        fill(0x4010, 0, &[floats(&[0.0, 90.0]), area].concat()),
        ["fill ff0000 30,30 20x20"]
    );
    let closed = [floats(&[0.0]), longs(&[3]), points].concat();
    assert_eq!(fill(0x4016, 0, &closed), ["fill ff0000 0,0 20x30"]);
    assert_eq!(
        describe(&file(&plus().record(0x4009, 0, &brush))),
        ["fill ff0000 0,0 96x96"]
    );
    // A count that is larger than the data.
    assert!(fill(0x400C, 0, &[longs(&[-1]), floats(&[0.0; 6])].concat()).is_empty());
}

#[test]
fn lines_are_drawn_with_pens() {
    let pen = plus().pen(3, OPAQUE_BLUE, 2.0, 0, &[]);
    let draw =
        |kind, flags: u16, data: &[u8]| describe(&file(&pen.clone().record(kind, 3 | flags, data)));
    let line = |rect: &str| [format!("line 0000ff 2 {rect}")];
    let area = floats(&[10.0, 10.0, 40.0, 40.0]);
    assert_eq!(
        draw(0x400B, 0, &[longs(&[1]), area.clone()].concat()),
        line("10,10 40x40")
    );
    assert_eq!(draw(0x400F, 0, &area), line("10,10 40x40"));
    assert_eq!(
        draw(0x4012, 0, &[floats(&[0.0, 90.0]), area.clone()].concat()),
        line("30,30 20x20")
    );
    assert_eq!(
        draw(0x4011, 0, &[floats(&[180.0, 90.0]), area].concat()),
        line("10,10 20x20")
    );
    let points = words(&[0, 0, 20, 0, 20, 30, 0, 30]);
    let counted = [longs(&[4]), points.clone()].concat();
    assert_eq!(draw(DRAW_LINES, COMPRESSED, &counted), line("0,0 20x30"));
    assert_eq!(draw(0x4019, COMPRESSED, &counted), line("0,0 20x30"));
    let curve = [floats(&[0.0]), longs(&[1, 2, 4]), points.clone()].concat();
    // Two pieces from the second point on.
    assert_eq!(draw(0x4018, COMPRESSED, &curve), line("0,0 20x30"));
    let short = [floats(&[0.0]), longs(&[1, 1, 4]), points].concat();
    assert_eq!(draw(0x4018, COMPRESSED, &short), line("20,0 0x30"));
    // A number without a pen.
    assert!(describe(&file(&pen.record(
        0x400F,
        9,
        &floats(&[0.0, 0.0, 9.0, 9.0])
    )))
    .is_empty());
}

#[test]
fn pens_have_dashes_caps_and_joins() {
    let straight = [longs(&[2]), words(&[10, 10, 60, 10])].concat();
    let draw = |flags, rest: &[u8]| {
        line_of(
            &plus()
                .pen(0, OPAQUE_BLUE, 4.0, flags, rest)
                .record(DRAW_LINES, COMPRESSED, &straight),
        )
    };
    let (_, plain) = draw(0, &[]);
    assert_eq!(
        (plain.cap, plain.join, plain.dashes.len()),
        (Cap::Flat, Join::Miter, 0)
    );
    // Caps at both ends, a join, a style of dashes and the caps of them.
    let (_, round) = draw(2 | 4 | 8, &longs(&[2, 2, 2]));
    assert_eq!((round.cap, round.join), (Cap::Round, Join::Round));
    assert_eq!(draw(0x20, &longs(&[3])).1.dashes, [3.0, 1.0, 1.0, 1.0]);
    let (_, own) = draw(
        0x20 | 0x80 | 0x100,
        &[
            longs(&[5]),
            floats(&[1.5]),
            longs(&[2]),
            floats(&[4.0, 2.0]),
        ]
        .concat(),
    );
    assert_eq!((own.dashes, own.dash_offset), (vec![4.0, 2.0], 1.5));
    // An arrow is a figure at the end of the line, which ends under it.
    let arrow = plus()
        .pen(0, OPAQUE_BLUE, 4.0, 4, &longs(&[0x14]))
        .record(DRAW_LINES, COMPRESSED, &straight);
    let picture = parse(&file(&arrow));
    let bounds: Vec<_> = picture
        .operations
        .iter()
        .map(|operation| match &operation.drawing {
            Drawing::Stroke { outline, .. } | Drawing::Fill { outline, .. } => {
                outline.bounds().unwrap()
            }
            _ => panic!("no outline"),
        })
        .collect();
    assert!(bounds[0].right() < 55.0 && bounds[1].right() > 59.0 && bounds[1].height > 7.0);
}

#[test]
fn paths_in_all_forms() {
    let all = |data: &[u8]| {
        describe(&file(
            &plus().object(kind::PATH | 1, data).fill_path(OPAQUE_RED, 1),
        ))
    };
    assert_eq!(all(&triangle()), ["fill ff0000 10,10 40x30"]);
    let short = [
        longs(&[3, 0x4000]),
        words(&[10, 10, 50, 10, 50, 40]),
        vec![0, 1, 0x81],
    ]
    .concat();
    assert_eq!(all(&short), ["fill ff0000 10,10 40x30"]);
    // The kinds as runs: one start and two lines.
    let runs = [
        longs(&[3, 0x5000]),
        words(&[10, 10, 50, 10, 50, 40]),
        vec![1, 0, 2, 1],
    ]
    .concat();
    assert_eq!(all(&runs), ["fill ff0000 10,10 40x30"]);
    let empty_run = [
        longs(&[3, 0x5000]),
        words(&[10, 10, 50, 10, 50, 40]),
        vec![0, 0, 0, 0],
    ]
    .concat();
    assert!(all(&empty_run).is_empty());
    let pen = longs(&[2]);
    let drawn = plus()
        .object(kind::PATH | 1, &triangle())
        .pen(2, OPAQUE_BLUE, 2.0, 0, &[])
        .record(DRAW_PATH, 1, &pen);
    let (outline, _) = line_of(&drawn);
    assert_eq!(outline.commands.last(), Some(&PathCommand::Close));
}

#[test]
fn objects_may_take_several_records() {
    let data = [longs(&[VERSION]), triangle()].concat();
    let data = [
        data.clone(),
        vec![0; data.len().next_multiple_of(4) - data.len()],
    ]
    .concat();
    let half = data.len() / 8 * 4;
    let name = 0x8000 | kind::PATH | 1;
    let parts = [&data[..half], &data[half..]];
    let expected = ["fill ff0000 10,10 40x30"];
    // Each part begins with the size of the whole object, behind the size of its data.
    let total = longs(&[data.len() as i32]);
    let written = parts.iter().fold(plus(), |plus, part| {
        plus.record(0x4008, name, &[&total, *part].concat())
    });
    assert_eq!(describe(&file(&written.fill_path(OPAQUE_RED, 1))), expected);
    // The two sizes the other way round.
    let specified = parts.iter().fold(plus(), |plus, part| {
        plus.sized(
            0x4008,
            name,
            data.len(),
            &[&longs(&[part.len() as i32]), *part].concat(),
        )
    });
    assert_eq!(
        describe(&file(&specified.fill_path(OPAQUE_RED, 1))),
        expected
    );
    // The last part may say that it is the last one. It has no size of the whole then.
    let last = plus()
        .record(0x4008, name, &[&total, parts[0]].concat())
        .record(0x4008, kind::PATH | 1, parts[1]);
    assert_eq!(describe(&file(&last.fill_path(OPAQUE_RED, 1))), expected);
    // Another object in between ends the first one.
    let torn = plus()
        .record(0x4008, name, &[&total, parts[0]].concat())
        .solid(5, OPAQUE_RED);
    let torn = torn.record(0x4008, name, &[&total, parts[1]].concat());
    assert!(describe(&file(&torn.fill_path(OPAQUE_RED, 1))).is_empty());
}

#[test]
fn the_world_and_the_page_are_transformed() {
    let draw = |records: Plus| {
        describe(&file(
            &records.fill_rect(OPAQUE_RED, [0.0, 0.0, 10.0, 10.0]),
        ))
        .remove(0)
    };
    let double = plus().record(0x402E, 0, &floats(&[2.0, 2.0]));
    assert_eq!(draw(double.clone()), "fill ff0000 0,0 20x20");
    // Before the other changes, and after them.
    assert_eq!(
        draw(double.clone().record(0x402D, 0, &floats(&[10.0, 5.0]))),
        "fill ff0000 20,10 20x20"
    );
    assert_eq!(
        draw(double.clone().record(0x402D, 0x2000, &floats(&[10.0, 5.0]))),
        "fill ff0000 10,5 20x20"
    );
    assert_eq!(
        draw(double.clone().record(0x402F, 0x2000, &floats(&[90.0]))),
        "fill ff0000 -20,0 20x20"
    );
    assert_eq!(
        draw(double.clone().record(0x402B, 0, &[])),
        "fill ff0000 0,0 10x10"
    );
    assert_eq!(
        draw(double.record(0x402A, 0, &floats(&[1.0, 0.0, 0.0, 3.0, 1.0, 1.0]))),
        "fill ff0000 1,1 10x30"
    );
    // Points of 1/72 inch, twice as large.
    assert_eq!(
        draw(plus().record(0x4030, 3, &floats(&[2.0]))),
        "fill ff0000 0,0 26.67x26.67"
    );
}

#[test]
fn states_and_containers_are_restored() {
    let rect = [0.0, 0.0, 10.0, 10.0];
    let double = |plus: Plus| plus.record(0x402E, 0, &floats(&[2.0, 2.0]));
    let saved = double(double(plus()).record(SAVE, 0, &longs(&[7]))).fill_rect(OPAQUE_RED, rect);
    let saved = saved
        .record(RESTORE, 0, &longs(&[7]))
        .fill_rect(OPAQUE_RED, rect);
    // There is no such number.
    let saved = saved
        .record(RESTORE, 0, &longs(&[9]))
        .fill_rect(OPAQUE_RED, rect);
    let expected = [
        "fill ff0000 0,0 40x40",
        "fill ff0000 0,0 20x20",
        "fill ff0000 0,0 20x20",
    ];
    assert_eq!(describe(&file(&saved)), expected);
    // A container of 10 x 10 units in a place of 40 x 20, in a world that is twice as large.
    let parts = [
        floats(&[1.0, 1.0, 40.0, 20.0, 0.0, 0.0, 10.0, 10.0]),
        longs(&[1]),
    ]
    .concat();
    let container = double(plus())
        .record(0x4027, 2, &parts)
        .fill_rect(OPAQUE_RED, rect);
    let container = container
        .record(0x4029, 0, &longs(&[1]))
        .fill_rect(OPAQUE_RED, rect);
    assert_eq!(
        describe(&file(&container)),
        ["fill ff0000 2,2 80x40", "fill ff0000 0,0 20x20"]
    );
    let plain = double(double(plus()).record(0x4028, 0, &longs(&[1]))).fill_rect(OPAQUE_RED, rect);
    assert_eq!(describe(&file(&plain)), ["fill ff0000 0,0 40x40"]);
}

#[test]
fn clips_are_combined() {
    let rect = |mode: u16, rect: [f32; 4]| {
        move |plus: Plus| plus.record(0x4032, mode << 8, &floats(&rect))
    };
    let draw = |records: Plus| {
        let line = describe(&file(
            &records.fill_rect(OPAQUE_RED, [0.0, 0.0, 96.0, 96.0]),
        ))
        .remove(0);
        line.split_once(" in ")
            .map_or(String::new(), |(_, clip)| clip.to_owned())
    };
    let first = rect(0, [10.0, 10.0, 40.0, 40.0]);
    assert_eq!(draw(first(plus())), "10,10 40x40");
    assert_eq!(
        draw(rect(1, [30.0, 0.0, 50.0, 96.0])(first(plus()))),
        "30,10 20x40"
    );
    assert_eq!(
        draw(rect(4, [30.0, 0.0, 50.0, 96.0])(first(plus()))),
        "10,10 20x40"
    );
    // The second one without the first one.
    assert_eq!(
        draw(rect(5, [10.0, 10.0, 60.0, 40.0])(first(plus()))),
        "50,10 20x40"
    );
    assert_eq!(
        draw(first(plus()).record(0x4035, 0, &floats(&[5.0, 6.0]))),
        "15,16 40x40"
    );
    assert_eq!(draw(first(plus()).record(0x4031, 0, &[])), "");
    let path = plus().object(kind::PATH | 1, &triangle());
    assert_eq!(
        draw(path.clone().record(0x4033, 1, &[])),
        "outline 10,10 40x30"
    );
    assert_eq!(
        draw(first(path).record(0x4033, 0x101, &[])),
        "(10,10 40x40 and outline 10,10 40x30)"
    );
    // A region: a rectangle without a path.
    let nodes = [
        longs(&[2, 4, 0x1000_0000]),
        floats(&[0.0, 0.0, 60.0, 60.0]),
        longs(&[0x1000_0001]),
        sized(&triangle()),
    ];
    let region = plus().object(kind::REGION | 2, &nodes.concat());
    assert_eq!(
        draw(region.clone().record(0x4034, 2, &[])),
        "(0,0 60x60 without outline 10,10 40x30)"
    );
    let filled = region.record(0x4013, 0x8002, &longs(&[OPAQUE_RED as i32]));
    let expected = ["fill ff0000 0,0 60x60 in (0,0 60x60 without outline 10,10 40x30)"];
    assert_eq!(describe(&file(&filled)), expected);
}

#[test]
fn brushes_are_solid_hatched_or_gradients() {
    let paint = |data: &[u8]| {
        let records = plus().object(kind::BRUSH | 4, data);
        let fill = [longs(&[4, 1]), floats(&[0.0, 0.0, 50.0, 50.0])].concat();
        describe(&file(&records.record(0x400A, 0, &fill)))
    };
    assert_eq!(
        paint(&longs(&[0, 0x8000_FF00_u32 as i32])),
        ["fill 00ff00/80 0,0 50x50"]
    );
    assert_eq!(
        paint(&longs(&[1, 5, OPAQUE_RED as i32, OPAQUE_BLUE as i32])),
        ["fill tiles of 32x32 0,0 50x50"]
    );
    let linear = |flags: i32, rest: &[u8]| {
        let colors = longs(&[OPAQUE_RED as i32, OPAQUE_BLUE as i32, 0, 0]);
        paint(
            &[
                longs(&[4, flags, 4]),
                floats(&[0.0, 0.0, 50.0, 20.0]),
                colors,
                rest.to_vec(),
            ]
            .concat(),
        )
    };
    assert_eq!(
        linear(0, &[]),
        ["fill [0:ff0000 1:0000ff from 0,10 to 50,10] 0,0 50x50"]
    );
    // Turned by a quarter.
    let turned = floats(&[0.0, 1.0, -1.0, 0.0, 20.0, 0.0]);
    assert_eq!(
        linear(2, &turned),
        ["fill [0:ff0000 1:0000ff from 10,0 to 10,50] 0,0 50x50"]
    );
    let colors = [
        longs(&[3]),
        floats(&[0.0, 0.5, 1.0]),
        longs(&[OPAQUE_RED as i32, -1, OPAQUE_BLUE as i32]),
    ]
    .concat();
    assert_eq!(
        linear(4, &colors),
        ["fill [0:ff0000 0.5:ffffff 1:0000ff from 0,10 to 50,10] 0,0 50x50"]
    );
    let blend = [longs(&[3]), floats(&[0.0, 0.5, 1.0, 0.0, 1.0, 0.0])].concat();
    assert_eq!(
        linear(8, &blend),
        ["fill [0:ff0000 0.5:0000ff 1:ff0000 from 0,10 to 50,10] 0,0 50x50"]
    );
    // From blue corners to a red center.
    let corners = floats(&[0.0, 0.0, 50.0, 0.0, 50.0, 50.0, 0.0, 50.0]);
    let center = [
        longs(&[3, 0, 4, OPAQUE_RED as i32]),
        floats(&[25.0, 25.0]),
        longs(&[1, OPAQUE_BLUE as i32, 4]),
    ];
    assert_eq!(
        paint(&[center.concat(), corners].concat()),
        ["fill tiles of 96x96 0,0 50x50"]
    );
}

/// A bitmap of 32 bits with an alpha: a clear pixel and one that is half red.
fn bitmap() -> Vec<u8> {
    [
        longs(&[1, 2, 1, 8, 0x26_200A, 0]),
        vec![0, 0, 0, 0, 0, 0, 255, 128],
    ]
    .concat()
}

#[test]
fn images_are_drawn_to_their_places() {
    let image = plus().object(kind::IMAGE | 1, &bitmap());
    let head = [longs(&[0, 2]), floats(&[0.0, 0.0, 2.0, 1.0])].concat();
    let draw = |kind, rest: &[u8]| file(&image.clone().record(kind, 1, &[&head, rest].concat()));
    let data = draw(0x401A, &floats(&[10.0, 20.0, 40.0, 30.0]));
    assert_eq!(describe(&data), ["image 0,0 2x1 to 10,20 40x30"]);
    assert_eq!(pixels(&data), [[[0; 4], [255, 0, 0, 128]]]);
    // Three corners: the image lies on its side.
    let corners = [longs(&[3]), floats(&[50.0, 20.0, 50.0, 60.0, 20.0, 20.0])].concat();
    assert_eq!(
        describe(&draw(0x401B, &corners)),
        ["image 0,0 2x1 to 20,20 30x40"]
    );
    // A brush of the image.
    let brush = [longs(&[2, 0, 3, VERSION]), bitmap()].concat();
    let fill = [longs(&[4, 1]), floats(&[0.0, 0.0, 50.0, 50.0])].concat();
    let picture = parse(&file(
        &plus()
            .object(kind::BRUSH | 4, &brush)
            .record(0x400A, 0, &fill),
    ));
    let Drawing::Fill {
        paint: Paint::Tiles(tiles),
        ..
    } = &picture.operations[0].drawing
    else {
        panic!("no tiles")
    };
    assert_eq!(tiles.repeat, Repeat::FlipXY);
}

#[test]
fn bitmaps_in_their_formats() {
    let draw = |format: i32, stride: i32, head: &[i32], bits: &[u8]| {
        let image = [
            longs(&[1, 2, 1, stride, format, 0]),
            longs(head),
            bits.to_vec(),
        ]
        .concat();
        let place = [
            longs(&[0, 2]),
            floats(&[0.0, 0.0, 2.0, 1.0, 0.0, 0.0, 2.0, 1.0]),
        ]
        .concat();
        pixels(&file(
            &plus()
                .object(kind::IMAGE | 1, &image)
                .record(0x401A, 1, &place),
        ))
    };
    let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 255]);
    let palette = [0, 2, OPAQUE_RED as i32, OPAQUE_BLUE as i32];
    assert_eq!(
        draw(0x03_0101, 4, &palette, &[0b0100_0000, 0, 0, 0]),
        [[red, blue]]
    );
    assert_eq!(
        draw(0x03_0402, 4, &palette, &[0x01, 0, 0, 0]),
        [[red, blue]]
    );
    assert_eq!(draw(0x03_0803, 4, &palette, &[0, 1, 0, 0]), [[red, blue]]);
    assert_eq!(draw(0x02_1005, 4, &[], &[0, 0x7C, 0x1F, 0]), [[red, blue]]);
    assert_eq!(draw(0x02_1006, 4, &[], &[0, 0xF8, 0x1F, 0]), [[red, blue]]);
    assert_eq!(
        draw(0x06_1007, 4, &[], &[0, 0xFC, 0x1F, 0]),
        [[red, [0; 4]]]
    );
    assert_eq!(
        draw(0x02_1808, 8, &[], &[0, 0, 255, 255, 0, 0, 0, 0]),
        [[red, blue]]
    );
    assert_eq!(
        draw(0x02_2009, 8, &[], &[0, 0, 255, 0, 255, 0, 0, 0]),
        [[red, blue]]
    );
    // The colors are multiplied with the alpha.
    assert_eq!(
        draw(0x0E_200B, 8, &[], &[0, 0, 128, 128, 255, 0, 0, 255]),
        [[[255, 0, 0, 128], blue]]
    );
    assert_eq!(
        draw(0x10_300C, 12, &[], &[0, 0, 0, 0, 0, 32, 0, 32, 0, 0, 0, 0]),
        [[red, blue]]
    );
}

#[test]
fn a_metafile_may_be_an_image() {
    let inner = Emf::new(1, 1)
        .no_pen()
        .brush(1, RED)
        .rectangle(0, 0, 48, 48)
        .build();
    let nested = |inner: &[u8]| {
        let image = [longs(&[2, 3, inner.len() as i32]), inner.to_vec()].concat();
        let place = [
            longs(&[0, 2]),
            floats(&[0.0, 0.0, 96.0, 96.0, 10.0, 20.0, 48.0, 24.0]),
        ]
        .concat();
        file(
            &plus()
                .object(kind::IMAGE | 1, &image)
                .record(0x401A, 1, &place),
        )
    };
    assert_eq!(describe(&nested(&inner)), ["picture of 1 to 10,20 48x24"]);
    // Not too many of them in one another.
    let mut data = inner;
    for _ in 0..50 {
        data = nested(&data);
    }
    let mut picture = parse(&data);
    let mut depth = 0;
    while let Some(Drawing::Picture { picture: inner, .. }) =
        picture.operations.first().map(|first| &first.drawing)
    {
        let inner = (**inner).clone();
        picture = inner;
        depth += 1;
    }
    assert!((1..10).contains(&depth));
}

#[test]
fn text_is_laid_out_in_its_box() {
    let draw = |format: Option<&[i32]>, text: &str, area: [f32; 4]| {
        let mut records = plus().font(1, 20.0, "Arial");
        if let Some([flags, align, line_align]) = format {
            let data = [
                longs(&[*flags, 0, *align, *line_align, 0, 0, 0, 0]),
                floats(&[0.0; 6]),
            ]
            .concat();
            records = records.object(kind::FORMAT | 2, &data);
        }
        let length = text.encode_utf16().count() as i32;
        let data = [
            longs(&[OPAQUE_RED as i32, 2, length]),
            floats(&area),
            utf16(text),
        ]
        .concat();
        describe(&file(&records.record(0x401C, 0x8001, &data)))
    };
    // A sixth of the font before the text, and the ascent above its baseline.
    assert_eq!(
        draw(None, "abc", [0.0; 4]),
        ["text abc ff0000 at 3.33,18 size 20"]
    );
    let area = [10.0, 10.0, 80.0, 60.0];
    assert_eq!(
        draw(Some(&[0, 0, 0]), "abc", area),
        ["text abc ff0000 at 10,28 size 20"]
    );
    assert_eq!(
        draw(Some(&[0, 1, 1]), "abc", area),
        ["text abc ff0000 at 35,47 size 20"]
    );
    assert_eq!(
        draw(Some(&[0, 2, 2]), "abc", area),
        ["text abc ff0000 at 60,66 size 20"]
    );
    let wrapped = [
        "text abcd ff0000 at 10,28 size 20",
        "text efghij ff0000 at 10,50 size 20",
    ];
    assert_eq!(draw(Some(&[0, 0, 0]), "abcd efghij", area), wrapped);
    assert_eq!(draw(Some(&[0x1000, 0, 0]), "abcd efghij", area).len(), 1);
}

#[test]
fn glyphs_have_their_own_places() {
    let draw = |options: i32, points: &[f32], matrix: Option<[f32; 6]>| {
        let head = longs(&[OPAQUE_RED as i32, options, i32::from(matrix.is_some()), 2]);
        let data = [
            head,
            utf16("ab"),
            floats(points),
            floats(&matrix.unwrap_or_default()),
        ]
        .concat();
        let picture = parse(&file(
            &plus().font(1, 20.0, "Arial").record(0x4036, 0x8001, &data),
        ));
        let Drawing::Text { text, .. } = &picture.operations[0].drawing else {
            panic!("no text")
        };
        text.clone()
    };
    let text = draw(1, &[10.0, 40.0, 25.0, 40.0], None);
    assert!(!text.is_glyphs);
    assert_eq!(
        (text.matrix.m31.round(), text.matrix.m32.round()),
        (10.0, 40.0)
    );
    let Advance::Widths(widths) = text.advance else {
        panic!("no widths")
    };
    assert_eq!((widths[0].round(), widths[1].round()), (15.0, 10.0));
    let Advance::Points(points) = draw(0, &[10.0, 40.0, 25.0, 50.0], None).advance else {
        panic!("no points")
    };
    assert_eq!((points[1].x.round(), points[1].y.round()), (15.0, 10.0));
    // The matrix is for the letters, and not for their places.
    let large = draw(
        1,
        &[10.0, 40.0, 25.0, 40.0],
        Some([2.0, 0.0, 0.0, 2.0, 0.0, 0.0]),
    );
    assert_eq!((large.size.round(), large.matrix.m31.round()), (40.0, 10.0));
}
