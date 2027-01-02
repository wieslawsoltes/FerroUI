//! What a whole document looks like: its theme, sets of styles, and the room between paragraphs.

use super::{Action, Editor};
use crate::props::*;
use crate::{builtin_style, usual_theme, StyleKind, Styles, Theme};
use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

/// Room between and in the paragraphs of a document that is offered ready-made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParagraphSpacing {
    pub name: &'static str,
    /// The room after a paragraph in twips.
    pub after: i32,
    /// The height of a line in parts of 240.
    pub line: i32,
}

impl ParagraphSpacing {
    pub const ALL: [Self; 7] = {
        const fn spacing(name: &'static str, after: i32, line: i32) -> ParagraphSpacing {
            ParagraphSpacing { name, after, line }
        }
        [
            spacing("Standard", 160, 259),
            spacing("No Paragraph Space", 0, 240),
            spacing("Compact", 80, 240),
            spacing("Tight", 120, 276),
            spacing("Open", 200, 276),
            spacing("Relaxed", 120, 360),
            spacing("Double", 160, 480),
        ]
    };
}

/// What a set of styles makes of the usual ones.
struct Dresser<'a> {
    styles: &'a mut Styles,
}

impl Dresser<'_> {
    /// The distances and the size of plain text.
    fn text(&mut self, after: i32, line: i32, size: i32) {
        let paragraph = Arc::make_mut(&mut self.styles.paragraph_defaults);
        (paragraph.before, paragraph.after) = (Some(0), Some(after));
        (paragraph.line, paragraph.line_rule) = (Some(line), Some(LineRule::Auto));
        Arc::make_mut(&mut self.styles.run_defaults).set_size(size);
    }

    fn change(&mut self, name: &str, change: impl FnOnce(&mut ParagraphProps, &mut RunProps)) {
        let known = self.styles.by_name(name).map(|style| (**style).clone());
        let Some(mut style) = known else { return };
        change(
            Arc::make_mut(&mut style.props.paragraph),
            Arc::make_mut(&mut style.props.run),
        );
        self.styles.set(style);
    }

    /// Changes the headings that can be seen in most documents, with their levels from 1.
    fn headings(&mut self, mut change: impl FnMut(i32, &mut ParagraphProps, &mut RunProps)) {
        for level in 1..=6 {
            self.change(&format!("heading {level}"), |paragraph, run| {
                change(level, paragraph, run);
            });
        }
    }
}

const ACCENT: ThemeColor = ThemeColor::Accent1;

fn color(color: ThemeColor, shade: Option<u8>) -> Option<Color> {
    Some(Color::Theme {
        color,
        tint: None,
        shade,
        rgb: [0; 3],
    })
}

fn pale(color: ThemeColor, tint: u8) -> Color {
    Color::Theme {
        color,
        tint: Some(tint),
        shade: None,
        rgb: [0xD9; 3],
    }
}

fn line(size: u16, color: Option<Color>) -> Option<Border> {
    let mut border = Border::single(size, color.unwrap_or(Color::Auto));
    border.space = 4;
    Some(border)
}

fn lines(top: Option<Border>, bottom: Option<Border>) -> Option<Arc<ParagraphBorders>> {
    Some(Arc::new(ParagraphBorders {
        top,
        bottom,
        ..ParagraphBorders::default()
    }))
}

fn bold(run: &mut RunProps, on: bool) {
    (run.bold, run.bold_complex) = (Some(on), Some(on));
}

fn upright(run: &mut RunProps) {
    (run.italic, run.italic_complex) = (None, None);
}

/// A look for the title, the headings and the text of a document.
pub struct StyleSet {
    pub name: &'static str,
    dress: fn(&mut Dresser),
}

/// The styles that a set is about.
const DRESSED: [&str; 10] = [
    "Title",
    "Subtitle",
    "heading 1",
    "heading 2",
    "heading 3",
    "heading 4",
    "heading 5",
    "heading 6",
    "Quote",
    "Intense Quote",
];

