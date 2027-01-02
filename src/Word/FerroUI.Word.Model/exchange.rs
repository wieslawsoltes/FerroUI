//! What the readers of RTF and of HTML have in common: formatting that says no more than the
//! styles leave open, and the sizes of pictures.

use crate::content::*;
use crate::docx::Interner;
use crate::props::*;
use crate::resolve::{borders_at, CellFormat, CellPlace, ParagraphFormat, Resolver};
use crate::{Document, Note, Str, StyleKind, Styles};
use ferroui_openxml::units::{EMU_PER_INCH, EMU_PER_PIXEL};
use ferroui_openxml::{Element, Ns};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// Tables in cells deeper than this are read as the text in them: other parts of the crate walk
/// through tables by calling themselves.
pub(crate) const MAX_TABLE_DEPTH: usize = 40;

/// Takes out of the formatting of all text what the styles say too.
///
/// With `complete` the formatting that was read is all there is, as in RTF: what a style turns on
/// and the text does not state is turned off. Without it the styles go on counting, as in HTML.
pub(crate) fn leave_out_styles(document: &mut Document, complete: bool) {
    let mut direct = Direct::new(document, complete);
    let mut stories = std::mem::take(&mut document.stories);
    for story in &mut stories {
        direct.blocks(&mut Arc::make_mut(story).blocks, None);
    }
    document.stories = stories;
}

/// The lines over the notes, which every document with notes has.
pub(crate) fn need_separators(document: &mut Document) {
    for endnote in [false, true] {
        let notes = document.notes(endnote);
        if notes.is_empty() || notes.iter().any(|note| note.separator.is_some()) {
            continue;
        }
        let lines = [
            ("separator", Object::Separator),
            ("continuationSeparator", Object::ContinuationSeparator),
        ];
        for (index, (name, object)) in lines.into_iter().enumerate() {
            let mut paragraph = Paragraph {
                props: Arc::new(ParagraphProps {
                    after: Some(0),
                    line: Some(240),
                    line_rule: Some(LineRule::Auto),
                    ..ParagraphProps::default()
                }),
                ..Paragraph::default()
            };
            paragraph.push_object(object, &Arc::default(), None);
            let story = document.add_story(Story {
                kind: StoryKind::NoteSeparator,
                blocks: vec![Arc::new(Block::Paragraph(paragraph))],
            });
            let notes = if endnote {
                &mut document.endnotes
            } else {
                &mut document.footnotes
            };
            let note = Note {
                id: index as i32 - 1,
                separator: Some(name.into()),
                story,
            };
            Arc::make_mut(notes).insert(index, note);
        }
    }
}

/// Styles that are not the ones of a document yet, to tell what another style adds to them.
pub(crate) struct Beside(Direct);

impl Beside {
    pub(crate) fn new(document: &Document, styles: Styles) -> Self {
        let mut document = document.empty_like();
        document.styles = Arc::new(styles);
        Self(Direct::new(&document, true))
    }
}

/// What a style states beside the one it is based on, when all of its formatting is known.
pub(crate) fn beside_style(
    styles: &Beside,
    base: Option<&Str>,
    paragraph: &ParagraphProps,
    run: &RunProps,
) -> (ParagraphProps, RunProps) {
    let all = ParagraphProps {
        style: base.cloned(),
        ..paragraph.clone()
    };
    let (mut paragraph, format) = styles.0.paragraph_props(&all, None);
    paragraph.style = None;
    (paragraph, styles.0.run_props(run, &format))
}

/// All properties of a paragraph that can be turned off, as they are where nobody does.
fn usual_paragraph() -> ParagraphProps {
    ParagraphProps {
        auto_space_letters: Some(true),
        auto_space_digits: Some(true),
        adjust_right_indent: Some(true),
        word_wrap: Some(true),
        overflow_punctuation: Some(true),
        top_line_punctuation: Some(false),
        suppress_overlap: Some(false),
        text_alignment: Some(TextAlignment::Auto),
        ..ParagraphProps::usual()
    }
}

type Known<K, V> = FxHashMap<(usize, usize), (Arc<K>, V)>;

struct Direct {
    resolver: Resolver,
    default_paragraph: Option<Str>,
    complete: bool,
    /// By the addresses of the properties and of what the table gives; the properties are kept so
    /// that their address stays theirs.
    paragraphs: Known<ParagraphProps, (Arc<ParagraphProps>, Arc<ParagraphFormat>)>,
    runs: Known<RunProps, Arc<RunProps>>,
    all_paragraphs: Interner<ParagraphProps>,
    all_runs: Interner<RunProps>,
}

impl Direct {
    fn new(document: &Document, complete: bool) -> Self {
        let default = document.styles.default_style(StyleKind::Paragraph);
        Self {
            resolver: Resolver::new(document),
            default_paragraph: default.map(|style| style.id.clone()),
            complete,
            paragraphs: FxHashMap::default(),
            runs: FxHashMap::default(),
            all_paragraphs: Interner::default(),
            all_runs: Interner::default(),
        }
    }

