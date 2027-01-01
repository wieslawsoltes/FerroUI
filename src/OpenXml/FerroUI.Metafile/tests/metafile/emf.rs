//! Enhanced metafiles.

use crate::build::*;
use crate::describe::{describe, parse, pixels};
use ferroui_drawingml::geometry::PathCommand;
use ferroui_metafile::{Advance, Cap, Drawing, Join, Mix, Paint, Text};

/// A picture of an inch without an outline around its shapes, whose brush is red.
fn red() -> Emf {
    Emf::new(1, 1).no_pen().brush(1, RED)
}

fn text_of(file: &Emf) -> Text {
    let picture = parse(&file.build());
    let texts = picture
        .operations
        .into_iter()
        .filter_map(|operation| match operation.drawing {
            Drawing::Text { text, .. } => Some(text),
            _ => None,
        });
    let [text] = <[_; 1]>::try_from(texts.collect::<Vec<_>>()).expect("one text");
    text
}

#[test]
fn the_size_is_that_of_the_frame() {
    let picture = parse(&Emf::new(2, 1).build());
    assert!((picture.size.width - 192.0).abs() < 1e-6 && (picture.size.height - 96.0).abs() < 1e-6);
    assert!(picture.operations.is_empty());
    // Without a frame it is that of the bounds.
    let mut data = red().rectangle(0, 0, 48, 48).build();
    data[24..40].fill(0);
    let picture = parse(&data);
    assert!((picture.size.width - 96.0).abs() < 1e-6);
    assert_eq!(describe(&data), ["fill ff0000 0,0 48x48"]);
}

#[test]
fn map_modes_have_their_units() {
    let draw = |mode, rect: [i32; 4]| {
        describe(&red().record(17, &[mode]).record(43, &rect).build()).remove(0)
    };
    assert_eq!(draw(1, [0, 0, 96, 48]), "fill ff0000 0,0 96x48");
    // Tenths and hundredths of a millimeter, hundredths and thousandths of an inch, and 1/1440.
    assert_eq!(draw(2, [0, 0, 127, -254]), "fill ff0000 0,0 48x96");
    assert_eq!(draw(3, [0, 0, 1270, -2540]), "fill ff0000 0,0 48x96");
    assert_eq!(draw(4, [0, 0, 50, -100]), "fill ff0000 0,0 48x96");
    assert_eq!(draw(5, [0, 0, 500, -1000]), "fill ff0000 0,0 48x96");
    assert_eq!(draw(6, [0, 0, 720, -1440]), "fill ff0000 0,0 48x96");
    let free = |mode| {
        let file = red()
            .record(17, &[mode])
            .record(9, &[100, 200])
            .record(11, &[50, 50]);
        let file = file.record(10, &[10, 10]).record(12, &[5, 5]);
        describe(&file.rectangle(10, 10, 110, 110).build()).remove(0)
    };
    assert_eq!(free(8), "fill ff0000 5,5 50x25");
    // The axes have the same scale.
    assert_eq!(free(7), "fill ff0000 5,5 25x25");
    let scaled = red()
        .record(17, &[8])
        .record(9, &[10, 10])
        .record(11, &[10, 10]);
    let scaled = scaled
        .record(31, &[3, 1, 2, 1])
        .record(32, &[1, 2, 1, 1])
        .rectangle(0, 0, 10, 10);
    assert_eq!(describe(&scaled.build()), ["fill ff0000 0,0 60x20"]);
}

#[test]
fn the_world_is_turned_and_moved() {
    let matrix = |values: [f32; 6], mode: i32| [floats(&values), longs(&[mode])].concat();
    let (double, moved) = (
        [2.0, 0.0, 0.0, 2.0, 0.0, 0.0],
        [1.0, 0.0, 0.0, 1.0, 10.0, 5.0],
    );
    let file = red().bytes(35, &floats(&double));
    let draw = |file: &Emf| describe(&file.clone().rectangle(0, 0, 10, 10).build()).remove(0);
    assert_eq!(draw(&file), "fill ff0000 0,0 20x20");
    // Before the others, after them, in their place, and none.
    assert_eq!(
        draw(&file.clone().bytes(36, &matrix(moved, 2))),
        "fill ff0000 20,10 20x20"
    );
    assert_eq!(
        draw(&file.clone().bytes(36, &matrix(moved, 3))),
        "fill ff0000 10,5 20x20"
    );
    assert_eq!(
        draw(&file.clone().bytes(36, &matrix(moved, 4))),
        "fill ff0000 10,5 10x10"
    );
    assert_eq!(
        draw(&file.clone().bytes(36, &matrix(moved, 1))),
        "fill ff0000 0,0 10x10"
    );
    let saved = file
        .record(33, &[])
        .bytes(36, &matrix(moved, 1))
        .record(34, &[-1]);
    assert_eq!(draw(&saved), "fill ff0000 0,0 20x20");
}