impl StyleSet {
    /// The sets of the gallery.
    pub fn all() -> &'static [Self] {
        static ALL: [StyleSet; 11] = [
            StyleSet {
                name: "Standard",
                dress: |_| {},
            },
            StyleSet {
                name: "Simple",
                dress: simple,
            },
            StyleSet {
                name: "Elegant",
                dress: elegant,
            },
            StyleSet {
                name: "Stylish",
                dress: stylish,
            },
            StyleSet {
                name: "Casual",
                dress: casual,
            },
            StyleSet {
                name: "Centered",
                dress: centered,
            },
            StyleSet {
                name: "Ruled",
                dress: ruled,
            },
            StyleSet {
                name: "Framed",
                dress: framed,
            },
            StyleSet {
                name: "Shaded",
                dress: shaded,
            },
            StyleSet {
                name: "Minimal",
                dress: minimal,
            },
            StyleSet {
                name: "Compact",
                dress: compact,
            },
        ];
        &ALL
    }

    /// Gives the styles the look of this set. Styles of the document itself stay as they are.
    pub(crate) fn apply(&self, styles: &mut Styles) {
        for name in DRESSED {
            let Some(usual) = builtin_style(name) else {
                continue;
            };
            styles.need(name);
            let known = styles.by_name(name).map(|style| (**style).clone());
            if let Some(mut style) = known {
                style.props.paragraph = usual.props.paragraph;
                style.props.run = usual.props.run;
                styles.set(style);
            }
        }
        // What the plain style states would hide the distances of the set.
        let plain = styles.default_style(StyleKind::Paragraph);
        if let Some(mut style) = plain.map(|style| (**style).clone()) {
            let paragraph = Arc::make_mut(&mut style.props.paragraph);
            (paragraph.before, paragraph.after) = (None, None);
            (paragraph.line, paragraph.line_rule) = (None, None);
            let run = Arc::make_mut(&mut style.props.run);
            (run.size, run.size_complex) = (None, None);
            styles.set(style);
        }
        let mut dresser = Dresser { styles };
        dresser.text(160, 259, 22);
        (self.dress)(&mut dresser);
    }
}

fn simple(styles: &mut Dresser) {
    styles.text(120, 264, 22);
    styles.change("Title", |_, run| {
        run.set_size(48);
        run.spacing = Some(0);
    });
    styles.headings(|level, paragraph, run| {
        upright(run);
        bold(run, level <= 3);
        run.color = color(ThemeColor::Text1, None);
        run.set_size([32, 28, 24, 24, 22, 22][level as usize - 1]);
        paragraph.before = Some(if level == 1 { 360 } else { 200 });
        paragraph.after = Some(80);
    });
}

fn elegant(styles: &mut Dresser) {
    styles.text(180, 300, 22);
    styles.change("Title", |paragraph, run| {
        paragraph.justification = Some(Justification::Center);
        paragraph.after = Some(240);
        paragraph.borders = lines(line(6, None), line(6, None));
        run.small_caps = Some(true);
        run.spacing = Some(60);
        run.set_size(52);
    });
    styles.change("Subtitle", |paragraph, _| {
        paragraph.justification = Some(Justification::Center);
    });
    styles.headings(|level, paragraph, run| {
        upright(run);
        run.small_caps = Some(level <= 2);
        run.spacing = Some(if level <= 2 { 30 } else { 10 });
        run.color = color(ThemeColor::Text2, None);
        run.set_size([34, 28, 26, 24, 22, 22][level as usize - 1]);
        paragraph.before = Some(if level == 1 { 480 } else { 280 });
        paragraph.after = Some(120);
        if level == 1 {
            paragraph.justification = Some(Justification::Center);
        }
    });
}

