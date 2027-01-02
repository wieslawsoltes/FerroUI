//! The styles every document can use, and an empty document that has the usual ones.

use crate::props::*;
use crate::{Document, Settings, Str, Style, StyleKind, StylePart, Styles, Theme};
use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

/// The names of the styles that are offered, in the order of their lists.
pub const STYLE_NAMES: &[&str] = &[
    "Normal",
    "No Spacing",
    "heading 1",
    "heading 2",
    "heading 3",
    "heading 4",
    "heading 5",
    "heading 6",
    "heading 7",
    "heading 8",
    "heading 9",
    "Title",
    "Subtitle",
    "Subtle Emphasis",
    "Emphasis",
    "Intense Emphasis",
    "Strong",
    "Quote",
    "Intense Quote",
    "Subtle Reference",
    "Intense Reference",
    "Book Title",
    "List Paragraph",
    "caption",
    "toc 1",
    "toc 2",
    "toc 3",
    "toc 4",
    "toc 5",
    "toc 6",
    "toc 7",
    "toc 8",
    "toc 9",
    "TOC Heading",
    "table of figures",
    "header",
    "footer",
    "page number",
    "line number",
    "footnote text",
    "footnote reference",
    "endnote text",
    "endnote reference",
    "annotation text",
    "annotation reference",
    "annotation subject",
    "Balloon Text",
    "Hyperlink",
    "FollowedHyperlink",
    "Placeholder Text",
    "Body Text",
    "Body Text Indent",
    "List Bullet",
    "List Number",
    "index 1",
    "index 2",
    "index 3",
    "index heading",
    "Bibliography",
    "table of authorities",
    "toa heading",
    "envelope address",
    "envelope return",
    "Date",
    "Signature",
    "Closing",
    "Salutation",
    "Plain Text",
    "HTML Preformatted",
    "Table Grid",
    "Table Grid Light",
    "Plain Table 1",
    "Plain Table 2",
    "Plain Table 3",
    "Plain Table 4",
    "Plain Table 5",
];

/// The accents that the coloured table styles come in; the first has none.
pub const TABLE_ACCENTS: [&str; 7] = [
    "",
    " Accent 1",
    " Accent 2",
    " Accent 3",
    " Accent 4",
    " Accent 5",
    " Accent 6",
];

/// The names of all table styles that are offered.
pub fn table_style_names() -> Vec<String> {
    let mut names: Vec<String> = STYLE_NAMES
        .iter()
        .filter(|name| name.contains("Table ") && name.starts_with(['T', 'P']))
        .map(|name| (*name).to_owned())
        .collect();
    for family in ["Grid Table", "List Table"] {
        for (number, look) in TABLE_LOOKS.iter().enumerate() {
            for accent in TABLE_ACCENTS {
                names.push(format!("{family} {} {look}{accent}", number + 1));
            }
        }
    }
    names
}

/// The names of the paragraph and character styles of the program.
pub fn text_style_names() -> impl Iterator<Item = &'static str> {
    let names = STYLE_NAMES.iter().copied();
    names.filter(|name| table_style(name).is_none())
}

const TABLE_LOOKS: [&str; 7] = ["Light", "", "", "", "Dark", "Colorful", "Colorful"];

fn theme_color(color: ThemeColor, rgb: [u8; 3]) -> Color {
    Color::Theme {
        color,
        tint: None,
        shade: None,
        rgb,
    }
}

/// A theme colour mixed with white (`tint`) or black (`shade`), of which 255 leaves the colour.
fn mixed(color: ThemeColor, tint: Option<u8>, shade: Option<u8>) -> Color {
    let rgb = THEME_COLORS
        .iter()
        .find(|(other, _)| *other == color)
        .map_or([0, 0, 0], |(_, rgb)| *rgb);
    Color::Theme {
        color,
        tint,
        shade,
        rgb: crate::resolve::tint_and_shade(rgb, tint, shade),
    }
}

const THEME_COLORS: [(ThemeColor, [u8; 3]); 10] = [
    (ThemeColor::Text1, [0, 0, 0]),
    (ThemeColor::Background1, [255, 255, 255]),
    (ThemeColor::Text2, [0x44, 0x54, 0x6A]),
    (ThemeColor::Background2, [0xE7, 0xE6, 0xE6]),
    (ThemeColor::Accent1, [0x44, 0x72, 0xC4]),
    (ThemeColor::Accent2, [0xED, 0x7D, 0x31]),
    (ThemeColor::Accent3, [0xA5, 0xA5, 0xA5]),
    (ThemeColor::Accent4, [0xFF, 0xC0, 0x00]),
    (ThemeColor::Accent5, [0x5B, 0x9B, 0xD5]),
    (ThemeColor::Accent6, [0x70, 0xAD, 0x47]),
];

