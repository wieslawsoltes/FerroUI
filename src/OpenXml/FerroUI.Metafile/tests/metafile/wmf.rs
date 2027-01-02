//! Windows metafiles.

use crate::build::*;
use crate::describe::{describe, parse, pixels};
use ferroui_metafile::{is_metafile, Advance, Cap, Drawing, Image, Join, Picture, RoughFonts};

const SET_MAP_MODE: u16 = 0x0103;
const SET_WINDOW_ORIGIN: u16 = 0x020B;
const SET_WINDOW_SIZE: u16 = 0x020C;
const SET_TEXT_ALIGN: u16 = 0x012E;
const SAVE: u16 = 0x001E;
const RESTORE: u16 = 0x0127;

fn size(file: &Wmf) -> (f64, f64) {
    let size = parse(&file.build()).size;
    let round = |length: f64| (length * 1e6).round() / 1e6;
    (round(size.width), round(size.height))
}

#[test]
fn the_size_is_that_of_the_header_or_of_the_window() {
    assert_eq!(size(&Wmf::placed([0, 0, 2880, 1440], 1440)), (192.0, 96.0));
    // The corners may be in any order.
    assert_eq!(size(&Wmf::placed([100, 50, -100, 0], 96)), (200.0, 50.0));
    let window = Wmf::bare().record(SET_WINDOW_SIZE, &[100, 200]);
    assert_eq!(size(&window), (200.0, 100.0));
    // A large window counts in units that nobody knows.
    assert_eq!(
        size(&Wmf::bare().record(SET_WINDOW_SIZE, &[9600, 19200])),
        (960.0, 480.0)
    );
    // Hundredths of a millimeter.
    let metric = Wmf::bare()
        .record(SET_MAP_MODE, &[3])
        .record(SET_WINDOW_SIZE, &[1270, 2540]);
    assert_eq!(size(&metric), (96.0, 48.0));
    // Without a word about its size a picture is as large as what it draws.
    let plain = Wmf::bare().no_pen(0).rectangle(10, 20, 110, 70).build();
    assert_eq!(parse(&plain).size.width, 100.0);
    assert_eq!(describe(&plain), ["fill ffffff 0,0 100x50"]);
}

#[test]
fn only_metafiles_are_read() {
    let file = Wmf::new(10, 10).build();
    assert!(is_metafile(&file) && is_metafile(&Wmf::bare().build()));
    assert!(!is_metafile(b"\x89PNG\r\n\x1a\n") && !is_metafile(b"") && !is_metafile(&file[..20]));
    assert!(Picture::parse(b"GIF89a", &RoughFonts).is_none());
    // Nothing is drawn, and nothing says how large that is.
    assert!(Picture::parse(&Wmf::bare().build(), &RoughFonts).is_none());
}

#[test]
fn the_header_for_the_place_may_be_filled_up_to_double_words() {
    let file = Wmf::placed([0, 0, 1000, 500], 480)
        .no_pen(0)
        .rectangle(100, 100, 200, 200)
        .build();
    let mut filled = file.clone();
    filled.splice(22..22, [0, 0]);
    assert!(is_metafile(&filled));
    assert_eq!(describe(&filled), describe(&file));
}

#[test]
fn the_window_is_mapped_to_the_picture() {
    let file = Wmf::placed([0, 0, 1000, 500], 480).no_pen(0);
    // By the header alone.
    assert_eq!(
        describe(&file.clone().rectangle(100, 100, 200, 200).build()),
        ["fill ffffff 20,20 20x20"]
    );
    // The window of the file has other units than the header.
    let window = file
        .clone()
        .record(SET_WINDOW_ORIGIN, &[-10, -20])
        .record(SET_WINDOW_SIZE, &[50, 100]);
    assert_eq!(
        describe(&window.clone().rectangle(-20, -10, 30, 15).build()),
        ["fill ffffff 0,0 100x50"]
    );
    // The y axis goes up.
    let up = file
        .clone()
        .record(SET_WINDOW_ORIGIN, &[500, 0])
        .record(SET_WINDOW_SIZE, &[-500, 1000]);
    assert_eq!(
        describe(&up.rectangle(0, 500, 100, 400).build()),
        ["fill ffffff 0,0 20x20"]
    );
    // OffsetWindowOrg and ScaleWindowExt.
    let moved = window
        .record(0x020F, &[10, 20])
        .record(0x0410, &[2, 1, 2, 1])
        .rectangle(0, 0, 10, 10);
    assert_eq!(describe(&moved.build()), ["fill ffffff 0,0 40x40"]);
}