fn stylish(styles: &mut Dresser) {
    styles.text(160, 264, 21);
    styles.change("Title", |_, run| {
        run.color = color(ACCENT, None);
        run.set_size(72);
        run.spacing = Some(-20);
    });
    styles.headings(|level, paragraph, run| {
        upright(run);
        run.color = match level {
            1 => color(ACCENT, None),
            2 => color(ThemeColor::Accent2, None),
            _ => color(ThemeColor::Text1, None),
        };
        bold(run, level >= 3);
        run.set_size([44, 32, 24, 22, 22, 21][level as usize - 1]);
        paragraph.before = Some(if level == 1 { 400 } else { 240 });
        paragraph.after = Some(60);
        if level == 1 {
            paragraph.borders = lines(None, line(8, color(ACCENT, None)));
        }
    });
}

fn casual(styles: &mut Dresser) {
    styles.text(200, 300, 24);
    styles.change("Title", |_, run| {
        run.color = color(ThemeColor::Accent2, None);
        run.set_size(64);
    });
    styles.headings(|level, paragraph, run| {
        run.color = color(
            [ACCENT, ThemeColor::Accent2, ThemeColor::Accent3][(level as usize - 1) % 3],
            Some(0xBF),
        );
        run.set_size([40, 32, 28, 26, 24, 24][level as usize - 1]);
        paragraph.before = Some(320);
        paragraph.after = Some(100);
    });
}

fn centered(styles: &mut Dresser) {
    styles.text(160, 276, 22);
    for name in ["Title", "Subtitle"] {
        styles.change(name, |paragraph, run| {
            paragraph.justification = Some(Justification::Center);
            run.caps = Some(name == "Title");
            run.spacing = Some(40);
        });
    }
    styles.headings(|level, paragraph, run| {
        upright(run);
        paragraph.justification = Some(Justification::Center);
        paragraph.before = Some(if level == 1 { 480 } else { 320 });
        paragraph.after = Some(160);
        run.caps = Some(level <= 2);
        run.spacing = Some(if level <= 2 { 40 } else { 10 });
        run.color = color(ThemeColor::Text1, None);
        bold(run, level == 2);
        run.set_size([32, 24, 24, 22, 22, 22][level as usize - 1]);
    });
}

fn ruled(styles: &mut Dresser) {
    styles.text(140, 264, 22);
    styles.change("Title", |paragraph, run| {
        paragraph.borders = lines(None, line(24, color(ACCENT, None)));
        paragraph.after = Some(200);
        bold(run, true);
        run.set_size(52);
    });
    styles.headings(|level, paragraph, run| {
        upright(run);
        bold(run, level <= 2);
        run.color = color(ACCENT, Some(0xBF));
        run.set_size([32, 27, 24, 22, 22, 22][level as usize - 1]);
        paragraph.before = Some(if level == 1 { 360 } else { 240 });
        paragraph.after = Some(100);
        let size = [18, 8, 4][(level as usize - 1).min(2)];
        if level <= 3 {
            paragraph.borders = lines(None, line(size, color(ACCENT, None)));
        }
    });
}

fn framed(styles: &mut Dresser) {
    styles.text(140, 264, 22);
    styles.change("Title", |paragraph, run| {
        paragraph.justification = Some(Justification::Center);
        paragraph.borders = lines(line(12, color(ACCENT, None)), line(12, color(ACCENT, None)));
        run.caps = Some(true);
        run.color = color(ACCENT, Some(0xBF));
        run.spacing = Some(20);
        run.set_size(48);
    });
    styles.headings(|level, paragraph, run| {
        upright(run);
        run.color = color(ACCENT, Some(if level == 1 { 0xBF } else { 0x7F }));
        run.caps = Some(level == 1);
        bold(run, level == 1);
        run.set_size([28, 26, 24, 22, 22, 22][level as usize - 1]);
        paragraph.before = Some(if level == 1 { 400 } else { 220 });
        paragraph.after = Some(120);
        if level == 1 {
            paragraph.borders = lines(line(6, color(ACCENT, None)), line(6, color(ACCENT, None)));
        }
    });
}