    fn blocks(&mut self, blocks: &mut [Arc<Block>], cell: Option<&Arc<CellFormat>>) {
        for block in blocks {
            match Arc::make_mut(block) {
                Block::Paragraph(paragraph) => self.paragraph(paragraph, cell),
                Block::Table(table) => self.table(table),
                Block::Other(_) => {}
            }
        }
    }

    fn table(&mut self, table: &mut Table) {
        let props = self.resolver.table(&table.props);
        let (rows, columns) = (table.rows.len(), table.column_count());
        for (row, data) in table.rows.iter_mut().enumerate() {
            let data = Arc::make_mut(data);
            let mut column = usize::from(data.props.grid_before.unwrap_or(0));
            for cell in &mut data.cells {
                let span = cell.props.span();
                let place = CellPlace {
                    row,
                    rows,
                    column,
                    last_column: column + span - 1,
                    columns,
                };
                column += span;
                let format = self.resolver.cell(&props, place);
                self.blocks(&mut Arc::make_mut(cell).blocks, Some(&format));
            }
        }
    }

    fn paragraph(&mut self, paragraph: &mut Paragraph, cell: Option<&Arc<CellFormat>>) {
        let key = (
            Arc::as_ptr(&paragraph.props) as usize,
            cell.map_or(0, |cell| Arc::as_ptr(cell) as usize),
        );
        let known = self
            .paragraphs
            .get(&key)
            .map(|(_, (props, format))| (props.clone(), format.clone()));
        let (props, format) = known.unwrap_or_else(|| {
            let (props, format) = self.paragraph_props(&paragraph.props, cell);
            let made = (self.all_paragraphs.get(props), format);
            let old = std::mem::take(&mut paragraph.props);
            self.paragraphs.insert(key, (old, made.clone()));
            made
        });
        paragraph.props = props;
        paragraph.mark = self.run(&paragraph.mark, &format);
        for run in &mut paragraph.runs {
            run.props = self.run(&run.props, &format);
        }
        paragraph.normalize();
    }

    /// The properties a paragraph states beside its style, and what its text starts from.
    fn paragraph_props(
        &self,
        props: &ParagraphProps,
        cell: Option<&Arc<CellFormat>>,
    ) -> (ParagraphProps, Arc<ParagraphFormat>) {
        let style = props
            .style
            .clone()
            .filter(|style| Some(style) != self.default_paragraph.as_ref());
        let styled = |list: Option<ListRef>| {
            Arc::new(ParagraphProps {
                style: style.clone(),
                list,
                ..ParagraphProps::default()
            })
        };
        // The list is stated where it is not the one of the style.
        let of_style = self.resolver.paragraph(&styled(None), cell);
        let own = props
            .list
            .filter(|list| list.list != Some(0))
            .map(|list| (list.list.unwrap_or(0), list.level.unwrap_or(0)));
        let list = match (own, of_style.list) {
            (own, of_style) if own == of_style => None,
            (None, Some(_)) if self.complete || props.list.is_some() => Some(ListRef {
                list: Some(0),
                level: None,
            }),
            _ => props.list,
        };
        let format = match list {
            Some(_) => self.resolver.paragraph(&styled(list), cell),
            None => of_style,
        };
        let mut base = usual_paragraph();
        base.apply(&format.props);
        let mut looks = if self.complete {
            usual_paragraph()
        } else {
            ParagraphProps::default()
        };
        looks.apply(props);
        let mut direct = looks.without(&base);
        if direct.line_rule.is_some() || direct.line.is_some() {
            direct.line = looks.line;
            direct.line_rule = looks.line_rule;
        }
        direct.style = style;
        direct.list = list;
        direct.frame.clone_from(&props.frame);
        direct.borders = self.paragraph_borders(props, &format.props);
        direct.tabs = self.tabs(props, &format.props);
        if self.complete && props.shading.is_none() {
            direct.shading = base
                .shading
                .filter(|shading| self.resolver.shade(shading).is_some())
                .map(|_| Shading::fill(Color::Auto));
        }
        // A distance in lines or characters wins over the one in twips.
        for (stated, own, below) in [
            (
                props.before.is_some() && props.before_lines.is_none(),
                &mut direct.before_lines,
                base.before_lines,
            ),
            (
                props.after.is_some() && props.after_lines.is_none(),
                &mut direct.after_lines,
                base.after_lines,
            ),
            (
                props.indent_start.is_some() && props.indent_start_chars.is_none(),
                &mut direct.indent_start_chars,
                base.indent_start_chars,
            ),
            (
                props.indent_end.is_some() && props.indent_end_chars.is_none(),
                &mut direct.indent_end_chars,
                base.indent_end_chars,
            ),
            (
                props.first_line.is_some() && props.first_line_chars.is_none(),
                &mut direct.first_line_chars,
                base.first_line_chars,
            ),
        ] {
            if stated && below.is_some_and(|below| below != 0) {
                *own = Some(0);
            }
        }
        if !self.complete {
            if props.before.is_some()
                && props.before_auto != Some(true)
                && base.before_auto == Some(true)
            {
                direct.before_auto = direct.before_auto.or(Some(false));
            }
            if props.after.is_some()
                && props.after_auto != Some(true)
                && base.after_auto == Some(true)
            {
                direct.after_auto = direct.after_auto.or(Some(false));
            }
        }
        if let Some(change) = &props.change {
            let (old, _) = self.paragraph_props(&change.old, cell);
            direct.change = Some(Arc::new(PropertyChange {
                author: change.author.clone(),
                old: Arc::new(old),
            }));
        }
        (direct, format)
    }

