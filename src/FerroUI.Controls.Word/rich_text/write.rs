//! What rich text can show of a document.

use super::{NUMBERS, PIXELS_PER_HALF_POINT, PIXELS_PER_TWIP, STYLES};
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{
    BaselineAlignment, Color, FlowDirection, FontCapitals, FontFamily, FontStyle, FontWeight,
    IBrush, Stretch, TextAlignment, TextDecorationCollection, TextDecorations,
};
use ferroui_base::Thickness;
use ferroui_controls::documents::{
    CharacterFormat, DocumentSnapshot, InlineSnapshot, InlineSnapshotKind, LineSpacingRule,
    MarkerStyle, MarkerType, ParagraphFormat as RichFormat, ParagraphSnapshot, TabAlignment,
    TabLeader, TextTabStop, TextTabStops, UnderlineStyle,
};
use ferroui_controls::{Control, Image};
use ferroui_document_text::symbol_to_unicode;
use ferroui_openxml::units::emu_to_pixels;
use ferroui_word_layout::equations::Math;
use ferroui_word_model::resolve::{label, CellFormat, ListCounters, ParagraphFormat, Resolver};
use ferroui_word_model::{
    chars, Block, Content, Document, FieldCode, Hyperlink, Justification, LevelSuffix, LineRule,
    NumberFormat, Object, Paragraph, ParagraphProps, RunProps, Str, TabKind, TabLeader as Leader,
    Table, UnderlineKind, VerticalPosition, Wrap,
};
use std::rc::Rc;
use std::sync::Arc;

/// Word leaves this much room, in twips, where the program is to choose it.
const AUTOMATIC_SPACE: i32 = 280;

/// What a document shows in a control for rich text: the text with its looks, lists, links and
/// pictures, as it is when all changes are accepted. The cells of a row of a table are in one
/// paragraph, with tabs between them. Headers, notes, comments and shapes stay behind.
///
/// Text whose color is automatic has that of the control.
pub fn from_document(document: &Document) -> DocumentSnapshot {
    let mut writer = Writer {
        document,
        resolver: Resolver::new(document),
        counters: ListCounters::default(),
        sequences: Vec::new(),
        fields: Vec::new(),
        joined: Vec::new(),
        paragraphs: Vec::new(),
    };
    writer.blocks(&document.body().blocks);
    DocumentSnapshot {
        paragraphs: writer.paragraphs,
        ..DocumentSnapshot::default()
    }
}

/// How text looks, as far as rich text knows it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Look {
    font: Option<Str>,
    /// Half-points.
    size: Option<i32>,
    language: Option<Str>,
    bold: bool,
    italic: bool,
    small_caps: bool,
    underline: bool,
    strike: bool,
    color: Option<[u8; 3]>,
    ground: Option<[u8; 3]>,
    vertical: Option<BaselineAlignment>,
    /// Twips between the characters.
    spacing: i32,
}

fn brush([red, green, blue]: [u8; 3]) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(
        red, green, blue,
    )))
}

fn twips(value: Option<i32>) -> f64 {
    f64::from(value.unwrap_or(0)) * PIXELS_PER_TWIP
}

impl Look {
    fn of(resolver: &Resolver, props: &RunProps) -> Self {
        let on = |value: Option<bool>| value == Some(true);
        let font = props.font_ascii.as_ref().map(|font| resolver.font(font));
        let marked = props.highlight.and_then(|highlight| highlight.rgb());
        let shade = |shading| resolver.shade(shading);
        Self {
            font: font.filter(|name| !name.is_empty()),
            size: props.size.filter(|size| *size > 0),
            language: props.language.clone(),
            bold: on(props.bold),
            italic: on(props.italic),
            small_caps: on(props.small_caps),
            underline: props
                .underline
                .as_ref()
                .is_some_and(|line| line.kind != UnderlineKind::None),
            strike: on(props.strike) || on(props.double_strike),
            color: props.color.as_ref().and_then(|color| resolver.rgb(color)),
            ground: marked.or_else(|| props.shading.as_ref().and_then(shade)),
            vertical: match props.vertical {
                Some(VerticalPosition::Superscript) => Some(BaselineAlignment::Superscript),
                Some(VerticalPosition::Subscript) => Some(BaselineAlignment::Subscript),
                _ => None,
            },
            spacing: props.spacing.unwrap_or(0),
        }
    }

