//! The workbook part, and how the parts of a file become a workbook and a workbook a file.

use crate::cells::{CellContext, CellWriter};
use crate::comments::{read_comments, read_people, write_comments, write_people, CommentSource, People};
use crate::controls::{read_controls, with_shapes, write_control_list, write_controls, ControlEntry, WrittenControl};
use crate::drawings::{free_uri, read_drawings, DrawingWriter};
use crate::embedded::{copy_pictures, lost_relationships, read_objects, shown_objects, update_shapes, write_list, LISTS};
use crate::names::Named;
use crate::pivots::{read_cache, read_pivot, write_cache, write_pivot, CacheEntry, PivotEntry};
use crate::sheet::{insert_cells, read_password, read_sheet, unselected, write_password, write_sheet, SheetParts, SheetSource};
use crate::slicers::{read_parts, read_slicers, replace_workbook_lists, write_parts, CacheWriter, SlicerPart};
use crate::strings::{write_strings, SharedStrings};
use crate::styles::{read_styles, write_styles, Dxfs, NumberFormats, StyleSource};
use crate::tables::{read_table, write_table, TableSource};
use crate::text::{number_text, read_formula, text_element, Attributes, Build};
use crate::{FileFormat, Source};
use ferroui_drawingml::color::{Rgba, SchemeSlot};
use ferroui_drawingml::theme::Theme;
use ferroui_openxml::xml::Node;
use ferroui_openxml::{ct, rel, relative_target, Element, Error, Ns, Package, Result, SmallStr};
use ferroui_spreadsheet_core::calc::{areas_of, can_be_array, CalculationEnvironment};
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent};
use ferroui_spreadsheet_core::formula::{Area, Reference, SheetPrefix};
use ferroui_spreadsheet_core::pivot::{PivotCache, PivotTable};
use ferroui_spreadsheet_core::slicer::SlicerSource;
use ferroui_spreadsheet_core::style::Palette;
use ferroui_spreadsheet_core::workbook::{CalculationMode, CalculationSettings, ExternalWorkbook, WorkbookProtection};
use ferroui_spreadsheet_core::{
    CellRef, CellStore, CellStyle, CellValue, DateSystem, DefinedName, Expression, SheetId, SheetKind, StyleId, Visibility,
    Workbook, Worksheet,
};
use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// A worksheet of a file: where it is, and what it has beside the model.
#[derive(Clone, Debug, Default)]
pub(crate) struct SheetEntry {
    pub uri: String,
    pub rel_type: SmallStr,
    /// The number of the worksheet in the file, which slicers and timelines refer to.
    pub number: u32,
    pub sheet: SheetSource,
    pub comments: CommentSource,
    pub tables: Vec<TableSource>,
    pub pivots: Vec<PivotEntry>,
    /// The numbers of the objects of other programs that are among the drawings.
    pub objects: Vec<u32>,
    pub slicers: Vec<SlicerPart>,
    pub controls: Vec<ControlEntry>,
}

/// The colors of a theme in the order of their numbers in files.
const THEME_COLORS: [SchemeSlot; 12] = [
    SchemeSlot::Light1,
    SchemeSlot::Dark1,
    SchemeSlot::Light2,
    SchemeSlot::Dark2,
    SchemeSlot::Accent1,
    SchemeSlot::Accent2,
    SchemeSlot::Accent3,
    SchemeSlot::Accent4,
    SchemeSlot::Accent5,
    SchemeSlot::Accent6,
    SchemeSlot::Hyperlink,
    SchemeSlot::FollowedHyperlink,
];

/// Calls `work` for the numbers below `count`, on several threads where there are any.
fn in_parallel<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = if cfg!(target_family = "wasm") { 1 } else { std::thread::available_parallelism().map_or(1, usize::from) };
    let threads = threads.min(count);
    if threads <= 1 {
        return (0..count).map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<T>>> = Mutex::new((0..count).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= count {
                    break;
                }
                let result = work(index);
                if let Ok(mut results) = results.lock() {
                    results[index] = Some(result);
                }
            });
        }
    });
    results.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner).into_iter().flatten().collect()
}

/// The names whose formulas can result in more than one value, in lower case.
fn array_names(workbook: &Workbook) -> HashSet<String> {
    let names = workbook.names.iter().filter(|name| can_be_array(&name.expression));
    names.map(|name| name.name.to_lowercase()).collect()
}

/// A part that a file can do without.
fn optional(package: &Package, source: &str, rel_type: &str) -> Result<Option<Element>> {
    match package.related(source, rel_type).and_then(|uri| package.part(&uri)) {
        Some(part) => part.element().map(Some),
        None => Ok(None),
    }
}

/// For each `cm` of a file, whether it marks the formula of a dynamic array.
fn read_dynamic(metadata: Option<&Element>) -> Vec<bool> {
    let Some(metadata) = metadata else { return Vec::new() };
    let children = |element: &str| metadata.child_local(element).into_iter().flat_map(Element::elements);
    let kinds: Vec<&str> = children("metadataTypes").map(|kind| kind.attr("name").unwrap_or_default()).collect();
    let records = children("cellMetadata").map(|block| block.elements().next());
    records
        .map(|record| {
            let kind = record.and_then(|record| record.parsed::<usize>("t")).and_then(|kind| kind.checked_sub(1));
            kind.and_then(|kind| kinds.get(kind)).is_some_and(|name| *name == "XLDAPR")
        })
        .collect()
}

/// The part with a dynamic array as the last of its records.
fn with_dynamic(metadata: Option<Element>) -> Element {
    let mut root = metadata.unwrap_or_else(|| {
        let mut root = Element::x("metadata");
        root.declarations = vec![(SmallStr::EMPTY, Ns::X), ("xda".into(), Ns::of_prefix("xda").unwrap_or(Ns::NONE))];
        root
    });
    const ORDER: [&str; 8] =
        ["metadataTypes", "metadataStrings", "mdxMetadata", "futureMetadata", "cellMetadata", "valueMetadata", "extLst", ""];
    let place = |root: &Element, local: &str| {
        let rank = |name: &str| ORDER.iter().position(|known| *known == name).unwrap_or(ORDER.len());
        root.elements().take_while(|child| rank(&child.local) <= rank(local)).count()
    };
    // The list with a name, which counts its children.
    let mut add = |local: &str, child: Element| -> usize {
        if root.child_local(local).is_none() {
            let at = place(&root, local);
            root.children.insert(at, Node::Element(Element::x(local)));
        }
        let Some(list) = root.child_mut(Ns::X, local) else { return 0 };
        list.push(child);
        let count = list.elements().count();
        list.set("count", count.to_string());
        count
    };
    let mut kind = Element::x("metadataType");
    for (name, value) in [("name", "XLDAPR"), ("minSupportedVersion", "120000")] {
        kind.set(name, value);
    }
    for name in [
        "copy",
        "pasteAll",
        "pasteValues",
        "merge",
        "splitFirst",
        "rowColShift",
        "clearFormats",
        "clearComments",
        "assign",
        "coerce",
        "cellMeta",
    ] {
        kind.set(name, "1");
    }
    let kind = add("metadataTypes", kind);
    let record = Element::x("rc").with_attr("t", kind.to_string()).with_attr("v", "0");
    add("cellMetadata", Element::x("bk").with_child(record));
    let mut properties = Element::new(Ns::of_prefix("xda").unwrap_or(Ns::NONE), "dynamicArrayProperties");
    properties.set("fDynamic", "1");
    properties.set("fCollapsed", "0");
    let mut ext = Element::x("ext");
    ext.set("uri", "{bdbb8cdc-fa1e-496e-a857-3c3f30c029c3}");
    let block = Element::x("bk").with_child(Element::x("extLst").with_child(ext.with_child(properties)));
    let mut future = Element::x("futureMetadata");
    future.set("name", "XLDAPR");
    future.set("count", "1");
    let at = place(&root, "futureMetadata");
    root.children.insert(at, Node::Element(future.with_child(block)));
    root
}