    fn paragraph_borders(
        &self,
        props: &ParagraphProps,
        base: &ParagraphProps,
    ) -> Option<Arc<ParagraphBorders>> {
        let (none, nothing) = (ParagraphBorders::default(), ParagraphBorders::default());
        let own = props.borders.as_deref().unwrap_or(&none);
        let base = base.borders.as_deref().unwrap_or(&nothing);
        let side = |own: &Option<Border>, base: &Option<Border>| {
            let visible = |border: &&Border| border.is_visible();
            let (shown, known) = (own.as_ref().filter(visible), base.as_ref().filter(visible));
            match shown {
                _ if own.is_none() && !self.complete => None,
                Some(_) if shown == known => None,
                Some(border) => Some(border.clone()),
                None => known.map(|_| Border::NONE),
            }
        };
        let direct = ParagraphBorders {
            top: side(&own.top, &base.top),
            left: side(&own.left, &base.left),
            bottom: side(&own.bottom, &base.bottom),
            right: side(&own.right, &base.right),
            between: side(&own.between, &base.between),
            bar: side(&own.bar, &base.bar),
        };
        (direct != ParagraphBorders::default()).then(|| Arc::new(direct))
    }

    fn tabs(&self, props: &ParagraphProps, base: &ParagraphProps) -> Option<Vec<Tab>> {
        let own = props.tabs.as_deref().unwrap_or_default();
        let base = base.tabs.as_deref().unwrap_or_default();
        let is_stop = |tab: &&Tab| tab.kind != TabKind::Clear;
        let mut direct: Vec<Tab> = own
            .iter()
            .filter(|tab| !base.contains(tab))
            .copied()
            .collect();
        if self.complete || props.tabs.is_some() {
            let gone = base.iter().filter(is_stop).filter(|tab| {
                let position = tab.position;
                own.iter().all(|own| own.position != position)
            });
            direct.extend(gone.map(|tab| Tab {
                kind: TabKind::Clear,
                leader: TabLeader::None,
                ..*tab
            }));
        }
        direct.sort_by_key(|tab| tab.position);
        (!direct.is_empty()).then_some(direct)
    }

    fn run(&mut self, props: &Arc<RunProps>, format: &Arc<ParagraphFormat>) -> Arc<RunProps> {
        let key = (Arc::as_ptr(props) as usize, Arc::as_ptr(format) as usize);
        if let Some((_, known)) = self.runs.get(&key) {
            return known.clone();
        }
        let direct = self.run_props(props, format);
        let direct = self.all_runs.get(direct);
        self.runs.insert(key, (props.clone(), direct.clone()));
        direct
    }

    fn run_props(&self, props: &RunProps, format: &Arc<ParagraphFormat>) -> RunProps {
        let styled = Arc::new(RunProps {
            style: props.style.clone(),
            ..RunProps::default()
        });
        let mut base = RunProps::usual();
        base.apply(&self.resolver.run(&styled, format));
        let mut looks = if self.complete {
            RunProps::usual()
        } else {
            RunProps::default()
        };
        looks.apply(props);
        if self.complete {
            // A size that is not stated is not a small one.
            looks.size = props.size;
            looks.size_complex = props.size_complex;
        }
        let mut direct = looks.without(&base);
        direct.style.clone_from(&props.style);
        for (own, below) in [
            (&mut direct.font_ascii, &base.font_ascii),
            (&mut direct.font_high_ansi, &base.font_high_ansi),
            (&mut direct.font_east_asia, &base.font_east_asia),
            (&mut direct.font_complex, &base.font_complex),
        ] {
            // A name can be the one of a font of the theme. Two of those are two fonts.
            let same = match (&*own, below) {
                (Some(FontRef::Theme(_)), Some(FontRef::Theme(_))) => false,
                (Some(one), Some(two)) => self.resolver.font(one) == self.resolver.font(two),
                _ => false,
            };
            if same {
                *own = None;
            }
        }
        if let Some(own) = &direct.color {
            let below = base.color.unwrap_or_default();
            let (one, two) = (self.resolver.rgb(own), self.resolver.rgb(&below));
            // Black text in HTML says no more than that nobody chose a colour.
            let is_plain = !self.complete && one == Some([0; 3]) && two.is_none();
            if one == two || is_plain {
                direct.color = None;
            }
        }
        if let (Some(own), Some(below)) = (direct.underline, base.underline) {
            if own.kind == UnderlineKind::None && below.kind == UnderlineKind::None {
                direct.underline = None;
            }
        }
        if let (Some(own), Some(below)) = (&direct.border, &base.border) {
            if !own.is_visible() && !below.is_visible() {
                direct.border = None;
            }
        }
        if self.complete && props.shading.is_none() {
            direct.shading = base
                .shading
                .filter(|shading| self.resolver.shade(shading).is_some())
                .map(|_| Shading::fill(Color::Auto));
        }
        if let Some(change) = &props.change {
            direct.change = Some(Arc::new(PropertyChange {
                author: change.author.clone(),
                old: Arc::new(self.run_props(&change.old, format)),
            }));
        }
        direct
    }
}