#[test]
fn states_are_saved_and_restored() {
    let file = Wmf::new(100, 100)
        .no_pen(0)
        .brush(0, RED, 0)
        .brush(0, GREEN, 0);
    let states = file
        .select(1)
        .record(SAVE, &[])
        .select(2)
        .record(SAVE, &[])
        .record(SET_WINDOW_ORIGIN, &[-5, -5])
        .rectangle(0, 0, 10, 10)
        .record(RESTORE, &[-1])
        .rectangle(0, 0, 10, 10);
    let green = ["fill 00ff00 5,5 10x10", "fill 00ff00 0,0 10x10"];
    assert_eq!(describe(&states.clone().build())[..2], green);
    let first = states
        .record(SAVE, &[])
        .record(SAVE, &[])
        .record(RESTORE, &[1])
        .rectangle(0, 0, 10, 10);
    assert_eq!(describe(&first.clone().build())[2], "fill ff0000 0,0 10x10");
    // There is no state left, and no number 7.
    let none = first
        .record(RESTORE, &[-1])
        .record(RESTORE, &[7])
        .rectangle(1, 1, 2, 2);
    assert_eq!(describe(&none.build())[3], "fill ff0000 1,1 1x1");
}

#[test]
fn objects_take_the_first_free_number() {
    let file = Wmf::new(100, 100)
        .no_pen(0)
        .brush(0, RED, 0)
        .brush(0, GREEN, 0)
        .delete(1)
        // A palette that is broken has a number all the same.
        .record(0x00F7, &[0])
        .brush(0, BLUE, 0)
        .select(3)
        .rectangle(0, 0, 10, 10)
        .select(2)
        .rectangle(0, 0, 10, 10)
        // Neither of these is a brush.
        .select(1)
        .select(99)
        .rectangle(0, 0, 10, 10);
    let expected = [
        "fill 0000ff 0,0 10x10",
        "fill 00ff00 0,0 10x10",
        "fill 00ff00 0,0 10x10",
    ];
    assert_eq!(describe(&file.build()), expected);
}

#[test]
fn pens_have_widths_and_dashes() {
    let file = Wmf::placed([0, 0, 200, 200], 192)
        .record(0x02FC, &[1, 0, 0, 0])
        .select(0);
    let draw = |style, width| {
        describe(
            &file
                .clone()
                .pen(style, width, RED)
                .select(1)
                .rectangle(20, 20, 60, 60)
                .build(),
        )
    };
    assert_eq!(draw(0, 8), ["line ff0000 4 10,10 20x20"]);
    assert_eq!(draw(0, 0), ["line ff0000 0.75 10,10 20x20"]);
    assert!(draw(5, 8).is_empty());
    // The gaps have the color of the ground.
    assert_eq!(
        draw(2, 1),
        [
            "line ffffff 0.75 10,10 20x20",
            "line dashed ff0000 0.75 10,10 20x20"
        ]
    );
    // A wide pen of this kind is solid.
    assert_eq!(draw(1, 8), ["line ff0000 4 10,10 20x20"]);
    // The pen stays inside of the rectangle.
    assert_eq!(draw(6, 8), ["line ff0000 4 12,12 16x16"]);
    let clear = file
        .clone()
        .transparent()
        .pen(1, 1, RED)
        .select(1)
        .rectangle(20, 20, 60, 60);
    assert_eq!(
        describe(&clear.build()),
        ["line dashed ff0000 0.75 10,10 20x20"]
    );
    let line = parse(
        &file
            .pen(0x2100, 4, RED)
            .select(1)
            .record(0x0214, &[0, 0])
            .record(0x0213, &[50, 50])
            .build(),
    );
    let Drawing::Stroke { stroke, .. } = &line.operations[0].drawing else {
        panic!("no line")
    };
    assert_eq!((stroke.cap, stroke.join), (Cap::Square, Join::Miter));
}