fn read_external(package: &Package, uri: &str, dates: DateSystem) -> Option<ExternalWorkbook> {
    let root = package.part(uri)?.element().ok()?;
    let book = root.child_local("externalBook")?;
    let id = book.attr_ns(Ns::R, "id")?;
    let target = package.rels(uri).get(id).map(|target| (&*target.target).into()).unwrap_or_else(|| "".into());
    let names = book.child_local("sheetNames").into_iter().flat_map(Element::elements);
    let mut sheets: Vec<(Arc<str>, CellStore)> =
        names.map(|name| (name.shared("val").unwrap_or_else(|| "".into()), CellStore::new())).collect();
    for data in book.child_local("sheetDataSet").into_iter().flat_map(Element::elements) {
        let Some((_, cells)) = data.parsed::<usize>("sheetId").and_then(|sheet| sheets.get_mut(sheet)) else { continue };
        for cell in data.elements().flat_map(Element::elements) {
            let Some(at) = cell.parsed::<CellRef>("r") else { continue };
            let text = cell.child_local("v").map(Element::text).unwrap_or_default();
            let value = match cell.attr("t").unwrap_or("n") {
                "b" => CellValue::Boolean(crate::text::parse_flag(&text)),
                "e" => text.parse().map_or(CellValue::Empty, CellValue::Error),
                "n" => text.parse().map_or(CellValue::Empty, CellValue::Number),
                "d" => crate::cells::parse_iso_date(&text, dates).map_or(CellValue::Empty, CellValue::Number),
                _ => CellValue::text(crate::text::decode_text(&text).as_ref()),
            };
            cells.set_value(at, &value);
        }
    }
    Some(ExternalWorkbook { target, sheets, id: None })
}

fn read_calculation(element: &Element) -> CalculationSettings {
    CalculationSettings {
        mode: element.attr("calcMode").and_then(CalculationMode::from_name).unwrap_or(CalculationMode::Automatic),
        is_iterative: element.flag("iterate", false),
        iterations: element.parsed("iterateCount").unwrap_or(100),
        maximum_change: element.parsed("iterateDelta").unwrap_or(0.001),
        precision_as_displayed: !element.flag("fullPrecision", true),
    }
}

fn read_theme(theme: &Theme, palette: &mut Palette) -> (Arc<str>, Arc<str>) {
    palette.theme = THEME_COLORS
        .iter()
        .map(|slot| theme.colors.color(*slot).to_color().to_uint32() & 0xFF_FFFF)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap_or(palette.theme);
    (theme.fonts.major.latin.as_str().into(), theme.fonts.minor.latin.as_str().into())
}

/// Gives a workbook the colors and the fonts of a theme.
pub fn use_theme(workbook: &mut Workbook, theme: &Theme) {
    let mut palette = Palette::clone(&workbook.palette);
    let (heading, body) = read_theme(theme, &mut palette);
    workbook.set_theme_colors(palette.theme);
    workbook.set_theme_fonts(&heading, &body);
}

/// What the tab in the workbook part says of a worksheet.
struct Tab {
    name: Arc<str>,
    uri: String,
    rel_type: SmallStr,
    number: u32,
    visibility: Visibility,
    id: SheetId,
}

/// The parts that worksheets refer to.
struct Shared<'a> {
    package: &'a Package,
    context: CellContext<'a>,
    dxfs: &'a Dxfs,
    people: &'a People,
    caches: &'a [CacheEntry],
    formats: &'a NumberFormats,
}

fn read_tab(tab: &Tab, mut sheet: Worksheet, shared: &Shared) -> Result<(Worksheet, SheetEntry)> {
    let package = shared.package;
    sheet.visibility = tab.visibility;
    sheet.kind = match &*tab.rel_type {
        rel::WORKSHEET => SheetKind::Worksheet,
        rel::CHARTSHEET => SheetKind::Chart,
        _ => SheetKind::Other,
    };
    let mut entry = SheetEntry { uri: tab.uri.clone(), rel_type: tab.rel_type.clone(), number: tab.number, ..Default::default() };
    if sheet.kind == SheetKind::Other {
        return Ok((sheet, entry));
    }
    let data = package.required(&tab.uri)?;
    let relationships = package.rels(&tab.uri);
    entry.sheet = read_sheet(&data, &mut sheet, &shared.context, shared.dxfs, relationships)?;
    drop(data);
    for relationship in relationships.iter().filter(|item| item.rel_type == rel::TABLE_DEFINITION && !item.external) {
        let Some(part) = package.resolve(&tab.uri, &relationship.id).and_then(|uri| package.part(&uri)) else { continue };
        let element = part.element()?;
        if let Some(table) = read_table(&element, shared.dxfs) {
            entry.tables.push(TableSource { uri: part.uri().to_owned(), table, element });
        }
    }
    sheet.tables = Arc::new(entry.tables.iter().map(|source| source.table.clone()).collect());
    for relationship in relationships.iter().filter(|item| item.rel_type == rel::PIVOT_TABLE && !item.external) {
        let Some(part) = package.resolve(&tab.uri, &relationship.id).and_then(|uri| package.part(&uri)) else { continue };
        if let Some(mut table) = read_pivot(&part.element()?, shared.caches, shared.formats) {
            table.follow_captions(&sheet.cells);
            entry.pivots.push(PivotEntry { uri: part.uri().to_owned(), table });
        }
    }
    sheet.pivots = Arc::new(entry.pivots.iter().map(|known| known.table.clone()).collect());
    let notes = optional(package, &tab.uri, rel::WORKSHEET_COMMENTS)?;
    let thread = optional(package, &tab.uri, rel::WORKSHEET_THREADED_COMMENTS)?;
    let drawing = entry.sheet.child("legacyDrawing").and_then(|element| element.attr_ns(Ns::R, "id"));
    let drawing = drawing.and_then(|id| package.resolve(&tab.uri, id)).and_then(|uri| package.part(&uri));
    let shapes_uri = drawing.map(|part| part.uri());
    let drawing = drawing.map(|part| part.data()).transpose()?;
    entry.comments = read_comments(&mut sheet, notes.as_ref(), drawing.as_deref(), thread.as_ref(), shared.people);
    let drawing = entry.sheet.child("drawing").and_then(|element| element.attr_ns(Ns::R, "id"));
    if let Some(part) = drawing.and_then(|id| package.resolve(&tab.uri, id)).and_then(|uri| package.part(&uri)) {
        sheet.drawings = Arc::new(read_drawings(package, part.uri(), &part.element()?));
    }
    entry.slicers = read_parts(package, &tab.uri, &entry)?;
    let has_list = LISTS.iter().any(|list| entry.sheet.child(list).is_some());
    if has_list || entry.comments.shapes.is_some() {
        let drawings = Arc::make_mut(&mut sheet.drawings);
        entry.controls = read_controls(package, (&entry.sheet, &tab.uri), &mut entry.comments.shapes, drawings);
        let shapes = entry.comments.shapes.as_ref().zip(shapes_uri);
        read_objects(package, (&entry.sheet, &tab.uri), shapes, drawings);
        entry.objects = shown_objects(drawings);
    }
    Ok((sheet, entry))
}

/// Reads the records of the pivot tables of a workbook part.
fn read_caches(
    package: &Package,
    uri: &str,
    root: &Element,
    formats: &NumberFormats,
    dates: DateSystem,
) -> Result<Vec<CacheEntry>> {
    let list = root.child_local("pivotCaches").into_iter().flat_map(Element::elements);
    let parts: Vec<(u32, String)> = list
        .filter_map(|cache| Some((cache.parsed("cacheId")?, package.resolve(uri, cache.attr_ns(Ns::R, "id")?)?)))
        .filter(|(_, uri)| package.part(uri).is_some())
        .collect();
    let results = in_parallel(parts.len(), |index| {
        let (id, uri) = &parts[index];
        let root = package.required(uri).and_then(|data| Element::parse_bytes(&data))?;
        let records = package.related(uri, rel::PIVOT_TABLE_CACHE_RECORDS).and_then(|uri| package.part(&uri));
        let records = records.map(|part| part.data()).transpose()?;
        read_cache(*id, uri, &root, records.as_deref(), formats, dates)
    });
    results.into_iter().collect()
}