#[test]
fn stock_objects_are_there() {
    let draw = |number| {
        describe(
            &Emf::new(1, 1)
                .no_pen()
                .stock(number)
                .rectangle(0, 0, 10, 10)
                .build(),
        )
    };
    assert_eq!(draw(1), ["fill c0c0c0 0,0 10x10"]);
    assert_eq!(draw(4), ["fill 000000 0,0 10x10"]);
    assert!(draw(5).is_empty());
    assert_eq!(
        draw(6),
        ["fill ffffff 0,0 10x10", "line ffffff 0.75 0,0 10x10"]
    );
    // An object that is deleted stays selected.
    let deleted = red()
        .record(40, &[1])
        .rectangle(0, 0, 10, 10)
        .select(1)
        .rectangle(0, 0, 10, 10);
    assert_eq!(describe(&deleted.build()), ["fill ff0000 0,0 10x10"; 2]);
}

/// A pen with all its features: its style, width, color and dashes.
fn extended_pen(style: i32, width: i32, color: u32, dashes: &[i32]) -> Vec<u8> {
    let count = dashes.len() as i32;
    [
        longs(&[2, 0, 0, 0, 0, style, width, 0, color as i32, 0, count]),
        longs(dashes),
    ]
    .concat()
}

#[test]
fn pens_with_all_features() {
    let stroke = |style, width, dashes: &[i32]| {
        let file = Emf::new(1, 1)
            .bytes(95, &extended_pen(style, width, BLUE, dashes))
            .select(2);
        let picture = parse(&file.record(27, &[0, 10]).record(54, &[90, 10]).build());
        let Drawing::Stroke { stroke, .. } = &picture.operations[0].drawing else {
            panic!("no line")
        };
        (**stroke).clone()
    };
    let wide = stroke(0x1_2200, 6, &[]);
    assert_eq!(
        (wide.width.round(), wide.cap, wide.join),
        (6.0, Cap::Flat, Join::Miter)
    );
    assert!(wide.dashes.is_empty());
    // A cosmetic pen is as wide as a pixel.
    assert!(stroke(0, 6, &[]).width < 1.0);
    assert_eq!(stroke(0x1_0001, 6, &[]).dashes, [3.0, 1.0]);
    assert_eq!(stroke(0x1_0007, 5, &[10, 20]).dashes, [2.0, 4.0]);
}