#[test]
fn shapes_are_filled_and_drawn() {
    let file = Wmf::new(100, 100).brush(0, RED, 0).select(0);
    let draw =
        |function, parameters: &[i16]| describe(&file.clone().record(function, parameters).build());
    let both = |rect: &str| {
        vec![
            format!("fill ff0000 {rect}"),
            format!("line 000000 0.75 {rect}"),
        ]
    };
    assert_eq!(
        draw(0x0324, &[3, 10, 10, 40, 10, 10, 30]),
        both("10,10 30x20")
    );
    assert_eq!(
        draw(0x0325, &[3, 10, 10, 40, 10, 10, 30]),
        both("10,10 30x20")[1..]
    );
    assert_eq!(
        draw(0x0538, &[2, 3, 2, 0, 0, 10, 0, 0, 10, 20, 20, 30, 40]),
        both("0,0 30x40")
    );
    assert_eq!(draw(0x0418, &[50, 60, 10, 20]), both("20,10 40x40"));
    assert_eq!(draw(0x061C, &[8, 8, 50, 60, 10, 20]), both("20,10 40x40"));
    // A quarter of a circle against the clock, from the right to the top: an arc, a pie, a chord.
    let quarter = [0, 50, 50, 100, 100, 100, 0, 0];
    assert_eq!(draw(0x0817, &quarter), both("50,0 50x50")[1..]);
    assert_eq!(draw(0x081A, &quarter), both("50,0 50x50"));
    assert_eq!(draw(0x0830, &quarter), both("50,0 50x50"));
    // A count that is larger than the data.
    assert!(draw(0x0324, &[9, 10, 10, 40, 10, 10, 30]).is_empty());
    assert_eq!(draw(0x041F, &[0xFF, 0, 7, 5]), ["fill ff0000 5,7 1x1"]);
}

#[test]
fn overlapping_figures_follow_the_fill_mode() {
    let draw = |mode: i16| {
        let file = Wmf::new(100, 100)
            .record(0x0106, &[mode])
            .record(0x0324, &[3, 0, 0, 9, 0, 9, 9]);
        let picture = parse(&file.build());
        let Drawing::Fill { outline, .. } = &picture.operations[0].drawing else {
            panic!("no fill")
        };
        outline.winding
    };
    assert!(!draw(1) && draw(2));
}

