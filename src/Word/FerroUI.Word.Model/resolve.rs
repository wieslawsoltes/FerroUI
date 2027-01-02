//! The formatting that the defaults, the styles, the lists and the direct properties give
//! together.

use crate::props::*;
use crate::{Document, Numbering, Settings, Str, StyleKind, Styles, Theme};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use std::cell::RefCell;
use std::hash::Hash;
use std::sync::Arc;

/// Computes effective properties. It keeps what it computed, so there is one for as long as the
/// styles, the lists, the settings and the theme of a document stay the same
/// ([`is_for`](Self::is_for)).
pub struct Resolver {
    styles: Arc<Styles>,
    numbering: Arc<Numbering>,
    settings: Arc<Settings>,
    theme: Arc<Theme>,
    default_paragraph: Str,
    /// The properties of a style with those it is based on, by kind.
    chains: RefCell<FxHashMap<(Str, bool), Arc<Chain>>>,
    paragraphs: RefCell<FxHashMap<ParagraphKey, Arc<ParagraphFormat>>>,
    runs: RefCell<Runs>,
    cells: RefCell<FxHashMap<CellKey, Arc<CellFormat>>>,
    outlined: RefCell<FxHashMap<(usize, u8, bool), Arc<ParagraphFormat>>>,
}

/// Twips from one level of an outline to the next.
const OUTLINE_STEP: i32 = 360;

/// The properties of text by the address of the format of its paragraph and its own.
type Runs = FxHashMap<(usize, Arc<RunProps>), Arc<RunProps>>;
type ParagraphKey = (Arc<ParagraphProps>, usize);

#[derive(Default)]
struct Chain {
    paragraph: ParagraphProps,
    run: RunProps,
}

/// The effective properties of a paragraph, and what its runs start from.
#[derive(Debug)]
pub struct ParagraphFormat {
    /// The properties with those of the styles and the list. Absent ones have the usual value.
    pub props: ParagraphProps,
    /// The list and the level of the paragraph.
    pub list: Option<(i32, u8)>,
    /// The properties of text without any of its own.
    base: RunProps,
    /// The switches that the styles of the table and of the paragraph turn on together.
    toggles: Toggles,
    /// Keeps the properties of the table alive, whose address is a key.
    cell: Option<Arc<CellFormat>>,
}

impl ParagraphFormat {
    /// What the table style gives the cell the paragraph is in.
    pub fn cell(&self) -> Option<&Arc<CellFormat>> {
        self.cell.as_ref()
    }
}

/// The properties a table style gives a cell, by its place in the table.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CellFormat {
    pub paragraph: ParagraphProps,
    pub run: RunProps,
    pub cell: CellProps,
    pub row: RowProps,
}

/// Where a cell is in its table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CellPlace {
    pub row: usize,
    pub rows: usize,
    /// The first and the last column of the grid the cell covers.
    pub column: usize,
    pub last_column: usize,
    pub columns: usize,
}

#[derive(PartialEq, Eq, Hash)]
struct CellKey {
    style: Str,
    parts: SmallVec<[(TablePart, [bool; 4]); 8]>,
}

/// The properties that two styles turn off again when both turn them on.
type Toggles = [bool; 12];

fn toggles(props: &RunProps) -> [Option<bool>; 12] {
    [
        props.bold,
        props.bold_complex,
        props.italic,
        props.italic_complex,
        props.caps,
        props.small_caps,
        props.strike,
        props.outline,
        props.shadow,
        props.emboss,
        props.imprint,
        props.vanish,
    ]
}

fn set_toggles(props: &mut RunProps, values: [Option<bool>; 12]) {
    let fields = [
        &mut props.bold,
        &mut props.bold_complex,
        &mut props.italic,
        &mut props.italic_complex,
        &mut props.caps,
        &mut props.small_caps,
        &mut props.strike,
        &mut props.outline,
        &mut props.shadow,
        &mut props.emboss,
        &mut props.imprint,
        &mut props.vanish,
    ];
    for (field, value) in fields.into_iter().zip(values) {
        if value.is_some() {
            *field = value;
        }
    }
}