pub(crate) fn read_package(package: Package) -> Result<(Workbook, Source)> {
    let uri = package.main_document().ok_or_else(|| Error::MissingPart("/xl/workbook.xml".to_owned()))?;
    let part = package.part(&uri).ok_or_else(|| Error::MissingPart(uri.clone()))?;
    let format = FileFormat::from_content_type(part.content_type()).ok_or_else(|| {
        Error::Package(format!("the main part has the type {}, which is not that of a workbook", part.content_type()))
    })?;
    // Parts stay in memory once they are read. The clone goes when this is done.
    let reading = package.clone();
    let root = reading.required(&uri).and_then(|data| Element::parse_bytes(&data))?;
    let mut workbook = Workbook::empty();
    if let Some(properties) = root.child_local("workbookPr") {
        workbook.dates = if properties.flag("date1904", false) { DateSystem::Date1904 } else { DateSystem::Date1900 };
        workbook.code_name = properties.attr("codeName").filter(|name| !name.is_empty()).map(Into::into);
    }
    if let Some(protection) = root.child_local("workbookProtection") {
        workbook.protection = WorkbookProtection {
            structure: protection.flag("lockStructure", false),
            windows: protection.flag("lockWindows", false),
            password: read_password(protection, "workbookPassword", "workbook"),
        };
    }
    if let Some(calculation) = root.child_local("calcPr") {
        workbook.calculation = read_calculation(calculation);
    }
    let theme = optional(&reading, &uri, rel::THEME)?.map(Theme::read);
    if let Some(theme) = &theme {
        workbook.theme_fonts = read_theme(theme, Arc::make_mut(&mut workbook.palette));
    }
    let styles = match optional(&reading, &uri, rel::WORKBOOK_STYLES)? {
        Some(styles) => read_styles(&styles, &mut workbook),
        None => StyleSource::default(),
    };
    let strings = match reading.related(&uri, rel::SHARED_STRING_TABLE).and_then(|uri| reading.part(&uri)) {
        Some(part) => SharedStrings::read(&part.data()?)?,
        None => SharedStrings::default(),
    };
    let metadata = optional(&reading, &uri, rel::CELL_METADATA)?;
    let dynamic = read_dynamic(metadata.as_ref());
    let persons = optional(&reading, &uri, rel::WORKBOOK_PERSON)?;
    let people = persons.as_ref().map(read_people).unwrap_or_default();
    let externals = root.child_local("externalReferences").into_iter().flat_map(Element::elements);
    let externals = externals.map(|element| {
        let id = element.attr_ns(Ns::R, "id");
        let uri = id.and_then(|id| reading.resolve(&uri, id));
        let link = uri.and_then(|uri| read_external(&reading, &uri, workbook.dates)).unwrap_or_default();
        ExternalWorkbook { id: id.map(Into::into), ..link }
    });
    workbook.external = Arc::new(externals.collect());

    let mut tabs = Vec::new();
    for element in root.child_local("sheets").into_iter().flat_map(Element::elements) {
        let Some(relationship) = element.attr_ns(Ns::R, "id").and_then(|id| reading.rels(&uri).get(id)) else { continue };
        let Some(part) = reading.resolve(&uri, &relationship.id).filter(|uri| reading.part(uri).is_some()) else { continue };
        let name = element.shared("name").unwrap_or_else(|| "".into());
        // Other programs write names that are too long: they stay, and only a second one of a name cannot.
        let id = match workbook.push_sheet(name.clone()) {
            Ok(id) => id,
            Err(error) => {
                let free = workbook.free_sheet_name("Sheet");
                let id = workbook.push_sheet(free).map_err(|error| Error::Package(error.to_string()))?;
                let is_new = error == ferroui_spreadsheet_core::WorkbookError::InvalidSheetName && !name.is_empty();
                if let Some(sheet) = workbook.sheet_mut(id).filter(|_| is_new) {
                    sheet.name = name;
                }
                id
            }
        };
        tabs.push(Tab {
            name: workbook.sheet(id).map(|sheet| sheet.name.clone()).unwrap_or_else(|| "".into()),
            uri: part,
            rel_type: relationship.rel_type.clone(),
            number: element.parsed("sheetId").unwrap_or(id.0),
            visibility: element.attr("state").and_then(Visibility::from_name).unwrap_or_default(),
            id,
        });
    }
    if tabs.is_empty() {
        return Err(Error::Package("the workbook has no worksheet".to_owned()));
    }
    let names = root.child_local("definedNames").into_iter().flat_map(Element::elements);
    let names = names.filter_map(|name| {
        let sheet = name.parsed::<usize>("localSheetId");
        Some(DefinedName {
            name: name.shared("name").filter(|name| &**name != FILTER_DATABASE)?,
            sheet: match sheet {
                Some(position) => Some(tabs.get(position)?.id),
                None => None,
            },
            expression: Arc::new(read_formula(&crate::text::decode_text(&name.text()))),
            comment: name.shared("comment"),
            is_hidden: name.flag("hidden", false),
        })
    });
    workbook.names = Arc::new(names.collect());
    let array_names = array_names(&workbook);
    let is_array_name = |name: &str| array_names.contains(&*name.to_lowercase());
    // A cell with the default format in a row with another one needs a format of its own for it.
    let plain = StyleId(workbook.styles.len() as u32);
    let context =
        CellContext { strings: &strings, dynamic: &dynamic, plain, is_array_name: &is_array_name, dates: workbook.dates };
    let caches = read_caches(&reading, &uri, &root, &styles.formats, workbook.dates)?;
    workbook.pivot_caches = Arc::new(caches.iter().map(|entry| entry.cache.clone()).collect());
    let shared =
        Shared { package: &reading, context, dxfs: &styles.dxfs, people: &people, caches: &caches, formats: &styles.formats };
    let results = in_parallel(tabs.len(), |index| {
        let tab = &tabs[index];
        read_tab(tab, Worksheet::new(tab.id, tab.name.clone()), &shared)
    });
    let mut entries = FxHashMap::default();
    let mut uses_plain = false;
    for (tab, result) in tabs.iter().zip(results) {
        let (sheet, entry) = result?;
        uses_plain |= entry.sheet.extras.uses_plain;
        entries.insert(tab.id, entry);
        if let Some(place) = workbook.sheet_mut(tab.id) {
            *place = sheet;
        }
    }
    if uses_plain {
        let default = CellStyle::clone(workbook.styles.get(StyleId(0)));
        Arc::make_mut(&mut workbook.styles).push(default);
    }
    let records: Vec<(u32, String)> = caches.iter().map(|entry| (entry.cache.id, entry.uri.clone())).collect();
    let slicers = read_slicers(&reading, &uri, &mut workbook, &records, &mut entries)?;
    read_filtered_lists(&root, &tabs, &entries, &mut workbook);
    let active = root
        .path(Ns::X, &["bookViews", "workbookView"])
        .and_then(|view| view.parsed::<usize>("activeTab"))
        .and_then(|position| tabs.get(position))
        .filter(|tab| tab.visibility == Visibility::Visible)
        .or_else(|| tabs.iter().find(|tab| tab.visibility == Visibility::Visible))
        .unwrap_or(&tabs[0]);
    workbook.active_sheet = active.id;
    let selected: Vec<SheetId> = entries.iter().filter(|(_, entry)| entry.sheet.is_selected).map(|(id, _)| *id).collect();
    if selected.iter().any(|id| *id != active.id) {
        workbook.group_sheets(&selected);
    }
    let source = Source {
        package,
        format,
        uri,
        root,
        theme: Arc::new(theme.unwrap_or_default()),
        original: Some(workbook.clone()),
        styles,
        strings,
        metadata,
        dynamic,
        persons,
        people,
        sheets: entries,
        caches,
        slicers,
        macros: None,
    };
    Ok((workbook, source))
}

