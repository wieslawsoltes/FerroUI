//! Draws paragraphs with each feature of the layout into a PNG:
//! `cargo run -p ferroui-document-text --example paragraphs -- [file]`.

use ferroui_document_text::*;
use ferroui_platform_core::FerroLocator;
use ferroui_render::{Canvas, Color, Matrix, Paint, Point, Rect, Renderer};
use ferroui_rendering_contracts::platform::{
    IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl,
};

struct Page<'c, 'a> {
    canvas: &'c mut Canvas<'a>,
    context: &'c TextContext,
    y: f64,
}

impl Page<'_, '_> {
    fn paragraph(
        &mut self,
        parts: &[(&str, RunStyle)],
        right_to_left: bool,
        options: &LineOptions<'_>,
    ) {
        let mut text = Vec::new();
        let mut runs = Vec::new();
        for (part, style) in parts {
            let start = text.len();
            text.extend(part.encode_utf16());
            runs.push(Run {
                length: text.len() - start,
                style: self.context.style(style),
                content: RunContent::Text,
            });
        }
        let mut source = ParagraphSource::new(&text, &runs, runs[0].style.clone());
        source.right_to_left = right_to_left;
        source.auto_space_letters = true;
        let paragraph = self.context.shape(&source);
        let left = 40.0;
        for line in paragraph.break_lines(self.context, options) {
            let baseline = self.y + f64::from(line.gap + line.ascent);
            let height = f64::from(line.gap + line.ascent + line.descent);
            self.canvas.draw_rect(
                Rect::new(left, self.y, options.width, height),
                &Paint::stroke_rgb(0xE0, 0xE8, 0xF0, 1.0),
            );
            for run in paragraph.visual_runs(&line) {
                if let Some(glyphs) = run.glyph_run(0.0) {
                    let colors = [
                        (0x20, 0x20, 0x20),
                        (0xB0, 0x30, 0x20),
                        (0x20, 0x50, 0xB0),
                        (0x20, 0x80, 0x40),
                    ];
                    let (red, green, blue) = colors[run.run % colors.len()];
                    let drawn = glyphs.platform_impl();
                    self.canvas.with_transform(
                        Matrix::new(run.scale(), 0.0, 0.0, 1.0, left, baseline),
                        |canvas| {
                            canvas.draw_glyph_run(&drawn, &Paint::fill_rgb(red, green, blue));
                        },
                    );
                } else if *run.kind == ItemKind::Tab {
                    let y = baseline - 3.0;
                    let (from, to) = (
                        Point::new(left + run.x + 2.0, y),
                        Point::new(left + run.x + run.width - 2.0, y),
                    );
                    self.canvas
                        .draw_line(from, to, &Paint::stroke_rgb(0xC0, 0xA0, 0x40, 1.0));
                }
            }
            self.y += height;
        }
        self.y += 12.0;
    }
}

fn main() {
    let renderer = Renderer::new().expect("a renderer");
    let locator = FerroLocator::current_mutable();
    locator
        .bind::<dyn IFontManagerImpl>()
        .to_constant(renderer.font_manager().clone());
    locator
        .bind::<dyn ITextShaperImpl>()
        .to_constant(renderer.text_shaper().expect("a shaper").clone());
    locator
        .bind::<dyn IPlatformRenderInterface>()
        .to_constant(renderer.render_interface().clone());
    let context = TextContext::new();
    let target = renderer.create_offscreen(720, 900);
    let serif = RunStyle::new("Times New Roman", 20.0);
    let sans = RunStyle::new("Calibri", 20.0);
    let bold = {
        let mut style = sans.clone();
        style.fonts.iter_mut().for_each(|font| font.weight = 700);
        style
    };
    let options = LineOptions::new(640.0);
    let latin = "The quick brown fox jumps over the lazy dog, and the office files of affluent waffles keep their ligatures. ";
    target.draw(|canvas| {
        canvas.clear(Color::from_rgb(0xFF, 0xFF, 0xFF));
        let mut page = Page { canvas, context: &context, y: 20.0 };
        page.paragraph(&[(latin, serif.clone()), ("Bold text in the middle ", bold), (latin, sans.clone())], false, &options);
        let justified = LineOptions { alignment: Alignment::Justify, ..options.clone() };
        page.paragraph(&[(latin, serif.clone()), (latin, sans.clone())], false, &justified);
        page.paragraph(&[(latin, sans.clone())], false, &LineOptions { alignment: Alignment::Center, ..LineOptions::new(300.0) });
        let arabic = "السلام عليكم، هذه فقرة FerroUI 2027 مكتوبة من اليمين إلى اليسار. ";
        page.paragraph(&[(arabic, serif.clone()), (arabic, sans.clone())], true, &justified);
        page.paragraph(&[("漢字とかなの混ざった文章です。FerroUIで組版します。「括弧」も、句読点も。漢字とかなの混ざった文章です。", serif.clone())], false, &justified);
        let tabs = [
            TabStop { position: 120.0, align: TabAlign::Left, leader: 0 },
            TabStop { position: 320.0, align: TabAlign::Center, leader: 0 },
            TabStop { position: 460.0, align: TabAlign::Decimal, leader: 0 },
            TabStop { position: 640.0, align: TabAlign::Right, leader: 1 },
        ];
        let tabbed = LineOptions { tabs: &tabs, ..options.clone() };
        page.paragraph(&[("Left\tstop\tcentred text\t1,234.56\tright", sans.clone())], false, &tabbed);
        page.paragraph(&[("Left\tstop\tcentre\t7.5\tright side", sans.clone())], false, &tabbed);
        let small = RunStyle { caps: Caps::Small, ..serif.clone() };
        let raised = {
            let mut style = serif.clone();
            style.fonts.iter_mut().for_each(|font| font.size = 13.0);
            RunStyle { rise: 7.0, ..style }
        };
        let wide = RunStyle { scale: 1.5, ..serif.clone() };
        let spaced = RunStyle { spacing: 4.0, ..serif.clone() };
        page.paragraph(
            &[("Small Capitals ", small), ("raised", raised), (" wide text ", wide), ("spaced text", spaced)],
            false,
            &options,
        );
        let symbols = RunStyle::new("Symbol", 20.0);
        page.paragraph(&[("\u{F0B7} abg ", symbols), ("bullets, emoji \u{1F600} and e\u{301} marks हिन्दी ไทย", sans)], false, &options);
    });
    let file = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/paragraphs.png".into());
    target.save_png(&file).expect("the picture is written");
    println!("{file}");
}