fn flip(on: &mut Toggles, style: &RunProps) {
    for (on, style) in on.iter_mut().zip(toggles(style)) {
        *on ^= style == Some(true);
    }
}

impl Resolver {
    pub fn new(document: &Document) -> Self {
        let default_paragraph = document.styles.default_style(StyleKind::Paragraph);
        Self {
            styles: document.styles.clone(),
            numbering: document.numbering.clone(),
            settings: document.settings.clone(),
            theme: document.theme.clone(),
            default_paragraph: default_paragraph
                .map(|style| style.id.clone())
                .unwrap_or_default(),
            chains: RefCell::default(),
            paragraphs: RefCell::default(),
            runs: RefCell::default(),
            cells: RefCell::default(),
            outlined: RefCell::default(),
        }
    }

    /// Whether the styles, the lists, the settings and the theme of a document are still those
    /// the properties were computed from.
    pub fn is_for(&self, document: &Document) -> bool {
        Arc::ptr_eq(&self.styles, &document.styles)
            && Arc::ptr_eq(&self.numbering, &document.numbering)
            && Arc::ptr_eq(&self.settings, &document.settings)
            && Arc::ptr_eq(&self.theme, &document.theme)
    }

    pub fn styles(&self) -> &Arc<Styles> {
        &self.styles
    }

    pub fn numbering(&self) -> &Arc<Numbering> {
        &self.numbering
    }

    pub fn settings(&self) -> &Arc<Settings> {
        &self.settings
    }

    pub fn theme(&self) -> &Arc<Theme> {
        &self.theme
    }

    /// The style of a paragraph: its own, or the default one.
    pub fn paragraph_style<'s>(&'s self, props: &'s ParagraphProps) -> &'s Str {
        let own = props.style.as_ref().filter(|id| {
            self.styles
                .get(id)
                .is_some_and(|style| style.kind == StyleKind::Paragraph)
        });
        own.unwrap_or(&self.default_paragraph)
    }

    /// The properties of a style with those it is based on. `listed` says whether the indents of
    /// the list of the style count.
    fn chain(&self, id: &Str, listed: bool) -> Arc<Chain> {
        if let Some(known) = self.chains.borrow().get(&(id.clone(), listed)) {
            return known.clone();
        }
        let mut chain = Chain::default();
        for style in self.styles.chain(id).into_iter().rev() {
            let props = &style.props.paragraph;
            if let Some(list) = props.list.filter(|_| listed) {
                // A style that numbers its paragraphs is at the level that names it.
                let number = list
                    .list
                    .or(chain.paragraph.list.and_then(|below| below.list));
                let level = list
                    .level
                    .or_else(|| number.and_then(|number| self.level_of_style(number, &style.id)));
                let list = ListRef {
                    list: number,
                    level: level.or(Some(0)),
                };
                self.apply_level(&mut chain.paragraph, list);
                chain.paragraph.apply_over(props);
                chain.paragraph.list = Some(list);
            } else {
                chain.paragraph.apply_over(props);
            }
            chain.run.apply(&style.props.run);
        }
        let chain = Arc::new(chain);
        self.chains
            .borrow_mut()
            .insert((id.clone(), listed), chain.clone());
        chain
    }

    fn level_of_style(&self, list: i32, style: &Str) -> Option<u8> {
        let list = self.numbering.list(list)?;
        let definition = self.numbering.definition_of(list, &self.styles)?;
        definition
            .levels
            .iter()
            .find(|level| level.style.as_ref() == Some(style))
            .map(|level| level.level)
    }

    fn apply_level(&self, props: &mut ParagraphProps, list: ListRef) {
        let Some(number) = list.list.filter(|number| *number != 0) else {
            return;
        };
        if let Some((level, _)) =
            self.numbering
                .level(number, list.level.unwrap_or(0), &self.styles)
        {
            props.apply_over(&level.paragraph);
        }
    }