/// The hidden name that files have for the range of a filter.
const FILTER_DATABASE: &str = "_xlnm._FilterDatabase";

/// The lists that an advanced filter hides rows of. Only a hidden name says where they are.
fn read_filtered_lists(root: &Element, tabs: &[Tab], entries: &FxHashMap<SheetId, SheetEntry>, workbook: &mut Workbook) {
    let names = root.child_local("definedNames").into_iter().flat_map(Element::elements);
    for name in names.filter(|name| name.attr("name") == Some(FILTER_DATABASE)) {
        let Some(id) = name.parsed::<usize>("localSheetId").and_then(|place| tabs.get(place)).map(|tab| tab.id) else {
            continue;
        };
        let properties = entries.get(&id).and_then(|entry| entry.sheet.child("sheetPr"));
        let is_filtered = properties.is_some_and(|properties| properties.flag("filterMode", false));
        if !is_filtered || workbook.sheet(id).is_none_or(|sheet| sheet.auto_filter.is_some()) {
            continue;
        }
        let formula = read_formula(&crate::text::decode_text(&name.text()));
        let areas = areas_of(workbook, &CalculationEnvironment::default(), &formula, id).unwrap_or_default();
        if let (Some(area), Some(sheet)) = (areas.iter().find(|area| area.sheet == id), workbook.sheet_mut(id)) {
            sheet.filtered_list = Some(area.range);
        }
    }
}

/// The parts a package can reach from its relationships.
fn reachable(package: &Package) -> HashSet<String> {
    let mut known: HashSet<String> = HashSet::new();
    let mut open = vec!["/".to_owned()];
    while let Some(source) = open.pop() {
        for item in package.rels(&source).iter().filter(|item| !item.external) {
            let uri = ferroui_openxml::resolve_target(&source, &item.target);
            if known.insert(uri.to_ascii_lowercase()) {
                open.push(uri);
            }
        }
    }
    known
}

/// Removes the parts that nothing refers to any more, and that something referred to `before`.
fn remove_unreachable(package: &mut Package, before: &HashSet<String>) {
    let after = reachable(package);
    let is_lost = |uri: &str| {
        let uri = uri.to_ascii_lowercase();
        before.contains(&uri) && !after.contains(&uri)
    };
    let lost: Vec<String> = package.parts().iter().map(|part| part.uri().to_owned()).filter(|uri| is_lost(uri)).collect();
    for uri in lost {
        package.remove_part(&uri);
    }
}

/// What has to be written of a worksheet.
struct Plan<'a> {
    sheet: &'a Worksheet,
    entry: Option<&'a SheetEntry>,
    uri: String,
    number: u32,
    is_active: bool,
    /// Alone, or together with the active one.
    is_selected: bool,
    /// The part of the file is what it would be.
    is_unchanged: bool,
    comments_changed: bool,
    drawings_changed: bool,
}

impl Plan<'_> {
    /// The pivot tables of the worksheet, and what they were in the file.
    fn pivots(&self) -> Vec<(&PivotTable, Option<&PivotEntry>)> {
        let known = self.entry.map_or(&[][..], |entry| &entry.pivots);
        let tables = &self.sheet.pivots;
        let named = |name: &str| known.iter().find(|entry| *entry.table.name == *name);
        let new = |entry: &&PivotEntry| tables.iter().all(|table| table.name != entry.table.name);
        // One table with a new name is the one whose name is gone.
        let renamed = known.iter().find(new).filter(|_| {
            tables.iter().filter(|table| named(&table.name).is_none()).count() == 1 && known.iter().filter(new).count() == 1
        });
        tables.iter().map(|table| (table, named(&table.name).or(renamed))).collect()
    }
}