/// The properties of a cell with those of its table and of the style of the table.
pub(crate) fn cell_look(
    table: &TableProps,
    format: &CellFormat,
    cell: &CellProps,
    place: CellPlace,
) -> CellProps {
    let edges = [
        place.row == 0,
        place.column == 0,
        place.row + 1 == place.rows,
        place.last_column + 1 == place.columns,
    ];
    let mut props = CellProps {
        borders: table
            .borders
            .as_deref()
            .map(|borders| Arc::new(borders_at(borders, edges))),
        shading: table.shading,
        ..CellProps::default()
    };
    props.apply_over(&format.cell);
    props.apply_over(cell);
    props
}

/// The edges of the columns of a table in twips, from 0 on. The grid of a table is often not the
/// one its cells have, so their widths count where they say something else.
pub(crate) fn column_edges(table: &Table, text_width: i32) -> Vec<i32> {
    let count = table.column_count().clamp(1, 16_384);
    let whole = match table.props.width {
        Some(Measure::Twips(width)) if width > 0 => width,
        Some(Measure::Percent(share)) if share > 0 => {
            (i64::from(text_width) * i64::from(share) / 5000) as i32
        }
        _ => text_width,
    };
    let in_twips = |width: Option<Measure>| match width {
        Some(Measure::Twips(width)) if width > 0 => Some(width),
        Some(Measure::Percent(share)) if share > 0 => {
            Some((i64::from(whole) * i64::from(share) / 5000) as i32)
        }
        _ => None,
    };
    let mut widths: Vec<i32> = (0..count)
        .map(|column| {
            table
                .grid
                .get(column)
                .copied()
                .unwrap_or(0)
                .clamp(0, 31_680)
        })
        .collect();
    // What cells of a single column say, and how many agree with the grid.
    let mut own = vec![0; count];
    let (mut same, mut other) = (0usize, 0usize);
    // A column is wider than its cells say when a table in a cell needs it.
    let mut is_widened = false;
    for row in &table.rows {
        let mut column = usize::from(row.props.grid_before.unwrap_or(0));
        for cell in &row.cells {
            let span = cell.props.span();
            let end = (column + span).min(count);
            if let (Some(width), true) = (in_twips(cell.props.width), column < end) {
                let grid: i64 = if span > 64 {
                    i64::from(width)
                } else {
                    widths[column..end]
                        .iter()
                        .map(|width| i64::from(*width))
                        .sum()
                };
                if (grid - i64::from(width)).abs() <= i64::from(width / 20).max(30) {
                    same += 1;
                } else {
                    other += 1;
                    is_widened |= cell.blocks.iter().any(|block| match &**block {
                        Block::Table(inner) => {
                            let inner = match inner.props.width {
                                Some(Measure::Twips(inner)) => i64::from(inner),
                                _ => inner.grid.iter().map(|width| i64::from(*width)).sum(),
                            };
                            inner > i64::from(width) && inner <= grid
                        }
                        _ => false,
                    });
                }
                if span == 1 {
                    own[column] = own[column].max(width.min(31_680));
                }
            }
            column = column.saturating_add(span);
        }
    }
    if other > same && !is_widened {
        for (width, own) in widths.iter_mut().zip(&own) {
            if *own > 0 {
                *width = *own;
            }
        }
    }
    let missing = widths.iter().filter(|width| **width == 0).count() as i32;
    if missing > 0 {
        let used: i64 = widths.iter().map(|width| i64::from(*width)).sum();
        let rest = (i64::from(whole) - used).max(0) as i32;
        let share = (rest / missing).max(200);
        for width in widths.iter_mut().filter(|width| **width == 0) {
            *width = share;
        }
    }
    let mut edge = 0i32;
    std::iter::once(0)
        .chain(widths.into_iter().map(|width| {
            edge = edge.saturating_add(width);
            edge
        }))
        .collect()
}

/// Where small text over other text is, and how large both are in half-points.
pub(crate) struct RubyLook<'a> {
    pub alignment: &'a str,
    pub size: i32,
    pub raise: i32,
    pub base_size: i32,
}

