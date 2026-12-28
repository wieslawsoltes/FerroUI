//! Random scenes for the tests of what a drawing context holds back from its canvas. The module that has this file gives it
//! `GlyphRunImpl`: the tests of the core have it as their own, those of a GPU driver from the core.

use super::GlyphRunImpl;
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::text_formatting::GlyphInfo;
use ferroui_base::media::{BoxShadow, BoxShadows, Color};
use ferroui_base::platform::IDrawingContextImpl;
use ferroui_base::{Matrix, Point, Rect, RoundedRect};
use skia_safe as sk;

/// A sequence of numbers that looks random and is the same in every run.
pub(crate) struct Numbers(u64);

impl Numbers {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub(crate) fn below(&mut self, limit: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 24) as u32) % limit
    }

    /// A length on a grid of a quarter, a third or a whole.
    pub(crate) fn length(&mut self, limit: u32) -> f64 {
        let whole = f64::from(self.below(limit));
        whole + [0.0, 0.0, 0.25, 0.5, 1.0 / 3.0][self.below(5) as usize]
    }

    pub(crate) fn color(&mut self) -> Color {
        let alpha = [255, 255, 160][self.below(3) as usize];
        Color::from_argb(alpha, self.below(256) as u8, self.below(256) as u8, self.below(256) as u8)
    }
}

/// The runs of glyphs of the scenes: short and long ones, of several sizes and two typefaces.
pub(crate) fn runs() -> Vec<GlyphRunImpl> {
    let manager = sk::FontMgr::new();
    let typefaces: Vec<_> = [sk::FontStyle::normal(), sk::FontStyle::bold()]
        .into_iter()
        .filter_map(|style| manager.legacy_make_typeface(None, style))
        .collect();
    let mut runs = Vec::new();
    for typeface in &typefaces {
        for (text, size) in [
            ("42", 1.7),
            ("a7", 4.4),
            ("Label", 9.0),
            ("Hxgjpqy 0123", 12.0),
            ("Q|_", 21.0),
            ("A run of glyphs that is longer than the ones that are merged", 11.0),
        ] {
            let font = sk::Font::from_typeface(typeface.clone(), size);
            let mut glyphs = vec![0u16; text.chars().count()];
            font.str_to_glyphs(text, &mut glyphs);
            let mut widths = vec![0f32; glyphs.len()];
            font.get_widths(&glyphs, &mut widths);
            let glyphs: Vec<GlyphInfo> = glyphs
                .iter()
                .zip(widths)
                .enumerate()
                .map(|(cluster, (glyph, width))| GlyphInfo::new(*glyph, cluster as i32, f64::from(width)))
                .collect();
            let origin = Point::new(1.0, f64::from(size));
            runs.push(GlyphRunImpl::from_font(&font, f64::from(size), &glyphs, origin));
        }
    }
    runs
}

/// What a visual of a scene draws in.
enum Pushed {
    Clip,
    Layer,
    Opacity,
    Nothing,
}