pub(crate) fn write_package(workbook: &Workbook, source: &Source, format: FileFormat) -> Result<Package> {
    let mut tidy = workbook.clone();
    tidy.tidy_slicers();
    let workbook = &tidy;
    let mut package = source.package.clone();
    let uri = if source.uri.is_empty() { "/xl/workbook.xml".to_owned() } else { source.uri.clone() };
    let original = source.original.as_ref();
    if original.is_none() {
        package.add_related("/", rel::OFFICE_DOCUMENT, &uri, format.content_type(), Vec::new());
    }
    let before = reachable(&package);

    // The worksheets, and what becomes of their parts.
    let mut next_number = source.sheets.values().map(|entry| entry.number).max().unwrap_or(0);
    let (active, group) = (workbook.active().map(|sheet| sheet.id), workbook.grouped_sheets());
    let plans: Vec<Plan> = workbook
        .sheets()
        .map(|sheet| {
            let entry = source.sheets.get(&sheet.id);
            let old = original.and_then(|original| original.sheet(sheet.id));
            let is_active = active == Some(sheet.id);
            let is_same = original.is_some_and(|original| original.is_same_sheet(workbook, sheet.id));
            let drawings_changed = !old.is_some_and(|old| Arc::ptr_eq(&old.drawings, &sheet.drawings));
            // Embedded objects and controls are in the drawing of the notes, too.
            let is_control = |drawing: &Drawing| matches!(drawing.content, DrawingContent::Control(_));
            let has_any = |entry: &SheetEntry| !entry.objects.is_empty() || !entry.controls.is_empty();
            let objects_changed = drawings_changed && (entry.is_some_and(has_any) || sheet.drawings.iter().any(is_control));
            let number = entry.map_or_else(
                || {
                    next_number += 1;
                    next_number
                },
                |entry| entry.number,
            );
            Plan {
                sheet,
                entry,
                uri: entry.map(|entry| entry.uri.clone()).unwrap_or_default(),
                number,
                is_active,
                is_selected: group.contains(&sheet.id),
                is_unchanged: entry.is_some() && (sheet.kind == SheetKind::Other || is_same),
                comments_changed: objects_changed
                    || !entry.is_some_and(|entry| {
                        Arc::ptr_eq(&entry.comments.comments, &sheet.comments) || entry.comments.comments == sheet.comments
                    }),
                drawings_changed,
            }
        })
        .collect();

    // Parts that are written again go first, so that their names are free.
    let kept: HashSet<&str> = plans.iter().map(|plan| &*plan.uri).filter(|uri| !uri.is_empty()).collect();
    let removed: Vec<String> =
        source.sheets.values().map(|entry| entry.uri.clone()).filter(|uri| !kept.contains(&**uri)).collect();
    package
        .rels_mut(&uri)
        .retain(|item| item.external || !removed.contains(&ferroui_openxml::resolve_target(&uri, &item.target)));
    let caches = CachePlan::all(workbook, source);
    let kept_caches: HashSet<&str> = caches.iter().filter_map(|plan| Some(&*plan.entry?.uri)).collect();
    let lost_caches: Vec<&str> = source.caches.iter().map(|entry| &*entry.uri).filter(|uri| !kept_caches.contains(uri)).collect();
    package
        .rels_mut(&uri)
        .retain(|item| item.external || !lost_caches.contains(&&*ferroui_openxml::resolve_target(&uri, &item.target)));
    let slicers = CacheWriter {
        workbook,
        original,
        entries: &source.slicers,
        tabs: plans.iter().map(|plan| (plan.sheet.id, plan.number)).collect(),
        old_tabs: source.sheets.iter().map(|(id, entry)| (*id, entry.number)).collect(),
    };
    let lost_slicers = slicers.lost();
    package
        .rels_mut(&uri)
        .retain(|item| item.external || !lost_slicers.contains(&&*ferroui_openxml::resolve_target(&uri, &item.target)));
    for plan in plans.iter().filter(|plan| !plan.is_unchanged && plan.entry.is_some()) {
        let pivots: Vec<String> = plan.pivots().into_iter().filter_map(|(_, entry)| Some(entry?.uri.clone())).collect();
        let is_lost = |target: &str| {
            let target = ferroui_openxml::resolve_target(&plan.uri, target);
            plan.entry.is_some_and(|entry| entry.pivots.iter().any(|known| known.uri == target)) && !pivots.contains(&target)
        };
        let drawing = plan.entry.and_then(|entry| entry.sheet.child("legacyDrawing")?.attr_ns(Ns::R, "id"));
        let lost = plan
            .entry
            .filter(|entry| plan.drawings_changed && !entry.objects.is_empty())
            .map(|entry| lost_relationships(&entry.sheet, &entry.objects, &plan.sheet.drawings))
            .unwrap_or_default();
        package.rels_mut(&plan.uri).retain(|item| match &*item.rel_type {
            _ if lost.contains(&item.id) => false,
            rel::WORKSHEET_COMMENTS | rel::WORKSHEET_THREADED_COMMENTS => !plan.comments_changed,
            rel::VML_DRAWING => !(plan.comments_changed && drawing == Some(&item.id)),
            rel::DRAWINGS | rel::SLICERS | rel::CONTROL_PROPERTIES => !plan.drawings_changed,
            rel::TABLE_DEFINITION => false,
            rel::PIVOT_TABLE => item.external || !is_lost(&item.target),
            _ => true,
        });
    }
    let is_changed = plans.iter().any(|plan| !plan.is_unchanged) || !removed.is_empty();
    if is_changed {
        package.rels_mut(&uri).retain(|item| item.rel_type != rel::CALCULATION_CHAIN);
    }
    remove_unreachable(&mut package, &before);

    let of_tables = workbook.slicer_caches.iter().filter(|cache| matches!(cache.source, SlicerSource::Table { .. }));
    let table_slicers = of_tables.map(|cache| cache.name.clone()).collect();
    let mut writer = WorkbookWriter {
        workbook,
        source,
        dxfs: source.styles.dxfs.clone(),
        people: source.people.clone(),
        drawings: DrawingWriter { table_slicers, ..Default::default() },
        formats: source.styles.formats.clone(),
        caches: FxHashMap::default(),
    };
    let caches: Vec<(u32, SmallStr)> =
        caches.iter().map(|plan| writer.write_cache(&mut package, &uri, plan)).collect::<Result<_>>()?;
    let slicers = slicers.write(&mut package, &uri, &writer.caches)?;
    let mut ids = Vec::new();
    let mut skeletons = Vec::new();
    for plan in &plans {
        let sheet_uri = if plan.uri.is_empty() {
            let (stem, kind, content_type) = match plan.sheet.kind {
                SheetKind::Chart => ("/xl/chartsheets/sheet", rel::CHARTSHEET, ct::CHARTSHEET),
                _ => ("/xl/worksheets/sheet", rel::WORKSHEET, ct::WORKSHEET),
            };
            let sheet_uri = package.free_uri(stem, "xml");
            package.add_related(&uri, kind, &sheet_uri, content_type, Vec::new());
            sheet_uri
        } else {
            plan.uri.clone()
        };
        let target = relative_target(&uri, &sheet_uri);
        let kind = plan.entry.map_or_else(
            || if plan.sheet.kind == SheetKind::Chart { rel::CHARTSHEET } else { rel::WORKSHEET },
            |entry| &*entry.rel_type,
        );
        ids.push(find_or_add(&mut package, &uri, kind, &target, &sheet_uri));
        if let Some(entry) = plan.entry.filter(|entry| plan.is_unchanged && entry.sheet.is_selected && !plan.is_selected) {
            let data = source.package.part(&entry.uri).map(|part| part.data()).transpose()?;
            if let (Some(data), Some(part)) = (data.and_then(|data| unselected(&data)), package.part_mut(&sheet_uri)) {
                part.set_data(data);
            }
        }
        if !plan.is_unchanged {
            skeletons.push((plan, sheet_uri.clone(), writer.write_sheet(&mut package, plan, &sheet_uri)));
        }
    }

    if is_changed || original.is_none() {
        let (strings, numbers) = write_strings(workbook, &source.strings);
        replace_part(&mut package, &uri, rel::SHARED_STRING_TABLE, "/xl/sharedStrings.xml", ct::SHARED_STRING_TABLE, strings);
        let known = source.dynamic.iter().position(|is_dynamic| *is_dynamic);
        let dynamic = known.unwrap_or(source.dynamic.len()) as u32 + 1;
        let uses_dynamic = std::sync::atomic::AtomicBool::new(false);
        let array_names = array_names(workbook);
        let is_array_name = |name: &str| array_names.contains(&*name.to_lowercase());
        let none = BTreeMap::new();
        let parts = in_parallel(skeletons.len(), |index| {
            let (plan, _, skeleton) = &skeletons[index];
            let cells = CellWriter {
                strings: &numbers,
                dynamic,
                uses_dynamic: &uses_dynamic,
                values: plan.entry.map_or(&none, |entry| &entry.sheet.extras.values),
                is_array_name: &is_array_name,
            };
            insert_cells(skeleton, plan.sheet, &cells)
        });
        for ((_, sheet_uri, _), data) in skeletons.iter().zip(parts) {
            if let Some(part) = package.part_mut(sheet_uri) {
                part.set_data(data);
            }
        }
        if uses_dynamic.into_inner() && known.is_none() {
            let metadata = with_dynamic(source.metadata.clone()).to_part();
            replace_part(&mut package, &uri, rel::CELL_METADATA, "/xl/metadata.xml", ct::CELL_METADATA, metadata);
        }
    }
    let same_styles = original.is_some_and(|original| {
        Arc::ptr_eq(&original.styles, &workbook.styles)
            && Arc::ptr_eq(&original.table_styles, &workbook.table_styles)
            && Arc::ptr_eq(&original.palette, &workbook.palette)
            && original.default_table_style == workbook.default_table_style
    });
    // The number of an explicit default format is beyond those of the file.
    let adds_plain = is_changed && source.sheets.values().any(|entry| entry.sheet.extras.uses_plain);
    let has_new_formats = writer.dxfs.len() != source.styles.dxfs.len() || writer.formats.len() != source.styles.formats.len();
    if !same_styles || adds_plain || has_new_formats {
        let styles = write_styles(workbook, &source.styles, &mut writer.dxfs, &mut writer.formats).to_part();
        replace_part(&mut package, &uri, rel::WORKBOOK_STYLES, "/xl/styles.xml", ct::WORKBOOK_STYLES, styles);
    }
    let same_theme = original
        .is_some_and(|original| original.palette.theme == workbook.palette.theme && original.theme_fonts == workbook.theme_fonts);
    if !same_theme {
        let theme = theme_of(&source.theme, workbook).element().to_part();
        replace_part(&mut package, &uri, rel::THEME, "/xl/theme/theme1.xml", ct::THEME, theme);
    }
    if writer.people.len() != source.people.len() {
        let people = write_people(source.persons.clone(), &writer.people);
        replace_part(&mut package, &uri, rel::WORKBOOK_PERSON, "/xl/persons/person.xml", ct::WORKBOOK_PERSON, people);
    }
    let is_same = !is_changed
        && original.is_some_and(|original| {
            let tabs = |workbook: &Workbook| {
                workbook.sheets().map(|sheet| (sheet.id, sheet.name.clone(), sheet.visibility)).collect::<Vec<_>>()
            };
            original.active_sheet == workbook.active_sheet
                && original.dates == workbook.dates
                && original.protection == workbook.protection
                && original.code_name == workbook.code_name
                && original.calculation == workbook.calculation
                && Arc::ptr_eq(&original.names, &workbook.names)
                && Arc::ptr_eq(&original.pivot_caches, &workbook.pivot_caches)
                && Arc::ptr_eq(&original.slicer_caches, &workbook.slicer_caches)
                && Arc::ptr_eq(&original.external, &workbook.external)
                && tabs(original) == tabs(workbook)
        });
    let has_old_links = original.is_some_and(|original| Arc::ptr_eq(&original.external, &workbook.external));
    let links = (!has_old_links).then(|| crate::external::write(&mut package, &uri, &workbook.external));
    let root = (!is_same).then(|| {
        let mut root = write_workbook(workbook, source, &plans, &ids, &caches, is_changed);
        if let Some(links) = links {
            replace_child(&mut root, "externalReferences", links);
        }
        if !slicers.is_empty() || !source.slicers.is_empty() {
            replace_workbook_lists(&mut root, &slicers, &|id| package.rels(&uri).get(id).is_some());
        }
        root.to_part()
    });
    if format.content_type() != source.format.content_type() && !format.has_macros() {
        remove_macros(&mut package, &uri);
    } else if let Some(macros) = &source.macros {
        // Signatures are of the macros that the file had.
        remove_macros(&mut package, &uri);
        if let Some(macros) = macros.as_ref().filter(|_| format.has_macros()) {
            replace_part(&mut package, &uri, rel::VBA_PROJECT, "/xl/vbaProject.bin", ct::VBA_PROJECT, macros.to_vec());
        }
    }
    if !is_same {
        remove_titles(&mut package)?;
    }
    if let Some(part) = package.part_mut(&uri) {
        if let Some(root) = root {
            part.set_data(root);
        }
        part.set_content_type(format.content_type());
    }
    Ok(package)
}