#[test]
fn clips_are_cut_and_moved() {
    let file = Wmf::new(100, 100).no_pen(0);
    let inner = file.clone().record(0x0416, &[60, 60, 10, 10]);
    let draw = |file: &Wmf| describe(&file.clone().rectangle(0, 0, 100, 100).build()).remove(0);
    assert_eq!(draw(&inner), "fill ffffff 0,0 100x100 in 10,10 50x50");
    assert_eq!(
        draw(&inner.clone().record(0x0416, &[100, 20, 0, 0])),
        "fill ffffff 0,0 100x100 in 10,10 10x50"
    );
    let hole = inner.clone().record(0x0415, &[60, 30, 10, 10]);
    assert_eq!(draw(&hole), "fill ffffff 0,0 100x100 in 30,10 30x50");
    assert_eq!(
        draw(&inner.clone().record(0x0220, &[5, -5])),
        "fill ffffff 0,0 100x100 in 5,15 50x50"
    );
    // Nothing is left.
    assert!(describe(
        &inner
            .record(0x0416, &[90, 90, 80, 80])
            .rectangle(0, 0, 100, 100)
            .build()
    )
    .is_empty());
    // A region of two scans, selected by its number, and taken away again.
    let scans = [
        0, 6, 0, 0, 0, 2, 0, 0, 0, 0, 0, 2, 10, 20, 30, 40, 2, 2, 20, 30, 30, 90, 2,
    ];
    let region = file.bytes(0x06FF, &words(&scans)).record(0x012C, &[1]);
    assert_eq!(
        draw(&region),
        "fill ffffff 0,0 100x100 in 30,10 10x10 + 30,20 60x10"
    );
    assert_eq!(
        draw(&region.record(0x012C, &[0])),
        "fill ffffff 0,0 100x100"
    );
    let painted = Wmf::new(100, 100)
        .bytes(0x06FF, &words(&scans))
        .brush(0, RED, 0)
        .record(0x0228, &[0, 1]);
    assert_eq!(describe(&painted.build()), ["fill ff0000 30,10 60x20"]);
}