struct Maker(Style);

impl Maker {
    fn paragraph(name: &str, priority: i32) -> Self {
        let mut style = Style::new(StyleKind::Paragraph, id_of(name), name);
        style.priority = Some(priority);
        if name != "Normal" {
            style.based_on = Some("Normal".into());
        }
        Self(style)
    }

    fn character(name: &str, priority: i32) -> Self {
        let mut style = Style::new(StyleKind::Character, id_of(name), name);
        style.priority = Some(priority);
        style.based_on = Some("DefaultParagraphFont".into());
        Self(style)
    }

    fn quick(mut self) -> Self {
        self.0.quick = true;
        self
    }

    fn rare(mut self) -> Self {
        self.0.unhide_when_used = true;
        self
    }

    fn next(mut self, name: &str) -> Self {
        self.0.next = Some(id_of(name));
        self
    }

    fn on(mut self, name: &str) -> Self {
        self.0.based_on = Some(id_of(name));
        self
    }

    fn run(mut self, change: impl FnOnce(&mut RunProps)) -> Self {
        change(Arc::make_mut(&mut self.0.props.run));
        self
    }

    fn props(mut self, change: impl FnOnce(&mut ParagraphProps)) -> Self {
        change(Arc::make_mut(&mut self.0.props.paragraph));
        self
    }
}

/// The identifier that files usually have for a style of the program.
fn id_of(name: &str) -> Str {
    let fixed = match name {
        "table of figures" => "TableofFigures",
        "table of authorities" => "TableofAuthorities",
        "toa heading" => "TOAHeading",
        "TOC Heading" => "TOCHeading",
        "annotation text" => "CommentText",
        "annotation reference" => "CommentReference",
        "annotation subject" => "CommentSubject",
        "HTML Preformatted" => "HTMLPreformatted",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.into();
    }
    if let Some(level) = name.strip_prefix("toc ") {
        return format!("TOC{level}").into();
    }
    let mut id = String::new();
    for word in name.split([' ', '-']).filter(|word| !word.is_empty()) {
        let mut letters = word.chars();
        id.extend(letters.next().map(|letter| letter.to_ascii_uppercase()));
        id.push_str(letters.as_str());
    }
    id.into()
}

