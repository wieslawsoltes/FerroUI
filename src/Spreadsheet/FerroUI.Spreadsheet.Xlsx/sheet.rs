//! A worksheet part, without its cells.

use crate::cells::{read_cells, CellContext, CellExtras, CellWriter};
use crate::conditional::{read_conditional_formats, write_conditional_formats};
use crate::controls::{unwrap_list, wrap_list};
use crate::filters::{read_auto_filter, write_auto_filter};
use crate::names::Named;
use crate::sparklines::{read_sparklines, write_sparklines};
use crate::styles::{read_color, write_color, Dxfs};
use crate::text::{
    decode_text, encode_text, formula_of, number_text, range_text, ranges_text, text_element, Attributes, Build, XM,
};
use ferroui_openxml::xml::{decode, Node, Reader};
use ferroui_openxml::{rel, Element, Error, Ns, Relationships, Result, SmallStr};
use ferroui_spreadsheet_core::filter::AutoFilter;
use ferroui_spreadsheet_core::page::{HeaderFooter, PageSetup, PrintComments, PrintErrors};
use ferroui_spreadsheet_core::problems::{IgnoredProblems, Problem, ProblemSet};
use ferroui_spreadsheet_core::validation::{ComparisonOperator, DataValidation, ErrorStyle, ValidationKind};
use ferroui_spreadsheet_core::worksheet::{
    AllowedRange, AxisEntry, Hyperlink, PasswordHash, Scenario, SheetKind, SheetProtection, SheetView, Split, ViewMode,
    DEFAULT_COLUMN_WIDTH,
};
use ferroui_spreadsheet_core::{CellRef, Color, ErrorKind, RangeRef, StyleId, Worksheet, MAX_COLUMNS, MAX_ROWS};
use std::sync::Arc;

/// The children of a worksheet in the order a file has to have them in.
const ORDER: [&str; 39] = [
    "sheetPr",
    "dimension",
    "sheetViews",
    "sheetFormatPr",
    "cols",
    "sheetData",
    "sheetCalcPr",
    "sheetProtection",
    "protectedRanges",
    "scenarios",
    "autoFilter",
    "sortState",
    "dataConsolidate",
    "customSheetViews",
    "mergeCells",
    "phoneticPr",
    "conditionalFormatting",
    "dataValidations",
    "hyperlinks",
    "printOptions",
    "pageMargins",
    "pageSetup",
    "headerFooter",
    "rowBreaks",
    "colBreaks",
    "customProperties",
    "cellWatches",
    "ignoredErrors",
    "smartTags",
    "drawing",
    "legacyDrawing",
    "legacyDrawingHF",
    "drawingHF",
    "picture",
    "oleObjects",
    "controls",
    "webPublishItems",
    "tableParts",
    "extLst",
];

/// What a chart sheet has of them.
const CHART_SHEET: [&str; 14] = [
    "sheetPr",
    "sheetViews",
    "sheetProtection",
    "customSheetViews",
    "pageMargins",
    "pageSetup",
    "headerFooter",
    "drawing",
    "legacyDrawing",
    "legacyDrawingHF",
    "drawingHF",
    "picture",
    "webPublishItems",
    "extLst",
];

const CONDITIONAL_FORMATS: &str = "{78C0D931-6437-407d-A8EE-F0AAD7539E65}";
const VALIDATIONS: &str = "{CCE6A557-97BC-4b89-ADB6-D9C93CAAB3DF}";
const SPARKLINES: &str = "{05C60535-1F16-4fd2-B633-F4F36F0B64E0}";

/// A worksheet part as it was read, without what the model has of it.
#[derive(Clone, Debug, Default)]
pub(crate) struct SheetSource {
    /// The root element without children.
    root: Element,
    /// The children, without the cells. What the model does not know of them is written again.
    children: Vec<Element>,
    pub extras: CellExtras,
    pub is_selected: bool,
}

impl SheetSource {
    pub fn child(&self, local: &str) -> Option<&Element> {
        self.children.iter().find(|child| child.local == local)
    }

    pub fn extension(&self, uri: &str) -> Option<&Element> {
        let list = self.child("extLst")?;
        list.elements().find(|ext| ext.attr("uri").is_some_and(|known| known.eq_ignore_ascii_case(uri)))?.elements().next()
    }
}

/// Reads a worksheet part into `sheet`. Tables, comments and drawings are parts of their own.
pub(crate) fn read_sheet(
    bytes: &[u8],
    sheet: &mut Worksheet,
    context: &CellContext,
    dxfs: &Dxfs,
    relationships: &Relationships,
) -> Result<SheetSource> {
    let text = decode(bytes)?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
    let mut reader = Reader::new(text);
    reader.root()?;
    let mut source = SheetSource { root: read_root(text, reader.position())?, ..Default::default() };
    while let Some(child) = reader.next_child()? {
        if child.local == "sheetData" {
            // What comes before the cells says how rows are by default.
            read_axes(&source, sheet);
            source.extras = read_cells(&mut reader, sheet, context)?;
        } else {
            source.children.push(unwrap_list(reader.read_element()?));
        }
    }
    read_children(&mut source, sheet, dxfs, relationships);
    Ok(source)
}

/// The root element, whose start tag ends at `end`, without its children.
fn read_root(text: &str, end: usize) -> Result<Element> {
    let missing = || Error::Xml { offset: end, message: "the part has no root element".to_owned() };
    let head = text.get(..end).ok_or_else(missing)?;
    let tag = head.rfind('<').map(|begin| &head[begin..]).ok_or_else(missing)?;
    let tag = tag.trim_end_matches('>').trim_end_matches('/');
    Element::parse(&format!("{tag}/>"))
}