/// Small text over other text, with its element.
pub(crate) fn ruby(
    document: &Document,
    base: Vec<(Arc<str>, Arc<RunProps>)>,
    text: Vec<(Arc<str>, Arc<RunProps>)>,
    look: &RubyLook<'_>,
) -> Ruby {
    let &RubyLook {
        alignment,
        size,
        raise,
        base_size,
    } = look;
    let w = |local: &str| Element::new(Ns::W, local);
    let value = |local: &str, value: &str| {
        let mut element = w(local);
        element.set_attr(Ns::W, "val", value);
        element
    };
    let part = |local: &str, runs: &[(Arc<str>, Arc<RunProps>)]| {
        let mut part = w(local);
        for (text, props) in runs {
            let mut run = w("r");
            if let Some(props) = props.to_element(document) {
                run.push(props);
            }
            run.push(w("t").with_text(text.to_string()));
            part.push(run);
        }
        part
    };
    let props = w("rubyPr")
        .with_child(value("rubyAlign", alignment))
        .with_child(value("hps", &size.to_string()))
        .with_child(value("hpsRaise", &raise.to_string()))
        .with_child(value("hpsBaseText", &base_size.to_string()))
        .with_child(value("lid", "ja-JP"));
    let element = w("ruby")
        .with_child(props)
        .with_child(part("rt", &text))
        .with_child(part("rubyBase", &base));
    Ruby {
        element: Arc::new(element),
        base,
        text,
        alignment: alignment.into(),
        size,
        raise,
    }
}

/// The kind and the size of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PictureInfo {
    pub content_type: &'static str,
    /// EMU.
    pub width: i64,
    pub height: i64,
}

/// What the head of a picture says about it.
pub(crate) fn picture_info(data: &[u8]) -> Option<PictureInfo> {
    let info = |content_type, width: i64, height: i64| PictureInfo {
        content_type,
        width: width.clamp(0, MAX_EMU),
        height: height.clamp(0, MAX_EMU),
    };
    let pixels = |content_type, width: u32, height: u32, dots: Option<(f64, f64)>| {
        let (x, y) = dots
            .filter(|(x, y)| *x >= 10.0 && *y >= 10.0)
            .unwrap_or((96.0, 96.0));
        let emu = |size: u32, dots: f64| (f64::from(size) * EMU_PER_INCH as f64 / dots) as i64;
        info(content_type, emu(width, x), emu(height, y))
    };
    if data.starts_with(b"\x89PNG\r\n\x1A\n") {
        let (width, height) = (big(data, 16)?, big(data, 20)?);
        return Some(pixels("image/png", width, height, png_density(data)));
    }
    if data.starts_with(b"\xFF\xD8") {
        let (width, height, dots) = jpeg_size(data)?;
        return Some(pixels("image/jpeg", width, height, dots));
    }
    if data.starts_with(b"GIF8") {
        let (width, height) = (little(data, 6, 2)?, little(data, 8, 2)?);
        return Some(pixels("image/gif", width, height, None));
    }
    if data.starts_with(b"BM") {
        let (width, height) = (little(data, 18, 4)?, little(data, 22, 4)? as i32);
        let dots = |at| Some(f64::from(little(data, at, 4)?) * 0.0254);
        let dots = dots(38).zip(dots(42));
        return Some(pixels("image/bmp", width, height.unsigned_abs(), dots));
    }
    if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        let (width, height) = webp_size(data)?;
        return Some(pixels("image/webp", width, height, None));
    }
    if little(data, 0, 4) == Some(1) && data.get(40..44) == Some(b" EMF") {
        let side = |at| Some(i64::from(little(data, at, 4)? as i32));
        // The frame is in hundredths of a millimetre.
        let width = (side(32)? - side(24)?) * 360;
        let height = (side(36)? - side(28)?) * 360;
        return Some(info("image/x-emf", width, height));
    }
    if little(data, 0, 4) == Some(0x9AC6_CDD7) {
        let side = |at| Some(i64::from(little(data, at, 2)? as i16));
        let inch = i64::from(little(data, 14, 2)?).max(1);
        let width = (side(10)? - side(6)?) * EMU_PER_INCH / inch;
        let height = (side(12)? - side(8)?) * EMU_PER_INCH / inch;
        return Some(info("image/x-wmf", width, height));
    }
    if matches!(data.get(..4)?, b"\x01\x00\x09\x00" | b"\x02\x00\x09\x00") {
        return Some(info("image/x-wmf", 0, 0));
    }
    if data.starts_with(b"II*\0") || data.starts_with(b"MM\0*") {
        let (width, height) = tiff_size(data).unwrap_or((0, 0));
        return Some(pixels("image/tiff", width, height, None));
    }
    let head = &data[..data.len().min(4096)];
    let head = String::from_utf8_lossy(head);
    let start = head.find("<svg")?;
    let tag = &head[start..];
    let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
    let (width, height) = svg_size(tag);
    Some(info("image/svg+xml", width, height))
}

/// Ten metres: no page is as large.
const MAX_EMU: i64 = 360_000 * 1000;

fn big(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

fn little(data: &[u8], at: usize, size: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(size)?)?;
    let add = |sum: u32, byte: &u8| sum << 8 | u32::from(*byte);
    Some(bytes.iter().rev().fold(0, add))
}