/// The definition of a style of the program by its name in English. Names with capitals other
/// than usual are found too.
pub fn builtin_style(name: &str) -> Option<Style> {
    if let Some(style) = table_style(name) {
        return Some(style);
    }
    let name = STYLE_NAMES
        .iter()
        .find(|known| known.eq_ignore_ascii_case(name))
        .copied()
        .or_else(|| {
            let lower = name.to_ascii_lowercase();
            (lower == "default paragraph font").then_some("Default Paragraph Font")
        })?;
    let heading_font = |props: &mut RunProps| {
        props.font_ascii = Some(FontRef::Theme(ThemeFont::MajorHAnsi));
        props.font_high_ansi = Some(FontRef::Theme(ThemeFont::MajorHAnsi));
        props.font_east_asia = Some(FontRef::Theme(ThemeFont::MajorEastAsia));
        props.font_complex = Some(FontRef::Theme(ThemeFont::MajorBidi));
    };
    let bold = |props: &mut RunProps| {
        props.bold = Some(true);
        props.bold_complex = Some(true);
    };
    let italic = |props: &mut RunProps| {
        props.italic = Some(true);
        props.italic_complex = Some(true);
    };
    let accent = |shade: u8| mixed(ThemeColor::Accent1, None, Some(shade));
    let gray = |tint: u8| mixed(ThemeColor::Text1, Some(tint), None);
    let single = |props: &mut ParagraphProps| {
        props.line = Some(240);
        props.line_rule = Some(LineRule::Auto);
    };
    let superscript = |props: &mut RunProps| props.vertical = Some(VerticalPosition::Superscript);

    let maker = match name {
        "Normal" => {
            let mut maker = Maker::paragraph(name, 0).quick();
            maker.0.default = true;
            maker.0.priority = None;
            maker
        }
        "Default Paragraph Font" => {
            let mut maker = Maker::character(name, 1).rare();
            maker.0.default = true;
            maker.0.based_on = None;
            maker.0.semi_hidden = true;
            maker
        }
        "No Spacing" => {
            let mut maker = Maker::paragraph(name, 1).quick().props(|props| {
                props.after = Some(0);
                single(props);
            });
            maker.0.based_on = None;
            maker
        }
        _ if name.starts_with("heading ") => {
            let level: u8 = name[8..].parse().ok()?;
            let sizes = [32, 26, 24, 22, 22, 22, 22, 21, 21];
            let maker = Maker::paragraph(name, 9)
                .quick()
                .next("Normal")
                .props(|props| {
                    props.keep_next = Some(true);
                    props.keep_lines = Some(true);
                    props.before = Some(if level == 1 { 240 } else { 40 });
                    props.after = Some(0);
                    props.outline_level = Some(level - 1);
                })
                .run(|props| {
                    heading_font(props);
                    let size = sizes[usize::from(level) - 1];
                    if size != 22 {
                        props.set_size(size);
                    }
                    props.color = Some(match level {
                        3 | 6 | 7 => accent(0x7F),
                        8 | 9 => gray(0xD8),
                        _ => accent(0xBF),
                    });
                    if matches!(level, 4 | 7 | 9) {
                        italic(props);
                    }
                });
            if level > 1 {
                maker.rare()
            } else {
                maker
            }
        }
        "Title" => Maker::paragraph(name, 10)
            .quick()
            .next("Normal")
            .props(|props| {
                props.after = Some(0);
                single(props);
                props.contextual_spacing = Some(true);
            })
            .run(|props| {
                heading_font(props);
                props.set_size(56);
                props.spacing = Some(-10);
                props.kern = Some(28);
            }),
        "Subtitle" => Maker::paragraph(name, 11)
            .quick()
            .next("Normal")
            .run(|props| {
                props.color = Some(gray(0xA5));
                props.spacing = Some(15);
            }),
        "Subtle Emphasis" => Maker::character(name, 19).quick().run(|props| {
            italic(props);
            props.color = Some(gray(0xBF));
        }),
        "Emphasis" => Maker::character(name, 20).quick().run(italic),
        "Intense Emphasis" => Maker::character(name, 21).quick().run(|props| {
            italic(props);
            props.color = Some(theme_color(ThemeColor::Accent1, THEME_COLORS[4].1));
        }),
        "Strong" => Maker::character(name, 22).quick().run(bold),
        "Quote" => Maker::paragraph(name, 29)
            .quick()
            .next("Normal")
            .props(|props| {
                props.before = Some(200);
                props.indent_start = Some(864);
                props.indent_end = Some(864);
                props.justification = Some(Justification::Center);
            })
            .run(|props| {
                italic(props);
                props.color = Some(gray(0xBF));
            }),
        "Intense Quote" => Maker::paragraph(name, 30)
            .quick()
            .next("Normal")
            .props(|props| {
                props.before = Some(360);
                props.after = Some(360);
                props.indent_start = Some(864);
                props.indent_end = Some(864);
                props.justification = Some(Justification::Center);
                let mut line =
                    Border::single(4, theme_color(ThemeColor::Accent1, THEME_COLORS[4].1));
                line.space = 10;
                props.borders = Some(Arc::new(ParagraphBorders {
                    top: Some(line.clone()),
                    bottom: Some(line),
                    ..ParagraphBorders::default()
                }));
            })
            .run(|props| {
                italic(props);
                props.color = Some(theme_color(ThemeColor::Accent1, THEME_COLORS[4].1));
            }),
        "Subtle Reference" => Maker::character(name, 31).quick().run(|props| {
            props.small_caps = Some(true);
            props.color = Some(gray(0xA5));
        }),
        "Intense Reference" => Maker::character(name, 32).quick().run(|props| {
            bold(props);
            props.small_caps = Some(true);
            props.color = Some(theme_color(ThemeColor::Accent1, THEME_COLORS[4].1));
            props.spacing = Some(5);
        }),
        "Book Title" => Maker::character(name, 33).quick().run(|props| {
            bold(props);
            italic(props);
            props.spacing = Some(5);
        }),
        "List Paragraph" => Maker::paragraph(name, 34).quick().props(|props| {
            props.indent_start = Some(720);
            props.contextual_spacing = Some(true);
        }),
        "caption" => Maker::paragraph(name, 35)
            .quick()
            .rare()
            .next("Normal")
            .props(|props| {
                props.after = Some(200);
                single(props);
            })
            .run(|props| {
                italic(props);
                props.color = Some(theme_color(ThemeColor::Text2, THEME_COLORS[2].1));
                props.set_size(18);
            }),
        _ if name.starts_with("toc ") => {
            let level: i32 = name[4..].parse().ok()?;
            Maker::paragraph(name, 39)
                .rare()
                .next("Normal")
                .props(|props| {
                    props.after = Some(100);
                    if level > 1 {
                        props.indent_start = Some(220 * (level - 1));
                    }
                })
        }
        "TOC Heading" => Maker::paragraph(name, 39)
            .quick()
            .rare()
            .on("heading 1")
            .next("Normal")
            .props(|props| props.outline_level = Some(9)),
        "table of figures" => Maker::paragraph(name, 99)
            .rare()
            .next("Normal")
            .props(|props| props.after = Some(0)),
        "header" | "footer" => Maker::paragraph(name, 99).rare().props(|props| {
            let tab = |position, kind| Tab {
                position,
                kind,
                leader: TabLeader::None,
            };
            props.tabs = Some(vec![tab(4680, TabKind::Center), tab(9360, TabKind::End)]);
            props.after = Some(0);
            single(props);
        }),
        "page number" | "line number" => Maker::character(name, 99).rare(),
        "footnote text" | "endnote text" => Maker::paragraph(name, 99)
            .rare()
            .props(|props| {
                props.after = Some(0);
                single(props);
            })
            .run(|props| props.set_size(20)),
        "footnote reference" | "endnote reference" => {
            Maker::character(name, 99).rare().run(superscript)
        }
        "annotation text" => Maker::paragraph(name, 99)
            .rare()
            .props(single)
            .run(|props| props.set_size(20)),
        "annotation reference" => Maker::character(name, 99)
            .rare()
            .run(|props| props.set_size(16)),
        "annotation subject" => Maker::paragraph(name, 99)
            .rare()
            .on("annotation text")
            .next("annotation text")
            .run(bold),
        "Balloon Text" => Maker::paragraph(name, 99)
            .rare()
            .props(|props| {
                props.after = Some(0);
                single(props);
            })
            .run(|props| {
                props.set_font("Segoe UI");
                props.font_east_asia = None;
                props.set_size(18);
            }),
        "Hyperlink" | "FollowedHyperlink" => {
            let (color, rgb) = if name == "Hyperlink" {
                (ThemeColor::Hyperlink, [0x05, 0x63, 0xC1])
            } else {
                (ThemeColor::FollowedHyperlink, [0x95, 0x4F, 0x72])
            };
            Maker::character(name, 99).rare().run(|props| {
                props.color = Some(theme_color(color, rgb));
                props.underline = Some(Underline {
                    kind: UnderlineKind::Single,
                    color: None,
                });
            })
        }
        "Placeholder Text" => Maker::character(name, 99)
            .rare()
            .run(|props| props.color = Some(Color::Rgb([0x66, 0x66, 0x66]))),
        "Body Text" => Maker::paragraph(name, 99)
            .rare()
            .props(|props| props.after = Some(120)),
        "Body Text Indent" => Maker::paragraph(name, 99).rare().props(|props| {
            props.after = Some(120);
            props.indent_start = Some(360);
        }),
        "List Bullet" | "List Number" => Maker::paragraph(name, 99)
            .rare()
            .props(|props| props.contextual_spacing = Some(true)),
        _ if name.starts_with("index ") && name != "index heading" => {
            let level: i32 = name[6..].parse().ok()?;
            Maker::paragraph(name, 99)
                .rare()
                .next("Normal")
                .props(|props| {
                    props.after = Some(0);
                    single(props);
                    props.indent_start = Some(220 * level);
                    props.first_line = Some(-220);
                })
        }
        "index heading" => Maker::paragraph(name, 99)
            .rare()
            .next("index 1")
            .run(|props| {
                heading_font(props);
                bold(props);
            }),
        "Bibliography" => Maker::paragraph(name, 37).rare().next("Normal"),
        "table of authorities" => Maker::paragraph(name, 99)
            .rare()
            .next("Normal")
            .props(|props| {
                props.after = Some(0);
                props.indent_start = Some(220);
                props.first_line = Some(-220);
            }),
        "toa heading" => Maker::paragraph(name, 99)
            .rare()
            .next("Normal")
            .props(|props| props.before = Some(120))
            .run(|props| {
                heading_font(props);
                bold(props);
                props.set_size(24);
            }),
        "envelope address" => Maker::paragraph(name, 99)
            .rare()
            .props(|props| {
                props.after = Some(0);
                single(props);
            })
            .run(|props| {
                heading_font(props);
                props.set_size(24);
            }),
        "envelope return" => Maker::paragraph(name, 99)
            .rare()
            .props(|props| {
                props.after = Some(0);
                single(props);
            })
            .run(|props| {
                heading_font(props);
                props.set_size(20);
            }),
        "Signature" | "Closing" => Maker::paragraph(name, 99).rare().props(|props| {
            props.after = Some(0);
            single(props);
            props.indent_start = Some(4252);
        }),
        "Date" | "Salutation" => Maker::paragraph(name, 99).rare().next("Normal"),
        "Plain Text" | "HTML Preformatted" => Maker::paragraph(name, 99)
            .rare()
            .props(|props| {
                props.after = Some(0);
                single(props);
            })
            .run(|props| {
                props.set_font(if name == "Plain Text" {
                    "Consolas"
                } else {
                    "Courier New"
                });
                props.font_east_asia = None;
                props.set_size(if name == "Plain Text" { 21 } else { 20 });
            }),
        _ => return None,
    };
    Some(maker.0)
}