fn read_axes(source: &SheetSource, sheet: &mut Worksheet) {
    if let Some(format) = source.child("sheetFormatPr") {
        let rows = Arc::make_mut(&mut sheet.rows);
        if let Some(height) = format.parsed::<f64>("defaultRowHeight").filter(|height| height.is_finite() && *height >= 0.0) {
            rows.default_size = height;
        }
        rows.is_hidden_by_default = format.flag("zeroHeight", false);
        let width = format.parsed::<f64>("defaultColWidth").or_else(|| {
            // The width in characters, without the padding.
            let characters = format.parsed::<u32>("baseColWidth").filter(|characters| *characters != 8)?;
            Some(f64::from(characters) + DEFAULT_COLUMN_WIDTH - 8.0)
        });
        if let Some(width) = width.filter(|width| width.is_finite() && *width >= 0.0) {
            Arc::make_mut(&mut sheet.columns).default_size = width;
        }
    }
    let columns = source.children.iter().filter(|child| child.local == "cols").flat_map(Element::elements);
    for column in columns {
        let index = |name: &str| column.parsed::<u32>(name).and_then(|index| index.checked_sub(1));
        let Some(first) = index("min").filter(|first| *first < MAX_COLUMNS) else { continue };
        let last = index("max").unwrap_or(first).clamp(first, MAX_COLUMNS - 1);
        let entry = AxisEntry {
            size: column.parsed("width").filter(|width: &f64| width.is_finite()),
            is_custom_size: column.flag("customWidth", false),
            is_hidden: column.flag("hidden", false),
            outline_level: column.parsed::<u32>("outlineLevel").unwrap_or(0).min(7) as u8,
            is_collapsed: column.flag("collapsed", false),
            style: column.parsed("style").filter(|style| *style != 0).map(StyleId),
        };
        Arc::make_mut(&mut sheet.columns).set(first, last, entry);
    }
}

fn read_children(source: &mut SheetSource, sheet: &mut Worksheet, dxfs: &Dxfs, relationships: &Relationships) {
    // The page of a chart sheet lies on its side.
    let is_chart = sheet.kind == SheetKind::Chart;
    let mut page = PageSetup { is_landscape: is_chart, ..PageSetup::default() };
    for child in &source.children {
        match &*child.local {
            "sheetPr" => {
                sheet.code_name = child.shared("codeName");
                sheet.tab_color = child.child_local("tabColor").map(read_color);
                if let Some(outline) = child.child_local("outlinePr") {
                    sheet.summary_below = outline.flag("summaryBelow", true);
                    sheet.summary_right = outline.flag("summaryRight", true);
                }
                if child.child_local("pageSetUpPr").is_some_and(|setup| setup.flag("fitToPage", false)) {
                    page.fit_to = Some((1, 1));
                }
            }
            "sheetViews" => {
                if let Some(view) = child.elements().find(|view| view.local == "sheetView") {
                    sheet.view = read_view(view);
                    source.is_selected = view.flag("tabSelected", false);
                }
            }
            "sheetProtection" => sheet.protection = Arc::new(read_protection(child)),
            "protectedRanges" => sheet.allowed_ranges = Arc::new(child.elements().map(read_allowed_range).collect()),
            "ignoredErrors" => {
                let items = child.elements().filter(|item| item.local == "ignoredError").map(read_ignored);
                sheet.ignored_problems = Arc::new(items.filter(|item| !item.problems.is_empty()).collect());
            }
            "scenarios" => sheet.scenarios = Arc::new(child.elements().map(read_scenario).collect()),
            "autoFilter" => sheet.auto_filter = read_auto_filter(child, dxfs).map(Arc::new),
            "mergeCells" => {
                sheet.merges = Arc::new(child.elements().filter_map(|merge| merge.parsed("ref")).collect());
            }
            "hyperlinks" => {
                sheet.hyperlinks = Arc::new(child.elements().filter_map(|link| read_hyperlink(link, relationships)).collect());
            }
            "printOptions" => {
                page.print_grid_lines = child.flag("gridLines", false);
                page.print_headings = child.flag("headings", false);
                page.center_horizontally = child.flag("horizontalCentered", false);
                page.center_vertically = child.flag("verticalCentered", false);
            }
            "pageMargins" => {
                for (margin, name) in page.margins.iter_mut().zip(MARGINS) {
                    *margin = child.parsed(name).unwrap_or(*margin);
                }
            }
            "pageSetup" => {
                read_page_setup(child, &mut page);
                page.is_landscape |= is_chart && child.attr("orientation") != Some("portrait");
            }
            "headerFooter" => page.header_footer = read_header_footer(child),
            "rowBreaks" => page.row_breaks = read_breaks(child, MAX_ROWS),
            "colBreaks" => page.column_breaks = read_breaks(child, MAX_COLUMNS),
            _ => {}
        }
    }
    sheet.page = Arc::new(page);
    let extension = source.extension(CONDITIONAL_FORMATS);
    let formats = source.children.iter().filter(|child| child.local == "conditionalFormatting");
    sheet.conditional_formats = Arc::new(read_conditional_formats(formats, extension, dxfs));
    let validations = [source.child("dataValidations"), source.extension(VALIDATIONS)];
    sheet.validations =
        Arc::new(validations.into_iter().flatten().flat_map(Element::elements).filter_map(read_validation).collect());
    sheet.sparklines = Arc::new(source.extension(SPARKLINES).map(read_sparklines).unwrap_or_default());
}