    /// The effective properties of a paragraph, in a cell of a table or outside of one.
    pub fn paragraph(
        &self,
        props: &Arc<ParagraphProps>,
        cell: Option<&Arc<CellFormat>>,
    ) -> Arc<ParagraphFormat> {
        let address = cell.map_or(0, |cell| Arc::as_ptr(cell) as usize);
        let key = (props.clone(), address);
        if let Some(known) = self.paragraphs.borrow().get(&key) {
            return known.clone();
        }
        let style = self.paragraph_style(props);
        // A paragraph that leaves the list of its style leaves its indents too.
        let listed = props.list.is_none_or(|list| list.list != Some(0));
        let chain = self.chain(style, listed);
        let mut resolved = ParagraphProps::clone(&self.styles.paragraph_defaults);
        if let Some(cell) = cell {
            resolved.apply_over(&cell.paragraph);
        }
        resolved.apply_over(&chain.paragraph);
        let own = props.list.map(|list| {
            let below = chain.paragraph.list.unwrap_or_default();
            ListRef {
                list: list.list.or(below.list),
                level: list.level.or(below.level),
            }
        });
        if let Some(list) = own {
            self.apply_level(&mut resolved, list);
        }
        resolved.apply_over(props);
        if own.is_some() {
            resolved.list = own;
        }
        let list = resolved.list.and_then(|list| {
            let number = list.list.filter(|number| *number != 0)?;
            self.numbering.list(number)?;
            Some((number, list.level.unwrap_or(0).min(8)))
        });

        let mut base = RunProps::clone(&self.styles.run_defaults);
        let defaults = toggles(&base);
        let mut on = Toggles::default();
        if let Some(cell) = cell {
            base.apply(&cell.run);
            flip(&mut on, &cell.run);
        }
        base.apply(&chain.run);
        flip(&mut on, &chain.run);
        set_toggles(
            &mut base,
            std::array::from_fn(|index| Some(on[index] || defaults[index] == Some(true))),
        );
        let format = Arc::new(ParagraphFormat {
            props: resolved,
            list,
            base,
            toggles: on,
            cell: cell.cloned(),
        });
        self.paragraphs.borrow_mut().insert(key, format.clone());
        format
    }

    /// The format of a paragraph in an outline, where it is indented by its depth and has nothing
    /// of its own beside the look of its text. That is the usual one too where the outline is
    /// `plain`.
    pub fn outlined(
        &self,
        format: &Arc<ParagraphFormat>,
        depth: u8,
        plain: bool,
    ) -> Arc<ParagraphFormat> {
        // The formats stay in the resolver, so their addresses are good for a key.
        let key = (Arc::as_ptr(format) as usize, depth, plain);
        if let Some(known) = self.outlined.borrow().get(&key) {
            return known.clone();
        }
        let usual = plain.then(|| self.paragraph(&Arc::default(), None));
        let look = usual.as_ref().unwrap_or(format);
        // A number or a bullet stands where other text begins.
        let hanging = format.list.map_or(0, |_| OUTLINE_STEP);
        let outlined = Arc::new(ParagraphFormat {
            props: ParagraphProps {
                list: format.props.list,
                outline_level: format.props.outline_level,
                right_to_left: format.props.right_to_left,
                indent_start: Some((i32::from(depth) + 1) * OUTLINE_STEP + hanging),
                first_line: Some(-hanging),
                ..ParagraphProps::default()
            },
            list: format.list,
            base: look.base.clone(),
            toggles: look.toggles,
            cell: None,
        });
        self.outlined.borrow_mut().insert(key, outlined.clone());
        outlined
    }

