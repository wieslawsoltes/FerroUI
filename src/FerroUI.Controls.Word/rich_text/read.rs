//! A document of rich text.

use super::{NUMBERS, PIXELS_PER_HALF_POINT, PIXELS_PER_TWIP, STYLES};
use crate::clipboard::png;
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::media::{
    BaselineAlignment, FlowDirection, FontCapitals, FontStyle, FontWeight, IBrush, TextAlignment,
    TextDecorationLocation, TextDecorations,
};
use ferroui_controls::documents::{
    CharacterFormat, DocumentSnapshot, InlineSnapshot, InlineSnapshotKind, LineSpacingRule,
    LineStackingStrategy, MarkerStyle, MarkerType, ParagraphFormat, TabAlignment, TabLeader,
    TextTabStop,
};
use ferroui_controls::{Control, Image};
use ferroui_openxml::ct;
use ferroui_openxml::units::pixels_to_emu;
use ferroui_word_model::edit::Picture;
use ferroui_word_model::{
    chars, AbstractList, Block, Color, Content, Document, Drawing, Highlight, Hyperlink,
    Justification, Level, LineRule, ListKind, ListRef, NumberFormat, Object, Paragraph,
    ParagraphProps, RunProps, Shading, Story, StoryId, StoryKind, Tab, TabKind,
    TabLeader as Leader, Underline, UnderlineKind, VerticalPosition, Wrap, WrapKind,
};
use std::rc::Rc;
use std::sync::Arc;

/// The levels of a list.
const LEVELS: usize = 9;
/// Twips from one level of a list to the next, where the text does not say it.
const LEVEL_ROOM: i32 = 360;

/// Makes a document of rich text, with its looks, lists, links and pictures. What the text leaves
/// to its control, such as the font, has the look of the styles of the document. Other controls in
/// the text stay behind.
pub fn to_document(text: &DocumentSnapshot) -> Document {
    let mut document = Document::blank();
    let places = add_lists(&mut document, text);
    let mut blocks = Vec::with_capacity(text.paragraphs.len().max(1));
    for (paragraph, place) in text.paragraphs.iter().zip(places) {
        let mut reader = Reader {
            document: &mut document,
            paragraph: Paragraph {
                props: Arc::new(paragraph_props(&paragraph.format, place)),
                mark: Arc::new(run_props(&paragraph.format.character)),
                ..Paragraph::default()
            },
        };
        reader.inlines(&paragraph.inlines, &paragraph.format.character, None);
        blocks.push(Arc::new(Block::Paragraph(reader.paragraph)));
    }
    if blocks.is_empty() {
        blocks.push(Arc::new(Block::Paragraph(Paragraph::default())));
    }
    let story = Story {
        kind: StoryKind::Body,
        blocks,
    };
    document.set_story(StoryId::BODY, Arc::new(story));
    document
}

fn twips(pixels: f64) -> i32 {
    (pixels / PIXELS_PER_TWIP).round() as i32
}

/// What makes paragraphs of a level belong together.
type Kind = (MarkerType, MarkerStyle, i32);

fn kind_of(format: &ParagraphFormat) -> Option<(usize, Kind)> {
    let kind = format.list_type.filter(|kind| *kind != MarkerType::None)?;
    let level = format.list_level_index.unwrap_or(1).clamp(1, LEVELS as i32);
    let start = format.list_start.unwrap_or(1);
    Some((
        level as usize - 1,
        (kind, format.list_style.unwrap_or_default(), start),
    ))
}

/// Adds the lists of the text to the document, and gives the list and the level of each paragraph.
///
/// Rich text has no lists of their own: paragraphs that follow each other are numbered together
/// while they have the same kind of number. So each list here ends with the first paragraph that
/// is in none, or whose number is of another kind.
fn add_lists(document: &mut Document, text: &DocumentSnapshot) -> Vec<Option<ListRef>> {
    let mut lists: Vec<[Option<Kind>; LEVELS]> = Vec::new();
    // The list each level goes on with.
    let mut open: [Option<usize>; LEVELS] = [None; LEVELS];
    let mut places = Vec::with_capacity(text.paragraphs.len());
    for paragraph in &text.paragraphs {
        let Some((level, kind)) = kind_of(&paragraph.format) else {
            open = [None; LEVELS];
            places.push(None);
            continue;
        };
        open[level + 1..].fill(None);
        let same = open[level].filter(|list| lists[*list][level] == Some(kind));
        let list = same.unwrap_or_else(|| {
            // A level below belongs to the list of the one above, unless it has another kind
            // there already.
            let above = open[..level].iter().rev().flatten().next().copied();
            let free = |list: &usize| lists[*list][level].is_none_or(|other| other == kind);
            above.filter(free).unwrap_or_else(|| {
                lists.push([None; LEVELS]);
                lists.len() - 1
            })
        });
        lists[list][level] = Some(kind);
        open[level] = Some(list);
        places.push(Some((list, level)));
    }
    let numbering = Arc::make_mut(&mut document.numbering);
    let numbers: Vec<i32> = lists
        .iter()
        .map(|levels| numbering.add(definition(levels)))
        .collect();
    let place = |(list, level): (usize, usize)| ListRef {
        list: Some(numbers[list]),
        level: Some(level as u8),
    };
    places.into_iter().map(|found| found.map(place)).collect()
}