/// Where the parts of a table style have lines and grounds.
fn table_style(name: &str) -> Option<Style> {
    let lower = name.to_ascii_lowercase();
    if lower == "normal table" || lower == "table normal" {
        let mut style = Style::new(StyleKind::Table, "TableNormal", "Normal Table");
        style.default = true;
        style.priority = Some(99);
        style.semi_hidden = true;
        style.unhide_when_used = true;
        style.props.table = Arc::new(TableProps {
            indent: Some(Measure::Twips(0)),
            cell_margins: Some(CellMargins {
                top: Some(0),
                left: Some(108),
                bottom: Some(0),
                right: Some(108),
            }),
            ..TableProps::default()
        });
        return Some(style);
    }
    let names = ["table grid", "table grid light"];
    let black = |size| Border::single(size, Color::Auto);
    let base = |id: &str, name: &str, priority: i32| {
        let mut style = Style::new(StyleKind::Table, id, name);
        style.based_on = Some("TableNormal".into());
        style.priority = Some(priority);
        style.props.paragraph = Arc::new(ParagraphProps {
            after: Some(0),
            line: Some(240),
            line_rule: Some(LineRule::Auto),
            ..ParagraphProps::default()
        });
        style
    };
    let bordered = |style: &mut Style, borders: TableBorders| {
        style.props.table = Arc::new(TableProps {
            row_band_size: Some(1),
            column_band_size: Some(1),
            borders: Some(Arc::new(borders)),
            ..TableProps::default()
        });
    };
    if names.contains(&lower.as_str()) {
        let light = lower == names[1];
        let mut style = if light {
            base("TableGridLight", "Grid Table Light", 40)
        } else {
            base("TableGrid", "Table Grid", 39)
        };
        let line = if light {
            Border::single(4, mixed(ThemeColor::Background1, None, Some(0xBF)))
        } else {
            black(4)
        };
        style.props.table = Arc::new(TableProps {
            borders: Some(Arc::new(TableBorders::all(line))),
            ..TableProps::default()
        });
        return Some(style);
    }
    let bold = || {
        Arc::new(RunProps {
            bold: Some(true),
            bold_complex: Some(true),
            ..RunProps::default()
        })
    };
    let part = |run: Arc<RunProps>, fill: Option<Color>, borders: Option<TableBorders>| StylePart {
        run,
        cell: Arc::new(CellProps {
            shading: fill.map(Shading::fill),
            borders: borders.map(Arc::new),
            ..CellProps::default()
        }),
        ..StylePart::default()
    };
    let plain = || Arc::new(RunProps::default());
    let band = mixed(ThemeColor::Background1, None, Some(0xF2));
    if let Some(number) = lower.strip_prefix("plain table ") {
        let number: usize = number
            .parse()
            .ok()
            .filter(|number| (1..=5).contains(number))?;
        let mut style = base(
            &format!("PlainTable{number}"),
            &format!("Plain Table {number}"),
            40 + number as i32,
        );
        let line = Border::single(4, mixed(ThemeColor::Text1, Some(0x80), None));
        let gray = Border::single(4, mixed(ThemeColor::Background1, None, Some(0xBF)));
        let only = |top: bool, bottom: bool, line: &Border| TableBorders {
            top: top.then(|| line.clone()),
            bottom: bottom.then(|| line.clone()),
            ..TableBorders::default()
        };
        let borders = match number {
            1 => TableBorders::all(gray),
            2 => only(true, true, &line),
            _ => TableBorders::default(),
        };
        bordered(&mut style, borders);
        let head_line = match number {
            1 => None,
            2 | 3 | 5 => Some(only(false, true, &line)),
            _ => None,
        };
        let total_line = match number {
            1 => Some(TableBorders {
                top: Some(Border {
                    kind: BorderKind::Double,
                    ..line.clone()
                }),
                ..TableBorders::default()
            }),
            2 | 5 => Some(only(true, false, &line)),
            _ => None,
        };
        let banded = match number {
            2 => part(plain(), None, Some(only(true, true, &line))),
            _ => part(plain(), Some(band), None),
        };
        style.parts = vec![
            (TablePart::FirstRow, part(bold(), None, head_line)),
            (TablePart::LastRow, part(bold(), None, total_line)),
            (TablePart::FirstColumn, part(bold(), None, None)),
            (TablePart::LastColumn, part(bold(), None, None)),
        ];
        if number != 2 {
            style
                .parts
                .push((TablePart::Band1Vertical, part(plain(), Some(band), None)));
        }
        style.parts.push((TablePart::Band1Horizontal, banded));
        return Some(style);
    }
    let (grid, rest) = match lower.strip_prefix("grid table ") {
        Some(rest) => (true, rest),
        None => (false, lower.strip_prefix("list table ")?),
    };
    let number: usize = rest
        .get(..1)?
        .parse()
        .ok()
        .filter(|number| (1..=7).contains(number))?;
    let accent: usize = match rest.split_once("accent ") {
        Some((_, accent)) => accent.trim().parse().ok().filter(|accent| *accent <= 6)?,
        None => 0,
    };
    let color = match accent {
        0 => ThemeColor::Text1,
        1 => ThemeColor::Accent1,
        2 => ThemeColor::Accent2,
        3 => ThemeColor::Accent3,
        4 => ThemeColor::Accent4,
        5 => ThemeColor::Accent5,
        _ => ThemeColor::Accent6,
    };
    let family = if grid { "Grid Table" } else { "List Table" };
    let look = TABLE_LOOKS[number - 1];
    let mut name = format!("{family} {number}");
    if !look.is_empty() {
        name.push(' ');
        name.push_str(look);
    }
    if accent > 0 {
        name.push_str(&format!(" Accent {accent}"));
    }
    let id = name.replace(" Accent ", "-Accent").replace(' ', "");
    let mut style = base(&id, &name, 45 + number as i32);
    let strong = mixed(color, None, None);
    let middle = mixed(color, Some(0x99), None);
    let soft = mixed(color, Some(0x66), None);
    let pale = mixed(color, Some(0x33), None);
    let line = |color: Color, size: u16| Border::single(size, color);
    let white = theme_color(ThemeColor::Background1, [255, 255, 255]);
    let light_text = Arc::new(RunProps {
        bold: Some(true),
        bold_complex: Some(true),
        color: Some(white),
        ..RunProps::default()
    });
    let under = |border: Border| TableBorders {
        bottom: Some(border),
        ..TableBorders::default()
    };
    let over = |border: Border| TableBorders {
        top: Some(border),
        ..TableBorders::default()
    };
    let double = |color: Color| Border {
        kind: BorderKind::Double,
        ..Border::single(4, color)
    };
    let edges = |border: Border, sides: bool| TableBorders {
        top: Some(border.clone()),
        bottom: Some(border.clone()),
        left: sides.then(|| border.clone()),
        right: sides.then(|| border.clone()),
        inside_h: Some(border),
        ..TableBorders::default()
    };
    let (borders, head, total, banding) = match (grid, number) {
        (true, 1) => (
            TableBorders::all(line(soft, 4)),
            part(bold(), None, Some(under(line(middle, 12)))),
            part(bold(), None, Some(over(double(middle)))),
            None,
        ),
        (true, 2) => (
            TableBorders {
                top: Some(line(middle, 2)),
                bottom: Some(line(middle, 2)),
                inside_h: Some(line(middle, 2)),
                inside_v: Some(line(middle, 2)),
                ..TableBorders::default()
            },
            part(bold(), None, Some(under(line(middle, 12)))),
            part(bold(), None, Some(over(double(middle)))),
            Some(pale),
        ),
        (true, 3) => (
            TableBorders::all(line(middle, 4)),
            part(bold(), None, Some(under(line(middle, 4)))),
            part(bold(), None, Some(over(line(middle, 4)))),
            Some(pale),
        ),
        (true, 4) => (
            TableBorders::all(line(middle, 4)),
            part(light_text.clone(), Some(strong), None),
            part(bold(), None, Some(over(double(strong)))),
            Some(pale),
        ),
        (true, 5) => (
            TableBorders::all(line(white, 4)),
            part(light_text.clone(), Some(strong), None),
            part(light_text.clone(), Some(strong), None),
            Some(soft),
        ),
        (true, _) => (
            TableBorders::all(line(middle, 4)),
            part(bold(), None, Some(under(line(middle, 12)))),
            part(bold(), None, Some(over(double(middle)))),
            Some(pale),
        ),
        (false, 1) => (
            TableBorders::default(),
            part(bold(), None, Some(under(line(middle, 4)))),
            part(bold(), None, Some(over(line(middle, 4)))),
            Some(pale),
        ),
        (false, 2) => (
            edges(line(middle, 4), false),
            part(bold(), None, None),
            part(bold(), None, None),
            Some(pale),
        ),
        (false, 3) => (
            TableBorders {
                inside_h: None,
                ..edges(line(strong, 4), true)
            },
            part(light_text.clone(), Some(strong), None),
            part(bold(), None, Some(over(double(strong)))),
            None,
        ),
        (false, 4) => (
            edges(line(middle, 4), true),
            part(light_text.clone(), Some(strong), None),
            part(bold(), None, Some(over(double(middle)))),
            Some(pale),
        ),
        (false, 5) => (
            TableBorders {
                inside_h: None,
                ..edges(line(strong, 24), true)
            },
            part(light_text.clone(), None, Some(under(line(white, 18)))),
            part(light_text.clone(), None, Some(over(line(white, 4)))),
            None,
        ),
        (false, 6) => (
            TableBorders {
                inside_h: None,
                ..edges(line(strong, 4), false)
            },
            part(bold(), None, Some(under(line(strong, 4)))),
            part(bold(), None, Some(over(double(strong)))),
            Some(pale),
        ),
        (false, _) => (
            TableBorders::default(),
            part(bold(), None, Some(under(line(strong, 4)))),
            part(bold(), None, Some(over(line(strong, 4)))),
            Some(pale),
        ),
    };
    bordered(&mut style, borders);
    if (grid, number) == (true, 5) {
        style.props.cell = Arc::new(CellProps {
            shading: Some(Shading::fill(pale)),
            ..CellProps::default()
        });
    }
    if (grid, number) == (false, 5) {
        style.props.cell = Arc::new(CellProps {
            shading: Some(Shading::fill(strong)),
            ..CellProps::default()
        });
        style.props.run = Arc::new(RunProps {
            color: Some(white),
            ..RunProps::default()
        });
    }
    if number >= 6 {
        let text = if accent == 0 {
            mixed(color, None, None)
        } else {
            mixed(color, None, Some(0xBF))
        };
        style.props.run = Arc::new(RunProps {
            color: Some(text),
            ..RunProps::default()
        });
    }
    let side = if (grid, number) == (true, 5) {
        part(light_text, Some(strong), None)
    } else {
        part(bold(), None, None)
    };
    style.parts = vec![
        (TablePart::FirstRow, head),
        (TablePart::LastRow, total),
        (TablePart::FirstColumn, side.clone()),
        (TablePart::LastColumn, side),
    ];
    if let Some(fill) = banding {
        style
            .parts
            .push((TablePart::Band1Vertical, part(plain(), Some(fill), None)));
        style
            .parts
            .push((TablePart::Band1Horizontal, part(plain(), Some(fill), None)));
    }
    Some(style)
}