fn read_view(element: &Element) -> SheetView {
    let mut view = SheetView {
        show_grid_lines: element.flag("showGridLines", true),
        show_headings: element.flag("showRowColHeaders", true),
        show_zeros: element.flag("showZeros", true),
        show_formulas: element.flag("showFormulas", false),
        show_outline: element.flag("showOutlineSymbols", true),
        right_to_left: element.flag("rightToLeft", false),
        grid_color: (!element.flag("defaultGridColor", true))
            .then(|| element.parsed::<u8>("colorId").filter(|index| *index < 64))
            .flatten()
            .map(|index| Color::Indexed { index, tint: Default::default() }),
        fits_window: element.flag("zoomToFit", false),
        zoom: element.parsed("zoomScale").unwrap_or(100).clamp(10, 400),
        mode: element.attr("view").and_then(ViewMode::from_name).unwrap_or_default(),
        top_left: element.parsed("topLeftCell").unwrap_or(CellRef::new(0, 0)),
        ..Default::default()
    };
    for (name, zoom) in ZOOMS.iter().zip(&mut view.zooms) {
        // 0 is for the one that the application finds good.
        if let Some(known) = element.parsed::<u32>(name).filter(|zoom| *zoom > 0) {
            *zoom = known.clamp(10, 400);
        }
    }
    let pane = element.child_local("pane");
    if let Some(pane) = pane {
        let (x, y) = (pane.parsed::<f64>("xSplit").unwrap_or(0.0), pane.parsed::<f64>("ySplit").unwrap_or(0.0));
        let scrolled = pane.parsed("topLeftCell");
        if matches!(pane.attr("state"), Some("frozen" | "frozenSplit")) {
            let (rows, columns) = (y.clamp(0.0, 1e6) as u32, x.clamp(0.0, 1e4) as u32);
            // The cells above the first visible one cannot be reached: they count as frozen, too.
            view.frozen = (
                if rows > 0 { (view.top_left.row + rows).min(MAX_ROWS - 1) } else { 0 },
                if columns > 0 { (view.top_left.column + columns).min(MAX_COLUMNS - 1) } else { 0 },
            );
            let first = scrolled.unwrap_or(view.top_left);
            view.top_left = CellRef::new(first.row.max(view.frozen.0), first.column.max(view.frozen.1));
        } else if x > 0.0 || y > 0.0 {
            // In twentieths of a point.
            view.split = Some(Split { at: (x / 20.0, y / 20.0), top_left: view.top_left });
            let first = scrolled.unwrap_or(view.top_left);
            view.top_left = CellRef::new(
                if y > 0.0 { first.row } else { view.top_left.row },
                if x > 0.0 { first.column } else { view.top_left.column },
            );
        }
    }
    let active_pane = pane.and_then(|pane| pane.attr("activePane")).unwrap_or("topLeft");
    let selections = || element.elements().filter(|child| child.local == "selection");
    let selection = selections()
        .find(|selection| selection.attr("pane").unwrap_or("topLeft") == active_pane)
        .or_else(|| selections().next_back());
    if let Some(selection) = selection {
        view.active_cell = selection.parsed("activeCell").unwrap_or(CellRef::new(0, 0));
        let ranges = selection.ranges("sqref");
        view.selection = if ranges.is_empty() { vec![RangeRef::cell(view.active_cell)] } else { ranges };
    }
    view
}

/// The attributes with the zoom of each [`ViewMode`], in their order.
const ZOOMS: [&str; 3] = ["zoomScaleNormal", "zoomScaleSheetLayoutView", "zoomScalePageLayoutView"];

fn write_view(view: &SheetView, old: Option<&Element>, is_selected: bool) -> Element {
    let mut element = old.cloned().unwrap_or_else(|| Element::x("sheetView"));
    element.children.retain(|child| matches!(child, Node::Element(child) if !matches!(&*child.local, "pane" | "selection")));
    element.set_flag("showFormulas", view.show_formulas, false);
    element.set_flag("showGridLines", view.show_grid_lines, true);
    element.set_flag("showRowColHeaders", view.show_headings, true);
    element.set_flag("showZeros", view.show_zeros, true);
    element.set_flag("rightToLeft", view.right_to_left, false);
    element.set_flag("tabSelected", is_selected, false);
    element.set_flag("showOutlineSymbols", view.show_outline, true);
    element.set_flag("zoomToFit", view.fits_window, false);
    for name in ["defaultGridColor", "colorId", "view", "topLeftCell"] {
        element.remove_attr(Ns::NONE, name);
    }
    if let Some(Color::Indexed { index, .. }) = view.grid_color {
        element.set("defaultGridColor", "0");
        element.set("colorId", index.to_string());
    }
    if view.mode != ViewMode::Normal {
        element.set("view", view.mode.to_name());
    }
    let usual = SheetView::default();
    let mut zooms = view.zooms;
    zooms[view.mode as usize] = view.zoom;
    for (name, zoom, usual) in std::iter::once(("zoomScale", view.zoom, usual.zoom))
        .chain(ZOOMS.into_iter().zip(zooms).zip(usual.zooms).map(|((name, zoom), usual)| (name, zoom, usual)))
    {
        if zoom == usual {
            element.remove_attr(Ns::NONE, name);
        } else {
            element.set(name, zoom.to_string());
        }
    }
    if element.attr("workbookViewId").is_none() {
        element.set("workbookViewId", "0");
    }
    let (rows, columns) = view.frozen;
    let mut panes: Vec<Element> = Vec::new();
    let mut pane = Element::x("pane");
    let mut active = None;
    if rows > 0 || columns > 0 {
        for (name, count) in [("xSplit", columns), ("ySplit", rows)] {
            if count > 0 {
                pane.set(name, count.to_string());
            }
        }
        let first = CellRef::new(view.top_left.row.max(rows), view.top_left.column.max(columns));
        pane.set("topLeftCell", first.to_string());
        active = Some(match (rows, columns) {
            (_, 0) => "bottomLeft",
            (0, _) => "topRight",
            _ => "bottomRight",
        });
        pane.set("state", "frozen");
    } else if let Some(Split { at: (x, y), top_left }) = view.split {
        let top_left = CellRef::new(
            if y > 0.0 { top_left.row } else { view.top_left.row },
            if x > 0.0 { top_left.column } else { view.top_left.column },
        );
        if top_left != CellRef::new(0, 0) {
            element.set("topLeftCell", top_left.to_string());
        }
        for (name, place) in [("xSplit", x), ("ySplit", y)] {
            if place > 0.0 {
                pane.set_number(name, (place * 20.0).round());
            }
        }
        pane.set("topLeftCell", view.top_left.to_string());
    } else if view.top_left != CellRef::new(0, 0) {
        element.set("topLeftCell", view.top_left.to_string());
    }
    if !pane.attributes.is_empty() {
        if let Some(active) = active {
            pane.set("activePane", active);
        }
        panes.push(pane);
    }
    if active == Some("bottomRight") {
        for name in ["topRight", "bottomLeft"] {
            let mut selection = Element::x("selection");
            selection.set("pane", name);
            panes.push(selection);
        }
    }
    let mut selection = Element::x("selection");
    if let Some(active) = active {
        selection.set("pane", active);
    }
    let ranges = if view.selection.is_empty() { vec![RangeRef::cell(view.active_cell)] } else { view.selection.clone() };
    if active.is_some() || ranges != [RangeRef::cell(CellRef::new(0, 0))] {
        selection.set("activeCell", view.active_cell.to_string());
        let position = ranges.iter().position(|range| range.contains(view.active_cell)).unwrap_or(0);
        if position > 0 {
            selection.set("activeCellId", position.to_string());
        }
        selection.set("sqref", ranges_text(&ranges));
        panes.push(selection);
    }
    element.children.splice(0..0, panes.into_iter().map(Node::Element));
    element
}