/// The relationship of `source` to a part, which may be written in another way than `target`.
pub(crate) fn find_or_add(package: &mut Package, source: &str, rel_type: &str, target: &str, uri: &str) -> SmallStr {
    let known = package
        .rels(source)
        .iter()
        .find(|item| !item.external && ferroui_openxml::resolve_target(source, &item.target).eq_ignore_ascii_case(uri))
        .map(|item| item.id.clone());
    known.unwrap_or_else(|| package.rels_mut(source).add(rel_type, target, false))
}

/// Replaces the data of a part of the workbook, or adds the part.
fn replace_part(package: &mut Package, source: &str, rel_type: &str, uri: &str, content_type: &str, data: Vec<u8>) {
    match package.related(source, rel_type) {
        Some(known) if package.part(&known).is_some() => {
            if let Some(part) = package.part_mut(&known) {
                part.set_data(data);
            }
        }
        _ => {
            let uri = free_uri(package, uri);
            package.add_related(source, rel_type, &uri, content_type, data);
        }
    }
}

/// The properties of a file can list its worksheets and names, which programs do without.
fn remove_titles(package: &mut Package) -> Result<()> {
    let uri = package.related("/", rel::EXTENDED_FILE_PROPERTIES);
    let Some(part) = uri.and_then(|uri| package.part_mut(&uri)) else { return Ok(()) };
    let mut root = part.element()?;
    let count = root.children.len();
    root.children
        .retain(|child| !matches!(child, Node::Element(child) if matches!(&*child.local, "HeadingPairs" | "TitlesOfParts")));
    if root.children.len() < count {
        part.set_data(root.to_part());
    }
    Ok(())
}

/// A file without macros has none of their parts.
fn remove_macros(package: &mut Package, uri: &str) {
    let before = reachable(package);
    package.rels_mut(uri).retain(|item| !item.rel_type.ends_with("/vbaProject"));
    remove_unreachable(package, &before);
}

/// A theme with the colors and the fonts that a workbook has now.
pub fn theme_of(theme: &Theme, workbook: &Workbook) -> Theme {
    let mut theme = theme.clone();
    let mut colors = theme.colors.clone();
    for (slot, rgb) in THEME_COLORS.iter().zip(workbook.palette.theme) {
        if colors.color(*slot).to_color().to_uint32() & 0xFF_FFFF != rgb {
            colors.set_color(*slot, Rgba::from_rgb(rgb));
        }
    }
    if colors != theme.colors {
        theme.set_colors(colors);
    }
    let (heading, body) = (&*workbook.theme_fonts.0, &*workbook.theme_fonts.1);
    if theme.fonts.major.latin != heading || theme.fonts.minor.latin != body {
        let mut fonts = theme.fonts.clone();
        fonts.major.latin = heading.to_owned();
        fonts.minor.latin = body.to_owned();
        theme.set_fonts(fonts);
    }
    theme
}

struct WorkbookWriter<'a> {
    workbook: &'a Workbook,
    source: &'a Source,
    dxfs: Dxfs,
    people: People,
    drawings: DrawingWriter,
    formats: NumberFormats,
    /// The parts of the records, by their numbers.
    caches: FxHashMap<u32, String>,
}

/// The records of pivot tables as they have to be written.
struct CachePlan<'a> {
    cache: &'a Arc<PivotCache>,
    entry: Option<&'a CacheEntry>,
}

impl<'a> CachePlan<'a> {
    /// The records that a file has to have: those of its tables, and those that were never of one.
    fn all(workbook: &'a Workbook, source: &'a Source) -> Vec<Self> {
        let uses = |workbook: &Workbook, id: u32| {
            workbook.sheets().any(|sheet| {
                let is_written = |table: &PivotTable| !table.is_fixed || source.sheets.contains_key(&sheet.id);
                sheet.pivots.iter().any(|table| table.cache == id && is_written(table))
            })
        };
        let was_unused = |id: u32| source.original.as_ref().is_some_and(|original| !uses(original, id));
        let entry = |cache: &PivotCache| source.caches.iter().find(|entry| entry.cache.id == cache.id);
        let plans = workbook.pivot_caches.iter().map(|cache| Self { cache, entry: entry(cache) });
        plans.filter(|plan| uses(workbook, plan.cache.id) || plan.entry.is_some() && was_unused(plan.cache.id)).collect()
    }
}