impl Styles {
    /// The styles a new document starts with.
    pub fn usual() -> Self {
        let mut styles = Self::default();
        styles.run_defaults = Arc::new(RunProps {
            font_ascii: Some(FontRef::Theme(ThemeFont::MinorHAnsi)),
            font_high_ansi: Some(FontRef::Theme(ThemeFont::MinorHAnsi)),
            font_east_asia: Some(FontRef::Theme(ThemeFont::MinorEastAsia)),
            font_complex: Some(FontRef::Theme(ThemeFont::MinorBidi)),
            size: Some(22),
            size_complex: Some(22),
            language: Some("en-US".into()),
            language_east_asia: Some("en-US".into()),
            language_complex: Some("ar-SA".into()),
            ..RunProps::default()
        });
        styles.paragraph_defaults = Arc::new(ParagraphProps {
            after: Some(160),
            line: Some(259),
            line_rule: Some(LineRule::Auto),
            ..ParagraphProps::default()
        });
        let names = [
            "Normal",
            "Default Paragraph Font",
            "Normal Table",
            "heading 1",
            "heading 2",
            "heading 3",
            "Title",
            "Subtitle",
            "Strong",
            "Emphasis",
            "Quote",
            "Intense Quote",
            "List Paragraph",
            "No Spacing",
        ];
        for style in names.into_iter().filter_map(builtin_style) {
            styles.set(style);
        }
        let mut none = Style::new(StyleKind::Numbering, "NoList", "No List");
        none.default = true;
        none.priority = Some(99);
        none.semi_hidden = true;
        none.unhide_when_used = true;
        styles.set(none);
        styles
    }