#[test]
fn shapes_of_both_sizes_of_points() {
    let bounds = [0; 4];
    let long =
        |kind, rest: &[i32]| describe(&red().record(kind, &[&bounds, rest].concat()).build());
    let short = |kind, counts: &[i32], points: &[i16]| {
        describe(
            &red()
                .bytes(
                    kind,
                    &[longs(&bounds), longs(counts), words(points)].concat(),
                )
                .build(),
        )
    };
    assert_eq!(
        long(3, &[3, 0, 0, 20, 0, 20, 30]),
        ["fill ff0000 0,0 20x30"]
    );
    assert_eq!(
        short(86, &[3], &[0, 0, 20, 0, 20, 30]),
        ["fill ff0000 0,0 20x30"]
    );
    assert_eq!(
        long(8, &[2, 4, 2, 2, 0, 0, 20, 0, 20, 30, 40, 50]),
        ["fill ff0000 0,0 40x50"]
    );
    assert_eq!(
        short(91, &[2, 4, 2, 2], &[0, 0, 20, 0, 20, 30, 40, 50]),
        ["fill ff0000 0,0 40x50"]
    );
    // Lines have no inside, and the counts must fit.
    assert!(long(4, &[3, 0, 0, 20, 0, 20, 30]).is_empty());
    assert!(long(3, &[i32::MAX, 0, 0, 20, 0, 20, 30]).is_empty());
    assert!(long(8, &[2, 4, 2, 9, 0, 0, 20, 0, 20, 30, 40, 50]).is_empty());
    let lines = |kind, points: &[i16]| {
        let count = longs(&[points.len() as i32 / 2]);
        let file = Emf::new(1, 1).stock(7).record(27, &[5, 5]);
        let file = file.bytes(kind, &[longs(&bounds), count, words(points)].concat());
        // The position is the end of the lines, or where it was.
        describe(&file.record(54, &[50, 60]).build())
    };
    let black = |rect: &str| format!("line 000000 0.75 {rect}");
    assert_eq!(
        lines(87, &[0, 0, 20, 30]),
        [black("0,0 20x30"), black("5,5 45x55")]
    );
    assert_eq!(
        lines(89, &[10, 10, 20, 30]),
        [black("5,5 15x25"), black("20,30 30x30")]
    );
    assert_eq!(
        lines(85, &[0, 0, 10, 0, 10, 10, 0, 10]),
        [black("0,0 10x10"), black("5,5 45x55")]
    );
    assert_eq!(
        lines(88, &[10, 0, 10, 10, 0, 10]),
        [black("0,0 10x10"), black("0,10 50x50")]
    );
    // A move, a line that closes the figure, and a curve.
    let kinds = [6, 3, 4, 4, 4, 0];
    let points = words(&[30, 30, 40, 40, 50, 30, 60, 40, 70, 30]);
    let draw = [longs(&bounds), longs(&[5]), points, kinds[..5].to_vec()].concat();
    let drawn = parse(&Emf::new(1, 1).stock(7).bytes(92, &draw).build());
    let Drawing::Stroke { outline, .. } = &drawn.operations[0].drawing else {
        panic!("no line")
    };
    assert!(matches!(
        outline.commands[1..],
        [
            PathCommand::MoveTo(_),
            PathCommand::LineTo(_),
            PathCommand::Close,
            PathCommand::CubicTo(..)
        ]
    ));
}

#[test]
fn arcs_go_in_their_direction() {
    let file = Emf::new(1, 1).stock(7);
    // From the right to the top of a circle, against the clock and with it.
    let quarter = [0, 0, 80, 80, 80, 40, 40, 0];
    assert_eq!(
        describe(&file.clone().record(45, &quarter).build()),
        ["line 000000 0.75 40,0 40x40"]
    );
    let clockwise = file.clone().record(57, &[2]).record(45, &quarter);
    assert_eq!(describe(&clockwise.build()), ["line 000000 0.75 0,0 80x80"]);
    // The ends are the same: the whole ellipse.
    assert_eq!(
        describe(
            &file
                .clone()
                .record(45, &[0, 0, 80, 80, 80, 40, 80, 40])
                .build()
        ),
        ["line 000000 0.75 0,0 80x80"]
    );
    // With a line from the position, which goes on at the end.
    let to = file
        .clone()
        .record(27, &[90, 90])
        .record(55, &quarter)
        .record(54, &[40, 10]);
    assert_eq!(
        describe(&to.build()),
        ["line 000000 0.75 40,0 50x90", "line 000000 0.75 40,0 0x10"]
    );
    let angle = [longs(&[40, 40, 40]), floats(&[0.0, 90.0])].concat();
    let angles = file.record(27, &[40, 40]).bytes(41, &angle);
    assert_eq!(describe(&angles.build()), ["line 000000 0.75 40,0 40x40"]);
    assert_eq!(
        describe(&red().record(47, &quarter).build()),
        ["fill ff0000 40,0 40x40"]
    );
    assert_eq!(
        describe(&red().record(46, &quarter).build()),
        ["fill ff0000 40,0 40x40"]
    );
}