impl WorkbookWriter<'_> {
    /// Writes the records of pivot tables where they are not those of the file. The result is for the
    /// list in the workbook.
    fn write_cache(&mut self, package: &mut Package, workbook_uri: &str, plan: &CachePlan) -> Result<(u32, SmallStr)> {
        let cache = plan.cache;
        let uri = match plan.entry {
            Some(entry) => entry.uri.clone(),
            None => {
                let uri = free_uri(package, "/xl/pivotCache/pivotCacheDefinition1.xml");
                let kind = ct::PIVOT_TABLE_CACHE_DEFINITION;
                package.add_related(workbook_uri, rel::PIVOT_TABLE_CACHE_DEFINITION, &uri, kind, Vec::new());
                uri
            }
        };
        self.caches.insert(cache.id, uri.clone());
        if !plan.entry.is_some_and(|entry| Arc::ptr_eq(&entry.cache, cache) || entry.cache == *cache) {
            let old = plan.entry.and_then(|entry| self.source.package.part(&entry.uri)).map(|part| part.element()).transpose()?;
            let tables: Vec<_> =
                self.workbook.sheets().flat_map(|sheet| &*sheet.pivots).filter(|table| table.cache == cache.id).collect();
            let (mut root, records) = write_cache(cache, old, &tables, &mut self.formats, self.workbook.dates);
            root.remove_attr(Ns::R, "id");
            let known = package.related(&uri, rel::PIVOT_TABLE_CACHE_RECORDS);
            match records {
                Some(records) => {
                    let (kind, name) = (rel::PIVOT_TABLE_CACHE_RECORDS, "/xl/pivotCache/pivotCacheRecords1.xml");
                    replace_part(package, &uri, kind, name, ct::PIVOT_TABLE_CACHE_RECORDS, records);
                    if let Some(item) = package.rels(&uri).iter().find(|item| item.rel_type == kind) {
                        root.set_attr(Ns::R, "id", item.id.clone());
                    }
                }
                None => {
                    package.rels_mut(&uri).retain(|item| item.rel_type != rel::PIVOT_TABLE_CACHE_RECORDS);
                    known.iter().for_each(|uri| _ = package.remove_part(uri));
                }
            }
            if let Some(part) = package.part_mut(&uri) {
                part.set_data(root.to_part());
            }
        }
        let target = relative_target(workbook_uri, &uri);
        Ok((cache.id, find_or_add(package, workbook_uri, rel::PIVOT_TABLE_CACHE_DEFINITION, &target, &uri)))
    }

    /// Writes the pivot tables of a worksheet, whose relationships lead to them.
    fn write_pivots(&mut self, package: &mut Package, plan: &Plan, sheet_uri: &str) {
        for (table, entry) in plan.pivots() {
            if entry.is_some_and(|entry| entry.table == *table) {
                continue;
            }
            if entry.is_none() && table.is_fixed {
                // What makes it one is not in the model. Its cells stay.
                continue;
            }
            let Some(cache) = self.workbook.pivot_cache(table.cache) else { continue };
            let Some(cache_uri) = self.caches.get(&table.cache).cloned() else { continue };
            let old = entry.and_then(|entry| self.source.package.part(&entry.uri)).and_then(|part| part.element().ok());
            let old = old.zip(entry.map(|entry| &entry.table));
            let data = write_pivot(table, cache, old, &mut self.formats).to_part();
            let uri = match entry {
                Some(entry) => {
                    if let Some(part) = package.part_mut(&entry.uri) {
                        part.set_data(data);
                    }
                    entry.uri.clone()
                }
                None => {
                    let uri = free_uri(package, "/xl/pivotTables/pivotTable1.xml");
                    package.add_related(sheet_uri, rel::PIVOT_TABLE, &uri, ct::PIVOT_TABLE, data);
                    uri
                }
            };
            let target = relative_target(&uri, &cache_uri);
            let relationships = package.rels_mut(&uri);
            let is_same = relationships
                .iter()
                .any(|item| !item.external && ferroui_openxml::resolve_target(&uri, &item.target) == cache_uri);
            if !is_same {
                relationships.retain(|item| item.rel_type != rel::PIVOT_TABLE_CACHE_DEFINITION);
                relationships.add(rel::PIVOT_TABLE_CACHE_DEFINITION, &target, false);
            }
        }
    }

    /// Writes the parts of a worksheet, and gives its own part without the cells.
    fn write_sheet(&mut self, package: &mut Package, plan: &Plan, uri: &str) -> Vec<u8> {
        let sheet = plan.sheet;
        let mut parts = SheetParts { elements: Vec::new(), replaced: Vec::new(), slicers: None };
        let objects = plan.entry.map_or(&[][..], |entry| &entry.objects);
        let known = plan.entry.map_or(&[][..], |entry| &entry.controls);
        let old_shapes = plan.entry.and_then(|entry| entry.comments.shapes.as_ref());
        let controls = match plan.drawings_changed || plan.comments_changed {
            true => write_controls(sheet, known, old_shapes, plan.number),
            false => Vec::new(),
        };
        if plan.drawings_changed {
            let mut new: Vec<Element> = controls.iter().map(|control| add_control(package, uri, control)).collect();
            for local in LISTS {
                let old = plan.entry.and_then(|entry| entry.sheet.child(local));
                let list = old.and_then(|list| write_list(list, objects, &sheet.drawings));
                parts.replaced.push(local);
                parts.elements.extend(match local {
                    "controls" => write_control_list(list, known, std::mem::take(&mut new)),
                    _ => list,
                });
            }
            parts.replaced.push("drawing");
            if !sheet.drawings.is_empty() {
                let drawing = free_uri(package, "/xl/drawings/drawing1.xml");
                self.drawings.write(package, &drawing, &sheet.drawings, objects, &controls);
                let id = package.rels_mut(uri).add(rel::DRAWINGS, &relative_target(uri, &drawing), false);
                parts.elements.push(Element::x("drawing").with_attr_ns(Ns::R, "id", id));
            }
        }
        if plan.drawings_changed {
            let old = plan.entry.map_or(&[][..], |entry| &entry.slicers);
            let lists = write_parts(self.workbook, &sheet.drawings, old);
            if !old.is_empty() || lists.iter().any(Option::is_some) {
                let mut add = |list: Element| {
                    let part = package.free_uri("/xl/slicers/slicer", "xml");
                    package.add_related(uri, rel::SLICERS, &part, ct::SLICERS, list.to_part())
                };
                parts.slicers = Some(lists.map(|list| list.map(&mut add)));
            }
        }
        if plan.comments_changed {
            parts.replaced.push("legacyDrawing");
            let source = plan.entry.map(|entry| &entry.comments);
            let mut shapes = source.and_then(|source| source.shapes.clone());
            if let Some(shapes) = shapes.as_mut().filter(|_| !objects.is_empty()) {
                update_shapes(shapes, objects, &sheet.drawings);
            }
            let shapes = with_shapes(shapes, &controls, plan.number);
            let comments = write_comments(sheet, source, shapes.as_ref(), plan.number, &mut self.people);
            let mut add = |name: &str, rel_type: &str, content_type: &str, data: Option<Vec<u8>>| {
                let data = data?;
                let part = free_uri(package, name);
                Some(package.add_related(uri, rel_type, &part, content_type, data))
            };
            add("/xl/comments1.xml", rel::WORKSHEET_COMMENTS, ct::WORKSHEET_COMMENTS, comments.notes);
            add(
                "/xl/threadedComments/threadedComment1.xml",
                rel::WORKSHEET_THREADED_COMMENTS,
                ct::WORKSHEET_THREADED_COMMENTS,
                comments.thread,
            );
            if let Some(id) = add("/xl/drawings/vmlDrawing1.vml", rel::VML_DRAWING, ct::VML_DRAWING, comments.drawing) {
                let old = plan.entry.and_then(|entry| {
                    let id = entry.sheet.child("legacyDrawing")?.attr_ns(Ns::R, "id")?;
                    self.source.package.resolve(&plan.uri, id)
                });
                if let (Some(shapes), Some(old), Some(new)) = (&shapes, old, package.resolve(uri, &id)) {
                    copy_pictures(&self.source.package, &old, package, &new, shapes);
                }
                parts.elements.push(Element::x("legacyDrawing").with_attr_ns(Ns::R, "id", id));
            }
        }
        self.write_pivots(package, plan, uri);
        parts.replaced.push("tableParts");
        if !sheet.tables.is_empty() {
            let mut list = Element::x("tableParts").with_attr("count", sheet.tables.len().to_string());
            for table in &*sheet.tables {
                let old = plan.entry.and_then(|entry| entry.tables.iter().find(|known| known.table.id == table.id));
                let part = free_uri(package, old.map_or("/xl/tables/table1.xml", |old| &old.uri));
                let data = match old.filter(|old| old.table == *table) {
                    Some(old) => old.element.to_part(),
                    None => write_table(table, old.map(|old| &old.element), &mut self.dxfs).to_part(),
                };
                let id = package.add_related(uri, rel::TABLE_DEFINITION, &part, ct::TABLE_DEFINITION, data);
                if let Some(old) = old {
                    // The query that a table comes from.
                    *package.rels_mut(&part) = self.source.package.rels(&old.uri).clone();
                    for item in self.source.package.rels(&old.uri).iter().filter(|item| !item.external) {
                        let target = ferroui_openxml::resolve_target(&old.uri, &item.target);
                        if let (None, Some(known)) = (package.part(&target), self.source.package.part(&target)) {
                            if let Ok(data) = known.data() {
                                package.add_part(&target, known.content_type(), data);
                            }
                        }
                    }
                }
                list.push(Element::x("tablePart").with_attr_ns(Ns::R, "id", id));
            }
            parts.elements.push(list);
        }
        let source = plan.entry.map(|entry| &entry.sheet);
        debug_assert!(self.workbook.sheet(sheet.id).is_some());
        write_sheet(sheet, source, parts, &mut self.dxfs, package.rels_mut(uri), plan.is_selected)
    }
}

/// Adds the part of a form control, and gives what the worksheet part has of it.
fn add_control(package: &mut Package, uri: &str, control: &WrittenControl) -> Element {
    let part = free_uri(package, "/xl/ctrlProps/ctrlProp1.xml");
    let data = control.properties.to_part();
    control.item(&package.add_related(uri, rel::CONTROL_PROPERTIES, &part, ct::CONTROL_PROPERTIES, data))
}