pub(crate) fn read_password(element: &Element, legacy: &str, prefix: &str) -> Option<PasswordHash> {
    let name = |part: &str| {
        // `algorithmName` of a worksheet is `workbookAlgorithmName` of a workbook.
        if prefix.is_empty() {
            part.to_owned()
        } else {
            format!("{prefix}{}{}", part[..1].to_uppercase(), &part[1..])
        }
    };
    if let (Some(hash), Some(salt)) = (element.shared(&name("hashValue")), element.shared(&name("saltValue"))) {
        return Some(PasswordHash::Salted {
            algorithm: element.shared(&name("algorithmName")).unwrap_or_else(|| "SHA-512".into()),
            hash,
            salt,
            spin_count: element.parsed(&name("spinCount")).unwrap_or(0),
        });
    }
    u16::from_str_radix(element.attr(legacy)?.trim(), 16).ok().map(PasswordHash::Legacy)
}

pub(crate) fn write_password(element: &mut Element, password: Option<&PasswordHash>, legacy: &str, prefix: &str) {
    let name = |part: &str| {
        if prefix.is_empty() {
            part.to_owned()
        } else {
            format!("{prefix}{}{}", part[..1].to_uppercase(), &part[1..])
        }
    };
    for part in ["algorithmName", "hashValue", "saltValue", "spinCount"] {
        element.remove_attr(Ns::NONE, &name(part));
    }
    element.remove_attr(Ns::NONE, legacy);
    match password {
        Some(PasswordHash::Legacy(hash)) => element.set(legacy, format!("{hash:04X}")),
        Some(PasswordHash::Salted { algorithm, hash, salt, spin_count }) => {
            element.set(&name("algorithmName"), &**algorithm);
            element.set(&name("hashValue"), &**hash);
            element.set(&name("saltValue"), &**salt);
            element.set(&name("spinCount"), spin_count.to_string());
        }
        None => {}
    }
}