/// Dots per inch, across and down.
type Density = (f64, f64);

/// The dots per inch a PNG picture states.
fn png_density(data: &[u8]) -> Option<Density> {
    let mut at = 8;
    while let Some(length) = big(data, at) {
        let kind = data.get(at + 4..at + 8)?;
        if kind == b"IDAT" {
            return None;
        }
        if kind == b"pHYs" {
            let metre = *data.get(at + 16)? == 1;
            let (x, y) = (big(data, at + 8)?, big(data, at + 12)?);
            return metre.then_some((f64::from(x) * 0.0254, f64::from(y) * 0.0254));
        }
        at = at.checked_add(length as usize)?.checked_add(12)?;
    }
    None
}

fn jpeg_size(data: &[u8]) -> Option<(u32, u32, Option<Density>)> {
    let pair = |at: usize| {
        let bytes = data.get(at..at + 2)?;
        Some(u32::from(bytes[0]) << 8 | u32::from(bytes[1]))
    };
    let (mut at, mut dots) = (2, None);
    loop {
        if *data.get(at)? != 0xFF {
            at += 1;
            continue;
        }
        let marker = *data.get(at + 1)?;
        match marker {
            0xFF => at += 1,
            0x01 | 0xD0..=0xD9 => at += 2,
            // The frames but for the tables among them.
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                return Some((pair(at + 7)?, pair(at + 5)?, dots));
            }
            _ => {
                if marker == 0xE0 && data.get(at + 4..at + 8) == Some(b"JFIF") {
                    let scale = match data.get(at + 11)? {
                        1 => 1.0,
                        2 => 2.54,
                        _ => 0.0,
                    };
                    let (x, y) = (pair(at + 12)?, pair(at + 14)?);
                    dots = Some((f64::from(x) * scale, f64::from(y) * scale));
                }
                at += 2 + pair(at + 2)?.max(2) as usize;
            }
        }
    }
}

fn webp_size(data: &[u8]) -> Option<(u32, u32)> {
    match data.get(12..16)? {
        b"VP8X" => Some((little(data, 24, 3)? + 1, little(data, 27, 3)? + 1)),
        b"VP8L" => {
            let bits = little(data, 21, 4)?;
            Some(((bits & 0x3FFF) + 1, (bits >> 14 & 0x3FFF) + 1))
        }
        _ => Some((little(data, 26, 2)? & 0x3FFF, little(data, 28, 2)? & 0x3FFF)),
    }
}

fn tiff_size(data: &[u8]) -> Option<(u32, u32)> {
    let is_little = data.starts_with(b"II");
    let number = |at: usize, size: usize| {
        if is_little {
            return little(data, at, size);
        }
        let bytes = data.get(at..at.checked_add(size)?)?;
        Some(
            bytes
                .iter()
                .fold(0, |sum, byte| sum << 8 | u32::from(*byte)),
        )
    };
    let start = number(4, 4)? as usize;
    let count = number(start, 2)? as usize;
    let (mut width, mut height) = (None, None);
    for index in 0..count {
        let entry = start.checked_add(2 + index * 12)?;
        let size = if number(entry + 2, 2)? == 3 { 2 } else { 4 };
        match number(entry, 2)? {
            256 => width = number(entry + 8, size),
            257 => height = number(entry + 8, size),
            _ => {}
        }
    }
    width.zip(height)
}

fn svg_size(tag: &str) -> (i64, i64) {
    let value = |name: &str| {
        let at = tag.find(&format!(" {name}="))? + name.len() + 2;
        let quote = tag[at..].chars().next()?;
        tag[at + 1..].split(quote).next()
    };
    let length = |name: &str| {
        let text = value(name)?.trim();
        match ferroui_openxml::units::emu(text) {
            Some(number) if text.ends_with(|char: char| char.is_ascii_digit()) => {
                Some(number * EMU_PER_PIXEL)
            }
            other => other,
        }
    };
    let mut frame = value("viewBox")
        .unwrap_or_default()
        .split([' ', ','])
        .filter_map(|part| part.parse::<f64>().ok())
        .map(|part| (part * EMU_PER_PIXEL as f64) as i64)
        .skip(2);
    let frame = (frame.next().unwrap_or(0), frame.next().unwrap_or(0));
    match (length("width"), length("height")) {
        (Some(width), Some(height)) => (width, height),
        (Some(width), None) if frame.0 > 0 => (
            width,
            (width as f64 * frame.1 as f64 / frame.0 as f64) as i64,
        ),
        (None, Some(height)) if frame.1 > 0 => (
            (height as f64 * frame.0 as f64 / frame.1 as f64) as i64,
            height,
        ),
        _ => frame,
    }
}