/// The children of the workbook part in the order a file has to have them in.
const ORDER: [&str; 20] = [
    "fileVersion",
    "fileSharing",
    "workbookPr",
    "AlternateContent",
    "revisionPtr",
    "workbookProtection",
    "bookViews",
    "sheets",
    "functionGroups",
    "externalReferences",
    "definedNames",
    "calcPr",
    "oleSize",
    "customWorkbookViews",
    "pivotCaches",
    "smartTagPr",
    "webPublishing",
    "fileRecoveryPr",
    "webPublishObjects",
    "extLst",
];

/// Gives the workbook part another list, or none.
fn replace_child(root: &mut Element, local: &str, new: Option<Element>) {
    root.children.retain(|child| !matches!(child, Node::Element(child) if child.local == local));
    let Some(new) = new else { return };
    let place = |local: &str| ORDER.iter().position(|known| *known == local);
    let is_behind = |child: &Node| matches!(child, Node::Element(child) if place(&child.local) > place(local));
    let at = root.children.iter().position(is_behind).unwrap_or(root.children.len());
    root.children.insert(at, Node::Element(new));
}

fn write_workbook(
    workbook: &Workbook,
    source: &Source,
    plans: &[Plan],
    ids: &[SmallStr],
    caches: &[(u32, SmallStr)],
    is_changed: bool,
) -> Element {
    let mut root = if source.root.local.is_empty() {
        let mut root = Element::x("workbook");
        root.declarations = vec![(SmallStr::EMPTY, Ns::X), ("r".into(), Ns::R)];
        root
    } else {
        source.root.clone()
    };
    let mut take = |local: &str| {
        let position = root.children.iter().position(|child| matches!(child, Node::Element(child) if child.local == local));
        match position.map(|position| root.children.remove(position)) {
            Some(Node::Element(child)) => child,
            _ => Element::x(local),
        }
    };
    let mut properties = take("workbookPr");
    properties.set_flag("date1904", workbook.dates == DateSystem::Date1904, false);
    if let Some(name) = &workbook.code_name {
        properties.set("codeName", &**name);
    }

    let mut protection = take("workbookProtection");
    protection.set_flag("lockStructure", workbook.protection.structure, false);
    protection.set_flag("lockWindows", workbook.protection.windows, false);
    write_password(&mut protection, workbook.protection.password.as_ref(), "workbookPassword", "workbook");

    let mut views = take("bookViews");
    if views.child_local("workbookView").is_none() {
        let mut view = Element::x("workbookView");
        for (name, value) in [("xWindow", "0"), ("yWindow", "0"), ("windowWidth", "28800"), ("windowHeight", "15000")] {
            view.set(name, value);
        }
        views.push(view);
    }
    if let Some(view) = views.child_mut(Ns::X, "workbookView") {
        let active = plans.iter().position(|plan| plan.is_active).unwrap_or(0);
        if active == 0 {
            view.remove_attr(Ns::NONE, "activeTab");
        } else {
            view.set("activeTab", active.to_string());
        }
        if view.parsed::<usize>("firstSheet").is_some_and(|first| first > active) {
            view.remove_attr(Ns::NONE, "firstSheet");
        }
    }

    take("sheets");
    let mut sheets = Element::x("sheets");
    for (plan, id) in plans.iter().zip(ids) {
        let mut element = Element::x("sheet");
        element.set("name", crate::text::encode_text(&plan.sheet.name));
        element.set("sheetId", plan.number.to_string());
        if plan.sheet.visibility != Visibility::Visible {
            element.set("state", plan.sheet.visibility.to_name());
        }
        element.set_attr(Ns::R, "id", id.clone());
        sheets.push(element);
    }

    let old_names = take("definedNames");
    let names = write_names(workbook, source, &old_names);

    let mut calculation = take("calcPr");
    let settings = &workbook.calculation;
    let default = CalculationSettings::default();
    if settings.mode == CalculationMode::Automatic {
        calculation.remove_attr(Ns::NONE, "calcMode");
    } else {
        calculation.set("calcMode", settings.mode.to_name());
    }
    calculation.set_flag("iterate", settings.is_iterative, false);
    if settings.iterations == default.iterations {
        calculation.remove_attr(Ns::NONE, "iterateCount");
    } else {
        calculation.set("iterateCount", settings.iterations.to_string());
    }
    if settings.maximum_change == default.maximum_change {
        calculation.remove_attr(Ns::NONE, "iterateDelta");
    } else {
        calculation.set("iterateDelta", number_text(settings.maximum_change));
    }
    calculation.set_flag("fullPrecision", !settings.precision_as_displayed, true);
    if is_changed {
        // Without the version that calculated it last, Excel calculates a file when it opens it.
        calculation.remove_attr(Ns::NONE, "calcId");
    }

    take("pivotCaches");
    let mut records = Element::x("pivotCaches");
    for (number, id) in caches {
        records.push(Element::x("pivotCache").with_attr("cacheId", number.to_string()).with_attr_ns(Ns::R, "id", id.clone()));
    }

    let mut children = vec![properties, views, sheets];
    children.extend((!records.children.is_empty()).then_some(records));
    children.extend((!protection.attributes.is_empty()).then_some(protection));
    children.extend((!names.is_empty()).then(|| Element::x("definedNames").with_children(names)));
    children.extend((!calculation.attributes.is_empty()).then_some(calculation));
    root.children.extend(children.into_iter().map(Node::Element));
    let rank = |child: &Node| match child {
        Node::Element(child) => ORDER.iter().position(|known| child.local == *known).unwrap_or(3),
        Node::Text(_) => 0,
    };
    root.children.sort_by_key(rank);
    root
}

fn write_names(workbook: &Workbook, source: &Source, old: &Element) -> Vec<Element> {
    let position = |id: SheetId| workbook.sheet_position(id);
    // The old elements by their name and worksheet, for what the model does not know of them.
    let old_sheets: Vec<SheetId> = source.original.iter().flat_map(|original| original.sheets().map(|sheet| sheet.id)).collect();
    let known: FxHashMap<(String, Option<SheetId>), &Element> = old
        .elements()
        .filter_map(|element| {
            let sheet = element.parsed::<usize>("localSheetId").and_then(|position| old_sheets.get(position).copied());
            Some(((element.shared("name")?.to_lowercase(), sheet), element))
        })
        .collect();
    let mut names: Vec<(String, usize, Element)> = Vec::new();
    for name in &*workbook.names {
        let sheet = match name.sheet {
            Some(sheet) => match position(sheet) {
                Some(position) => Some(position),
                None => continue,
            },
            None => None,
        };
        let key = (name.name.to_lowercase(), name.sheet);
        let mut element = known.get(&key).map_or_else(|| Element::x("definedName"), |old| (*old).clone());
        element.set("name", crate::text::encode_text(&name.name));
        match sheet {
            Some(position) => element.set("localSheetId", position.to_string()),
            None => {
                element.remove_attr(Ns::NONE, "localSheetId");
            }
        }
        element.set_text("comment", name.comment.as_deref().unwrap_or_default());
        element.set_flag("hidden", name.is_hidden, false);
        element.children = text_element(Ns::X, "definedName", &name.expression.to_file_text()).children;
        names.push((key.0, sheet.unwrap_or(usize::MAX), element));
    }
    for (place, sheet) in workbook.sheets().enumerate() {
        let Some(range) = sheet.auto_filter.as_ref().map(|filter| filter.range).or(sheet.filtered_list) else { continue };
        let prefix = SheetPrefix { workbook: None, first: sheet.name.clone(), last: None };
        let reference = Reference { sheet: Some(prefix), area: Area::absolute(range) };
        let mut element = Element::x("definedName").with_text(Expression::Reference(reference).to_file_text());
        element.set("name", FILTER_DATABASE);
        element.set("localSheetId", place.to_string());
        element.set("hidden", "1");
        names.push((FILTER_DATABASE.to_lowercase(), place, element));
    }
    for cache in &*workbook.slicer_caches {
        let mut element = Element::x("definedName").with_text("#N/A");
        element.set("name", crate::text::encode_text(&cache.name));
        names.push((cache.name.to_lowercase(), usize::MAX, element));
    }
    // Excel writes them by name.
    names.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    names.into_iter().map(|(_, _, element)| element).collect()
}