    /// The effective properties of text in a paragraph.
    pub fn run(&self, props: &Arc<RunProps>, paragraph: &Arc<ParagraphFormat>) -> Arc<RunProps> {
        let key = (Arc::as_ptr(paragraph) as usize, props.clone());
        if let Some(known) = self.runs.borrow().get(&key) {
            return known.clone();
        }
        let mut resolved = paragraph.base.clone();
        let style = props.style.as_ref().filter(|id| {
            self.styles
                .get(id)
                .is_some_and(|style| style.kind == StyleKind::Character)
        });
        if let Some(style) = style {
            let chain = self.chain(style, true);
            resolved.apply(&chain.run);
            let defaults = toggles(&self.styles.run_defaults);
            let mut on = paragraph.toggles;
            flip(&mut on, &chain.run);
            set_toggles(
                &mut resolved,
                std::array::from_fn(|index| Some(on[index] || defaults[index] == Some(true))),
            );
        }
        resolved.apply(props);
        let resolved = Arc::new(resolved);
        self.runs.borrow_mut().insert(key, resolved.clone());
        resolved
    }

    /// The properties of the number of a paragraph: those of its mark, and those of the level.
    pub fn number(
        &self,
        mark: &Arc<RunProps>,
        paragraph: &Arc<ParagraphFormat>,
    ) -> Option<Arc<RunProps>> {
        let (list, level) = paragraph.list?;
        let (level, _) = self.numbering.level(list, level, &self.styles)?;
        let mut props = RunProps::clone(&self.run(mark, paragraph));
        // An underlined paragraph does not underline its number.
        props.underline = None;
        props.apply(&level.run);
        Some(Arc::new(props))
    }

    /// The properties of a table with those of its style.
    pub fn table(&self, props: &TableProps) -> TableProps {
        let mut resolved = TableProps::default();
        for style in self.table_styles(props) {
            resolved.apply_over(&style.props.table);
        }
        resolved.apply_over(props);
        resolved
    }

    fn table_styles(&self, props: &TableProps) -> Vec<&Arc<crate::Style>> {
        let id = props.style.as_ref().filter(|id| {
            self.styles
                .get(id)
                .is_some_and(|style| style.kind == StyleKind::Table)
        });
        let id = id.or_else(|| {
            self.styles
                .default_style(StyleKind::Table)
                .map(|style| &style.id)
        });
        let mut chain = id.map(|id| self.styles.chain(id)).unwrap_or_default();
        chain.reverse();
        chain
    }

    /// What the style of a table gives a cell. `table` are the properties [`table`](Self::table)
    /// returns.
    pub fn cell(&self, table: &TableProps, place: CellPlace) -> Arc<CellFormat> {
        let look = table.look.unwrap_or(TableLook {
            first_row: false,
            first_column: false,
            no_row_bands: true,
            ..TableLook::default()
        });
        let key = CellKey {
            style: table.style.clone().unwrap_or_default(),
            parts: parts_of(table, &look, place),
        };
        if let Some(known) = self.cells.borrow().get(&key) {
            return known.clone();
        }
        let mut format = CellFormat::default();
        let chain = self.table_styles(table);
        for style in &chain {
            format.paragraph.apply_over(&style.props.paragraph);
            format.run.apply(&style.props.run);
            format.cell.apply_over(&style.props.cell);
            format.row.apply(&style.props.row);
        }
        for (part, edges) in &key.parts {
            for props in chain.iter().filter_map(|style| style.part(*part)) {
                format.paragraph.apply_over(&props.paragraph);
                format.run.apply(&props.run);
                let mut cell = CellProps::clone(&props.cell);
                let borders = cell.borders.as_deref().or(props.table.borders.as_deref());
                cell.borders = borders.map(|borders| Arc::new(borders_at(borders, *edges)));
                if cell.margins.is_none() {
                    cell.margins = props.table.cell_margins;
                }
                if cell.shading.is_none() {
                    cell.shading = props.table.shading;
                }
                format.cell.apply_over(&cell);
                format.row.apply(&props.row);
            }
        }
        let format = Arc::new(format);
        self.cells.borrow_mut().insert(key, format.clone());
        format
    }