/// Draws a random scene: visuals inside visuals, each with a transform, perhaps a clip or a layer, some shapes and
/// text in it, as a render walk makes the calls.
fn draw_visual(
    context: &mut dyn IDrawingContextImpl,
    numbers: &mut Numbers,
    runs: &[GlyphRunImpl],
    parent: Matrix,
    depth: u32,
) {
    let own = match numbers.below(12) {
        0 => Matrix::create_scale(1.3, 1.3),
        1 => Matrix::create_scale(0.7, 1.9),
        2 => Matrix::create_rotation(0.2),
        _ => Matrix::IDENTITY,
    };
    let transform = own * Matrix::create_translation(numbers.length(60), numbers.length(50)) * parent;
    context.set_transform(transform);
    let size = Rect::new(0.0, 0.0, 12.0 + numbers.length(110), 8.0 + numbers.length(90));
    let shape = match numbers.below(4) {
        0 => RoundedRect::from_rect(size),
        1 => RoundedRect::from_radius_xy(size, 3.0, 5.0),
        _ => RoundedRect::from_radius(size, 1.0 + f64::from(numbers.below(7))),
    };
    let pushed = match numbers.below(14) {
        0..=5 => {
            context.push_clip_rounded(shape);
            Pushed::Clip
        }
        6..=9 => {
            context.push_clip(size);
            Pushed::Clip
        }
        10 => {
            context.push_layer(size);
            Pushed::Layer
        }
        11 => {
            context.push_opacity(0.5, Some(size));
            Pushed::Opacity
        }
        _ => Pushed::Nothing,
    };
    let brush = ImmutableSolidColorBrush::new(numbers.color());
    match numbers.below(6) {
        0 => {}
        1 => {
            let shadow = BoxShadow {
                offset_x: f64::from(numbers.below(5)),
                offset_y: 2.0,
                blur: f64::from(numbers.below(9)),
                spread: f64::from(numbers.below(3)),
                color: numbers.color(),
                is_inset: numbers.below(2) == 0,
            };
            context.draw_rectangle(Some(&brush), None, shape, &BoxShadows::new(shadow));
        }
        2 => {
            let pen = ImmutablePen::from_uint32(0xff20_4060, 0.5 + f64::from(numbers.below(4)));
            context.draw_rectangle(Some(&brush), Some(&pen), shape, &BoxShadows::default());
        }
        _ => context.draw_rectangle(Some(&brush), None, shape, &BoxShadows::default()),
    }
    for _ in 0..1 + numbers.below(5) {
        // An item with a clip of its own, as a control makes it, with a shape and text.
        let item = Matrix::create_translation(numbers.length(70), numbers.length(60)) * transform;
        context.set_transform(item);
        let clips = numbers.below(3) != 0;
        if clips {
            context.push_clip(Rect::new(0.0, 0.0, 6.0 + numbers.length(60), 4.0 + numbers.length(20)));
        }
        let brush = ImmutableSolidColorBrush::new(numbers.color());
        match numbers.below(5) {
            0 => context.draw_ellipse(Some(&brush), None, Rect::new(1.0, 1.0, numbers.length(14), numbers.length(14))),
            1 => {
                let pen = ImmutablePen::from_uint32(0xff80_2010, 1.0);
                context.draw_line(Some(&pen), Point::new(1.0, 1.0), Point::new(numbers.length(30), numbers.length(9)));
            }
            2 => {
                let rect = RoundedRect::from_rect(Rect::new(numbers.length(5), 0.0, numbers.length(20), 5.0));
                context.draw_rectangle(Some(&brush), None, rect, &BoxShadows::default());
            }
            _ => {
                let color =
                    [Color::from_uint32(0xff10_1010), Color::from_uint32(0xffa0_2040)][numbers.below(2) as usize];
                let run = &runs[numbers.below(runs.len() as u32) as usize];
                context.draw_glyph_run(Some(&ImmutableSolidColorBrush::new(color)), run);
            }
        }
        if clips {
            context.pop_clip();
        }
    }
    if depth < 4 {
        for _ in 0..numbers.below(4) {
            draw_visual(context, numbers, runs, transform, depth + 1);
        }
    }
    match pushed {
        Pushed::Clip => context.pop_clip(),
        Pushed::Layer => context.pop_layer(),
        Pushed::Opacity => context.pop_opacity(),
        Pushed::Nothing => {}
    }
    context.set_transform(parent);
}

/// Draws the random scene of a number.
pub(crate) fn draw_scene(context: &mut dyn IDrawingContextImpl, seed: u64, runs: &[GlyphRunImpl]) {
    let mut numbers = Numbers::new(seed);
    context.clear(Color::from_uint32(0xffff_ffff));
    // One of a display of 200 percent is scaled.
    let scale = [1.0, 2.0][numbers.below(2) as usize];
    let transform = Matrix::create_scale(scale, scale);
    context.set_transform(transform);
    // A frame is drawn whole, or once for each rectangle of what changed, which is cleared before. The rectangles of
    // a frame are apart from each other; here they may also overlap.
    let changed = numbers.below(4);
    for _ in 0..changed {
        let size = [20.0 + numbers.length(90), 20.0 + numbers.length(60)];
        context.push_clip(Rect::new(numbers.length(90), numbers.length(70), size[0], size[1]));
        context.clear(Color::from_argb(255, 200 + numbers.below(56) as u8, 240, 250));
        for _ in 0..2 {
            draw_visual(context, &mut numbers, runs, transform, 0);
        }
        context.pop_clip();
    }
    if changed == 0 {
        for _ in 0..3 {
            draw_visual(context, &mut numbers, runs, transform, 0);
        }
    }
}
