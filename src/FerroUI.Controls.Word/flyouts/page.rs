//! Galleries for pages: margins, columns, headers, cover pages, watermarks, and what the whole
//! document looks like.

use super::gallery::{palette, Choice, Gallery, Row};
use super::sample::{select_all, select_paragraph, sketch, text_lines, Frame, Samples};
use super::text::{part, PALE};
use crate::canvas::{brush, pen};
use crate::colors::Colors;
use crate::commands::WordCommand as C;
use crate::session::WordSession;
use crate::word_editor::WordEditor;
use ferroui_base::media::DrawingContext;
use ferroui_base::{Rect, Ref};
use ferroui_controls::{Control, StackPanel};
use ferroui_controls_office::{DrawTile, TileLabels};
use ferroui_drawingml::color::{ColorScheme, DrawingColor, SchemeColor, SchemeSlot, TransformKind};
use ferroui_drawingml::designs::{DesignColors, DesignFonts, DesignTheme};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_openxml::Element;
use ferroui_word_model::edit::{
    ContentsOptions, Editor, Fragment, NoSource, ParagraphSpacing, PropertyPrompt, SectionScope,
    Selection, ShapeLook, StyleSet, Watermark,
};
use ferroui_word_model::{
    Anchor, AnchorAlign, Border, CitedSource, Color, Columns, Contributors, Document,
    DocumentProperty, FontRef, HorizontalBase, Justification, LineRule, PageMargins,
    ParagraphBorders, ParagraphProps, Place, RunProps, Shading, SourceKind, Sources, StoryId,
    TextWrap, ThemeColor, VerticalBase, WrapSide,
};
use std::rc::Rc;
use std::sync::Arc;

const INCH: i64 = 914_400;
const BLUE: u32 = 0xFF3A_78C2;

// ----- Pages -----

/// The margins of the gallery in twips: top, bottom, left and right.
const MARGINS: [(&str, [i32; 4], bool); 6] = [
    ("Normal", [1440, 1440, 1440, 1440], false),
    ("Narrow", [720, 720, 720, 720], false),
    ("Moderate", [1440, 1440, 1080, 1080], false),
    ("Wide", [1440, 1440, 2880, 2880], false),
    ("Mirrored", [1440, 1440, 1800, 1440], true),
    ("Small", [567, 567, 567, 567], false),
];

fn length(twips: i32, metric: bool) -> String {
    let inches = f64::from(twips) / 1440.0;
    let text = if metric {
        format!("{:.2}", inches * 2.54)
    } else {
        format!("{inches:.2}")
    };
    let text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
    text + if metric { " cm" } else { "\u{2033}" }
}

pub(super) fn margin_gallery(session: &Rc<WordSession>) -> Gallery {
    let now = session.read(Editor::section_format);
    let selected = now.margins.and_then(|now| {
        MARGINS.iter().position(|(_, sides, _)| {
            [now.top, now.bottom, now.left, now.right] == *sides && now.gutter == 0
        })
    });
    let metric = now
        .page_size
        .is_some_and(|size| (size.width.min(size.height) - 12_240).abs() > 20);
    let choices = MARGINS.iter().map(|(name, sides, mirrored)| {
        let (sides, mirrored) = (*sides, *mirrored);
        let [top, bottom, left, right] = sides;
        let share = |twips: i32, whole: f64| f64::from(twips) / whole;
        let area = part(
            share(left, 12_240.0),
            share(top, 15_840.0),
            1.0 - share(left + right, 12_240.0),
            1.0 - share(top + bottom, 15_840.0),
        );
        let text = format!(
            "{name}\nTop: {}   Bottom: {}\nLeft: {}   Right: {}",
            length(top, metric),
            length(bottom, metric),
            length(left, metric),
            length(right, metric),
        );
        Choice::new(
            text,
            sketch(0.773, text_lines(area, 10, PALE)),
            move |editor| {
                editor.change_page(SectionScope::Selected, &mut |section| {
                    let old = section.page_margins();
                    section.margins = Some(PageMargins {
                        top,
                        right,
                        bottom,
                        left,
                        gutter: 0,
                        ..old
                    });
                });
                if editor.document().settings.mirror_margins() != mirrored {
                    editor.change_settings(|settings| settings.set_flag("mirrorMargins", mirrored));
                }
            },
        )
    });
    Gallery::new((44.0, 56.0), 1)
        .labels(TileLabels::Beside(210.0))
        .part("", choices.collect())
        .selected(selected)
        .rows(&[C::PageSetupDialog])
}

/// Columns of the gallery: their shares of the width between the margins.
const COLUMNS: [(&str, &[f64]); 5] = [
    ("One", &[1.0]),
    ("Two", &[1.0, 1.0]),
    ("Three", &[1.0, 1.0, 1.0]),
    ("Left", &[1.0, 2.0]),
    ("Right", &[2.0, 1.0]),
];