#[test]
fn paths_are_filled_drawn_and_clipped_with() {
    let figure = |file: Emf| {
        file.record(59, &[])
            .record(27, &[10, 10])
            .record(54, &[50, 10])
            .record(54, &[50, 40])
            .record(61, &[])
            .record(60, &[])
    };
    let file = figure(Emf::new(1, 1).brush(1, RED).pen(2, 0, 2, BLUE));
    let (fill, line) = ("fill ff0000 10,10 40x30", "line 0000ff 2 10,10 40x30");
    assert_eq!(describe(&file.clone().record(62, &[0; 4]).build()), [fill]);
    assert_eq!(describe(&file.clone().record(64, &[0; 4]).build()), [line]);
    assert_eq!(
        describe(&file.clone().record(63, &[0; 4]).build()),
        [fill, line]
    );
    // A path is used once, or not at all.
    assert_eq!(
        describe(&file.clone().record(62, &[0; 4]).record(62, &[0; 4]).build()).len(),
        1
    );
    assert!(describe(&file.clone().record(68, &[]).record(62, &[0; 4]).build()).is_empty());
    let clipped = file
        .clone()
        .record(67, &[5])
        .record(67, &[1])
        .stock(8)
        .rectangle(0, 0, 96, 96);
    assert_eq!(
        describe(&clipped.build()),
        ["fill ff0000 0,0 96x96 in outline 10,10 40x30"]
    );
    // The area of the lines.
    let wide = file
        .clone()
        .record(66, &[])
        .record(67, &[5])
        .stock(8)
        .rectangle(0, 0, 96, 96);
    assert_eq!(
        describe(&wide.build()),
        ["fill ff0000 0,0 96x96 in line 2 10,10 40x30"]
    );
    assert_eq!(
        describe(&file.record(66, &[]).record(62, &[0; 4]).build()),
        ["line ff0000 2 10,10 40x30"]
    );
    // The letters of a text.
    let letters = red()
        .font(3, -20, 0, "Arial")
        .record(18, &[1])
        .record(59, &[]);
    let letters = letters
        .text([0, 0], 0, [0; 4], &utf16("ab"), &[])
        .record(60, &[])
        .record(67, &[5]);
    assert_eq!(
        describe(&letters.rectangle(0, 0, 96, 96).build()),
        ["fill ff0000 0,0 96x96 in 1 texts"]
    );
}

#[test]
fn curves_of_a_path_become_lines() {
    let curve = [longs(&[0; 4]), longs(&[3]), words(&[0, 50, 50, 50, 50, 0])].concat();
    let file = red()
        .record(59, &[])
        .record(27, &[0, 0])
        .bytes(88, &curve)
        .record(60, &[])
        .record(65, &[]);
    let picture = parse(&file.record(62, &[0; 4]).build());
    let Drawing::Fill { outline, .. } = &picture.operations[0].drawing else {
        panic!("no fill")
    };
    assert_eq!(outline.commands.len(), 17);
    assert!(outline.commands[1..]
        .iter()
        .all(|command| matches!(command, PathCommand::LineTo(_))));
}

fn region(rects: &[[i32; 4]]) -> Vec<u8> {
    let count = rects.len() as i32;
    [
        longs(&[32, 1, count, count * 16, 0, 0, 0, 0]),
        longs(rects.as_flattened()),
    ]
    .concat()
}

#[test]
fn clips_are_combined() {
    let first = region(&[[10, 10, 50, 50]]);
    let second = region(&[[30, 30, 70, 70]]);
    let select = |file: Emf, region: &[u8], mode: i32| {
        file.bytes(
            75,
            &[longs(&[region.len() as i32, mode]), region.to_vec()].concat(),
        )
    };
    let draw = |mode| {
        let file = select(select(red(), &first, 5), &second, mode).rectangle(0, 0, 96, 96);
        describe(&file.build())
            .remove(0)
            .split_off("fill ff0000 0,0 96x96".len())
    };
    assert_eq!(draw(1), " in 30,30 20x20");
    assert_eq!(draw(2), " in 10,10 40x20 + 10,30 20x20 + 30,30 40x40");
    assert_eq!(
        draw(3),
        " in 10,10 40x20 + 10,30 20x20 + 50,30 20x20 + 30,50 40x20"
    );
    assert_eq!(draw(4), " in 10,10 40x20 + 10,30 20x20");
    assert_eq!(draw(5), " in 30,30 40x40");
    let moved = select(red(), &first, 5)
        .record(26, &[5, 0])
        .record(30, &[0, 0, 40, 96])
        .record(29, &[0, 0, 96, 20]);
    assert_eq!(
        describe(&moved.rectangle(0, 0, 96, 96).build()),
        ["fill ff0000 0,0 96x96 in 15,20 25x30"]
    );
    // No region: the clip goes away.
    let none = select(red(), &first, 5)
        .record(75, &[0, 5])
        .rectangle(0, 0, 9, 9);
    assert_eq!(describe(&none.build()), ["fill ff0000 0,0 9x9"]);
}