    /// What the style of a table gives the cell of a row. `props` are the properties
    /// [`table`](Self::table) returns.
    pub fn cell_of(
        &self,
        table: &crate::Table,
        props: &TableProps,
        row: usize,
        cell: usize,
    ) -> Arc<CellFormat> {
        let column = table.column_of(row, cell);
        let span = table.rows[row].cells[cell].props.span();
        let place = CellPlace {
            row,
            rows: table.rows.len(),
            column,
            last_column: column + span - 1,
            columns: table.column_count(),
        };
        self.cell(props, place)
    }

    /// The effective properties of the paragraph at the end of a way through a story.
    pub fn paragraph_in(&self, story: &crate::Story, path: &crate::Path) -> Arc<ParagraphFormat> {
        let cell = path.table().and_then(|(table_path, row, cell)| {
            let table = story.table(&table_path)?;
            Some(self.cell_of(table, &self.table(&table.props), row, cell))
        });
        let empty = Arc::default();
        let props = story
            .paragraph(path)
            .map_or(&empty, |paragraph| &paragraph.props);
        self.paragraph(props, cell.as_ref())
    }

    /// The red, green and blue of a colour; nothing for the automatic one.
    pub fn rgb(&self, color: &Color) -> Option<[u8; 3]> {
        match color {
            Color::Auto => None,
            Color::Rgb(rgb) => Some(*rgb),
            Color::Theme {
                color: ThemeColor::None,
                rgb,
                ..
            } => Some(*rgb),
            Color::Theme {
                color,
                tint,
                shade,
                rgb,
            } => {
                let base = self
                    .theme
                    .color(self.settings.color_mapping(*color))
                    .unwrap_or(*rgb);
                Some(tint_and_shade(base, *tint, *shade))
            }
        }
    }

    /// The colour a shading shows; nothing where it leaves the ground as it is.
    pub fn shade(&self, shading: &Shading) -> Option<[u8; 3]> {
        let density = shading.pattern.density();
        if density == 0 {
            return self.rgb(&shading.fill);
        }
        let over = self.rgb(&shading.color).unwrap_or([0, 0, 0]);
        let under = self.rgb(&shading.fill).unwrap_or([255, 255, 255]);
        Some(std::array::from_fn(|index| {
            ((u32::from(over[index]) * density + u32::from(under[index]) * (1000 - density) + 500)
                / 1000) as u8
        }))
    }

    /// The name of a font.
    pub fn font(&self, font: &FontRef) -> Str {
        match font {
            FontRef::Name(name) => name.clone(),
            FontRef::Theme(font) => self.theme.font(*font, self.settings.theme_font_languages()),
        }
    }
}

/// Lightens and darkens a colour as the word processor does: in the lightness of the colour.
pub fn tint_and_shade(rgb: [u8; 3], tint: Option<u8>, shade: Option<u8>) -> [u8; 3] {
    if tint.is_none() && shade.is_none() {
        return rgb;
    }
    let (hue, saturation, mut lightness) = to_hsl(rgb);
    if let Some(shade) = shade {
        lightness *= f64::from(shade) / 255.0;
    }
    if let Some(tint) = tint {
        let tint = f64::from(tint) / 255.0;
        lightness = lightness * tint + (1.0 - tint);
    }
    from_hsl(hue, saturation, lightness)
}

pub(crate) fn to_hsl(rgb: [u8; 3]) -> (f64, f64, f64) {
    let [red, green, blue] = rgb.map(|part| f64::from(part) / 255.0);
    let (max, min) = (red.max(green).max(blue), red.min(green).min(blue));
    let lightness = (max + min) / 2.0;
    let range = max - min;
    if range == 0.0 {
        return (0.0, 0.0, lightness);
    }
    let saturation = range / (1.0 - (2.0 * lightness - 1.0).abs());
    let hue = if max == red {
        ((green - blue) / range).rem_euclid(6.0)
    } else if max == green {
        (blue - red) / range + 2.0
    } else {
        (red - green) / range + 4.0
    };
    (hue * 60.0, saturation, lightness)
}

