use super::*;

fn resolve(color: DrawingColor) -> Color {
    let (scheme, map) = (ColorScheme::default(), ColorMap::default());
    color.resolve(&ColorContext { scheme: &scheme, map: &map, placeholder: None }).to_color()
}

fn rgb(value: u32) -> Color {
    Color::from_uint32(0xFF00_0000 | value)
}

/// The examples of 20.1.2.3.34 (tint) and 20.1.2.3.31 (shade): half of pure green.
#[test]
fn tint_and_shade_work_on_linear_light() {
    assert_eq!(resolve(DrawingColor::rgb(0x00FF00).with(TransformKind::Tint, 50_000)), rgb(0xBCFFBC));
    assert_eq!(resolve(DrawingColor::rgb(0x00FF00).with(TransformKind::Shade, 50_000)), rgb(0x00BC00));
}

/// What the color picker of Office shows for the tints and shades of accent 1 of the 2013 theme.
#[test]
fn luminance_transforms_give_the_shades_of_the_color_picker() {
    let accent = |modulation, offset| {
        let color = DrawingColor::scheme(SchemeColor::Slot(SchemeSlot::Accent1))
            .with(TransformKind::LuminanceModulation, modulation);
        resolve(if offset == 0 { color } else { color.with(TransformKind::LuminanceOffset, offset) })
    };
    let near = |actual: Color, expected: u32| {
        let expected = rgb(expected);
        let distance = |a: u8, b: u8| a.abs_diff(b);
        assert!(
            distance(actual.r, expected.r) <= 1
                && distance(actual.g, expected.g) <= 1
                && distance(actual.b, expected.b) <= 1,
            "{actual:?} is not {expected:?}"
        );
    };
    near(accent(20_000, 80_000), 0xD9E2F3);
    near(accent(40_000, 60_000), 0xB4C6E7);
    near(accent(60_000, 40_000), 0x8EAADB);
    near(accent(75_000, 0), 0x2F5496);
    near(accent(50_000, 0), 0x1F3763);
}

#[test]
fn transforms_apply_in_order() {
    let base = DrawingColor::rgb(0x4472C4);
    let first = resolve(base.clone().with(TransformKind::LuminanceOffset, 20_000).with(TransformKind::Shade, 50_000));
    let second = resolve(base.with(TransformKind::Shade, 50_000).with(TransformKind::LuminanceOffset, 20_000));
    assert_ne!(first, second);
}

#[test]
fn a_color_map_changes_the_names_and_not_the_scheme() {
    let scheme = ColorScheme::default();
    let map = ColorMap {
        background1: SchemeSlot::Dark1,
        text1: SchemeSlot::Light1,
        ..ColorMap::default()
    };
    let context = ColorContext { scheme: &scheme, map: &map, placeholder: Some(Rgba::from_rgb(0x123456)) };
    let color = |name| DrawingColor::scheme(SchemeColor::from_name(name).unwrap()).resolve(&context).to_color();
    assert_eq!(color("tx1"), rgb(0xFFFFFF));
    assert_eq!(color("bg1"), rgb(0x000000));
    assert_eq!(color("dk1"), rgb(0x000000));
    assert_eq!(color("phClr"), rgb(0x123456));
}

/// Every name of `ST_PresetColorVal` that is not a plain web color name.
#[test]
fn preset_colors_have_short_forms_and_two_spellings() {
    for (short, long) in [
        ("dkBlue", "darkBlue"),
        ("ltGoldenrodYellow", "lightGoldenrodYellow"),
        ("medSpringGreen", "mediumSpringGreen"),
        ("dkSlateGrey", "darkSlateGray"),
        ("grey", "gray"),
        ("dimGrey", "dimGray"),
    ] {
        let color = preset_color(long);
        assert!(color.is_some(), "{long}");
        assert_eq!(preset_color(short), color, "{short}");
    }
    assert_eq!(preset_color("noColor"), None);
    assert_eq!(preset_color("#FF0000"), None);
}

#[test]
fn transform_names_match_their_kinds() {
    for name in ["tint", "lumMod", "invGamma", "alphaOff", "blueMod"] {
        assert_eq!(TransformKind::from_name(name).unwrap().name(), name);
    }
    for (index, name) in ["tint", "shade", "comp", "inv", "gray", "alpha"].iter().enumerate() {
        assert_eq!(TransformKind::from_name(name).unwrap() as usize, index);
    }
}

/// Excel's own names for the theme colors: "Blue, Accent 1, Lighter 80%" and "Darker 25%".
#[test]
fn the_tint_of_a_spreadsheet_changes_the_luminance() {
    assert_eq!(spreadsheet_tint(rgb(0xFFFFFF), -0.5), rgb(0x808080));
    assert_eq!(spreadsheet_tint(rgb(0x000000), 0.5), rgb(0x808080));
    assert_eq!(spreadsheet_tint(rgb(0x4472C4), 0.0), rgb(0x4472C4));
    let darker = spreadsheet_tint(rgb(0x4472C4), -0.249_977_111_117_893);
    assert!(darker.r.abs_diff(0x2F) <= 1 && darker.g.abs_diff(0x54) <= 1 && darker.b.abs_diff(0x96) <= 1);
}

#[test]
fn hsl_round_trips() {
    for value in [0x4472C4, 0xED7D31, 0x70AD47, 0xFFC000, 0x000000, 0xFFFFFF, 0x808080, 0x954F72] {
        let color = Rgba::from_rgb(value);
        let (hue, saturation, luminance) = transform::to_hsl(color);
        assert_eq!(transform::from_hsl(hue, saturation, luminance, 1.0).to_color(), rgb(value));
    }
}