#[test]
fn regions_are_filled_and_framed() {
    let data = region(&[[10, 10, 50, 50]]);
    let draw = |kind, middle: &[i32]| {
        let size = data.len() as i32;
        let parameters = [longs(&[0, 0, 0, 0, size]), longs(middle), data.clone()].concat();
        describe(
            &red()
                .brush(2, BLUE)
                .select(1)
                .bytes(kind, &parameters)
                .build(),
        )
    };
    assert_eq!(draw(71, &[2]), ["fill 0000ff 10,10 40x40"]);
    assert_eq!(draw(74, &[]), ["fill ff0000 10,10 40x40"]);
    assert_eq!(draw(73, &[]), ["fill ffffff 10,10 40x40 inverted"]);
    let two = region(&[[0, 0, 40, 20], [0, 20, 20, 40]]);
    let frame = [longs(&[0, 0, 0, 0, two.len() as i32, 1, 2, 2]), two].concat();
    let picture = parse(&red().bytes(72, &frame).build());
    let Drawing::Fill { outline, .. } = &picture.operations[0].drawing else {
        panic!("no fill")
    };
    // An edge of 2 around a figure whose sides are 160 long, less where they meet in five corners.
    let area: f64 = outline
        .commands
        .split(|command| matches!(command, PathCommand::Close))
        .filter_map(|figure| match figure {
            [PathCommand::MoveTo(a), _, PathCommand::LineTo(c), ..] => {
                Some(((c.x - a.x) * (c.y - a.y)).abs())
            }
            _ => None,
        })
        .sum();
    assert_eq!(area.round(), 160.0 * 2.0 - 5.0 * 4.0);
}

#[test]
fn text_has_places_for_its_characters() {
    let file = Emf::new(1, 1)
        .font(1, -20, 0, "Arial")
        .record(18, &[1])
        .record(22, &[24]);
    let text = text_of(
        &file
            .clone()
            .text([10, 40], 0, [0; 4], &utf16("añ"), &[12, 9]),
    );
    assert_eq!(
        (text.matrix.m31.round(), text.matrix.m32.round()),
        (10.0, 40.0)
    );
    assert_eq!(text.units, "añ".encode_utf16().collect::<Vec<_>>());
    let Advance::Widths(widths) = text.advance else {
        panic!("no widths")
    };
    assert_eq!(
        widths.iter().map(|width| width.round()).collect::<Vec<_>>(),
        [12.0, 9.0]
    );
    // A way down for each character as well.
    let text = text_of(
        &file
            .clone()
            .text([10, 40], 0x2000, [0; 4], &utf16("ab"), &[12, 3, 9, 0]),
    );
    let Advance::Points(points) = text.advance else {
        panic!("no points")
    };
    assert_eq!((points[1].x.round(), points[1].y.round()), (12.0, 3.0));
    // Numbers of glyphs, and text from the right to the left.
    let text = text_of(
        &file
            .clone()
            .text([10, 40], 0x90, [0; 4], &words(&[36, 37]), &[]),
    );
    assert!(text.is_glyphs && text.right_to_left);
    let opaque = file
        .clone()
        .text([10, 40], 2, [0, 20, 50, 50], &utf16("a"), &[12]);
    assert_eq!(describe(&opaque.build())[0], "fill ffffff 0,20 50x30");
    // Without text only the ground is drawn.
    assert_eq!(
        describe(&file.text([0, 0], 2, [0, 20, 50, 50], &[], &[]).build()),
        ["fill ffffff 0,20 50x30"]
    );
}