    /// What of the look a whole paragraph has. The rest cannot be taken back in a part of it.
    fn of_paragraph(&self) -> Self {
        Self {
            font: self.font.clone(),
            size: self.size,
            language: self.language.clone(),
            bold: self.bold,
            italic: self.italic,
            ..Self::default()
        }
    }

    /// What to say where everything around it has another look.
    fn format(&self, base: &Self) -> CharacterFormat {
        let mut format = CharacterFormat::default();
        if self.font != base.font {
            format.font_family = self.font.as_deref().map(FontFamily::new);
        }
        if self.size != base.size {
            let pixels = |size| f64::from(size) * PIXELS_PER_HALF_POINT;
            format.font_size = self.size.map(pixels);
        }
        if self.language != base.language {
            if let Some(language) = &self.language {
                // A language that nobody knows changes nothing.
                let _ = format.set_language_tag(language);
            }
        }
        if self.bold != base.bold {
            format.font_weight = Some(match self.bold {
                true => FontWeight::Bold,
                false => FontWeight::Normal,
            });
        }
        if self.italic != base.italic {
            format.font_style = Some(match self.italic {
                true => FontStyle::Italic,
                false => FontStyle::Normal,
            });
        }
        if self.small_caps {
            format.typography.capitals = Some(FontCapitals::SmallCaps);
        }
        if self.underline || self.strike {
            let under = self.underline.then(TextDecorations::underline);
            let strike = self.strike.then(TextDecorations::strikethrough);
            let lines = under.iter().chain(&strike).map(|lines| lines.get(0));
            format.text_decorations = Some(Some(TextDecorationCollection::from_items(lines)));
        }
        format.foreground = self.color.map(|color| Some(brush(color)));
        format.background = self.ground.map(|color| Some(brush(color)));
        format.baseline_alignment = self.vertical;
        if self.spacing != 0 {
            format.letter_spacing = Some(twips(Some(self.spacing)));
        }
        format
    }
}

/// A field that has begun and not ended.
struct Field {
    code: Vec<u16>,
    in_code: bool,
    link: Option<Rc<Hyperlink>>,
}

/// What is in front of the text of a paragraph in a list.
enum Marker {
    List(MarkerType, MarkerStyle, i32),
    /// A number that rich text cannot make, and whether a tab follows it.
    Text(String, bool),
}

struct Writer<'d> {
    document: &'d Document,
    resolver: Resolver,
    counters: ListCounters,
    /// For each level the kind, the style and the start of the list that rich text goes on with,
    /// and its last number.
    sequences: Vec<Option<(MarkerType, MarkerStyle, i32, i32)>>,
    fields: Vec<Field>,
    /// What a paragraph without its mark leaves to the next one.
    joined: Vec<InlineSnapshot>,
    paragraphs: Vec<ParagraphSnapshot>,
}

/// The content of one paragraph while it is put together.
struct Line<'l> {
    base: &'l Look,
    inlines: Vec<InlineSnapshot>,
    /// The text behind the last inline, and how it looks.
    text: Vec<u16>,
    look: Look,
    /// The link that the last inlines are in, and where it begins.
    link: Option<(Rc<Hyperlink>, usize)>,
}

impl<'l> Line<'l> {
    fn new(base: &'l Look) -> Self {
        Self {
            base,
            inlines: Vec::new(),
            text: Vec::new(),
            look: base.clone(),
            link: None,
        }
    }

    fn end_text(&mut self) {
        if !self.text.is_empty() {
            let text = String::from_utf16_lossy(&std::mem::take(&mut self.text));
            self.inlines.push(InlineSnapshot {
                format: self.look.format(self.base),
                kind: InlineSnapshotKind::Run(text),
            });
        }
    }

    fn set_link(&mut self, link: Option<&Rc<Hyperlink>>) {
        if self.link.as_ref().map(|(link, _)| &**link) == link.map(|link| &**link) {
            return;
        }
        self.end_text();
        if let Some((link, start)) = self.link.take() {
            let inlines = self.inlines.split_off(start);
            if !inlines.is_empty() {
                self.inlines.push(InlineSnapshot {
                    format: CharacterFormat::default(),
                    kind: linked(&link, inlines),
                });
            }
        }
        self.link = link.map(|link| (Rc::clone(link), self.inlines.len()));
    }