/// The place of the only text of a file.
fn text_of(file: &Wmf) -> ferroui_metafile::Text {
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
fn text_is_aligned_to_its_point() {
    // The fonts of the tests are 0.9 high above the baseline and 0.2 below it, and 0.5 wide.
    let file = Wmf::new(200, 200)
        .transparent()
        .font(-20, 0, 0, "Arial")
        .select(0);
    let draw = |align: i16| {
        describe(
            &file
                .clone()
                .record(SET_TEXT_ALIGN, &[align])
                .text(50, 50, b"Hello")
                .build(),
        )
    };
    assert_eq!(draw(0), ["text Hello 000000 at 50,68 size 20"]);
    assert_eq!(draw(24), ["text Hello 000000 at 50,50 size 20"]);
    assert_eq!(draw(8), ["text Hello 000000 at 50,46 size 20"]);
    assert_eq!(draw(24 + 6), ["text Hello 000000 at 25,50 size 20"]);
    assert_eq!(draw(24 + 2), ["text Hello 000000 at 0,50 size 20"]);
    // A positive height is that of the line.
    let line = Wmf::new(200, 200)
        .transparent()
        .font(22, 0, 0, "Arial")
        .select(0)
        .text(0, 0, b"a");
    assert_eq!(describe(&line.build()), ["text a 000000 at 0,18 size 20"]);
}

#[test]
fn text_goes_on_from_the_position() {
    let file = Wmf::new(200, 200)
        .transparent()
        .font(-20, 0, 0, "Arial")
        .select(0);
    let file = file
        .record(SET_TEXT_ALIGN, &[24 + 1])
        .record(0x0214, &[30, 10])
        .text(99, 99, b"ab")
        .text(99, 99, b"cd");
    assert_eq!(
        describe(&file.build()),
        [
            "text ab 000000 at 10,30 size 20",
            "text cd 000000 at 30,30 size 20"
        ]
    );
}

#[test]
fn text_turns_with_its_escapement() {
    let file = Wmf::new(200, 200)
        .transparent()
        .font(-20, 900, 0, "Arial")
        .select(0)
        .text(50, 50, b"up");
    let text = text_of(&file);
    assert!((text.matrix.m12 + 1.0).abs() < 1e-9 && text.matrix.m11.abs() < 1e-9);
    // The top of the letters is at the left.
    assert!((text.matrix.m31 - 68.0).abs() < 1e-9 && (text.matrix.m32 - 50.0).abs() < 1e-9);
}

#[test]
fn text_has_a_ground_and_widths() {
    let file = Wmf::new(200, 200)
        .font(-20, 0, 0, "Arial")
        .select(0)
        .back_color(GREEN)
        .text_color(RED);
    let ground = ["fill 00ff00 50,50 20x22", "text ab ff0000 at 50,68 size 20"];
    assert_eq!(describe(&file.clone().text(50, 50, b"ab").build()), ground);
    // An opaque rectangle takes the place of the ground.
    let opaque = file
        .clone()
        .ext_text([50, 50], 2, Some([40, 40, 140, 90]), b"ab", &[30, 15]);
    assert_eq!(
        describe(&opaque.build()),
        [
            "fill 00ff00 40,40 100x50",
            "text ab ff0000 at 50,68 size 20"
        ]
    );
    assert_eq!(text_of(&opaque).advance, Advance::Widths(vec![30.0, 15.0]));
    assert_eq!(
        text_of(&file.clone().text(0, 0, b"ab")).advance,
        Advance::Natural
    );
    let clipped =
        file.clone()
            .transparent()
            .ext_text([50, 50], 4, Some([40, 40, 60, 90]), b"ab", &[]);
    assert_eq!(
        describe(&clipped.build()),
        ["text ab ff0000 at 50,68 size 20 in 40,40 20x50"]
    );
    // The clip of the text is gone after it.
    assert_eq!(
        describe(&clipped.no_pen(1).rectangle(0, 0, 9, 9).build())[1],
        "fill ffffff 0,0 9x9"
    );
    // Space between the characters makes widths as well.
    let spaced = file.record(0x0108, &[3]).text(0, 0, b"ab");
    assert_eq!(text_of(&spaced).advance, Advance::Widths(vec![13.0, 13.0]));
}

#[test]
fn text_is_read_in_the_code_page_of_its_font() {
    let read = |charset: u8, name: &str, text: &[u8]| {
        let file = Wmf::new(200, 200)
            .font(-20, 0, charset, name)
            .select(0)
            .text(0, 0, text);
        String::from_utf16_lossy(&text_of(&file).units)
    };
    assert_eq!(read(0, "Arial", b"\x80 \xE4\x93"), "€ ä“");
    assert_eq!(read(2, "Symbol", b"a"), "\u{F061}");
    assert_eq!(read(1, "Symbol", b"\xE5"), "\u{F0E5}");
    assert_eq!(read(0, "Symbol", b"a"), "a");
    if cfg!(feature = "codepages") {
        assert_eq!(read(204, "Arial", b"\xCF\xF0\xE8"), "При");
        assert_eq!(read(238, "Arial", b"\xB9\xE8"), "ąč");
        assert_eq!(read(161, "Arial", b"\xE1\xE2"), "αβ");
        assert_eq!(read(162, "Arial", b"\xFE\xF0"), "şğ");
        assert_eq!(read(177, "Arial", b"\xE0\xE1"), "אב");
        assert_eq!(read(178, "Arial", b"\xC7\xC8"), "اب");
        assert_eq!(read(186, "Arial", b"\xE0\xFE"), "ąž");
        assert_eq!(read(222, "Arial", b"\xA1\xA2"), "กข");
        assert_eq!(read(128, "MS Gothic", b"\x93\xFA\x96\x7B"), "日本");
        assert_eq!(read(134, "SimSun", b"\xD6\xD0a"), "中a");
        // The name of an old font says the script.
        assert_eq!(read(0, "Arial Cyr", b"\xCF"), "П");
    }
}

#[test]
fn the_widths_of_two_bytes_are_those_of_one_character() {
    if !cfg!(feature = "codepages") {
        return;
    }
    let file = Wmf::new(200, 200).font(-20, 0, 128, "MS Gothic").select(0);
    let text = text_of(&file.ext_text([0, 0], 0, None, b"\x93\xFAa", &[10, 11, 12]));
    assert_eq!(text.advance, Advance::Widths(vec![21.0, 12.0]));
}

const K: [u8; 4] = [0, 0, 0, 255];
const W: [u8; 4] = [255; 4];
const R: [u8; 4] = [255, 0, 0, 255];
const G: [u8; 4] = [0, 255, 0, 255];
const B: [u8; 4] = [0, 0, 255, 255];

/// The pixels of a bitmap of a file.
fn decoded(dib: &Dib) -> Vec<Vec<[u8; 4]>> {
    pixels(
        &Wmf::new(100, 100)
            .stretch_dib(SRCCOPY, dib, [0, 0, 99, 99], [0, 0, 99, 99])
            .build(),
    )
}

#[test]
fn bitmaps_of_all_depths_are_read() {
    // Blue, green, red and zero.
    let table = [0x0000_0000, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF];
    let mut mono = vec![0b0100_0000, 0, 0, 0];
    mono.extend([0b1000_0000, 0, 0, 0]);
    // The first row is the one at the bottom.
    assert_eq!(
        decoded(&Dib::new(2, 2, 1, 0, &table[..2], &mono)),
        [[R, K], [K, R]]
    );
    assert_eq!(
        decoded(&Dib::new(3, 1, 4, 0, &table, &[0x12, 0x30, 0, 0])),
        [[R, G, B]]
    );
    assert_eq!(
        decoded(&Dib::new(3, 1, 8, 0, &table, &[1, 2, 3, 0])),
        [[R, G, B]]
    );
    let fifteen: Vec<u8> = [0x7C00_u16, 0x03E0, 0x001F, 0x7FFF]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    assert_eq!(
        decoded(&Dib::new(4, 1, 16, 0, &[], &fifteen)),
        [[R, G, B, W]]
    );
    let sixteen: Vec<u8> = [0xF800_u16, 0x07E0, 0x001F, 0xFFFF]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    let masks = [0xF800, 0x07E0, 0x001F];
    assert_eq!(
        decoded(&Dib::new(4, 1, 16, 3, &masks, &sixteen)),
        [[R, G, B, W]]
    );
    assert_eq!(decoded(&Dib::red_and_blue()), [[R, B]]);
    // The fourth byte has no meaning.
    assert_eq!(decoded(&Dib::new(1, 1, 32, 0, &[], &[0, 0, 255, 7])), [[R]]);
    let swapped = [0xFF, 0xFF00, 0xFF_0000];
    assert_eq!(
        decoded(&Dib::new(1, 1, 32, 3, &swapped, &[0, 0, 255, 0])),
        [[B]]
    );
    // From the top down.
    let down = Dib::new(1, -2, 24, 0, &[], &[0, 0, 255, 0, 255, 0, 0, 0]);
    assert_eq!(decoded(&down), [[R], [B]]);
}

#[test]
fn run_lengths_are_read() {
    let table = [0x0000_0000, 0x00FF_0000, 0x0000_FF00, 0x0000_00FF];
    // Two red pixels and the end of the row; three pixels with a byte behind them; the end.
    let eight = [2, 1, 0, 0, 0, 3, 3, 2, 1, 0, 0, 1];
    let clear = [0; 4];
    assert_eq!(
        decoded(&Dib::new(3, 2, 8, 1, &table, &eight)),
        [[B, G, R], [R, R, clear]]
    );
    // Runs of two colors in turn, and a move to the right and up.
    let four = [3, 0x12, 0, 2, 1, 1, 1, 0x30, 0, 1];
    let expected = [[clear, clear, clear, clear, B], [R, G, R, clear, clear]];
    assert_eq!(decoded(&Dib::new(5, 2, 4, 2, &table, &four)), expected);
}

#[test]
fn encoded_images_keep_their_data() {
    let file = Wmf::new(100, 100);
    let dib = Dib::new(40, 30, 0, 5, &[], b"\x89PNG and so on");
    let picture = parse(
        &file
            .stretch_dib(SRCCOPY, &dib, [0, 0, 40, 30], [0, 0, 100, 100])
            .build(),
    );
    let Drawing::Image { image, .. } = &picture.operations[0].drawing else {
        panic!("no image")
    };
    assert_eq!(
        **image,
        Image::Encoded {
            data: b"\x89PNG and so on".to_vec(),
            width: 40,
            height: 30
        }
    );
}

#[test]
fn a_part_of_a_bitmap_goes_to_its_place() {
    let draw = |from, to| {
        describe(
            &Wmf::new(100, 100)
                .stretch_dib(SRCCOPY, &Dib::red_and_blue(), from, to)
                .build(),
        )
    };
    assert_eq!(
        draw([0, 0, 2, 1], [10, 20, 50, 30]),
        ["image 0,0 2x1 to 10,20 50x30"]
    );
    assert_eq!(
        draw([1, 0, 1, 1], [10, 20, 50, 30]),
        ["image 1,0 1x1 to 10,20 50x30"]
    );
    // Only a half of what the record asks for is there.
    assert_eq!(
        draw([0, 0, 4, 1], [10, 20, 50, 30]),
        ["image 0,0 2x1 to 10,20 25x30"]
    );
    // Mirrored.
    assert_eq!(
        draw([0, 0, 2, 1], [60, 20, -50, 30]),
        ["image 0,0 2x1 to 10,20 50x30"]
    );
    assert!(draw([5, 0, 2, 1], [0, 0, 50, 30]).is_empty());
}

#[test]
fn a_mask_and_a_picture_make_one_image() {
    // The mask is black where the picture is shown, and the picture is black where it is not.
    let mask = Dib::new(2, 1, 24, 0, &[], &[0, 0, 0, 255, 255, 255, 0, 0]);
    let picture = Dib::new(2, 1, 24, 0, &[], &[0, 0, 255, 0, 0, 0, 0, 0]);
    let (part, place) = ([0, 0, 2, 1], [10, 10, 20, 10]);
    let file = Wmf::new(100, 100).stretch_dib(SRCAND, &mask, part, place);
    assert_eq!(describe(&file.build()), ["image 0,0 2x1 to 10,10 20x10"]);
    let data = file
        .clone()
        .stretch_dib(SRCPAINT, &picture, part, place)
        .build();
    assert_eq!(describe(&data), ["image 0,0 2x1 to 10,10 20x10"]);
    assert_eq!(pixels(&data), [[R, [0; 4]]]);
    // The same with "exclusive or", where the picture and the mask come first and last.
    let inverted = Wmf::new(100, 100)
        .stretch_dib(SRCINVERT, &picture, part, place)
        .stretch_dib(SRCAND, &mask, part, place)
        .stretch_dib(SRCINVERT, &picture, part, place);
    assert_eq!(pixels(&inverted.build()), [[R, [0; 4]]]);
    // Something between the two parts it.
    let parted = file
        .no_pen(0)
        .rectangle(0, 0, 5, 5)
        .stretch_dib(SRCPAINT, &picture, part, place);
    assert_eq!(describe(&parted.build()).len(), 3);
}

#[test]
fn raster_operations_of_the_brush() {
    let file = Wmf::new(100, 100).brush(0, RED, 0).select(0);
    let draw = |operation| describe(&file.clone().pat_blt(operation, [10, 10, 20, 30]).build());
    assert_eq!(draw(PATCOPY), ["fill ff0000 10,10 20x30"]);
    assert_eq!(draw(BLACKNESS), ["fill 000000 10,10 20x30"]);
    assert_eq!(draw(WHITENESS), ["fill ffffff 10,10 20x30"]);
    assert_eq!(draw(DSTINVERT), ["fill ffffff 10,10 20x30 inverted"]);
    assert_eq!(draw(0x5A_0049), ["fill ff0000 10,10 20x30 inverted"]);
    assert!(draw(0xAA_0029).is_empty());
    // SetROP2 is for lines and shapes.
    let shape = |mode: i16| {
        describe(
            &file
                .clone()
                .no_pen(1)
                .record(0x0104, &[mode])
                .rectangle(0, 0, 9, 9)
                .build(),
        )
    };
    assert_eq!(shape(7), ["fill ff0000 0,0 9x9 inverted"]);
    assert_eq!(shape(9), ["fill ff0000 0,0 9x9 multiplied"]);
    assert_eq!(shape(6), ["fill ffffff 0,0 9x9 inverted"]);
    assert_eq!(shape(1), ["fill 000000 0,0 9x9"]);
    assert!(shape(11).is_empty());
}

#[test]
fn bitmaps_of_a_device_take_the_colors_of_the_text() {
    // StretchBlt with a bitmap of 9 pixels in a row of two words.
    let parameters = [
        0x20, 0xCC, 1, 9, 0, 0, 10, 90, 0, 0, 0, 9, 1, 4, 0x101, -0x7FAB, 0,
    ];
    let file = Wmf::new(100, 100)
        .text_color(RED)
        .back_color(WHITE)
        .record(0x0B23, &parameters);
    assert_eq!(pixels(&file.build()), [[R, W, R, W, R, W, R, W, W]]);
    // Without a bitmap the record has one value more, and draws with the brush.
    let plain = Wmf::new(100, 100).brush(0, RED, 0).select(0);
    let plain = plain.record(0x0922, &[0x21, 0xF0, 0, 0, 0, 30, 20, 5, 6]);
    assert_eq!(describe(&plain.build()), ["fill ff0000 6,5 20x30"]);
}

#[test]
fn brushes_have_patterns() {
    let file = Wmf::new(100, 100).no_pen(0);
    let draw = |file: Wmf| describe(&file.select(1).rectangle(0, 0, 50, 50).build());
    assert_eq!(
        draw(file.clone().brush(2, RED, 4)),
        ["fill tiles of 32x32 0,0 50x50"]
    );
    assert!(draw(file.clone().brush(1, RED, 0)).is_empty());
    let dib = Dib::new(8, -8, 8, 0, &[0, 0xFF_0000], &[1; 64]);
    let pattern = [words(&[5, 0]), dib.packed()].concat();
    assert_eq!(
        draw(file.bytes(0x0142, &pattern)),
        ["fill tiles of 8x8 0,0 50x50"]
    );
}

#[test]
fn colors_may_be_numbers_of_the_palette() {
    let palette = words(&[0x300, 2])
        .into_iter()
        .chain([255, 0, 0, 0, 0, 255, 0, 0])
        .collect::<Vec<_>>();
    let file = Wmf::new(100, 100)
        .no_pen(0)
        .bytes(0x00F7, &palette)
        .record(0x0234, &[1]);
    let file = file
        .brush(0, 0x0100_0001, 0)
        .select(2)
        .rectangle(0, 0, 9, 9);
    assert_eq!(describe(&file.build()), ["fill 00ff00 0,0 9x9"]);
}

#[test]
fn the_enhanced_metafile_inside_is_preferred() {
    let emf = Emf::new(1, 1)
        .no_pen()
        .brush(1, RED)
        .rectangle(0, 0, 48, 48)
        .build();
    let file = |checked: usize| {
        let mut file = Wmf::new(192, 96).no_pen(0).rectangle(0, 0, 9, 9);
        let half = emf.len() / 2;
        for (index, part) in [&emf[..half], &emf[half..]].into_iter().enumerate() {
            let mut data = words(&[15, part.len() as i16 + 34]);
            data.extend(b"WMFC");
            data.extend(longs(&[1, 0x10000]));
            data.extend(words(&[0]));
            data.extend(longs(&[
                0,
                2,
                part.len() as i32,
                if index == 0 {
                    (emf.len() - half) as i32
                } else {
                    0
                },
            ]));
            data.extend(longs(&[checked as i32]));
            data.extend(part);
            file = file.bytes(0x0626, &data);
        }
        describe(&file.build())
    };
    // In the size of the header.
    assert_eq!(file(emf.len()), ["picture of 1 to 0,0 192x96"]);
    // A part of it is missing.
    assert_eq!(file(emf.len() + 4), ["fill ffffff 0,0 9x9"]);
}