fn definition(kinds: &[Option<Kind>; LEVELS]) -> AbstractList {
    let levels = kinds.iter().enumerate().map(|(index, kind)| {
        let (kind, style, start) = kind.unwrap_or((MarkerType::Arabic, MarkerStyle::Period, 1));
        let mut level = match kind {
            MarkerType::Bullet => {
                let bullet = ["\u{2022}", "\u{25E6}", "\u{25AA}"][index % 3];
                Level::new(index as u8, NumberFormat::Bullet, bullet)
            }
            _ => {
                let format = NUMBERS.iter().find(|(_, other)| *other == kind);
                let format = format.map_or(NumberFormat::Decimal, |(format, _)| *format);
                let around = STYLES.iter().find(|(other, ..)| *other == style);
                let text = around.map_or_else(String::new, |(_, before, after)| {
                    format!("{before}%{}{after}", index + 1)
                });
                Level::new(index as u8, format, text)
            }
        };
        level.start = start;
        level.paragraph = Arc::new(ParagraphProps {
            indent_start: Some((index as i32 + 1) * LEVEL_ROOM),
            first_line: Some(-LEVEL_ROOM),
            ..ParagraphProps::default()
        });
        level
    });
    AbstractList {
        id: 0,
        kind: Some(ListKind::HybridMultiLevel),
        name: None,
        number_id: None,
        template: None,
        style_link: None,
        number_style_link: None,
        restart_after_break: None,
        levels: levels.collect(),
        extra: Vec::new(),
    }
}

fn paragraph_props(format: &ParagraphFormat, list: Option<ListRef>) -> ParagraphProps {
    let margin = format.margin.unwrap_or_default();
    let left = margin.left + format.left_indent.unwrap_or(0.0);
    let right = margin.right + format.right_indent.unwrap_or(0.0);
    let mut first = twips(format.text_indent.unwrap_or(0.0));
    let mut start = twips(left);
    if let Some(level) = list.and_then(|list| list.level) {
        // The number is in the room in front of the text, and every level has this room.
        let room = format.list_tab.filter(|room| *room > 0.0);
        let room = room.map_or(LEVEL_ROOM, twips);
        start += room * (i32::from(level) + 1);
        first -= room;
    }
    let (line, line_rule) = line_spacing(format);
    let is_right_to_left = format.flow_direction == Some(FlowDirection::RightToLeft);
    ParagraphProps {
        list,
        before: Some(twips(margin.top)),
        after: Some(twips(margin.bottom)),
        line: Some(line),
        line_rule: Some(line_rule),
        indent_start: (start != 0 || list.is_some()).then_some(start),
        indent_end: (right != 0.0).then(|| twips(right)),
        first_line: (first != 0).then_some(first),
        right_to_left: is_right_to_left.then_some(true),
        justification: match format.text_alignment {
            Some(TextAlignment::Center) => Some(Justification::Center),
            Some(TextAlignment::Justify) => Some(Justification::Both),
            Some(TextAlignment::End) => Some(Justification::End),
            // These two are sides of the page, and not of the text.
            Some(TextAlignment::Right) if !is_right_to_left => Some(Justification::End),
            Some(TextAlignment::Left) if is_right_to_left => Some(Justification::End),
            _ => None,
        },
        tabs: format.tab_stops.as_ref().map(|stops| {
            let tab = |stop: &TextTabStop| Tab {
                position: twips(stop.position),
                kind: match stop.alignment {
                    TabAlignment::Left => TabKind::Start,
                    TabAlignment::Center => TabKind::Center,
                    TabAlignment::Right => TabKind::End,
                    TabAlignment::Decimal => TabKind::Decimal,
                    TabAlignment::Bar => TabKind::Bar,
                },
                leader: match stop.leader {
                    TabLeader::Spaces => Leader::None,
                    TabLeader::Dots => Leader::Dot,
                    TabLeader::Dashes => Leader::Hyphen,
                    TabLeader::Lines => Leader::Underscore,
                    TabLeader::ThickLines | TabLeader::Equals => Leader::Heavy,
                },
            };
            stops.as_slice().iter().map(tab).collect()
        }),
        ..ParagraphProps::default()
    }
}