pub(super) fn column_gallery(session: &Rc<WordSession>) -> Gallery {
    let now = session.read(Editor::section_format).columns;
    let selected = now.map_or(Some(0), |now| match (now.count, now.widths.as_slice()) {
        (count @ 1..=3, []) => Some(usize::from(count) - 1),
        (_, [(one, _), (two, _)]) if one < two => Some(3),
        (_, [(one, _), (two, _)]) if one > two => Some(4),
        _ => None,
    });
    let choices = COLUMNS.iter().map(|(name, shares)| {
        let (shares, room) = (*shares, 0.07);
        let total: f64 = shares.iter().sum();
        let width = 0.76 - room * (shares.len() - 1) as f64;
        let (mut x, mut lines) = (0.12, Vec::new());
        for share in shares {
            let own = width * share / total;
            lines.extend(text_lines(part(x, 0.12, own, 0.78), 9, PALE));
            x += own + room;
        }
        Choice::new(*name, sketch(0.773, lines), move |editor| {
            editor.change_page(SectionScope::Selected, &mut |section| {
                let (size, margins) = (section.size(), section.page_margins());
                let whole = size.width - margins.left - margins.right - margins.gutter;
                let space = 720;
                let even = shares.iter().all(|share| *share == shares[0]);
                let widths = if even {
                    Vec::new()
                } else {
                    let text = f64::from(whole - space * (shares.len() as i32 - 1));
                    let last = shares.len() - 1;
                    let width = |(index, share): (usize, &f64)| {
                        let behind = if index == last { 0 } else { space };
                        ((text * share / total).round() as i32, behind)
                    };
                    shares.iter().enumerate().map(width).collect()
                };
                let separator = section.columns.as_ref().is_some_and(|old| old.separator);
                section.columns = Some(Columns {
                    count: shares.len() as u16,
                    space,
                    separator,
                    widths,
                });
            });
        })
    });
    Gallery::new((40.0, 48.0), 1)
        .labels(TileLabels::Beside(90.0))
        .part("", choices.collect())
        .selected(selected)
        .rows(&[C::ColumnsDialog])
}

pub(super) fn color_palette(
    editor: &WordEditor,
    session: &Rc<WordSession>,
    done: &Rc<dyn Fn()>,
) -> Ref<Control> {
    let colors = Rc::new(Colors::of(session));
    let palette = palette(
        editor,
        (false, Some("No Color")),
        None,
        done,
        move |editor, color| {
            editor.set_background(colors.resolve(color));
        },
        |_, _| {},
    );
    let stack = StackPanel::new();
    stack.children().add(palette);
    let rows = vec![Row::Command(C::PageColorDialog)];
    super::gallery::add_rows(&stack, rows, editor, done);
    stack.upcast()
}

/// A letter page with text, drawn small.
const PAPER: (f64, f64) = (408.0, 528.0);

fn paper() -> Frame {
    Frame::paper(PAPER.0, PAPER.1).margins(48.0, 48.0)
}

const WATERMARKS: [(&str, &str); 3] = [
    (
        "Confidential",
        "CONFIDENTIAL,DO NOT COPY,TOP SECRET,PERSONAL",
    ),
    ("Status", "DRAFT,SAMPLE,COPY,ORIGINAL"),
    ("Urgent", "ASAP,URGENT"),
];

pub(super) fn watermark_gallery(session: &Rc<WordSession>) -> Gallery {
    let samples = Samples::new(session);
    let mut gallery = Gallery::new((96.0, 122.0), 4);
    for (title, words) in WATERMARKS {
        let mut choices = Vec::new();
        for text in words.split(',') {
            for diagonal in [true, false] {
                let mark = Watermark {
                    text: text.to_owned(),
                    diagonal,
                    ..Watermark::default()
                };
                let name = if diagonal {
                    format!("{text}, diagonal")
                } else {
                    format!("{text}, horizontal")
                };
                let own = mark.clone();
                let draw = samples.tile(paper(), move |editor| {
                    editor.set_watermark(Some(&own));
                });
                choices.push(Choice::new(name, draw, move |editor| {
                    editor.set_watermark(Some(&mark));
                }));
            }
        }
        gallery = gallery.part(title, choices);
    }
    gallery
        .rows(&[C::WatermarkDialog])
        .row("Remove Watermark", "Delete", |editor| {
            if let Some(session) = editor.session() {
                session.edit(|editor| editor.set_watermark(None));
            }
        })
}

// ----- The look of the document -----

/// A document with a title, headings and text.
fn write_sample(editor: &mut Editor) {
    const TEXT: &str =
        "On the insert tab, the galleries include items that are designed to go with \
                        the look of your document as a whole.";
    let lines = [
        ("Title", "Title"),
        ("heading 1", "Heading 1"),
        ("", TEXT),
        ("heading 2", "Heading 2"),
        ("", TEXT),
    ];
    let text: Vec<&str> = lines.iter().map(|(_, text)| *text).collect();
    editor.insert_text(&text.join("\n"));
    for (index, (style, _)) in lines.iter().enumerate() {
        if !style.is_empty() {
            select_paragraph(editor, index);
            editor.set_style_by_name(style);
        }
    }
}

pub(super) fn style_set_gallery(session: &Rc<WordSession>) -> Gallery {
    let samples = Samples::new(session);
    let choices = StyleSet::all().iter().map(|set| {
        let draw = samples.tile(
            Frame::paper(330.0, 228.0).margins(20.0, 10.0),
            move |editor| {
                write_sample(editor);
                editor.set_style_set(set);
            },
        );
        Choice::new(set.name, draw, move |editor| {
            editor.set_style_set(set);
        })
    });
    Gallery::new((106.0, 74.0), 4)
        .labels(TileLabels::Below(18.0))
        .part("", choices.collect())
}

/// The colors of a scheme for a document. Paper is light, so the colors of a dark slide change
/// their places.
fn theme_colors(scheme: &ColorScheme) -> [[u8; 3]; 12] {
    let mut colors = SchemeSlot::ALL.map(|slot| {
        let color = scheme.color(slot);
        [color.red, color.green, color.blue].map(|part| (part * 255.0).round() as u8)
    });
    let light = |color: [u8; 3]| color.iter().map(|part| u32::from(*part)).sum::<u32>();
    if light(colors[0]) > light(colors[1]) {
        colors.swap(0, 1);
        colors.swap(2, 3);
    }
    colors
}