#[test]
fn small_and_many_texts() {
    let file = Emf::new(1, 1)
        .font(1, -20, 0, "Arial")
        .record(18, &[1])
        .record(22, &[24]);
    let head = |count, options| [longs(&[10, 40, count, options, 2]), floats(&[1.0, 1.0])].concat();
    let small = file
        .clone()
        .bytes(108, &[head(2, 0x300), b"ab".to_vec()].concat());
    assert_eq!(
        describe(&small.build()),
        ["text ab 000000 at 10,40 size 20"]
    );
    let wide = file
        .clone()
        .bytes(108, &[head(2, 0), longs(&[0; 4]), utf16("ab")].concat());
    assert_eq!(describe(&wide.build()), ["text ab 000000 at 10,40 size 20"]);
    let entry = |x, offset| longs(&[x, 40, 1, offset, 0, 0, 0, 0, 0, 0]);
    let fixed = 8 + 32 + 80;
    let parts = [
        longs(&[0, 0, 0, 0, 2]),
        floats(&[1.0, 1.0]),
        longs(&[2]),
        entry(5, fixed),
        entry(25, fixed + 2),
    ];
    let many = file.bytes(97, &[parts.concat(), utf16("ab")].concat());
    assert_eq!(
        describe(&many.build()),
        [
            "text a 000000 at 5,40 size 20",
            "text b 000000 at 25,40 size 20"
        ]
    );
}

#[test]
fn bitmaps_are_stretched_and_mixed() {
    let (dib, from, to) = (Dib::red_and_blue(), [0, 0, 2, 1], [10, 20, 40, 30]);
    let expected = ["image 0,0 2x1 to 10,20 40x30"];
    assert_eq!(
        describe(&red().stretch_blt(77, SRCCOPY, &dib, from, to).build()),
        expected
    );
    let bits = |from: [i32; 4], to: [i32; 4]| {
        let fixed = [
            longs(&[0, 0, 0, 0, to[0], to[1]]),
            longs(&from),
            longs(&Emf::places(80, &dib)),
        ]
        .concat();
        let parameters = [
            fixed,
            longs(&[0, SRCCOPY as i32, to[2], to[3]]),
            dib.packed(),
        ]
        .concat();
        describe(&red().bytes(81, &parameters).build())
    };
    assert_eq!(bits(from, to), expected);
    assert_eq!(bits([1, 0, 1, 1], to), ["image 1,0 1x1 to 10,20 40x30"]);
    // The size of the bitmap is that of the device.
    let fixed = [
        longs(&[0, 0, 0, 0, 10, 20, 0, 0, 2, 1]),
        longs(&Emf::places(76, &dib)),
        longs(&[0, 0, 1]),
    ];
    let plain = red().bytes(80, &[fixed.concat(), dib.packed()].concat());
    assert_eq!(describe(&plain.build()), ["image 0,0 2x1 to 10,20 2x1"]);
}

#[test]
fn bitmaps_may_be_clear() {
    let (from, to) = ([0, 0, 2, 1], [10, 20, 40, 30]);
    let dib = Dib::new(2, 1, 32, 0, &[], &[0, 0, 128, 128, 255, 0, 0, 255]);
    // Half the opacity for all, and that of the pixels, whose colors are multiplied with it.
    let blended = red().stretch_blt(114, 0x0180_0000, &dib, from, to).build();
    assert_eq!(describe(&blended), ["image 0,0 2x1 to 10,20 40x30 at 0.5"]);
    assert_eq!(pixels(&blended), [[[255, 0, 0, 128], [0, 0, 255, 255]]]);
    let plain = red().stretch_blt(114, 0x00FF_0000, &dib, from, to).build();
    assert_eq!(pixels(&plain), [[[128, 0, 0, 255], [0, 0, 255, 255]]]);
    let keyed = red()
        .stretch_blt(116, BLUE, &Dib::red_and_blue(), from, to)
        .build();
    assert_eq!(pixels(&keyed), [[[255, 0, 0, 255], [0; 4]]]);
}