pub(crate) fn from_hsl(hue: f64, saturation: f64, lightness: f64) -> [u8; 3] {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let second = chroma * (1.0 - ((hue / 60.0).rem_euclid(2.0) - 1.0).abs());
    let low = lightness - chroma / 2.0;
    let parts = match (hue / 60.0) as u32 {
        0 => [chroma, second, 0.0],
        1 => [second, chroma, 0.0],
        2 => [0.0, chroma, second],
        3 => [0.0, second, chroma],
        4 => [second, 0.0, chroma],
        _ => [chroma, 0.0, second],
    };
    parts.map(|part| ((part + low) * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// The parts of a table style a cell is in, from the weakest to the strongest, each with the
/// edges of the part the cell touches: top, left, bottom, right.
fn parts_of(
    table: &TableProps,
    look: &TableLook,
    place: CellPlace,
) -> SmallVec<[(TablePart, [bool; 4]); 8]> {
    let mut parts = SmallVec::new();
    let CellPlace {
        row,
        rows,
        column,
        last_column,
        columns,
    } = place;
    let (top, left) = (row == 0, column == 0);
    let (bottom, right) = (row + 1 == rows, last_column + 1 >= columns);
    let first_row = look.first_row && top;
    let last_row = look.last_row && bottom && !first_row;
    let first_column = look.first_column && left;
    let last_column_on = look.last_column && right && !first_column;
    if !look.no_column_bands && !first_column && !last_column_on {
        let size = usize::from(table.column_band_size.unwrap_or(1).max(1));
        let first = usize::from(look.first_column);
        let end = columns - usize::from(look.last_column).min(columns);
        let at = column - first.min(column);
        let part = if (at / size).is_multiple_of(2) {
            TablePart::Band1Vertical
        } else {
            TablePart::Band2Vertical
        };
        parts.push((
            part,
            [
                row == usize::from(look.first_row),
                at % size == 0,
                bottom,
                (at % size) + (last_column - column) + 1 >= size || last_column + 1 >= end,
            ],
        ));
    }
    if !look.no_row_bands && !first_row && !last_row {
        let size = usize::from(table.row_band_size.unwrap_or(1).max(1));
        let first = usize::from(look.first_row);
        let end = rows - usize::from(look.last_row).min(rows);
        let at = row - first.min(row);
        let part = if (at / size).is_multiple_of(2) {
            TablePart::Band1Horizontal
        } else {
            TablePart::Band2Horizontal
        };
        parts.push((
            part,
            [
                at % size == 0,
                left,
                at % size + 1 == size || row + 1 == end,
                right,
            ],
        ));
    }
    if first_column {
        parts.push((TablePart::FirstColumn, [top, true, bottom, true]));
    }
    if last_column_on {
        parts.push((TablePart::LastColumn, [top, true, bottom, true]));
    }
    if first_row {
        parts.push((TablePart::FirstRow, [true, left, true, right]));
    }
    if last_row {
        parts.push((TablePart::LastRow, [true, left, true, right]));
    }
    let corner = match (first_row, last_row, first_column, last_column_on) {
        (true, _, true, _) => Some(TablePart::NorthWestCell),
        (true, _, _, true) => Some(TablePart::NorthEastCell),
        (_, true, true, _) => Some(TablePart::SouthWestCell),
        (_, true, _, true) => Some(TablePart::SouthEastCell),
        _ => None,
    };
    parts.extend(corner.map(|corner| (corner, [true; 4])));
    parts
}

/// The borders a cell has of those of a part: the outer ones at the edges of the part, the inner
/// ones between its cells.
pub fn borders_at(borders: &TableBorders, edges: [bool; 4]) -> TableBorders {
    let pick = |edge: bool, outer: &Option<Border>, inner: &Option<Border>| {
        if edge {
            outer.clone()
        } else {
            inner.clone()
        }
    };
    TableBorders {
        top: pick(edges[0], &borders.top, &borders.inside_h),
        left: pick(edges[1], &borders.left, &borders.inside_v),
        bottom: pick(edges[2], &borders.bottom, &borders.inside_h),
        right: pick(edges[3], &borders.right, &borders.inside_v),
        inside_h: None,
        inside_v: None,
        down: borders.down.clone(),
        up: borders.up.clone(),
    }
}

/// The numbers of the lists while a story is read from its start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListCounters {
    /// The last number of each level by the definition of the list.
    counts: Vec<(i32, [Option<i32>; 9])>,
    /// The lists that were used, so each starts over only once.
    used: Vec<i32>,
}

impl ListCounters {
    /// Counts a paragraph of a list and returns the numbers of all levels up to its own.
    pub fn count(
        &mut self,
        resolver: &Resolver,
        list: i32,
        level: u8,
    ) -> Option<SmallVec<[i32; 9]>> {
        let numbering = &resolver.numbering;
        let found = numbering.list(list)?;
        let definition = numbering.definition_of(found, &resolver.styles)?.id;
        let index = self
            .counts
            .iter()
            .position(|(known, _)| *known == definition)
            .unwrap_or_else(|| {
                self.counts.push((definition, [None; 9]));
                self.counts.len() - 1
            });
        let counts = &mut self.counts[index].1;
        if !self.used.contains(&list) {
            self.used.push(list);
            for change in found
                .overrides
                .iter()
                .filter(|change| change.start.is_some())
            {
                if let Some(count) = counts.get_mut(usize::from(change.level)) {
                    *count = None;
                }
            }
        }
        let start = |level: usize| {
            numbering
                .level(list, level as u8, &resolver.styles)
                .map_or(1, |(_, start)| start)
        };
        let level = usize::from(level.min(8));
        for (above, count) in counts.iter_mut().enumerate().take(level) {
            count.get_or_insert_with(|| start(above));
        }
        counts[level] =
            Some(counts[level].map_or_else(|| start(level), |count| count.saturating_add(1)));
        for (below, count) in counts.iter_mut().enumerate().skip(level + 1) {
            let restart = numbering
                .level(list, below as u8, &resolver.styles)
                .and_then(|(level, _)| level.restart);
            // A level starts again after the one above, or after the one it names.
            if restart.is_none_or(|restart| level < usize::try_from(restart).unwrap_or(0)) {
                *count = None;
            }
        }
        Some(
            counts[..=level]
                .iter()
                .map(|count| count.unwrap_or(0))
                .collect(),
        )
    }

    /// Counts a paragraph and returns the text of its number.
    pub fn label(&mut self, resolver: &Resolver, list: i32, level: u8) -> Option<String> {
        let numbers = self.count(resolver, list, level)?;
        Some(label(resolver, list, level, &numbers))
    }
}

/// The text of the number of a paragraph.
pub fn label(resolver: &Resolver, list: i32, level: u8, numbers: &[i32]) -> String {
    let Some((own, _)) = resolver.numbering.level(list, level, &resolver.styles) else {
        return String::new();
    };
    if own.format == NumberFormat::Bullet {
        return own.text.to_string();
    }
    let mut text = String::new();
    let mut rest = own.text.chars();
    while let Some(char) = rest.next() {
        let digit = (char == '%')
            .then(|| rest.clone().next())
            .flatten()
            .and_then(|digit| digit.to_digit(10));
        let Some(index) = digit
            .filter(|digit| *digit > 0)
            .map(|digit| digit as usize - 1)
        else {
            text.push(char);
            continue;
        };
        rest.next();
        let Some(&number) = numbers.get(index) else {
            continue;
        };
        let (format, custom) = match resolver
            .numbering
            .level(list, index as u8, &resolver.styles)
        {
            Some((other, _)) if !own.legal || index == usize::from(level) => {
                (other.format, other.custom_format.as_deref())
            }
            _ => (NumberFormat::Decimal, None),
        };
        text.push_str(&crate::numbers::format(number, format, custom, None));
    }
    text
}