pub(super) fn theme_gallery(session: &Rc<WordSession>) -> Gallery {
    let samples = Samples::new(session);
    let now = session.read(|editor| editor.theme_names().0.map(str::to_owned));
    let all = DesignTheme::all();
    let selected = all
        .iter()
        .position(|theme| now.as_deref() == Some(theme.name));
    let choices = all.iter().map(|theme| {
        let colors = theme_colors(&theme.color_scheme());
        let set = move |editor: &mut Editor| {
            editor.set_theme(theme.name, &colors, theme.major, theme.minor);
        };
        let draw = samples.tile(
            Frame::paper(330.0, 228.0).margins(20.0, 10.0),
            move |editor| {
                write_sample(editor);
                set(editor);
            },
        );
        Choice::new(theme.name, draw, set)
    });
    Gallery::new((106.0, 74.0), 4)
        .labels(TileLabels::Below(18.0))
        .part("", choices.collect())
        .selected(selected)
}

pub(super) fn theme_color_gallery(session: &Rc<WordSession>) -> Gallery {
    let now = session.read(|editor| editor.document().theme.colors);
    let all = DesignColors::all().iter();
    let all: Vec<_> = all
        .map(|colors| (colors.name, theme_colors(&colors.scheme())))
        .collect();
    let selected = all.iter().position(|(_, colors)| *colors == now);
    let choices = all.into_iter().map(|(name, colors)| {
        let draw: DrawTile = Rc::new(move |context: &mut DrawingContext, area: Rect| {
            let all = Rect::new(
                area.x + 4.0,
                area.y + 5.0,
                area.width - 8.0,
                area.height - 10.0,
            );
            // The two pairs of the text and its ground, and the accents.
            let width = all.width / 10.0;
            let fill = |context: &mut DrawingContext, place: Rect, color: [u8; 3]| {
                let [r, g, b] = color.map(u32::from);
                let color = brush(0xFF00_0000 | r << 16 | g << 8 | b);
                context.draw_rectangle(Some(&color), None, place, 0.0, 0.0, &Default::default());
            };
            for (index, color) in [1, 0, 3, 2, 4, 5, 6, 7, 8, 9].into_iter().enumerate() {
                let left = all.x + index as f64 * width;
                let place = Rect::new(left, all.y, width, all.height);
                fill(context, place, colors[color]);
            }
            let edge = pen(0x6080_8080, 1.0);
            context.draw_rectangle(None, Some(&edge), all, 0.0, 0.0, &Default::default());
        });
        Choice::new(name, draw, move |editor| {
            editor.set_theme_colors(name, &colors);
        })
    });
    Gallery::new((136.0, 26.0), 1)
        .labels(TileLabels::Beside(96.0))
        .part("", choices.collect())
        .selected(selected)
}

pub(super) fn theme_font_gallery(session: &Rc<WordSession>) -> Gallery {
    let samples = Samples::new(session);
    let now = session.read(|editor| {
        let theme = &editor.document().theme;
        [theme.major.latin.to_string(), theme.minor.latin.to_string()]
    });
    let all = DesignFonts::all();
    let selected = all
        .iter()
        .position(|fonts| [fonts.major, fonts.minor] == now.each_ref().map(String::as_str));
    let choices = all.iter().map(|fonts| {
        let draw = samples.tile(Frame::paper(50.0, 42.0).margins(6.0, 5.0), |editor| {
            editor.insert_text("Aa");
            select_all(editor);
            let whole = editor.selection().clone();
            let middle = whole.anchor.with_offset(1);
            let (first, last) = (whole.anchor.clone(), whole.focus.clone());
            let letters = [
                (first, middle.clone(), fonts.major, 44),
                (middle, last, fonts.minor, 32),
            ];
            for (start, end, font, size) in letters {
                editor.select(Selection::new(start, end));
                editor.format_text(&RunProps {
                    font_ascii: Some(FontRef::Name(font.into())),
                    font_high_ansi: Some(FontRef::Name(font.into())),
                    size: Some(size),
                    ..RunProps::default()
                });
            }
        });
        let name = if fonts.major == fonts.minor {
            format!("{}\n{}", fonts.name, fonts.major)
        } else {
            format!("{}\n{} / {}", fonts.name, fonts.major, fonts.minor)
        };
        Choice::new(name, draw, move |editor| {
            editor.set_theme_fonts(fonts.name, fonts.major, fonts.minor);
        })
    });
    Gallery::new((50.0, 42.0), 1)
        .labels(TileLabels::Beside(190.0))
        .part("", choices.collect())
        .selected(selected)
}

// ----- Headers, footers and page numbers -----

fn accent(shade: Option<u8>) -> Color {
    Color::Theme {
        color: ThemeColor::Accent1,
        tint: None,
        shade,
        rgb: [0x44, 0x72, 0xC4],
    }
}

fn gray() -> Color {
    Color::Rgb([0x70; 3])
}

fn title_field(editor: &mut Editor) {
    editor.insert_property_prompt(&PropertyPrompt::new(DocumentProperty::Title, TITLE));
}

/// The author of the document. One without an author gets the person who edits it.
fn author_field(editor: &mut Editor) {
    let author = editor.author.clone();
    editor.insert_property_prompt(&PropertyPrompt {
        usual: Some(&author),
        ..PropertyPrompt::new(DocumentProperty::Author, AUTHOR)
    });
}

fn paragraph(editor: &mut Editor, props: &ParagraphProps) {
    editor.format_paragraphs(props);
}