fn line_spacing(format: &ParagraphFormat) -> (i32, LineRule) {
    let spacing = format.line_spacing.unwrap_or(1.0);
    let lines = |lines: f64| ((lines * 240.0).round() as i32, LineRule::Auto);
    match format.line_spacing_rule.unwrap_or_default() {
        LineSpacingRule::Single => lines(1.0),
        LineSpacingRule::OneAndHalf => lines(1.5),
        LineSpacingRule::Double => lines(2.0),
        LineSpacingRule::Multiple => lines(spacing),
        LineSpacingRule::Percent => lines(spacing / 100.0),
        LineSpacingRule::AtLeast => (twips(spacing), LineRule::AtLeast),
        LineSpacingRule::Exactly => (twips(spacing), LineRule::Exact),
        LineSpacingRule::Undefined => match format.line_height {
            Some(height) if height.is_finite() && height > 0.0 => {
                let is_exact =
                    format.line_stacking_strategy == Some(LineStackingStrategy::BlockLineHeight);
                let rule = match is_exact {
                    true => LineRule::Exact,
                    false => LineRule::AtLeast,
                };
                (twips(height), rule)
            }
            _ => lines(1.0),
        },
    }
}

/// The color of a brush, without what it lets through.
fn color_of(brush: &Option<Option<Rc<dyn IBrush>>>) -> Option<Color> {
    let color = brush.as_ref()?.as_ref()?.as_solid_color_brush()?.color();
    (color.a > 0).then_some(Color::Rgb([color.r, color.g, color.b]))
}

fn run_props(format: &CharacterFormat) -> RunProps {
    let mut props = RunProps::default();
    if let Some(family) = &format.font_family {
        // The first one of a list of families.
        let name = family.name().split(',').next().unwrap_or_default().trim();
        if !name.is_empty() {
            props.set_font(name);
        }
    }
    if let Some(size) = format.font_size {
        let size = (size / PIXELS_PER_HALF_POINT).round().clamp(2.0, 3276.0) as i32;
        (props.size, props.size_complex) = (Some(size), Some(size));
    }
    if let Some(weight) = format.font_weight {
        let is_bold = weight.0 >= FontWeight::SemiBold.0;
        (props.bold, props.bold_complex) = (Some(is_bold), Some(is_bold));
    }
    if let Some(style) = format.font_style {
        let is_italic = style != FontStyle::Normal;
        (props.italic, props.italic_complex) = (Some(is_italic), Some(is_italic));
    }
    props.small_caps = format
        .typography
        .capitals
        .map(|capitals| capitals != FontCapitals::Normal);
    if let Some(lines) = &format.text_decorations {
        let has = |location| {
            lines.as_ref().is_some_and(|lines| {
                (0..lines.len()).any(|index| lines.get(index).location() == location)
            })
        };
        let kind = match has(TextDecorationLocation::Underline) {
            true => UnderlineKind::Single,
            false => UnderlineKind::None,
        };
        props.underline = Some(Underline { kind, color: None });
        props.strike = Some(has(TextDecorationLocation::Strikethrough));
    }
    props.color = color_of(&format.foreground);
    if let Some(color) = color_of(&format.background) {
        // A marker pen is what one takes away again with one click.
        let pen = Highlight::ALL
            .iter()
            .find(|pen| pen.rgb().map(Color::Rgb) == Some(color));
        match pen {
            Some(pen) => props.highlight = Some(*pen),
            None => props.shading = Some(Shading::fill(color)),
        }
    }
    props.vertical = format
        .baseline_alignment
        .and_then(|alignment| match alignment {
            BaselineAlignment::Superscript => Some(VerticalPosition::Superscript),
            BaselineAlignment::Subscript => Some(VerticalPosition::Subscript),
            _ => None,
        });
    props.spacing = format.letter_spacing.map(twips);
    props.language = format
        .language_tag()
        .filter(|tag| !tag.is_empty())
        .map(|tag| tag.as_str().into());
    props
}