    /// The identifier of a style by its name. One of the program that the document does not have
    /// is added, with those it is based on and that follow it.
    pub fn need(&mut self, name: &str) -> Option<Str> {
        if let Some(style) = self.by_name(name) {
            return Some(style.id.clone());
        }
        let mut style = builtin_style(name)?;
        let own = style.id.clone();
        if self.get(&own).is_some() {
            style.id = self.free_id(&own);
        }
        let id = style.id.clone();
        // The names of the others come from their definitions.
        let linked = |styles: &mut Self, other: &Option<Str>| -> Option<Str> {
            let other = other.as_ref()?;
            if *other == own {
                return Some(id.clone());
            }
            if styles.get(other).is_some() {
                return Some(other.clone());
            }
            let name = STYLE_NAMES
                .iter()
                .copied()
                .chain(["Default Paragraph Font", "Normal Table"])
                .find(|name| builtin_style(name).is_some_and(|style| style.id == *other))?;
            styles.need(name)
        };
        // It is there before the others are asked for, as they can lead back to it.
        let (base, next) = (style.based_on.clone(), style.next.clone());
        self.set(style.clone());
        style.based_on = linked(self, &base);
        style.next = linked(self, &next);
        self.set(style);
        Some(id)
    }
}

/// The colours and fonts of a new document.
pub(crate) fn usual_theme() -> Theme {
    let a = Ns::A;
    let rgb = |name: &str, value: &str| {
        Element::new(a, name).with_children([Element::new(a, "srgbClr").with_attr("val", value)])
    };
    let system = |name: &str, value: &str, last: &str| {
        Element::new(a, name).with_children([Element::new(a, "sysClr")
            .with_attr("val", value)
            .with_attr("lastClr", last)])
    };
    let fonts = |name: &str, latin: &str| {
        Element::new(a, name).with_children([
            Element::new(a, "latin").with_attr("typeface", latin),
            Element::new(a, "ea").with_attr("typeface", ""),
            Element::new(a, "cs").with_attr("typeface", ""),
        ])
    };
    let holder = || {
        Element::new(a, "solidFill")
            .with_children([Element::new(a, "schemeClr").with_attr("val", "phClr")])
    };
    let line = |width: &str| {
        Element::new(a, "ln")
            .with_attr("w", width)
            .with_attr("cap", "flat")
            .with_attr("cmpd", "sng")
            .with_attr("algn", "ctr")
            .with_children([
                holder(),
                Element::new(a, "prstDash").with_attr("val", "solid"),
                Element::new(a, "miter").with_attr("lim", "800000"),
            ])
    };
    let effect = || Element::new(a, "effectStyle").with_children([Element::new(a, "effectLst")]);
    let three = |name: &str, children: [Element; 3]| Element::new(a, name).with_children(children);
    let element = Element::new(a, "theme")
        .with_attr("name", "Office Theme")
        .with_children([
            Element::new(a, "themeElements").with_children([
                Element::new(a, "clrScheme")
                    .with_attr("name", "Office")
                    .with_children([
                        system("dk1", "windowText", "000000"),
                        system("lt1", "window", "FFFFFF"),
                        rgb("dk2", "44546A"),
                        rgb("lt2", "E7E6E6"),
                        rgb("accent1", "4472C4"),
                        rgb("accent2", "ED7D31"),
                        rgb("accent3", "A5A5A5"),
                        rgb("accent4", "FFC000"),
                        rgb("accent5", "5B9BD5"),
                        rgb("accent6", "70AD47"),
                        rgb("hlink", "0563C1"),
                        rgb("folHlink", "954F72"),
                    ]),
                Element::new(a, "fontScheme")
                    .with_attr("name", "Office")
                    .with_children([
                        fonts("majorFont", "Calibri Light"),
                        fonts("minorFont", "Calibri"),
                    ]),
                Element::new(a, "fmtScheme")
                    .with_attr("name", "Office")
                    .with_children([
                        three("fillStyleLst", [holder(), holder(), holder()]),
                        three("lnStyleLst", [line("6350"), line("12700"), line("19050")]),
                        three("effectStyleLst", [effect(), effect(), effect()]),
                        three("bgFillStyleLst", [holder(), holder(), holder()]),
                    ]),
            ]),
            Element::new(a, "objectDefaults"),
            Element::new(a, "extraClrSchemeLst"),
        ]);
    Theme::read(element)
}

impl Document {
    /// An empty document with the usual styles and theme.
    pub fn blank() -> Self {
        Self {
            styles: Arc::new(Styles::usual()),
            theme: Arc::new(usual_theme()),
            settings: Arc::new(Settings::default()),
            ..Self::default()
        }
    }

    /// A new document with the styles, the lists and the theme of this one.
    pub fn empty_like(&self) -> Self {
        let mut settings = self.settings.clone();
        if settings.track_revisions()
            || settings
                .element
                .child(Ns::W, "documentProtection")
                .is_some()
        {
            let settings = Arc::make_mut(&mut settings);
            settings.set_flag("trackRevisions", false);
            settings.set("documentProtection", None);
        }
        Self {
            styles: self.styles.clone(),
            numbering: self.numbering.clone(),
            theme: self.theme.clone(),
            resources: self.resources.clone(),
            package: self.package.clone(),
            data: self.data.clone(),
            settings,
            ..Self::default()
        }
    }
}