/// The attributes of a protection, and whether they say by default that something is protected.
fn protected_parts(protection: &mut SheetProtection) -> [(&'static str, bool, &mut bool); 15] {
    [
        ("objects", false, &mut protection.edit_objects),
        ("scenarios", false, &mut protection.edit_scenarios),
        ("formatCells", true, &mut protection.format_cells),
        ("formatColumns", true, &mut protection.format_columns),
        ("formatRows", true, &mut protection.format_rows),
        ("insertColumns", true, &mut protection.insert_columns),
        ("insertRows", true, &mut protection.insert_rows),
        ("insertHyperlinks", true, &mut protection.insert_hyperlinks),
        ("deleteColumns", true, &mut protection.delete_columns),
        ("deleteRows", true, &mut protection.delete_rows),
        ("selectLockedCells", false, &mut protection.select_locked_cells),
        ("sort", true, &mut protection.sort),
        ("autoFilter", true, &mut protection.auto_filter),
        ("pivotTables", true, &mut protection.pivot_tables),
        ("selectUnlockedCells", false, &mut protection.select_unlocked_cells),
    ]
}

pub(crate) fn read_protection(element: &Element) -> SheetProtection {
    let mut protection = SheetProtection {
        // A worksheet has `sheet`, a chart sheet has `content`.
        is_enabled: element.flag("sheet", false) || element.flag("content", false),
        password: read_password(element, "password", ""),
        ..Default::default()
    };
    for (name, is_protected, allowed) in protected_parts(&mut protection) {
        *allowed = !element.flag(name, is_protected);
    }
    protection
}

fn write_protection(protection: &SheetProtection) -> Element {
    let mut element = Element::x("sheetProtection");
    write_password(&mut element, protection.password.as_ref(), "password", "");
    element.set_flag("sheet", protection.is_enabled, false);
    for (name, is_protected, allowed) in protected_parts(&mut protection.clone()) {
        element.set_flag(name, !*allowed, is_protected);
    }
    element
}

fn read_allowed_range(element: &Element) -> AllowedRange {
    AllowedRange {
        name: element.shared("name").unwrap_or_else(|| "".into()),
        ranges: element.ranges("sqref"),
        password: read_password(element, "password", ""),
    }
}

/// The attributes of the kinds of mistakes that are ignored.
const PROBLEMS: [(&str, Problem); 9] = [
    ("evalError", Problem::Error(ErrorKind::Value)),
    ("twoDigitTextYear", Problem::TextYear),
    ("numberStoredAsText", Problem::NumberAsText),
    ("formula", Problem::InconsistentFormula),
    ("formulaRange", Problem::OmittedCells),
    ("unlockedFormula", Problem::UnlockedFormula),
    ("emptyCellReference", Problem::EmptyReference),
    ("listDataValidation", Problem::InvalidValue),
    ("calculatedColumn", Problem::InconsistentColumn),
];

fn read_ignored(element: &Element) -> IgnoredProblems {
    let of = |all: ProblemSet, (name, problem): (&str, Problem)| all.with(problem, element.flag(name, false));
    IgnoredProblems { ranges: element.ranges("sqref"), problems: PROBLEMS.into_iter().fold(ProblemSet::NONE, of) }
}

fn write_ignored(item: &IgnoredProblems) -> Element {
    let mut element = Element::x("ignoredError");
    element.set("sqref", ranges_text(&item.ranges));
    for (name, problem) in PROBLEMS {
        element.set_flag(name, item.problems.contains(problem), false);
    }
    element
}

fn read_scenario(element: &Element) -> Scenario {
    let text = |name: &str| element.shared(name).unwrap_or_else(|| "".into());
    Scenario {
        name: text("name"),
        comment: text("comment"),
        user: text("user"),
        cells: element
            .elements()
            .filter_map(|cell| Some((cell.parsed("r")?, cell.shared("val").unwrap_or_else(|| "".into()))))
            .collect(),
        is_locked: element.flag("locked", false),
        is_hidden: element.flag("hidden", false),
    }
}

fn write_scenario(scenario: &Scenario) -> Element {
    let mut element = Element::x("scenario");
    element.set("name", encode_text(&scenario.name).as_ref());
    element.set_flag("locked", scenario.is_locked, false);
    element.set_flag("hidden", scenario.is_hidden, false);
    element.set("count", scenario.cells.len().to_string());
    element.set_text("user", &scenario.user);
    element.set_text("comment", &scenario.comment);
    for (cell, value) in &scenario.cells {
        let mut input = Element::x("inputCells");
        input.set("r", cell.to_string());
        input.set("val", encode_text(value).as_ref());
        element.push(input);
    }
    element
}

fn read_hyperlink(element: &Element, relationships: &Relationships) -> Option<Hyperlink> {
    let target = element.attr_ns(Ns::R, "id").and_then(|id| relationships.get(id)).map(|target| &*target.target);
    Some(Hyperlink {
        range: element.parsed("ref")?,
        target: target.map(Into::into),
        location: element.shared("location"),
        tooltip: element.shared("tooltip"),
        display: element.shared("display"),
    })
}

fn write_hyperlink(link: &Hyperlink, relationships: &mut Relationships) -> Element {
    let mut element = Element::x("hyperlink");
    element.set("ref", range_text(link.range));
    if let Some(target) = &link.target {
        let id = relationships.get_or_add(rel::HYPERLINK, target, true);
        element.set_attr(Ns::R, "id", id);
    }
    for (name, text) in [("location", &link.location), ("tooltip", &link.tooltip), ("display", &link.display)] {
        if let Some(text) = text {
            element.set_text(name, text);
        }
    }
    element
}

const MARGINS: [&str; 6] = ["left", "right", "top", "bottom", "header", "footer"];

pub(crate) fn read_page_setup(element: &Element, page: &mut PageSetup) {
    page.paper_size = element.parsed("paperSize").unwrap_or(1);
    page.is_landscape = element.attr("orientation") == Some("landscape");
    page.scale = element.parsed("scale").unwrap_or(100).clamp(10, 400);
    if page.fit_to.is_some() {
        page.fit_to = Some((element.parsed("fitToWidth").unwrap_or(1), element.parsed("fitToHeight").unwrap_or(1)));
    }
    page.first_page_number = element
        .parsed::<i64>("firstPageNumber")
        .filter(|_| element.flag("useFirstPageNumber", false))
        .map(|number| number.max(0) as u32);
    page.over_then_down = element.attr("pageOrder") == Some("overThenDown");
    page.is_black_and_white = element.flag("blackAndWhite", false);
    page.is_draft = element.flag("draft", false);
    page.comments = element.attr("cellComments").and_then(PrintComments::from_name).unwrap_or_default();
    page.errors = element.attr("errors").and_then(PrintErrors::from_name).unwrap_or_default();
}

fn write_page_setup(page: &PageSetup, old: Option<&Element>) -> Element {
    let mut element = old.cloned().unwrap_or_else(|| Element::x("pageSetup"));
    let mut set = |name: &str, value: Option<String>| match value {
        Some(value) => element.set(name, value),
        None => {
            element.remove_attr(Ns::NONE, name);
        }
    };
    set("paperSize", (page.paper_size != 1).then(|| page.paper_size.to_string()));
    set("scale", (page.scale != 100).then(|| page.scale.to_string()));
    let (width, height) = page.fit_to.unwrap_or((1, 1));
    set("fitToWidth", (width != 1).then(|| width.to_string()));
    set("fitToHeight", (height != 1).then(|| height.to_string()));
    set("firstPageNumber", page.first_page_number.map(|number| number.to_string()));
    set("useFirstPageNumber", page.first_page_number.map(|_| "1".to_owned()));
    set("pageOrder", page.over_then_down.then(|| "overThenDown".to_owned()));
    set("orientation", Some(if page.is_landscape { "landscape" } else { "portrait" }.to_owned()));
    set("blackAndWhite", page.is_black_and_white.then(|| "1".to_owned()));
    set("draft", page.is_draft.then(|| "1".to_owned()));
    set("cellComments", (page.comments != PrintComments::None).then(|| page.comments.to_name().to_owned()));
    set("errors", (page.errors != PrintErrors::Displayed).then(|| page.errors.to_name().to_owned()));
    element
}

pub(crate) fn read_header_footer(element: &Element) -> HeaderFooter {
    let text = |local: &str| element.child_local(local).map(|part| decode_text(&part.text()).into_owned()).unwrap_or_default();
    HeaderFooter {
        odd_header: text("oddHeader"),
        odd_footer: text("oddFooter"),
        even_header: text("evenHeader"),
        even_footer: text("evenFooter"),
        first_header: text("firstHeader"),
        first_footer: text("firstFooter"),
        different_odd_even: element.flag("differentOddEven", false),
        different_first: element.flag("differentFirst", false),
        scale_with_document: element.flag("scaleWithDoc", true),
        align_with_margins: element.flag("alignWithMargins", true),
    }
}

fn write_header_footer(header_footer: &HeaderFooter) -> Option<Element> {
    if *header_footer == PageSetup::default().header_footer {
        return None;
    }
    let mut element = Element::x("headerFooter");
    element.set_flag("differentOddEven", header_footer.different_odd_even, false);
    element.set_flag("differentFirst", header_footer.different_first, false);
    element.set_flag("scaleWithDoc", header_footer.scale_with_document, true);
    element.set_flag("alignWithMargins", header_footer.align_with_margins, true);
    for (local, text) in [
        ("oddHeader", &header_footer.odd_header),
        ("oddFooter", &header_footer.odd_footer),
        ("evenHeader", &header_footer.even_header),
        ("evenFooter", &header_footer.even_footer),
        ("firstHeader", &header_footer.first_header),
        ("firstFooter", &header_footer.first_footer),
    ] {
        if !text.is_empty() {
            element.push(text_element(Ns::X, local, text));
        }
    }
    Some(element)
}

fn read_breaks(element: &Element, limit: u32) -> Vec<u32> {
    // The number is that of the row before the break, which is the index of the one after it.
    let breaks = element.elements().filter(|entry| entry.flag("man", false));
    breaks.filter_map(|entry| entry.parsed("id")).filter(|index| (1..limit).contains(index)).collect()
}

fn write_breaks(local: &str, breaks: &[u32], limit: u32) -> Option<Element> {
    if breaks.is_empty() {
        return None;
    }
    let mut element = Element::x(local);
    element.set("count", breaks.len().to_string());
    element.set("manualBreakCount", breaks.len().to_string());
    for index in breaks {
        let mut entry = Element::x("brk");
        entry.set("id", index.to_string());
        entry.set("max", (limit - 1).to_string());
        entry.set("man", "1");
        element.push(entry);
    }
    Some(element)
}

fn read_validation(element: &Element) -> Option<DataValidation> {
    let text = |name: &str| element.shared(name).unwrap_or_else(|| "".into());
    // In the extension, formulas and ranges are elements.
    let formula = |local: &str| {
        let formula = element.child_local(local)?;
        formula_of(formula.child_local("f").unwrap_or(formula))
    };
    let ranges = match element.child_local("sqref") {
        Some(ranges) => crate::text::parse_ranges(&ranges.text()),
        None => element.ranges("sqref"),
    };
    (!ranges.is_empty()).then(|| DataValidation {
        ranges,
        kind: element.attr("type").and_then(ValidationKind::from_name).unwrap_or_default(),
        operator: element.attr("operator").and_then(ComparisonOperator::from_name).unwrap_or_default(),
        formula1: formula("formula1"),
        formula2: formula("formula2"),
        allow_blank: element.flag("allowBlank", false),
        // The attribute says that the button is not shown.
        show_drop_down: !element.flag("showDropDown", false),
        show_input_message: element.flag("showInputMessage", false),
        show_error_message: element.flag("showErrorMessage", false),
        error_style: element.attr("errorStyle").and_then(ErrorStyle::from_name).unwrap_or_default(),
        prompt_title: text("promptTitle"),
        prompt: text("prompt"),
        error_title: text("errorTitle"),
        error: text("error"),
        input_method: element.shared("imeMode"),
    })
}

fn write_validation(validation: &DataValidation) -> Element {
    let mut element = Element::x("dataValidation");
    if validation.kind != ValidationKind::Any {
        element.set("type", validation.kind.to_name());
    }
    if validation.error_style != ErrorStyle::Stop {
        element.set("errorStyle", validation.error_style.to_name());
    }
    if let Some(method) = &validation.input_method {
        element.set("imeMode", &**method);
    }
    let has_operator = !matches!(validation.kind, ValidationKind::Any | ValidationKind::List | ValidationKind::Custom);
    if has_operator && validation.operator != ComparisonOperator::Between {
        element.set("operator", validation.operator.to_name());
    }
    element.set_flag("allowBlank", validation.allow_blank, false);
    element.set_flag("showDropDown", !validation.show_drop_down, false);
    element.set_flag("showInputMessage", validation.show_input_message, false);
    element.set_flag("showErrorMessage", validation.show_error_message, false);
    element.set_text("errorTitle", &validation.error_title);
    element.set_text("error", &validation.error);
    element.set_text("promptTitle", &validation.prompt_title);
    element.set_text("prompt", &validation.prompt);
    element.set("sqref", ranges_text(&validation.ranges));
    for (local, formula) in [("formula1", &validation.formula1), ("formula2", &validation.formula2)] {
        if let Some(formula) = formula {
            element.push(text_element(Ns::X, local, &formula.to_file_text()));
        }
    }
    element
}

/// What the parts beside a worksheet part have for it.
pub(crate) struct SheetParts {
    /// The elements with the relationships to drawings, notes and tables.
    pub elements: Vec<Element>,
    /// The elements of the source that `elements` stand for.
    pub replaced: Vec<&'static str>,
    /// The relationships to the slicers of pivot tables and of tables, where they were written.
    pub slicers: Option<[Option<SmallStr>; 2]>,
}

fn list(local: &str, children: Vec<Element>, with_count: bool) -> Option<Element> {
    if children.is_empty() {
        return None;
    }
    let mut element = Element::x(local);
    if with_count {
        element.set("count", children.len().to_string());
    }
    Some(element.with_children(children))
}

/// What the model knows of a worksheet part, which is written new.
const WRITTEN: [&str; 22] = [
    "ignoredErrors",
    "sheetPr",
    "dimension",
    "sheetViews",
    "sheetFormatPr",
    "cols",
    "sheetProtection",
    "protectedRanges",
    "scenarios",
    "autoFilter",
    "mergeCells",
    "conditionalFormatting",
    "dataValidations",
    "hyperlinks",
    "printOptions",
    "pageMargins",
    "pageSetup",
    "headerFooter",
    "rowBreaks",
    "colBreaks",
    "extLst",
    "sheetData",
];

/// Writes a worksheet part without its cells, for which [`insert_cells`] finds the place.
pub(crate) fn write_sheet(
    sheet: &Worksheet,
    source: Option<&SheetSource>,
    parts: SheetParts,
    dxfs: &mut Dxfs,
    relationships: &mut Relationships,
    is_selected: bool,
) -> Vec<u8> {
    let old = |local: &str| source.and_then(|source| source.child(local));
    let mut children: Vec<Element> = source
        .into_iter()
        .flat_map(|source| &source.children)
        .filter(|child| !WRITTEN.contains(&&*child.local) && !parts.replaced.contains(&&*child.local))
        .cloned()
        .collect();
    children.extend(parts.elements);
    children.extend(write_properties(sheet, old("sheetPr")));
    let mut dimension = Element::x("dimension");
    let used = sheet.cells.formatted_range().unwrap_or(RangeRef::cell(CellRef::new(0, 0)));
    dimension.set("ref", range_text(used));
    children.push(dimension);

    let mut views = old("sheetViews").cloned().unwrap_or_else(|| Element::x("sheetViews"));
    let view = write_view(&sheet.view, views.child_local("sheetView"), is_selected);
    match views.child_mut(Ns::X, "sheetView") {
        Some(old) => *old = view,
        None => views.push(view),
    }
    children.push(views);
    children.push(write_format_properties(sheet, old("sheetFormatPr")));
    children.extend(list("cols", write_columns(sheet), false));
    children.push(Element::x("sheetData"));

    if *sheet.protection != SheetProtection::default() {
        children.push(write_protection(&sheet.protection));
    }
    let allowed = sheet.allowed_ranges.iter().map(|range| {
        let mut element = Element::x("protectedRange");
        write_password(&mut element, range.password.as_ref(), "password", "");
        element.set("sqref", ranges_text(&range.ranges));
        element.set("name", encode_text(&range.name).as_ref());
        element
    });
    children.extend(list("protectedRanges", allowed.collect(), false));
    children.extend(list("ignoredErrors", sheet.ignored_problems.iter().map(write_ignored).collect(), false));
    children.extend(list("scenarios", sheet.scenarios.iter().map(write_scenario).collect(), false));
    children.extend(sheet.auto_filter.as_deref().map(|filter: &AutoFilter| write_auto_filter(filter, dxfs, true)));
    let merges = sheet.merges.iter().map(|range| {
        let mut element = Element::x("mergeCell");
        element.set("ref", range_text(*range));
        element
    });
    children.extend(list("mergeCells", merges.collect(), true));
    let (formats, formats_extension) = write_conditional_formats(&sheet.conditional_formats, dxfs, sheet.id.0);
    children.extend(formats);
    children.extend(list("dataValidations", sheet.validations.iter().map(write_validation).collect(), true));
    relationships.retain(|relationship| relationship.rel_type != rel::HYPERLINK || !relationship.external);
    let links = sheet.hyperlinks.iter().map(|link| write_hyperlink(link, relationships)).collect();
    children.extend(list("hyperlinks", links, false));
    children.extend(write_page(&sheet.page, old("pageSetup")));
    children.extend(write_extensions(source, sheet, formats_extension, parts.slicers.as_ref()));

    if sheet.kind == SheetKind::Chart {
        children.retain(|child| CHART_SHEET.contains(&&*child.local));
        for child in &mut children {
            match &*child.local {
                "sheetPr" => child.children.retain(|child| matches!(child, Node::Element(child) if child.local == "tabColor")),
                "sheetViews" => child.elements_mut().for_each(|view| {
                    view.children.clear();
                    let is_kept = |name: &str| matches!(name, "tabSelected" | "zoomScale" | "workbookViewId" | "zoomToFit");
                    view.attributes.retain(|item| is_kept(&item.local));
                }),
                _ => {}
            }
        }
    }
    let position = |child: &Element| ORDER.iter().position(|known| child.local == *known).unwrap_or(ORDER.len() - 2);
    children.sort_by_key(position);
    let mut root = source.map_or_else(
        || Element::x(if sheet.kind == SheetKind::Chart { "chartsheet" } else { "worksheet" }),
        |source| source.root.clone(),
    );
    root.declarations.retain(|(prefix, ns)| *ns != Ns::X && !prefix.is_empty());
    root.declarations.insert(0, (SmallStr::EMPTY, Ns::X));
    if !root.declarations.iter().any(|(_, ns)| *ns == Ns::R) {
        root.declarations.push(("r".into(), Ns::R));
    }
    let children = children.into_iter().map(|child| if child.local == "controls" { wrap_list(child) } else { child });
    root.children = children.map(Node::Element).collect();
    root.to_part()
}

/// The part of a worksheet that is not selected any more: two that are would be edited together.
/// `None` where that takes more than to change one attribute.
pub(crate) fn unselected(part: &[u8]) -> Option<Vec<u8>> {
    let end = find(part, b"<sheetData")?;
    let attribute = b"tabSelected=\"";
    let at = find(&part[..end], attribute)? + attribute.len();
    let length = find(&part[at..end], b"\"")?;
    let rest = &part[at + length..];
    // A second window has a view of its own.
    find(&rest[..end - at - length], attribute).is_none().then(|| [&part[..at], b"0", rest].concat())
}

fn find(data: &[u8], searched: &[u8]) -> Option<usize> {
    data.windows(searched.len()).position(|part| part == searched)
}

/// The cells are many, and written without an element tree.
pub(crate) fn insert_cells(part: &[u8], sheet: &Worksheet, cells: &CellWriter) -> Vec<u8> {
    const PLACE: &[u8] = b"<sheetData/>";
    // No text or attribute has a `<`, so this is the element.
    let Some(at) = find(part, PLACE) else { return part.to_vec() };
    let mut out = Vec::with_capacity(part.len() + 1024);
    out.extend_from_slice(&part[..at]);
    out.extend_from_slice(b"<sheetData>");
    cells.write(sheet, &mut out);
    out.extend_from_slice(b"</sheetData>");
    out.extend_from_slice(&part[at + PLACE.len()..]);
    out
}

fn write_properties(sheet: &Worksheet, old: Option<&Element>) -> Option<Element> {
    let mut element = old.cloned().unwrap_or_else(|| Element::x("sheetPr"));
    let fits = sheet.page.fit_to.is_some();
    match &sheet.code_name {
        Some(name) => element.set_text("codeName", name),
        None => {
            element.remove_attr(Ns::NONE, "codeName");
        }
    }
    let is_filtered = |filter: &AutoFilter| filter.columns.iter().any(|column| column.criteria.is_some());
    let is_filtered = sheet.filtered_list.is_some() || sheet.auto_filter.as_deref().is_some_and(is_filtered);
    element.set_flag("filterMode", is_filtered, false);
    let take = |element: &mut Element, local: &str| {
        let position = element.children.iter().position(|child| matches!(child, Node::Element(child) if child.local == local));
        match position.map(|position| element.children.remove(position)) {
            Some(Node::Element(child)) => child,
            _ => Element::x(local),
        }
    };
    let mut outline = take(&mut element, "outlinePr");
    outline.set_flag("summaryBelow", sheet.summary_below, true);
    outline.set_flag("summaryRight", sheet.summary_right, true);
    let mut setup = take(&mut element, "pageSetUpPr");
    setup.set_flag("fitToPage", fits, false);
    take(&mut element, "tabColor");
    element.children.extend(sheet.tab_color.map(|color| Node::Element(write_color(Ns::X, "tabColor", color, None))));
    let parts = [outline, setup].into_iter().filter(|part| !part.attributes.is_empty());
    element.children.extend(parts.map(Node::Element));
    (!element.attributes.is_empty() || !element.children.is_empty()).then_some(element)
}

fn write_format_properties(sheet: &Worksheet, old: Option<&Element>) -> Element {
    let mut element = old.cloned().unwrap_or_else(|| Element::x("sheetFormatPr"));
    let is_changed = |name: &str, size: f64| {
        let known = old.and_then(|old| old.parsed::<f64>(name));
        known.is_none_or(|known| known != size)
    };
    if is_changed("defaultRowHeight", sheet.rows.default_size) {
        element.set_number("defaultRowHeight", sheet.rows.default_size);
        if old.is_some() {
            element.set("customHeight", "1");
        }
    }
    element.set_flag("zeroHeight", sheet.rows.is_hidden_by_default, false);
    let has_base = element.attr("baseColWidth").is_some();
    if sheet.columns.default_size != DEFAULT_COLUMN_WIDTH && !has_base || element.attr("defaultColWidth").is_some() {
        element.set_number("defaultColWidth", sheet.columns.default_size);
    }
    let level = |axis: &ferroui_spreadsheet_core::worksheet::Axis| {
        axis.spans().map(|(_, _, entry)| entry.outline_level).max().unwrap_or(0)
    };
    for (name, level) in [("outlineLevelRow", level(&sheet.rows)), ("outlineLevelCol", level(&sheet.columns))] {
        if level == 0 {
            element.remove_attr(Ns::NONE, name);
        } else {
            element.set(name, level.to_string());
        }
    }
    element
}

fn write_columns(sheet: &Worksheet) -> Vec<Element> {
    let columns = sheet.columns.spans().map(|(first, last, entry)| {
        let mut element = Element::x("col");
        element.set("min", (first + 1).to_string());
        element.set("max", (last + 1).to_string());
        element.set("width", number_text(entry.size.unwrap_or(sheet.columns.default_size)));
        if let Some(style) = entry.style {
            element.set("style", style.0.to_string());
        }
        element.set_flag("hidden", entry.is_hidden, false);
        element.set_flag("customWidth", entry.is_custom_size, false);
        if entry.outline_level > 0 {
            element.set("outlineLevel", entry.outline_level.to_string());
        }
        element.set_flag("collapsed", entry.is_collapsed, false);
        element
    });
    columns.collect()
}

fn write_page(page: &PageSetup, old: Option<&Element>) -> Vec<Element> {
    let default = PageSetup::default();
    let mut elements = Vec::new();
    let mut options = Element::x("printOptions");
    options.set_flag("horizontalCentered", page.center_horizontally, false);
    options.set_flag("verticalCentered", page.center_vertically, false);
    options.set_flag("headings", page.print_headings, false);
    options.set_flag("gridLines", page.print_grid_lines, false);
    if !options.attributes.is_empty() {
        elements.push(options);
    }
    let mut margins = Element::x("pageMargins");
    for (margin, name) in page.margins.iter().zip(MARGINS) {
        margins.set_number(name, *margin);
    }
    elements.push(margins);
    let plain = PageSetup {
        margins: page.margins,
        header_footer: page.header_footer.clone(),
        row_breaks: page.row_breaks.clone(),
        column_breaks: page.column_breaks.clone(),
        ..default
    };
    if old.is_some() || *page != plain {
        elements.push(write_page_setup(page, old));
    }
    elements.extend(write_header_footer(&page.header_footer));
    elements.extend(write_breaks("rowBreaks", &page.row_breaks, MAX_COLUMNS));
    elements.extend(write_breaks("colBreaks", &page.column_breaks, MAX_ROWS));
    elements
}

fn write_extensions(
    source: Option<&SheetSource>,
    sheet: &Worksheet,
    formats: Option<Element>,
    slicers: Option<&[Option<SmallStr>; 2]>,
) -> Option<Element> {
    let mut list = source.and_then(|source| source.child("extLst")).cloned().unwrap_or_else(|| Element::x("extLst"));
    list.children.retain(|ext| {
        let Node::Element(ext) = ext else { return false };
        let uri = ext.attr("uri").unwrap_or_default();
        ![CONDITIONAL_FORMATS, VALIDATIONS, SPARKLINES].iter().any(|known| known.eq_ignore_ascii_case(uri))
    });
    let sparklines = (!sheet.sparklines.is_empty()).then(|| write_sparklines(&sheet.sparklines));
    for (uri, content) in [(CONDITIONAL_FORMATS, formats), (SPARKLINES, sparklines)] {
        if let Some(mut content) = content {
            content.declarations.push(("xm".into(), XM));
            let mut ext = Element::x("ext").with_declaration(Ns::X14);
            ext.set("uri", uri);
            list.push(ext.with_child(content));
        }
    }
    if let Some(ids) = slicers {
        crate::slicers::replace_sheet_lists(&mut list, ids);
    }
    (!list.children.is_empty()).then_some(list)
}