#[test]
fn a_mask_chooses_the_operation() {
    let dib = Dib::red_and_blue();
    let mask = Dib::new(2, 1, 1, 0, &[0, 0xFF_FFFF], &[0b0100_0000, 0, 0, 0]);
    let size = dib.packed().len();
    let (fixed, behind) = (128, 128 + size);
    let mut parameters = longs(&[0, 0, 0, 0, 10, 20, 2, 1, 0xAACC_0020_u32 as i32, 0, 0]);
    parameters.extend(floats(&[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]));
    parameters.extend(longs(&[0, 0]));
    parameters.extend(longs(&Emf::places(fixed, &dib)));
    parameters.extend(longs(&[0, 0, 0]));
    parameters.extend(longs(&Emf::places(behind, &mask)));
    parameters.extend(dib.packed());
    parameters.extend(mask.packed());
    // The first pixel stays as it was.
    assert_eq!(
        pixels(&red().bytes(78, &parameters).build()),
        [[[0; 4], [0, 0, 255, 255]]]
    );
}

#[test]
fn gradients_go_from_corner_to_corner() {
    let corner =
        |x: i32, y: i32, color: [i16; 3]| [longs(&[x, y]), words(&color), words(&[0])].concat();
    let (full, none) = (0xFF00_u16 as i16, 0);
    let draw = |mode: i32, shape: &[i32], corners: &[Vec<u8>]| {
        let counts = [0, 0, 0, 0, corners.len() as i32, 1, mode];
        parse(
            &red()
                .bytes(
                    118,
                    &[longs(&counts), corners.concat(), longs(shape)].concat(),
                )
                .build(),
        )
    };
    let corners = [
        corner(10, 10, [full, none, none]),
        corner(50, 30, [none, none, full]),
    ];
    let level = draw(0, &[0, 1], &corners);
    let Drawing::Fill {
        paint: Paint::Gradient(gradient),
        ..
    } = &level.operations[0].drawing
    else {
        panic!("no gradient")
    };
    assert_eq!(
        (
            gradient.from.x.round(),
            gradient.to.x.round(),
            gradient.to.y.round()
        ),
        (10.0, 50.0, 10.0)
    );
    let corners = [corners.to_vec(), vec![corner(10, 50, [none, full, none])]].concat();
    let triangle = draw(2, &[0, 1, 2], &corners);
    assert!(matches!(
        &triangle.operations[0].drawing,
        Drawing::Fill {
            paint: Paint::Tiles(_),
            ..
        }
    ));
    // A corner that is not there.
    assert!(draw(2, &[0, 1, 7], &corners).operations.is_empty());
}

#[test]
fn brushes_of_bitmaps() {
    let dib = Dib::new(
        8,
        -8,
        1,
        0,
        &[0, 0xFF_FFFF],
        &[0b1010_1010, 0, 0, 0].repeat(8),
    );
    let brush = |kind| {
        let parameters = [longs(&[2, 0]), longs(&Emf::places(32, &dib)), dib.packed()].concat();
        let file = Emf::new(1, 1)
            .no_pen()
            .record(24, &[RED as i32])
            .record(25, &[BLUE as i32]);
        let picture = parse(
            &file
                .bytes(kind, &parameters)
                .select(2)
                .rectangle(0, 0, 50, 50)
                .build(),
        );
        let Drawing::Fill {
            paint: Paint::Tiles(tiles),
            ..
        } = &picture.operations[0].drawing
        else {
            panic!("no tiles")
        };
        let ferroui_metafile::Image::Pixels(pixels) = &*tiles.image else {
            panic!("no pixels")
        };
        [pixels.data[0], pixels.data[1]]
    };
    // A pattern of two colors has those of the text and its ground.
    assert_eq!(brush(93), [[0, 0, 255, 255], [255, 0, 0, 255]]);
    assert_eq!(brush(94), [[255; 4], [0, 0, 0, 255]]);
}

#[test]
fn pixels_and_raster_operations() {
    let file = red()
        .record(15, &[5, 6, GREEN as i32])
        .record(20, &[7])
        .rectangle(0, 0, 9, 9);
    assert_eq!(
        describe(&file.build()),
        ["fill 00ff00 5,6 1x1", "fill ff0000 0,0 9x9 inverted"]
    );
    let blit = red().stretch_blt(
        77,
        SRCINVERT,
        &Dib::red_and_blue(),
        [0, 0, 2, 1],
        [0, 0, 2, 1],
    );
    assert_eq!(parse(&blit.build()).operations[0].mix, Mix::Difference);
}