fn shaded(styles: &mut Dresser) {
    styles.text(160, 264, 21);
    styles.change("Title", |_, run| {
        run.caps = Some(true);
        run.color = color(ACCENT, None);
        run.spacing = Some(10);
        run.set_size(56);
    });
    styles.headings(|level, paragraph, run| {
        upright(run);
        run.caps = Some(level <= 3);
        run.spacing = Some(15);
        run.set_size([24, 22, 22, 21, 21, 21][level as usize - 1]);
        paragraph.before = Some(if level == 1 { 300 } else { 220 });
        paragraph.after = Some(if level <= 2 { 120 } else { 40 });
        let fill = match level {
            1 => color(ACCENT, None),
            2 => Some(pale(ACCENT, 0x33)),
            _ => None,
        };
        run.color = match level {
            1 => color(ThemeColor::Background1, None),
            2 => color(ThemeColor::Text1, None),
            _ => color(ACCENT, Some(0x7F)),
        };
        bold(run, level == 1);
        if let Some(fill) = fill {
            paragraph.shading = Some(Shading::fill(fill));
            let edge = || line(24, Some(fill)).map(|border| Border { space: 0, ..border });
            paragraph.borders = Some(Arc::new(ParagraphBorders {
                top: edge(),
                left: edge(),
                bottom: edge(),
                right: edge(),
                ..ParagraphBorders::default()
            }));
        }
    });
}

fn minimal(styles: &mut Dresser) {
    styles.text(120, 276, 20);
    styles.change("Title", |_, run| {
        run.set_size(36);
        run.spacing = Some(0);
        bold(run, true);
    });
    styles.headings(|level, paragraph, run| {
        upright(run);
        bold(run, level <= 2);
        run.color = match level {
            1 => color(ThemeColor::Text1, None),
            _ => Some(pale(ThemeColor::Text1, 0xA5)),
        };
        run.set_size([22, 20, 20, 20, 20, 20][level as usize - 1]);
        paragraph.before = Some(240);
        paragraph.after = Some(40);
    });
}

fn compact(styles: &mut Dresser) {
    styles.text(60, 240, 20);
    styles.change("Title", |_, run| {
        run.set_size(40);
        run.spacing = Some(0);
    });
    styles.headings(|level, paragraph, run| {
        upright(run);
        bold(run, true);
        run.color = color(ACCENT, Some(0xBF));
        run.set_size([26, 23, 21, 20, 20, 20][level as usize - 1]);
        paragraph.before = Some(if level == 1 { 160 } else { 100 });
        paragraph.after = Some(20);
    });
}

fn text_of([red, green, blue]: [u8; 3]) -> String {
    format!("{red:02X}{green:02X}{blue:02X}")
}

/// Changes one of the schemes of a theme, which gets those of a new document when it has none.
fn change_theme(theme: &mut Arc<Theme>, scheme: &str, change: impl FnOnce(&mut Element)) {
    let mut element = if theme.element.children.is_empty() {
        usual_theme().element
    } else {
        theme.element.clone()
    };
    let elements = element.child_mut(Ns::A, "themeElements");
    if let Some(scheme) = elements.and_then(|elements| elements.child_mut(Ns::A, scheme)) {
        change(scheme);
    }
    *theme = Arc::new(Theme::read(element));
}

impl Editor {
    /// Gives the theme other colors: those of text and background, a second pair of them, six
    /// accents, and those of links. Everything that names a color of the theme follows.
    pub fn set_theme_colors(&mut self, name: &str, colors: &[[u8; 3]; 12]) -> bool {
        self.change_document(Action::Design, |document| {
            change_theme(&mut document.theme, "clrScheme", |scheme| {
                scheme.set_attr(Ns::NONE, "name", name);
                for (color, slot) in colors.iter().zip(scheme.elements_mut()) {
                    let color = Element::new(Ns::A, "srgbClr").with_attr("val", text_of(*color));
                    slot.children = vec![ferroui_openxml::xml::Node::Element(color)];
                }
            });
        })
    }