/// The file of a bitmap that came without the head of a file.
pub(crate) fn bitmap_file(data: &[u8]) -> Option<Vec<u8>> {
    let head = little(data, 0, 4)?;
    let (bits, colors, masks) = if head == 12 {
        (little(data, 10, 2)?, 0, 0)
    } else {
        let masks = if head == 40 && little(data, 16, 4)? == 3 {
            12
        } else {
            0
        };
        (little(data, 14, 2)?, little(data, 32, 4)?, masks)
    };
    let colors = match bits {
        1 | 4 | 8 if colors == 0 => 1 << bits,
        _ => colors.min(256),
    };
    let entry = if head == 12 { 3 } else { 4 };
    let start = 14 + head.min(4096) + masks + colors * entry;
    let mut file = Vec::with_capacity(data.len() + 14);
    file.extend_from_slice(b"BM");
    file.extend_from_slice(&(data.len() as u32 + 14).to_le_bytes());
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&start.to_le_bytes());
    file.extend_from_slice(data);
    Some(file)
}

/// A metafile with the head that says how large it is. `width` and `height` are in twips.
pub(crate) fn placeable_metafile(data: &[u8], width: i32, height: i32) -> Vec<u8> {
    if little(data, 0, 4) == Some(0x9AC6_CDD7) {
        return data.to_vec();
    }
    // Sides are numbers of 16 bits, so large ones are in larger units.
    let mut inch = 1440;
    let (mut width, mut height) = (width.max(1), height.max(1));
    while width > 32_000 || height > 32_000 {
        (width, height, inch) = (width / 2, height / 2, (inch / 2).max(1));
    }
    let words = [
        0xCDD7,
        0x9AC6,
        0,
        0,
        0,
        width.max(1) as u16,
        height.max(1) as u16,
        inch as u16,
        0,
        0,
    ];
    let sum = words.iter().fold(0, |sum, word| sum ^ word);
    let mut file = Vec::with_capacity(data.len() + 22);
    for word in words.iter().chain([&sum]) {
        file.extend_from_slice(&word.to_le_bytes());
    }
    file.extend_from_slice(data);
    file
}

/// The first picture of a GIF file as a PNG file, for formats that do not know the first.
pub(crate) fn gif_to_png(data: &[u8]) -> Option<Vec<u8>> {
    let flags = *data.get(10)?;
    let table = |flags: u8| 3 * (2usize << (flags & 7));
    let mut at = 13;
    let mut palette: &[u8] = &[];
    if flags & 0x80 != 0 {
        palette = data.get(at..at + table(flags))?;
        at += table(flags);
    }
    let mut clear = None;
    loop {
        match *data.get(at)? {
            // An extension; the one of pictures names the colour that is not seen.
            0x21 => {
                if data.get(at + 1) == Some(&0xF9) && data.get(at + 3)? & 1 != 0 {
                    clear = data.get(at + 6).copied();
                }
                at += 2;
                while let Some(length) = data.get(at).filter(|length| **length != 0) {
                    at += usize::from(*length) + 1;
                }
                at += 1;
            }
            0x2C => break,
            _ => return None,
        }
    }
    let side = |offset: usize| little(data, at + offset, 2).map(|side| side as usize);
    let (width, height) = (side(5)?, side(7)?);
    let flags = *data.get(at + 9)?;
    at += 10;
    if flags & 0x80 != 0 {
        palette = data.get(at..at + table(flags))?;
        at += table(flags);
    }
    if width == 0 || height == 0 || width * height > 1 << 26 || palette.is_empty() {
        return None;
    }
    let size = u32::from(*data.get(at)?);
    at += 1;
    let mut packed = Vec::new();
    while let Some(length) = data.get(at).filter(|length| **length != 0) {
        let end = (at + 1 + usize::from(*length)).min(data.len());
        packed.extend_from_slice(&data[at + 1..end]);
        at = end;
    }
    let pixels = unpack_gif(&packed, size, width * height)?;
    // The rows come in four passes where the picture is interlaced.
    let order: Vec<usize> = if flags & 0x40 != 0 {
        [(0, 8), (4, 8), (2, 4), (1, 2)]
            .into_iter()
            .flat_map(|(first, step)| (first..height).step_by(step))
            .collect()
    } else {
        (0..height).collect()
    };
    let mut rows = vec![0; (width + 1) * height];
    for (from, to) in order.into_iter().enumerate() {
        let row = &mut rows[to * (width + 1) + 1..(to + 1) * (width + 1)];
        row.copy_from_slice(&pixels[from * width..(from + 1) * width]);
    }
    let mut alpha = vec![255; palette.len() / 3];
    if let Some(alpha) = clear.and_then(|index| alpha.get_mut(usize::from(index))) {
        *alpha = 0;
    }
    let mut head = Vec::new();
    head.extend((width as u32).to_be_bytes());
    head.extend((height as u32).to_be_bytes());
    head.extend([8, 3, 0, 0, 0]);
    // A PNG file does not have to be compressed.
    let mut stream = vec![0x78, 0x01];
    let count = rows.len().div_ceil(0xFFFF);
    for (index, part) in rows.chunks(0xFFFF).enumerate() {
        let length = part.len() as u16;
        stream.push(u8::from(index + 1 == count));
        stream.extend(length.to_le_bytes());
        stream.extend((!length).to_le_bytes());
        stream.extend_from_slice(part);
    }
    stream.extend(adler(&rows).to_be_bytes());
    let mut png = b"\x89PNG\r\n\x1A\n".to_vec();
    for (name, content) in [
        (b"IHDR", &*head),
        (b"PLTE", palette),
        (b"tRNS", &*alpha),
        (b"IDAT", &*stream),
        (b"IEND", &[]),
    ] {
        png.extend((content.len() as u32).to_be_bytes());
        let start = png.len();
        png.extend_from_slice(name);
        png.extend_from_slice(content);
        let sum = crc(&png[start..]);
        png.extend(sum.to_be_bytes());
    }
    Some(png)
}