    fn push(&mut self, kind: InlineSnapshotKind) {
        self.end_text();
        self.inlines.push(InlineSnapshot {
            format: self.look.format(self.base),
            kind,
        });
    }

    fn push_text(&mut self, text: &str) {
        self.text.extend(text.encode_utf16());
    }

    fn set_look(&mut self, look: Look) {
        if self.look != look {
            self.end_text();
            self.look = look;
        }
    }

    fn finish(mut self) -> Vec<InlineSnapshot> {
        self.end_text();
        self.set_link(None);
        self.inlines
    }
}

fn linked(link: &Hyperlink, inlines: Vec<InlineSnapshot>) -> InlineSnapshotKind {
    let mut address = link.target.as_deref().unwrap_or_default().to_owned();
    if let Some(anchor) = link.anchor.as_deref().filter(|_| !address.contains('#')) {
        address.push('#');
        address.push_str(anchor);
    }
    InlineSnapshotKind::Hyperlink {
        inlines,
        field_id: None,
        behavior: Default::default(),
        navigate_uri: Some(address),
        target_name: link.frame.as_deref().map(str::to_owned),
        is_enabled: true,
        is_tab_stop: true,
        tab_index: 0,
        is_visited: false,
        // The text says itself whether it is underlined.
        underline_style: UnderlineStyle::None,
    }
}