    /// Gives the theme another font for headings and one for text.
    pub fn set_theme_fonts(&mut self, name: &str, major: &str, minor: &str) -> bool {
        self.change_document(Action::Design, |document| {
            change_theme(&mut document.theme, "fontScheme", |scheme| {
                scheme.set_attr(Ns::NONE, "name", name);
                for (local, font) in [("majorFont", major), ("minorFont", minor)] {
                    let fonts = scheme.child_mut(Ns::A, local);
                    let latin = fonts.and_then(|fonts| fonts.child_mut(Ns::A, "latin"));
                    if let Some(latin) = latin {
                        latin.attributes.clear();
                        latin.set_attr(Ns::NONE, "typeface", font);
                    }
                }
            });
        })
    }

    /// Gives the theme other colors and other fonts at once, and a name.
    pub fn set_theme(
        &mut self,
        name: &str,
        colors: &[[u8; 3]; 12],
        major: &str,
        minor: &str,
    ) -> bool {
        self.change(Action::Design, |editor| {
            editor.set_theme_colors(name, colors)
                && editor.set_theme_fonts(name, major, minor)
                && editor.change_document(Action::Design, |document| {
                    let mut element = document.theme.element.clone();
                    element.set_attr(Ns::NONE, "name", name);
                    document.theme = Arc::new(Theme::read(element));
                })
        })
    }

    /// Gives all text properties that has none of its own and none of its styles.
    pub fn set_text_defaults(&mut self, over: &RunProps) -> bool {
        self.change_document(Action::Format, |document| {
            let styles = Arc::make_mut(&mut document.styles);
            Arc::make_mut(&mut styles.run_defaults).apply(over);
        })
    }

    /// The name of the colors and the one of the fonts of the theme.
    pub fn theme_names(&self) -> (Option<&str>, Option<&str>) {
        let element = &self.document.theme.element;
        let name = |scheme| {
            let scheme = element.path(Ns::A, &["themeElements", scheme])?;
            scheme.attr("name")
        };
        (name("clrScheme"), name("fontScheme"))
    }

    /// Gives the title, the headings and the text another look.
    pub fn set_style_set(&mut self, set: &StyleSet) -> bool {
        self.change_document(Action::Design, |document| {
            set.apply(Arc::make_mut(&mut document.styles));
        })
    }

    /// Changes the room between all paragraphs, and between their lines, that state none
    /// themselves.
    pub fn set_paragraph_spacing(&mut self, after: i32, line: i32) -> bool {
        self.change_document(Action::Design, |document| {
            let styles = Arc::make_mut(&mut document.styles);
            let plain = styles.default_style(StyleKind::Paragraph);
            if let Some(mut style) = plain.map(|style| (**style).clone()) {
                let paragraph = Arc::make_mut(&mut style.props.paragraph);
                (paragraph.after, paragraph.line, paragraph.line_rule) = (None, None, None);
                styles.set(style);
            }
            let paragraph = Arc::make_mut(&mut styles.paragraph_defaults);
            paragraph.after = Some(after);
            (paragraph.line, paragraph.line_rule) = (Some(line), Some(LineRule::Auto));
        })
    }

    /// The room after plain paragraphs, and the height of their lines.
    pub fn paragraph_spacing(&self) -> (i32, i32) {
        let styles = &self.document.styles;
        let plain = styles.default_style(StyleKind::Paragraph);
        let plain = plain.map(|style| &style.props.paragraph);
        let defaults = &styles.paragraph_defaults;
        let after = plain.and_then(|plain| plain.after).or(defaults.after);
        let line = plain.and_then(|plain| plain.line).or(defaults.line);
        (after.unwrap_or(0), line.unwrap_or(240))
    }
}