fn centered() -> ParagraphProps {
    ParagraphProps {
        justification: Some(Justification::Center),
        ..ParagraphProps::default()
    }
}

/// A header or a footer of the gallery: its name, and what writes it at the caret.
type Edge = (&'static str, fn(&mut Editor, bool));

fn page_of(editor: &mut Editor, words: [&str; 2]) {
    editor.insert_text(words[0]);
    editor.insert_field("PAGE", "1");
    if !words[1].is_empty() {
        editor.insert_text(words[1]);
        editor.insert_field("NUMPAGES", "1");
    }
}

/// A line over a footer or under a header.
fn ruled(editor: &mut Editor, footer: bool, border: Border) {
    let borders = if footer {
        ParagraphBorders {
            top: Some(border),
            ..ParagraphBorders::default()
        }
    } else {
        ParagraphBorders {
            bottom: Some(border),
            ..ParagraphBorders::default()
        }
    };
    paragraph(
        editor,
        &ParagraphProps {
            borders: Some(Arc::new(borders)),
            ..ParagraphProps::default()
        },
    );
}

const EDGES: [Edge; 8] = [
    ("Blank", |editor, _| {
        editor.insert_prompt("Text", "[Type here]");
    }),
    ("Blank, Three Columns", |editor, _| {
        editor.insert_prompt("Left", "[Type here]");
        editor.insert_text("\t");
        editor.insert_prompt("Middle", "[Type here]");
        editor.insert_text("\t");
        editor.insert_prompt("Right", "[Type here]");
    }),
    ("Title and Page", |editor, _| {
        title_field(editor);
        editor.insert_text("\t\t");
        page_of(editor, ["Page ", ""]);
    }),
    ("Page X of Y", |editor, _| {
        paragraph(editor, &centered());
        page_of(editor, ["Page ", " of "]);
    }),
    ("Ruled Title", |editor, footer| {
        let mut border = Border::single(8, accent(None));
        border.space = 4;
        ruled(editor, footer, border);
        editor.format_text(&RunProps {
            color: Some(accent(Some(0xBF))),
            small_caps: Some(true),
            ..RunProps::default()
        });
        title_field(editor);
        editor.insert_text("\t\t");
        page_of(editor, ["", ""]);
    }),
    ("Centered Title", |editor, _| {
        paragraph(editor, &centered());
        editor.format_text(&RunProps {
            caps: Some(true),
            spacing: Some(40),
            color: Some(gray()),
            ..RunProps::default()
        });
        title_field(editor);
    }),
    ("Author and Date", |editor, _| {
        author_field(editor);
        editor.insert_text("\t\t");
        let now = crate::session::now();
        let shown = format!("{}/{}/{}", now.month, now.day, now.year);
        editor.insert_field("DATE \\@ \"M/d/yyyy\"", &shown);
    }),
    ("Band", |editor, _| {
        paragraph(
            editor,
            &ParagraphProps {
                shading: Some(Shading::fill(accent(None))),
                ..centered()
            },
        );
        editor.format_text(&RunProps {
            bold: Some(true),
            color: Some(Color::Theme {
                color: ThemeColor::Background1,
                tint: None,
                shade: None,
                rgb: [0xFF; 3],
            }),
            ..RunProps::default()
        });
        title_field(editor);
        editor.insert_text("  \u{2022}  ");
        page_of(editor, ["", ""]);
    }),
];

pub(super) fn edge_gallery(session: &Rc<WordSession>, footer: bool) -> Gallery {
    let samples = Samples::new(session);
    let choices = EDGES.iter().map(|(name, write)| {
        let draw = samples.tile(
            Frame::paper(664.0, 64.0).margins(20.0, 20.0),
            move |editor| {
                if let Some(style) = editor.header_style(footer) {
                    editor.set_style(&style);
                }
                write(editor, footer);
            },
        );
        Choice::new(*name, draw, move |editor| {
            editor.fill_header(footer, &mut |editor| write(editor, footer));
        })
    });
    let (edit, remove) = if footer {
        (C::EditFooter, "Remove Footer")
    } else {
        (C::EditHeader, "Remove Header")
    };
    Gallery::new((350.0, 38.0), 1)
        .labels(TileLabels::Below(18.0))
        .part("", choices.collect())
        .without_preview()
        .rows(&[edit, C::PageNumberDialog])
        .row(remove, "Delete", move |editor| {
            if let Some(session) = editor.session() {
                session.edit(|editor| {
                    for section in editor.selected_sections() {
                        editor.remove_header(section, footer);
                    }
                });
            }
        })
}

// ----- Text boxes and cover pages -----

fn scheme(slot: SchemeSlot) -> DrawingColor {
    DrawingColor::scheme(SchemeColor::Slot(slot))
}

fn look(fill: Option<DrawingColor>, line: Option<(DrawingColor, i64)>) -> ShapeLook {
    let fill = fill.map_or(Fill::None, Fill::Solid).write();
    let line = line.map_or_else(Line::none, |(color, width)| Line::solid(color, width));
    let props: Vec<Element> = vec![fill, line.write("ln")];
    ShapeLook {
        props,
        wraps: true,
        ..ShapeLook::default()
    }
}

/// How a text box of the gallery is made.
struct BoxKind {
    name: &'static str,
    /// Its place in the middle of a page, in parts of it, and whether the text runs beside it.
    place: Rect,
    color: u32,
    write: fn(&mut Editor) -> bool,
}

fn floating(
    horizontal: (HorizontalBase, AnchorAlign),
    vertical: (VerticalBase, Place),
    wrap: TextWrap,
) -> Anchor {
    Anchor {
        horizontal: (horizontal.0, Place::Align(horizontal.1)),
        vertical,
        wrap,
        ..Anchor::default()
    }
}

fn square() -> TextWrap {
    TextWrap::Square(WrapSide::Both)
}

/// Gives the text of the box with the caret some properties, and the next one that is typed.
fn with_text(editor: &mut Editor, props: &RunProps) {
    super::text::select_story(editor);
    editor.format_text(props);
}

fn colored(color: Color, size: i32) -> RunProps {
    let mut props = RunProps {
        color: Some(color),
        ..RunProps::default()
    };
    props.set_size(size);
    props
}

fn white() -> Color {
    Color::Theme {
        color: ThemeColor::Background1,
        tint: None,
        shade: None,
        rgb: [0xFF; 3],
    }
}

const QUOTE: &str = "[A quote from the document, or a summary of an interesting point.]";
const ASIDE: &str = "[Sidebars say more about what is in the text beside them.]";

const BOXES: [BoxKind; 6] = [
    BoxKind {
        name: "Simple Text Box",
        place: Rect::new(0.2, 0.36, 0.42, 0.14),
        color: 0xFF80_8890,
        write: |editor| {
            let anchor = floating(
                (HorizontalBase::Column, AnchorAlign::Left),
                (VerticalBase::Paragraph, Place::Offset(0)),
                square(),
            );
            let style = look(
                Some(DrawingColor::scheme(SchemeColor::Background1)),
                Some((DrawingColor::scheme(SchemeColor::Text1), 9_525)),
            );
            let size = (INCH * 5 / 2, INCH * 3 / 4);
            if editor
                .insert_box(("rect", "Text Box"), size, &anchor, &style)
                .is_none()
            {
                return false;
            }
            editor.insert_prompt("Text", "[Type the text of the box here.]")
        },
    },
    BoxKind {
        name: "Quote with Lines",
        place: Rect::new(0.25, 0.38, 0.5, 0.16),
        color: BLUE,
        write: |editor| {
            let anchor = floating(
                (HorizontalBase::Margin, AnchorAlign::Center),
                (VerticalBase::Paragraph, Place::Offset(0)),
                TextWrap::TopBottom,
            );
            let size = (INCH * 7 / 2, INCH);
            if editor
                .insert_box(("rect", "Quote"), size, &anchor, &look(None, None))
                .is_none()
            {
                return false;
            }
            let line = || {
                let mut line = Border::single(18, accent(None));
                line.space = 8;
                Some(line)
            };
            paragraph(
                editor,
                &ParagraphProps {
                    borders: Some(Arc::new(ParagraphBorders {
                        top: line(),
                        bottom: line(),
                        ..ParagraphBorders::default()
                    })),
                    after: Some(0),
                    ..centered()
                },
            );
            let is_done = editor.insert_prompt("Quote", QUOTE);
            with_text(
                editor,
                &RunProps {
                    italic: Some(true),
                    ..colored(accent(None), 26)
                },
            );
            is_done
        },
    },
    BoxKind {
        name: "Filled Quote",
        place: Rect::new(0.48, 0.34, 0.4, 0.2),
        color: BLUE,
        write: |editor| {
            let anchor = floating(
                (HorizontalBase::Margin, AnchorAlign::Right),
                (VerticalBase::Paragraph, Place::Offset(0)),
                square(),
            );
            let size = (INCH * 5 / 2, INCH * 5 / 4);
            let style = look(Some(scheme(SchemeSlot::Accent1)), None);
            if editor
                .insert_box(("rect", "Quote"), size, &anchor, &style)
                .is_none()
            {
                return false;
            }
            paragraph(editor, &centered());
            let is_done = editor.insert_prompt("Quote", QUOTE);
            with_text(editor, &colored(white(), 24));
            is_done
        },
    },
    BoxKind {
        name: "Sidebar on the Right",
        place: Rect::new(0.68, 0.06, 0.26, 0.88),
        color: BLUE,
        write: |editor| sidebar(editor, AnchorAlign::Right, true),
    },
    BoxKind {
        name: "Sidebar on the Left",
        place: Rect::new(0.06, 0.06, 0.26, 0.88),
        color: BLUE,
        write: |editor| sidebar(editor, AnchorAlign::Left, true),
    },
    BoxKind {
        name: "Pale Sidebar",
        place: Rect::new(0.68, 0.06, 0.26, 0.88),
        color: 0xFFC8_D8EC,
        write: |editor| sidebar(editor, AnchorAlign::Right, false),
    },
];

fn sidebar(editor: &mut Editor, side: AnchorAlign, strong: bool) -> bool {
    let anchor = Anchor {
        distance: [INCH / 8, 0, INCH / 8, 0],
        ..floating(
            (HorizontalBase::Margin, side),
            (VerticalBase::Margin, Place::Align(AnchorAlign::Top)),
            square(),
        )
    };
    let fill = if strong {
        scheme(SchemeSlot::Accent1)
    } else {
        scheme(SchemeSlot::Accent1)
            .with(TransformKind::LuminanceModulation, 20_000)
            .with(TransformKind::LuminanceOffset, 80_000)
    };
    let height = {
        let section = editor.section_format();
        let (size, margins) = (section.size(), section.page_margins());
        i64::from(size.height - margins.top.abs() - margins.bottom.abs()) * 635
    };
    let size = (INCH * 2, height.max(INCH));
    if editor
        .insert_box(("rect", "Sidebar"), size, &anchor, &look(Some(fill), None))
        .is_none()
    {
        return false;
    }
    let text = if strong { white() } else { Color::Auto };
    editor.insert_prompt("Title", "[Sidebar title]");
    with_text(
        editor,
        &RunProps {
            bold: Some(true),
            ..colored(text, 30)
        },
    );
    let end = editor.document().end_of(editor.selection().focus.story);
    editor.set_caret(end);
    editor.insert_text("\n");
    editor.format_text(&RunProps {
        bold: Some(false),
        ..colored(text, 22)
    });
    editor.insert_prompt("Text", ASIDE)
}

pub(super) fn text_box_gallery(_: &Rc<WordSession>) -> Gallery {
    let choices = BOXES.iter().map(|kind| {
        let mut parts = text_lines(part(0.12, 0.08, 0.76, 0.86), 14, PALE);
        // The text runs around the box.
        parts.retain(|(line, _)| !line.inflate(0.01).intersects(kind.place));
        parts.push((kind.place, kind.color));
        let line = kind.place;
        let inner = part(
            line.x + 0.03,
            line.y + 0.03,
            line.width - 0.06,
            line.height.min(0.24) - 0.05,
        );
        parts.extend(text_lines(inner, 3, 0xC0FF_FFFF));
        Choice::new(kind.name, sketch(0.773, parts), move |editor| {
            (kind.write)(editor);
        })
    });
    Gallery::new((78.0, 96.0), 3)
        .labels(TileLabels::Below(32.0))
        .part("", choices.collect())
        .without_preview()
        .row("Draw Text Box", "TextBox", |editor| {
            editor.canvas().set_tool(crate::WordTool::TextBox);
        })
}

/// A cover page of the gallery.
type Cover = (&'static str, fn(&mut Editor));

/// A rectangle that fills a part of the page, behind the text.
fn band(editor: &mut Editor, place: [i64; 4], color: DrawingColor) {
    let [x, y, width, height] = place;
    let anchor = Anchor {
        behind_text: true,
        horizontal: (HorizontalBase::Page, Place::Offset(x)),
        vertical: (VerticalBase::Page, Place::Offset(y)),
        wrap: TextWrap::None,
        ..Anchor::default()
    };
    let caret = editor.selection().range().start;
    let mut style = look(Some(color), None);
    style.wraps = false;
    let mut drawing =
        ferroui_word_model::Drawing::shape("rect", (width, height), "Decoration", &style);
    drawing.set_anchor(Some(&anchor));
    drawing.set_decorative(true);
    editor.insert_drawing(drawing, ferroui_word_model::edit::Action::InsertShape);
    editor.set_caret(caret);
}

/// The size of the page in EMU.
fn page_size(editor: &Editor) -> (i64, i64) {
    let size = editor.section_format().size();
    (i64::from(size.width) * 635, i64::from(size.height) * 635)
}

/// A box with the lines of a cover at a height of the page, each with its size and color.
fn words(
    editor: &mut Editor,
    (x, y, width): (i64, i64, i64),
    align: Justification,
    lines: &[(&str, &str, i32, Color)],
) {
    let caret = editor.selection().range().start;
    let anchor = Anchor {
        horizontal: (HorizontalBase::Page, Place::Offset(x)),
        vertical: (VerticalBase::Page, Place::Offset(y)),
        wrap: TextWrap::None,
        ..Anchor::default()
    };
    let style = ShapeLook {
        fits_text: true,
        ..look(None, None)
    };
    if editor
        .insert_box(("rect", "Cover Text"), (width, INCH), &anchor, &style)
        .is_none()
    {
        return;
    }
    for (index, (title, text, size, color)) in lines.iter().enumerate() {
        if index > 0 {
            editor.insert_text("\n");
        }
        paragraph(
            editor,
            &ParagraphProps {
                justification: Some(align),
                before: Some(0),
                after: Some(120),
                line: Some(240),
                line_rule: Some(LineRule::Auto),
                ..ParagraphProps::default()
            },
        );
        let mut props = colored(*color, *size);
        if *size >= 56 {
            props.font_ascii = Some(ferroui_word_model::FontRef::Theme(
                ferroui_word_model::ThemeFont::MajorHAnsi,
            ));
            props.font_high_ansi.clone_from(&props.font_ascii);
        }
        editor.format_text(&props);
        let property = match *title {
            "Title" => DocumentProperty::Title,
            "Subtitle" => DocumentProperty::Subject,
            "Company" => DocumentProperty::Company,
            "Year" => DocumentProperty::PublishDate,
            _ => {
                author_field(editor);
                continue;
            }
        };
        let now = crate::session::now();
        let now = format!("{:04}-{:02}-{:02}", now.year, now.month, now.day);
        let is_date = property == DocumentProperty::PublishDate;
        editor.insert_property_prompt(&PropertyPrompt {
            usual: is_date.then_some(&now),
            picture: is_date.then_some("yyyy"),
            ..PropertyPrompt::new(property, text)
        });
    }
    editor.set_caret(caret);
}

const TITLE: &str = "[Document title]";
const SUBTITLE: &str = "[Document subtitle]";
const AUTHOR: &str = "[Author name]";
const COMPANY: &str = "[Company name]";

const COVERS: [Cover; 8] = [
    ("Plain", |editor| {
        let (width, height) = page_size(editor);
        let text = Color::Auto;
        words(
            editor,
            (INCH, height * 2 / 5, width - INCH * 2),
            Justification::Center,
            &[
                ("Title", TITLE, 72, text),
                ("Subtitle", SUBTITLE, 32, gray()),
                ("Author", AUTHOR, 24, text),
            ],
        );
    }),
    ("Side Band", |editor| {
        let (width, height) = page_size(editor);
        band(
            editor,
            [0, 0, width / 4, height],
            scheme(SchemeSlot::Accent1),
        );
        words(
            editor,
            (width * 3 / 10, height / 3, width * 6 / 10),
            Justification::Start,
            &[
                ("Title", TITLE, 80, accent(Some(0xBF))),
                ("Subtitle", SUBTITLE, 32, gray()),
            ],
        );
        words(
            editor,
            (width * 3 / 10, height * 4 / 5, width * 6 / 10),
            Justification::Start,
            &[
                ("Author", AUTHOR, 24, Color::Auto),
                ("Company", COMPANY, 24, gray()),
            ],
        );
    }),
    ("Full Color", |editor| {
        let (width, height) = page_size(editor);
        band(editor, [0, 0, width, height], scheme(SchemeSlot::Accent1));
        band(
            editor,
            [INCH / 2, height * 3 / 5, width - INCH, INCH / 25],
            DrawingColor::scheme(SchemeColor::Background1),
        );
        words(
            editor,
            (INCH / 2, height * 2 / 5, width - INCH),
            Justification::Start,
            &[("Title", TITLE, 96, white())],
        );
        words(
            editor,
            (INCH / 2, height * 31 / 50, width - INCH),
            Justification::Start,
            &[
                ("Subtitle", SUBTITLE, 32, white()),
                ("Author", AUTHOR, 24, white()),
            ],
        );
    }),
    ("Top Block", |editor| {
        let (width, height) = page_size(editor);
        band(
            editor,
            [0, 0, width, height * 2 / 5],
            DrawingColor::scheme(SchemeColor::Text2),
        );
        words(
            editor,
            (INCH, height / 5, width - INCH * 2),
            Justification::Start,
            &[
                ("Title", TITLE, 80, white()),
                ("Subtitle", SUBTITLE, 30, white()),
            ],
        );
        words(
            editor,
            (INCH, height * 9 / 20, width - INCH * 2),
            Justification::Start,
            &[
                ("Author", AUTHOR, 26, Color::Auto),
                ("Year", "[Year]", 26, gray()),
            ],
        );
    }),
    ("Footer Block", |editor| {
        let (width, height) = page_size(editor);
        band(
            editor,
            [0, height * 7 / 10, width, height * 3 / 10],
            scheme(SchemeSlot::Accent1),
        );
        band(
            editor,
            [0, height * 7 / 10 - INCH / 6, width, INCH / 8],
            scheme(SchemeSlot::Accent2),
        );
        words(
            editor,
            (INCH, height / 4, width - INCH * 2),
            Justification::Start,
            &[
                ("Title", TITLE, 88, accent(Some(0xBF))),
                ("Subtitle", SUBTITLE, 32, gray()),
            ],
        );
        words(
            editor,
            (INCH, height * 4 / 5, width - INCH * 2),
            Justification::Start,
            &[
                ("Author", AUTHOR, 26, white()),
                ("Company", COMPANY, 24, white()),
            ],
        );
    }),
    ("Ruled", |editor| {
        let (width, height) = page_size(editor);
        let color = scheme(SchemeSlot::Accent1);
        for y in [height * 7 / 20, height * 11 / 20] {
            band(
                editor,
                [INCH, y, width - INCH * 2, INCH / 30],
                color.clone(),
            );
        }
        words(
            editor,
            (INCH, height * 37 / 100, width - INCH * 2),
            Justification::Center,
            &[
                ("Title", TITLE, 72, accent(Some(0xBF))),
                ("Subtitle", SUBTITLE, 28, gray()),
            ],
        );
        words(
            editor,
            (INCH, height * 17 / 20, width - INCH * 2),
            Justification::Center,
            &[
                ("Author", AUTHOR, 24, Color::Auto),
                ("Year", "[Year]", 24, gray()),
            ],
        );
    }),
    ("Squares", |editor| {
        let (width, height) = page_size(editor);
        let side = width / 6;
        let slots = [
            SchemeSlot::Accent1,
            SchemeSlot::Accent2,
            SchemeSlot::Accent3,
            SchemeSlot::Accent4,
        ];
        for (index, slot) in slots.into_iter().enumerate() {
            let index = index as i64;
            let place = [
                width - side * (index % 2 + 1),
                side * (index / 2),
                side,
                side,
            ];
            band(editor, place, scheme(slot));
        }
        words(
            editor,
            (INCH, height / 2, width - INCH * 2),
            Justification::Start,
            &[
                ("Title", TITLE, 80, Color::Auto),
                ("Subtitle", SUBTITLE, 32, gray()),
                ("Author", AUTHOR, 24, accent(Some(0xBF))),
            ],
        );
    }),
    ("Year", |editor| {
        let (width, height) = page_size(editor);
        band(
            editor,
            [width * 13 / 20, 0, width * 7 / 20, height],
            scheme(SchemeSlot::Accent1)
                .with(TransformKind::LuminanceModulation, 20_000)
                .with(TransformKind::LuminanceOffset, 80_000),
        );
        words(
            editor,
            (width * 13 / 20, INCH, width * 7 / 20),
            Justification::Center,
            &[("Year", "[Year]", 96, accent(None))],
        );
        words(
            editor,
            (INCH / 2, height * 3 / 5, width * 11 / 20),
            Justification::Start,
            &[
                ("Title", TITLE, 72, accent(Some(0xBF))),
                ("Subtitle", SUBTITLE, 28, gray()),
                ("Author", AUTHOR, 24, Color::Auto),
            ],
        );
    }),
];

/// A document with only the cover, in the styles of another one and for pages of its size.
fn cover_document(base: &Document, write: fn(&mut Editor), author: &str) -> Document {
    let mut editor = Editor::new(base.empty_like());
    editor.author = author.into();
    editor.change_document(ferroui_word_model::edit::Action::Properties, |document| {
        document.core = base.core.clone();
    });
    let own = base.sections().into_iter().next().map(|(_, props)| props);
    editor.change_page(SectionScope::Document, &mut |section| {
        if let Some(own) = &own {
            section.page_size = own.page_size;
            section.margins = own.margins;
        }
    });
    write(&mut editor);
    editor.document().clone()
}

pub(super) fn cover_gallery(session: &Rc<WordSession>) -> Gallery {
    let samples = Samples::new(session);
    let (width, height) = session.read(|editor| {
        let size = editor.section_format().size();
        (f64::from(size.width) / 15.0, f64::from(size.height) / 15.0)
    });
    let choices = COVERS.iter().map(|(name, write)| {
        let draw = samples.tile(Frame::paper(width, height).margins(96.0, 96.0), *write);
        Choice::new(*name, draw, move |editor| {
            let cover = {
                let document = cover_document(editor.document(), *write, &editor.author);
                Fragment::new(document, false)
            };
            editor.set_cover(Some(&cover));
            editor.set_title_page(true);
        })
    });
    Gallery::new((98.0, 126.0), 4)
        .labels(TileLabels::Below(18.0))
        .part("", choices.collect())
        .without_preview()
        .row("Remove Cover Page", "Delete", |editor| {
            if let Some(session) = editor.session() {
                session.edit(|editor| editor.set_cover(None));
            }
        })
}

// ----- Tables of contents -----

pub(super) fn contents_gallery(session: &Rc<WordSession>) -> Gallery {
    let samples = Samples::new(session);
    let kinds = [
        ("Automatic Table: Contents", Some("Contents")),
        (
            "Automatic Table: Table of Contents",
            Some("Table of Contents"),
        ),
        ("Only the Headings", None),
    ];
    let choices = kinds.into_iter().map(|(name, title)| {
        let options = ContentsOptions {
            title: title.map(str::to_owned),
            ..ContentsOptions::default()
        };
        let own = options.clone();
        let draw = samples.tile(
            Frame::paper(330.0, 132.0).margins(20.0, 10.0),
            move |editor| {
                editor.insert_break(ferroui_word_model::chars::PAGE_BREAK);
                for level in 1..=3 {
                    editor.insert_text(&format!("Heading {level}"));
                    editor.set_style_by_name(&format!("heading {level}"));
                    editor.insert_text("\n");
                }
                editor.set_caret(editor.document().start_of(StoryId::BODY));
                editor.insert_contents(&own, &NoSource);
            },
        );
        Choice::new(name, draw, move |editor| {
            editor.insert_contents(&options, &NoSource);
        })
    });
    Gallery::new((250.0, 100.0), 1)
        .labels(TileLabels::Below(18.0))
        .part("", choices.collect())
        .without_preview()
        .after(|editor, _| {
            // The pages are known only after the table is in the document.
            if let Some(session) = editor.session() {
                session.update_fields(None);
            }
        })
        .rows(&[C::ContentsDialog])
        .row("Remove Table of Contents", "Delete", |editor| {
            if let Some(session) = editor.session() {
                session.edit(Editor::remove_contents);
            }
        })
}

/// Two sources to show what a list of them looks like when the document has none.
fn sample_sources(known: &Sources) -> Sources {
    let mut sources = known.clone();
    if !sources.list.is_empty() {
        sources.list.truncate(2);
        return sources;
    }
    for (tag, name, title, year) in [
        ("Doe06", "Doe, Ann", "The Book of Gardens", "2006"),
        ("Roe12", "Roe, Ben", "Water and Stones", "2012"),
    ] {
        let mut source = CitedSource::new(SourceKind::Book, tag);
        source.set_contributors("Author", &Contributors::parse(name));
        for (field, text) in [
            ("Title", title),
            ("Year", year),
            ("City", "Cork"),
            ("Publisher", "Green Press"),
        ] {
            source.set(field, text);
        }
        sources.put(source);
    }
    sources
}

pub(super) fn bibliography_gallery(session: &Rc<WordSession>) -> Gallery {
    let samples = Samples::new(session);
    let known = Rc::new(sample_sources(
        &session.read(|editor| editor.document().sources()),
    ));
    let kinds = [
        ("Bibliography", Some("Bibliography")),
        ("References", Some("References")),
        ("Works Cited", Some("Works Cited")),
        ("Only the Sources", None),
    ];
    let choices = kinds.into_iter().map(|(name, title)| {
        let known = Rc::clone(&known);
        let draw = samples.tile(
            Frame::paper(330.0, 132.0).margins(20.0, 10.0),
            move |editor| {
                editor.set_sources(&known);
                editor.insert_bibliography(title, &NoSource);
            },
        );
        Choice::new(name, draw, move |editor| {
            editor.insert_bibliography(title, &NoSource);
        })
    });
    Gallery::new((250.0, 100.0), 1)
        .labels(TileLabels::Below(18.0))
        .part("", choices.collect())
        .without_preview()
        .rows(&[C::SourcesDialog])
}

/// The entries for the room between paragraphs.
pub(super) fn spacings(editor: &Editor) -> Vec<(ParagraphSpacing, bool)> {
    let now = editor.paragraph_spacing();
    let all = ParagraphSpacing::ALL.into_iter();
    all.map(|spacing| (spacing, (spacing.after, spacing.line) == now))
        .collect()
}