impl Writer<'_> {
    fn blocks(&mut self, blocks: &[Arc<Block>]) {
        for (index, block) in blocks.iter().enumerate() {
            match &**block {
                Block::Paragraph(paragraph) => {
                    let beside = |index: Option<usize>| {
                        let other = blocks.get(index?)?.paragraph()?;
                        Some(other.props.style == paragraph.props.style)
                    };
                    let same = [index.checked_sub(1), index.checked_add(1)].map(beside);
                    self.paragraph(paragraph, same.map(|same| same == Some(true)));
                }
                Block::Table(table) => self.table(table),
                Block::Other(_) => {}
            }
        }
        // The content of a last paragraph that was deleted with its mark.
        if !self.joined.is_empty() {
            let inlines = std::mem::take(&mut self.joined);
            self.paragraphs.push(ParagraphSnapshot {
                format: RichFormat::default(),
                inlines,
            });
        }
    }

    /// `same_style` says whether the paragraphs before and after it have the same style.
    fn paragraph(&mut self, paragraph: &Paragraph, same_style: [bool; 2]) {
        let format = self.resolver.paragraph(&paragraph.props, None);
        let base = self.base(&format);
        let marker = self.marker(&format);
        let mut inlines = std::mem::take(&mut self.joined);
        let is_gone = paragraph
            .mark_revisions
            .iter()
            .any(|revision| revision.kind.removes());
        let mut rich = self.format(&format, &base, same_style);
        match marker {
            Some(Marker::List(kind, style, start)) => {
                let level = i32::from(format.list.map_or(0, |(_, level)| level)) + 1;
                let room = -format.props.first_line.unwrap_or(0);
                rich.list_type = Some(kind);
                rich.list_style = Some(style);
                rich.list_start = Some(start);
                rich.list_level_index = Some(level);
                // The levels above add as much room again.
                if room > 0 {
                    rich.list_tab = Some(twips(Some(room)));
                    let left = twips(format.props.indent_start);
                    rich.left_indent = Some(left - twips(Some(room)) * f64::from(level));
                    rich.text_indent = None;
                }
            }
            Some(Marker::Text(mut text, has_tab)) if !is_gone => {
                if has_tab {
                    text.push('\t');
                }
                inlines.push(InlineSnapshot::run(text));
            }
            _ => {}
        }
        inlines.append(&mut self.inlines(paragraph, &format, &base));
        if is_gone {
            self.joined = inlines;
        } else {
            self.paragraphs.push(ParagraphSnapshot {
                format: rich,
                inlines,
            });
        }
    }

    /// The look of text in a paragraph that has none of its own.
    fn base(&self, format: &Arc<ParagraphFormat>) -> Look {
        let props = self.resolver.run(&Arc::default(), format);
        Look::of(&self.resolver, &props).of_paragraph()
    }

    /// The number of a paragraph in a list, and what rich text needs to come to the same one.
    fn marker(&mut self, format: &ParagraphFormat) -> Option<Marker> {
        let Some((list, level)) = format.list else {
            self.sequences.clear();
            return None;
        };
        let numbers = self.counters.count(&self.resolver, list, level)?;
        let numbering = Arc::clone(self.resolver.numbering());
        let (own, _) = numbering.level(list, level, self.resolver.styles())?;
        let number = *numbers.last()?;
        let place = format!("%{}", level + 1);
        let found = NUMBERS
            .iter()
            .find(|(format, _)| *format == own.format)
            .and_then(|(_, kind)| {
                if *kind == MarkerType::Bullet {
                    return Some((*kind, MarkerStyle::Plain));
                }
                let (before, after) = own.text.split_once(&*place)?;
                let style = STYLES
                    .iter()
                    .find(|(_, start, end)| *start == before && *end == after.trim_end())?;
                Some((*kind, style.0))
            });
        let Some((kind, style)) = found else {
            self.sequences.clear();
            let text = label(&self.resolver, list, level, &numbers);
            let is_shown = own.format != NumberFormat::None && !text.is_empty();
            return is_shown.then_some(Marker::Text(text, own.suffix == LevelSuffix::Tab));
        };
        let slot = usize::from(level);
        self.sequences.truncate(slot + 1);
        self.sequences.resize(slot + 1, None);
        let start = match self.sequences[slot] {
            Some((old, look, start, last))
                if (old, look) == (kind, style)
                    && (kind == MarkerType::Bullet || last.checked_add(1) == Some(number)) =>
            {
                start
            }
            _ if kind == MarkerType::Bullet => 1,
            _ => number,
        };
        self.sequences[slot] = Some((kind, style, start, number));
        Some(Marker::List(kind, style, start))
    }

    fn format(
        &self,
        format: &ParagraphFormat,
        base: &Look,
        [same_before, same_after]: [bool; 2],
    ) -> RichFormat {
        let props = &format.props;
        let space = |value, auto, same: bool| match auto {
            _ if same && props.contextual_spacing == Some(true) => 0.0,
            Some(true) => twips(Some(AUTOMATIC_SPACE)),
            _ => twips(value).max(0.0),
        };
        let top = space(props.before, props.before_auto, same_before);
        let bottom = space(props.after, props.after_auto, same_after);
        let line = f64::from(props.line.unwrap_or(240));
        let (rule, spacing) = match props.line_rule {
            Some(LineRule::Exact) => (LineSpacingRule::Exactly, line.abs() * PIXELS_PER_TWIP),
            Some(LineRule::AtLeast) => (LineSpacingRule::AtLeast, line.abs() * PIXELS_PER_TWIP),
            _ if line == 240.0 || line <= 0.0 => (LineSpacingRule::Single, 0.0),
            _ => (LineSpacingRule::Multiple, line / 240.0),
        };
        let some = |value: f64| (value != 0.0).then_some(value);
        RichFormat {
            character: base.format(&Look::default()),
            text_alignment: Some(match props.justification {
                Some(Justification::Center) => TextAlignment::Center,
                Some(Justification::End) => TextAlignment::End,
                None | Some(Justification::Start | Justification::NumTab) => TextAlignment::Start,
                _ => TextAlignment::Justify,
            }),
            flow_direction: (props.right_to_left == Some(true))
                .then_some(FlowDirection::RightToLeft),
            margin: (top > 0.0 || bottom > 0.0).then(|| Thickness::new(0.0, top, 0.0, bottom)),
            left_indent: some(twips(props.indent_start)),
            right_indent: some(twips(props.indent_end)),
            text_indent: some(twips(props.first_line)),
            line_spacing_rule: Some(rule),
            line_spacing: Some(spacing),
            tab_stops: tabs(props),
            default_tab_stop: Some(twips(Some(self.document.settings.default_tab().max(1)))),
            ..RichFormat::default()
        }
    }

    /// A paragraph for each row, with a tab stop for each column.
    fn table(&mut self, table: &Table) {
        let props = self.resolver.table(&table.props);
        let mut stops = Vec::new();
        let mut at = 0;
        for width in &table.grid {
            at += width;
            stops.push(at);
        }
        self.sequences.clear();
        for (index, row) in table.rows.iter().enumerate() {
            let mut inlines = Vec::new();
            let mut first: Option<(Arc<ParagraphFormat>, Look)> = None;
            let mut used = Vec::new();
            for (number, cell) in row.cells.iter().enumerate() {
                let style = self.resolver.cell_of(table, &props, index, number);
                if number > 0 {
                    let column = table.column_of(index, number);
                    used.extend(column.checked_sub(1).and_then(|column| stops.get(column)));
                    inlines.push(InlineSnapshot::run("\t"));
                }
                let mut has_text = false;
                self.cell(
                    &cell.blocks,
                    &style,
                    &mut first,
                    &mut inlines,
                    &mut has_text,
                );
            }
            let Some((format, base)) = first else {
                continue;
            };
            let mut rich = self.format(&format, &base, [false; 2]);
            rich.text_alignment = Some(TextAlignment::Start);
            (rich.left_indent, rich.right_indent, rich.text_indent) = (None, None, None);
            let stop = |at: &i32| {
                let at = f64::from(*at) * PIXELS_PER_TWIP;
                TextTabStop::new(at, TabAlignment::Left, TabLeader::Spaces)
            };
            used.sort_unstable();
            used.dedup();
            rich.tab_stops = TextTabStops::new(used.iter().copied().map(stop)).ok();
            self.paragraphs.push(ParagraphSnapshot {
                format: rich,
                inlines,
            });
        }
    }

    /// The paragraphs of a cell in one line, and those of the tables in it.
    fn cell(
        &mut self,
        blocks: &[Arc<Block>],
        style: &Arc<CellFormat>,
        first: &mut Option<(Arc<ParagraphFormat>, Look)>,
        inlines: &mut Vec<InlineSnapshot>,
        has_text: &mut bool,
    ) {
        for block in blocks {
            match &**block {
                Block::Paragraph(paragraph) => {
                    let format = self.resolver.paragraph(&paragraph.props, Some(style));
                    let own = self.base(&format);
                    let (_, base) = first.get_or_insert_with(|| (Arc::clone(&format), own));
                    let base = base.clone();
                    let mut content = self.inlines(paragraph, &format, &base);
                    if let Some((list, level)) = format.list {
                        let label = self.counters.label(&self.resolver, list, level);
                        if let Some(label) = label.filter(|label| !label.is_empty()) {
                            content.insert(0, InlineSnapshot::run(label + " "));
                        }
                    }
                    if content.is_empty() {
                        continue;
                    }
                    if std::mem::replace(has_text, true) {
                        inlines.push(InlineSnapshot {
                            format: CharacterFormat::default(),
                            kind: InlineSnapshotKind::LineBreak,
                        });
                    }
                    inlines.append(&mut content);
                }
                Block::Table(table) => {
                    let props = self.resolver.table(&table.props);
                    for (index, row) in table.rows.iter().enumerate() {
                        for (number, cell) in row.cells.iter().enumerate() {
                            let style = self.resolver.cell_of(table, &props, index, number);
                            self.cell(&cell.blocks, &style, first, inlines, has_text);
                        }
                    }
                }
                Block::Other(_) => {}
            }
        }
    }

    fn inlines(
        &mut self,
        paragraph: &Paragraph,
        format: &Arc<ParagraphFormat>,
        base: &Look,
    ) -> Vec<InlineSnapshot> {
        let mut line = Line::new(base);
        // Runs beside each other are often in the same link.
        let mut wrapped: Option<Rc<Hyperlink>> = None;
        for (index, (start, run)) in paragraph.spans().enumerate() {
            let text = &paragraph.text[start..start + run.length as usize];
            let mut removed = Wrap::revisions(run.wrap.as_ref());
            if removed.any(|revision| revision.kind.removes()) {
                continue;
            }
            match &run.content {
                Content::Code => {
                    if let Some(field) = self.fields.last_mut() {
                        field.code.extend_from_slice(text);
                    }
                    continue;
                }
                Content::Object(object)
                    if self.field(object) && !matches!(**object, Object::FieldEnd) =>
                {
                    continue;
                }
                _ => {}
            }
            if self.fields.iter().any(|field| field.in_code) {
                continue;
            }
            let props = self.resolver.run(&run.props, format);
            if props.vanish == Some(true) {
                continue;
            }
            let link = Wrap::hyperlink(run.wrap.as_ref());
            if wrapped.as_deref() != link {
                wrapped = link.cloned().map(Rc::new);
            }
            let link = wrapped.as_ref().or_else(|| {
                self.fields
                    .iter()
                    .rev()
                    .find_map(|field| field.link.as_ref())
            });
            // A place in the document is not there any more.
            line.set_link(link.filter(|link| link.target.is_some()));
            line.set_look(Look::of(&self.resolver, &props));
            match &run.content {
                Content::Object(object) if matches!(**object, Object::FieldEnd) => {
                    line.push_text(&paragraph.figure_text(index));
                }
                Content::Object(object) => self.object(object, &mut line),
                _ if props.caps == Some(true) => {
                    let text = String::from_utf16_lossy(text).to_uppercase();
                    for unit in text.encode_utf16() {
                        push_unit(&mut line, unit);
                    }
                }
                _ => text.iter().for_each(|unit| push_unit(&mut line, *unit)),
            }
        }
        line.finish()
    }

    /// Goes on in a field at one of its marks. Returns whether the object is one.
    fn field(&mut self, object: &Object) -> bool {
        match object {
            Object::FieldBegin(_) => self.fields.push(Field {
                code: Vec::new(),
                in_code: true,
                link: None,
            }),
            Object::FieldSeparator => {
                if let Some(field) = self.fields.last_mut() {
                    field.in_code = false;
                    let code = FieldCode::parse(&String::from_utf16_lossy(&field.code));
                    field.link = Hyperlink::of_code(&code).map(Rc::new);
                }
            }
            Object::FieldEnd => {
                self.fields.pop();
            }
            _ => return false,
        }
        true
    }

    fn object(&self, object: &Object, line: &mut Line<'_>) {
        match object {
            Object::Drawing(drawing) => {
                let data = drawing
                    .picture_resource()
                    .and_then(|index| self.document.resource_data(index));
                let bitmap = data.and_then(|(data, _)| Bitmap::from_stream(&mut &data[..]).ok());
                if let Some(bitmap) = bitmap {
                    let image = Image::new();
                    image.set_source(Some(Rc::new(bitmap)));
                    image.set_stretch(Stretch::Fill);
                    image.set_width(emu_to_pixels(drawing.width));
                    image.set_height(emu_to_pixels(drawing.height));
                    let control = image.upcast::<Control>().to_ref();
                    line.push(InlineSnapshotKind::Embedded(Some(control)));
                }
            }
            Object::Equation(equation) => {
                line.push_text(&Math::read(&equation.element).to_linear());
            }
            Object::Symbol { font, unit } => {
                let unit = symbol_to_unicode(font, *unit).unwrap_or(*unit);
                line.text.push(unit);
            }
            Object::Tab { .. } => line.push_text("\t"),
            Object::Break(_) => line.push(InlineSnapshotKind::LineBreak),
            Object::Ruby(ruby) => {
                for (text, _) in &ruby.base {
                    line.push_text(text);
                }
            }
            _ => {}
        }
    }
}