/// The numbers of the colours of `count` pixels.
fn unpack_gif(packed: &[u8], size: u32, count: usize) -> Option<Vec<u8>> {
    if !(1..=11).contains(&size) {
        return None;
    }
    let clear = 1usize << size;
    // Each entry is an earlier one and a byte more.
    let mut before = vec![0u16; 4096];
    let mut last = vec![0u8; 4096];
    let mut pixels: Vec<u8> = Vec::with_capacity(count);
    let (mut next, mut width) = (clear + 2, size + 1);
    let (mut bits, mut held) = (0u32, 0u32);
    let mut old: Option<usize> = None;
    let mut first = 0;
    let mut stack = Vec::new();
    let mut bytes = packed.iter();
    while pixels.len() < count {
        while held < width {
            let Some(byte) = bytes.next() else {
                // What is missing is shown in the first colour.
                pixels.resize(count, 0);
                return Some(pixels);
            };
            bits |= u32::from(*byte) << held;
            held += 8;
        }
        let code = (bits & ((1 << width) - 1)) as usize;
        bits >>= width;
        held -= width;
        if code == clear {
            (next, width, old) = (clear + 2, size + 1, None);
            continue;
        }
        if code == clear + 1 {
            pixels.resize(count, 0);
            break;
        }
        let Some(previous) = old else {
            first = code.min(clear - 1) as u8;
            pixels.push(first);
            old = Some(usize::from(first));
            continue;
        };
        let mut entry = code;
        if code >= next {
            stack.push(first);
            entry = previous;
        }
        while entry >= clear {
            stack.push(last[entry]);
            entry = usize::from(before[entry]);
        }
        first = entry as u8;
        stack.push(first);
        pixels.extend(stack.drain(..).rev());
        if next < 4096 {
            (before[next], last[next]) = (previous as u16, first);
            next += 1;
            if next == 1 << width && width < 12 {
                width += 1;
            }
        }
        old = Some(code.min(next - 1));
    }
    pixels.truncate(count);
    Some(pixels)
}

fn crc(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |sum: u32, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            if sum & 1 != 0 {
                sum >> 1 ^ 0xEDB8_8320
            } else {
                sum >> 1
            }
        })
    })
}

fn adler(data: &[u8]) -> u32 {
    let (mut one, mut two) = (1u32, 0u32);
    for part in data.chunks(5000) {
        for byte in part {
            one += u32::from(*byte);
            two += one;
        }
        (one, two) = (one % 65_521, two % 65_521);
    }
    two << 16 | one
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_say_their_sizes() {
        let mut png =
            b"\x89PNG\r\n\x1A\n\0\0\0\rIHDR\0\0\0\x60\0\0\0\x30\x08\x06\0\0\0....".to_vec();
        let known = picture_info(&png).unwrap();
        assert_eq!(known.content_type, "image/png");
        assert_eq!((known.width, known.height), (914_400, 457_200));
        png.extend_from_slice(b"\0\0\0\x09pHYs\0\0\x1E\xC2\0\0\x1E\xC2\x01....");
        let dense = picture_info(&png).unwrap();
        // 200 points in an inch.
        assert!((dense.width - 438_912).abs() < 400, "{}", dense.width);
        let jpeg = b"\xFF\xD8\xFF\xE0\0\x10JFIF\0\x01\x01\x01\0\x48\0\x48\0\0\xFF\xC0\0\x11\x08\0\x24\0\x48\x03";
        let known = picture_info(jpeg).unwrap();
        assert_eq!((known.width, known.height), (914_400, 457_200));
        let svg =
            br#"<?xml version="1.0"?><svg xmlns="x" viewBox="0 0 96 48" width="1in"><g/></svg>"#;
        let known = picture_info(svg).unwrap();
        assert_eq!((known.width, known.height), (914_400, 457_200));
        for end in 0..jpeg.len() {
            picture_info(&jpeg[..end]);
        }
        for end in 0..png.len() {
            picture_info(&png[..end]);
        }
        assert_eq!(picture_info(b"plain text"), None);
    }

    #[test]
    fn metafiles_get_a_head() {
        let file = placeable_metafile(b"\x01\x00\x09\x00", 1440, 720);
        let known = picture_info(&file).unwrap();
        assert_eq!((known.width, known.height), (914_400, 457_200));
    }
}