struct Reader<'d> {
    document: &'d mut Document,
    paragraph: Paragraph,
}

impl Reader<'_> {
    /// `around` is the look of what the text is in.
    fn inlines(
        &mut self,
        inlines: &[InlineSnapshot],
        around: &CharacterFormat,
        wrap: Option<&Arc<Wrap>>,
    ) {
        for inline in inlines {
            let mut format = around.overlay(&inline.format);
            match &inline.kind {
                InlineSnapshotKind::Run(text) => self.text(text, &format, wrap),
                InlineSnapshotKind::LineBreak => self.text("\n", &format, wrap),
                InlineSnapshotKind::Span(inlines) => self.inlines(inlines, &format, wrap),
                InlineSnapshotKind::Bold(inlines) => {
                    format.font_weight.get_or_insert(FontWeight::Bold);
                    self.inlines(inlines, &format, wrap);
                }
                InlineSnapshotKind::Italic(inlines) => {
                    format.font_style.get_or_insert(FontStyle::Italic);
                    self.inlines(inlines, &format, wrap);
                }
                InlineSnapshotKind::Underline(inlines) => {
                    format
                        .text_decorations
                        .get_or_insert_with(|| Some(TextDecorations::underline()));
                    self.inlines(inlines, &format, wrap);
                }
                InlineSnapshotKind::Hyperlink {
                    inlines,
                    navigate_uri,
                    target_name,
                    ..
                } => {
                    let link = navigate_uri
                        .as_deref()
                        .filter(|address| !address.is_empty())
                        .map(|address| Hyperlink {
                            frame: target_name.as_deref().map(Into::into),
                            ..Hyperlink::to(address)
                        });
                    let own = link.map(|link| Wrap::new(None, WrapKind::Hyperlink(link)));
                    self.inlines(inlines, &format, own.as_ref().or(wrap));
                }
                InlineSnapshotKind::Embedded(control) => {
                    let picture = control.as_ref().and_then(|control| self.picture(control));
                    if let Some(picture) = picture {
                        let drawing = Object::Drawing(Drawing::picture(&picture));
                        let props = Arc::new(run_props(&format));
                        self.paragraph.push_object(drawing, &props, wrap.cloned());
                    }
                }
            }
        }
    }

    fn text(&mut self, text: &str, format: &CharacterFormat, wrap: Option<&Arc<Wrap>>) {
        let units = text.encode_utf16().filter_map(unit);
        let start = self.paragraph.text.len();
        self.paragraph.text.extend(units);
        let length = self.paragraph.text.len() - start;
        let props = Arc::new(run_props(format));
        self.paragraph
            .push_run(length, &props, Content::Text, wrap.cloned());
    }

    /// The picture of an image in the text.
    fn picture(&mut self, control: &Control) -> Option<Picture> {
        let image = control.to_ref().cast::<Image>()?;
        let source = image.source()?;
        let bitmap = Bitmap::from_ref(source.as_bitmap()?.platform_impl());
        let size = source.size();
        // What the control says of one side goes for the other one too.
        let (width, height) = match (image.width(), image.height()) {
            (width, height) if width.is_finite() && height.is_finite() => (width, height),
            (width, _) if width.is_finite() => (width, size.height * width / size.width),
            (_, height) if height.is_finite() => (size.width * height / size.height, height),
            _ => (size.width, size.height),
        };
        let resource = self.document.add_picture(ct::PNG, png(&bitmap)?);
        Some(Picture {
            resource,
            svg: None,
            width: pixels_to_emu(width).max(1),
            height: pixels_to_emu(height).max(1),
            name: String::new(),
            description: String::new(),
        })
    }
}

/// A character of rich text as documents have it.
fn unit(unit: u16) -> Option<u16> {
    match unit {
        0x2011 => Some(chars::NO_BREAK_HYPHEN),
        0xAD => Some(chars::SOFT_HYPHEN),
        0x0A | 0x0D => Some(chars::LINE_BREAK),
        chars::TAB | chars::LINE_BREAK => Some(unit),
        // The other control characters mean something in the text of a document.
        unit if unit < 0x20 || unit == chars::OBJECT => None,
        unit => Some(unit),
    }
}