fn push_unit(line: &mut Line<'_>, unit: u16) {
    match unit {
        chars::RETURN | chars::LINE_BREAK => line.push(InlineSnapshotKind::LineBreak),
        // Rich text has no pages.
        chars::PAGE_BREAK | chars::COLUMN_BREAK => {}
        chars::NO_BREAK_HYPHEN => line.text.push(0x2011),
        chars::SOFT_HYPHEN => line.text.push(0xAD),
        chars::TAB => line.text.push(unit),
        unit if unit < 0x20 => {}
        unit => line.text.push(unit),
    }
}

fn tabs(props: &ParagraphProps) -> Option<TextTabStops> {
    let stops = props.tabs.as_ref()?.iter().filter_map(|tab| {
        let alignment = match tab.kind {
            TabKind::Clear => return None,
            TabKind::Center => TabAlignment::Center,
            TabKind::End => TabAlignment::Right,
            TabKind::Decimal => TabAlignment::Decimal,
            TabKind::Bar => TabAlignment::Bar,
            TabKind::Start | TabKind::Number => TabAlignment::Left,
        };
        let leader = match tab.leader {
            Leader::None => TabLeader::Spaces,
            Leader::Dot | Leader::MiddleDot => TabLeader::Dots,
            Leader::Hyphen => TabLeader::Dashes,
            Leader::Underscore => TabLeader::Lines,
            Leader::Heavy => TabLeader::ThickLines,
        };
        let at = twips(Some(tab.position));
        (at >= 0.0).then(|| TextTabStop::new(at, alignment, leader))
    });
    let stops = TextTabStops::new(stops).ok()?;
    (!stops.is_empty()).then_some(stops)
}
