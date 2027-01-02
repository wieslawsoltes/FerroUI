//! The parts of slicers: how they look, and the filters they share.

use crate::drawings::DrawingObject;
use crate::objects::graphic_frame;
use crate::pivots::{extension, set_extension};
use crate::text::{encode_text, Attributes, Build};
use crate::workbook::SheetEntry;
use ferroui_openxml::compatibility::alternate;
use ferroui_openxml::xml::Node;
use ferroui_openxml::{ct, rel, relative_target, Element, Ns, Package, Result, SmallStr};
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent};
use ferroui_spreadsheet_core::pivot::SlicedField;
use ferroui_spreadsheet_core::slicer::{CrossFilter, Slicer, SlicerCache, SlicerSource};
use ferroui_spreadsheet_core::{CalculationEnvironment, ErrorKind, Expression, SheetId, Workbook};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

/// The lists of worksheets and of the workbook, of slicers for pivot tables and for tables.
const SHEET_LISTS: [&str; 2] = ["{A8765BA9-456A-4dab-B4F3-ACF838C121DE}", "{3A4CF648-6AED-40f4-86FF-DC5316D8AED3}"];
const WORKBOOK_LISTS: [&str; 2] = ["{BBE1A952-AA13-448e-AADC-164F8A28A991}", "{46BE6895-7355-4a93-B00E-2C351335B9C9}"];
const TABLE_CACHE: &str = "{2F2917AC-EB37-4324-AD4E-5DD8C200BD13}";
const HIDES_ITEMS: &str = "{470722E0-AACD-4C17-9CDC-17EF765DBC7E}";
/// The number by which slicers know the records of pivot tables.
const RECORDS: &str = "{725AE2AE-9491-48be-B2B4-4EB974FC3084}";

/// The filter of slicers in a file.
#[derive(Clone, Debug)]
pub(crate) struct SlicerEntry {
    pub uri: String,
    cache: Arc<SlicerCache>,
}

/// A slicer part of a worksheet.
#[derive(Clone, Debug)]
pub(crate) struct SlicerPart {
    is_of_table: bool,
    element: Element,
}

fn x15() -> Ns {
    Ns::of_prefix("x15").unwrap_or(Ns::NONE)
}

/// The names of the slicers in a drawing that stays as it is.
fn names_in(drawing: &Drawing) -> Vec<SmallStr> {
    let mut names = Vec::new();
    if let DrawingContent::Other(payload) = &drawing.content {
        if let Some(object) = payload.as_any().downcast_ref::<DrawingObject>() {
            object.element.visit(&mut |element| {
                if element.local == "slicer" && element.ns == Ns::SLE {
                    names.extend(element.attr("name").map(SmallStr::from));
                }
            });
        }
    }
    names.dedup();
    names
}

/// The name of a slicer that is the whole of a drawing.
fn only_slicer(drawing: &Drawing) -> Option<Arc<str>> {
    let DrawingContent::Other(payload) = &drawing.content else { return None };
    let object = payload.as_any().downcast_ref::<DrawingObject>()?;
    let data = object.content().child_local("graphic")?.child_local("graphicData")?;
    data.elements().next().filter(|element| element.is(Ns::SLE, "slicer"))?.shared("name")
}

/// Reads the slicer parts of a worksheet.
pub(crate) fn read_parts(package: &Package, uri: &str, entry: &SheetEntry) -> Result<Vec<SlicerPart>> {
    let mut parts = Vec::new();
    for item in package.rels(uri).iter().filter(|item| item.rel_type == rel::SLICERS && !item.external) {
        let Some(part) = package.resolve(uri, &item.id).and_then(|uri| package.part(&uri)) else { continue };
        let list = entry.sheet.extension(SHEET_LISTS[1]);
        let is_of_table = list.is_some_and(|list| list.elements().any(|own| own.attr_ns(Ns::R, "id") == Some(&item.id)));
        parts.push(SlicerPart { is_of_table, element: part.element()? });
    }
    Ok(parts)
}

fn cross_filter(element: &Element) -> CrossFilter {
    match element.attr("crossFilter") {
        Some("none") => CrossFilter::None,
        Some("showItemsWithNoData") => CrossFilter::InPlace,
        _ => CrossFilter::DataFirst,
    }
}

fn read_slicer(element: &Element, name: &Arc<str>) -> Slicer {
    Slicer {
        cache: element.shared("cache").unwrap_or_else(|| "".into()),
        caption: element.shared("caption").unwrap_or_else(|| name.clone()),
        shows_header: element.flag("showCaption", true),
        columns: element.parsed("columnCount").unwrap_or(1).clamp(1, Slicer::MOST_COLUMNS),
        row_height: element.parsed("rowHeight").filter(|height| *height > 0).unwrap_or(Slicer::ROW_HEIGHT),
        style: element.shared("style"),
        is_position_locked: element.flag("lockedPosition", false),
        first_item: element.parsed("startItem").unwrap_or(0),
    }
}

/// What a cache part says: the filter, the pivot tables with the numbers of their worksheets, and
/// the values that are not selected.
struct ReadCache {
    cache: SlicerCache,
    tables: Vec<(u32, Arc<str>)>,
    unselected: Vec<u32>,
}

/// The number that slicers have for the records of a pivot table.
fn records_number(root: &Element) -> Option<u32> {
    extension(root, RECORDS)?.parsed("pivotCacheId")
}

fn read_cache(root: &Element, workbook: &Workbook, records: &dyn Fn(u32) -> Option<u32>) -> Option<ReadCache> {
    let (name, source_name) = (root.shared("name")?, root.shared("sourceName")?);
    let hides_items_without_data = root
        .child_local("extLst")
        .is_some_and(|list| list.elements().any(|ext| ext.attr("uri").is_some_and(|uri| uri.eq_ignore_ascii_case(HIDES_ITEMS))));
    let tables = root.child_local("pivotTables").into_iter().flat_map(Element::elements);
    let tables: Vec<(u32, Arc<str>)> = tables.filter_map(|table| Some((table.parsed("tabId")?, table.shared("name")?))).collect();
    let (own, source, unselected) = if let Some(own) = extension(root, TABLE_CACHE) {
        (own, SlicerSource::Table { table: own.parsed("tableId")?, column: own.parsed("column")? }, Vec::new())
    } else {
        let own = root.child_local("data")?.child_local("tabular")?;
        let cache = records(own.parsed("pivotCacheId")?)?;
        let known = workbook.pivot_cache(cache)?;
        let field = known.fields[known.field_named(&source_name)? as usize].name.clone();
        let items = own.child_local("items").into_iter().flat_map(Element::elements);
        let unselected = items.filter(|item| !item.flag("s", false)).filter_map(|item| item.parsed("x")).collect();
        (own, SlicerSource::Pivot { cache, field }, unselected)
    };
    let cache = SlicerCache {
        name,
        source_name,
        source,
        is_descending: own.attr("sortOrder") == Some("descending"),
        uses_custom_lists: own.flag("customListSort", true),
        shows_deleted: own.flag("showMissing", true),
        cross_filter: cross_filter(own),
        hides_items_without_data,
    };
    Some(ReadCache { cache, tables, unselected })
}

/// Makes slicers of the drawings that are some, and connects pivot tables to them. Those of cubes
/// and those in groups stay drawings.
pub(crate) fn read_slicers(
    package: &Package,
    uri: &str,
    workbook: &mut Workbook,
    records: &[(u32, String)],
    entries: &mut FxHashMap<SheetId, SheetEntry>,
) -> Result<Vec<SlicerEntry>> {
    let relationships = package.rels(uri).iter().filter(|item| item.rel_type == rel::SLICER_CACHE && !item.external);
    let parts: Vec<_> = relationships.filter_map(|item| package.part(&package.resolve(uri, &item.id)?)).collect();
    if parts.is_empty() {
        return Ok(Vec::new());
    }
    let mut numbers = Vec::new();
    for (id, uri) in records {
        let number = package.part(uri).map(|part| part.element()).transpose()?.and_then(|root| records_number(&root));
        numbers.push((number.unwrap_or(*id), *id));
    }
    let records = |number: u32| numbers.iter().find(|(known, _)| *known == number).map(|(_, id)| *id);

    // The slicers of each worksheet, and the caches of those that are no drawing of their own.
    let mut slicers: Vec<(SheetId, u32, Slicer)> = Vec::new();
    let mut others: FxHashSet<Arc<str>> = FxHashSet::default();
    for sheet in workbook.sheets() {
        let parts = entries.get(&sheet.id).map_or(&[][..], |entry| &entry.slicers);
        let mut shown = FxHashMap::default();
        for drawing in &*sheet.drawings {
            shown.extend(only_slicer(drawing).map(|name| (name, drawing.id)));
        }
        for element in parts.iter().flat_map(|part| part.element.elements()) {
            let Some(name) = element.shared("name") else { continue };
            let slicer = read_slicer(element, &name);
            match shown.get(&name) {
                Some(drawing) => slicers.push((sheet.id, *drawing, slicer)),
                None => _ = others.insert(slicer.cache),
            }
        }
    }
    let mut known = Vec::new();
    for part in parts {
        let Some(read) = read_cache(&part.element()?, workbook, &records) else { continue };
        if others.contains(&read.cache.name) || !slicers.iter().any(|(_, _, slicer)| slicer.cache == read.cache.name) {
            continue;
        }
        if let SlicerSource::Pivot { field, .. } = &read.cache.source {
            for (number, name) in &read.tables {
                let Some((id, entry)) = entries.iter_mut().find(|(_, entry)| entry.number == *number) else { continue };
                connect(workbook, *id, name, (&read.cache.name, field), &read.unselected);
                for (known, table) in entry.pivots.iter_mut().zip(workbook.sheet(*id).iter().flat_map(|sheet| &*sheet.pivots)) {
                    known.table.clone_from(table);
                }
            }
        }
        known.push(SlicerEntry { uri: part.uri().to_owned(), cache: Arc::new(read.cache) });
    }
    workbook.slicer_caches = Arc::new(known.iter().map(|entry| entry.cache.clone()).collect());
    let is_marker = |expression: &Expression| matches!(expression, Expression::Error(ErrorKind::NotAvailable));
    if workbook.names.iter().any(|name| is_marker(&name.expression) && workbook.slicer_cache(&name.name).is_some()) {
        let names = workbook.names.iter();
        let names = names.filter(|name| !is_marker(&name.expression) || workbook.slicer_cache(&name.name).is_none());
        workbook.names = Arc::new(names.cloned().collect());
    }
    for (sheet, drawing, slicer) in slicers {
        if workbook.slicer_cache(&slicer.cache).is_none() {
            continue;
        }
        let drawings = workbook.sheet_mut(sheet).map(|sheet| Arc::make_mut(&mut sheet.drawings));
        if let Some(drawing) = drawings.and_then(|drawings| drawings.iter_mut().find(|known| known.id == drawing)) {
            drawing.content = DrawingContent::Slicer(Arc::new(slicer));
        }
    }
    Ok(known)
}

/// Connects a pivot table to a slicer. A field that is on no axis can lack its items: the slicer has them.
fn connect(workbook: &mut Workbook, sheet: SheetId, name: &str, slicer: (&Arc<str>, &Arc<str>), unselected: &[u32]) {
    let Some(known) = workbook.pivot(sheet, name).map(|(table, _)| table.cache) else { return };
    let Some(records) = workbook.pivot_cache(known).cloned() else { return };
    let tables = workbook.sheet_mut(sheet).map(|sheet| Arc::make_mut(&mut sheet.pivots));
    let Some(table) = tables.and_then(|tables| tables.iter_mut().find(|table| *table.name == *name)) else { return };
    table.slicers.push(SlicedField { slicer: slicer.0.clone(), field: slicer.1.clone() });
    let Some(field) = records.field_named(slicer.1).filter(|_| !table.is_fixed) else { return };
    if !unselected.is_empty() && table.fields.get(field as usize).is_some_and(|field| field.items.is_empty()) {
        table.complete_items(&records, field);
        table.show_items(field, |value| !unselected.contains(&value));
    }
}

/// A slicer as a drawing, with a shape for programs that do not know slicers.
pub(crate) fn write_frame(drawing: &Drawing, is_of_table: bool) -> Element {
    let own = Element::new(Ns::SLE, "slicer").with_declaration(Ns::SLE).with_attr("name", encode_text(&drawing.name));
    let requires = match is_of_table {
        true => Ns::intern("http://schemas.microsoft.com/office/drawing/2012/slicer", "sle15"),
        false => Ns::A14,
    };
    let text = "This shape represents a slicer, which this version of the program does not show.";
    let fallback = Element::clone(&DrawingObject::text_box(text).element);
    alternate(requires, graphic_frame(Ns::SLE, own), Some(fallback)).with_declaration(Ns::MC)
}

fn write_slicer(name: &str, slicer: &Slicer, old: Option<&Element>) -> Element {
    let mut element = old.cloned().unwrap_or_else(|| Element::new(Ns::X14, "slicer"));
    element.set("name", encode_text(name));
    element.set("cache", encode_text(&slicer.cache));
    element.set("caption", encode_text(&slicer.caption));
    for (name, value, usual) in [("columnCount", slicer.columns, 1), ("startItem", slicer.first_item, 0)] {
        element.set_text(name, &if value == usual { String::new() } else { value.to_string() });
    }
    element.set_flag("showCaption", slicer.shows_header, true);
    element.set_text("style", slicer.style.as_deref().unwrap_or_default());
    element.set_flag("lockedPosition", slicer.is_position_locked, false);
    element.set("rowHeight", slicer.row_height.to_string());
    element
}

fn new_part(local: &str) -> Element {
    let mut root = Element::new(Ns::X14, local);
    root.declarations = vec![(SmallStr::EMPTY, Ns::X14), ("mc".into(), Ns::MC), ("x".into(), Ns::X)];
    root.set_attr(Ns::MC, "Ignorable", "x");
    root
}

/// The slicer parts of a worksheet: those of pivot tables, and those of tables.
pub(crate) fn write_parts(workbook: &Workbook, drawings: &[Drawing], old: &[SlicerPart]) -> [Option<Element>; 2] {
    let old_element = |name: &str| {
        let elements = old.iter().flat_map(|part| part.element.elements().map(|element| (part.is_of_table, element)));
        elements.into_iter().find(|(_, element)| element.shared("name").is_some_and(|known| *known == *name))
    };
    let mut lists = [Vec::new(), Vec::new()];
    for drawing in drawings {
        if let DrawingContent::Slicer(slicer) = &drawing.content {
            let Some(cache) = workbook.slicer_cache(&slicer.cache) else { continue };
            let is_of_table = matches!(cache.source, SlicerSource::Table { .. });
            let old = old_element(&drawing.name).map(|(_, element)| element);
            lists[usize::from(is_of_table)].push(write_slicer(&drawing.name, slicer, old));
        }
        for (is_of_table, element) in names_in(drawing).iter().filter_map(|name| old_element(name)) {
            lists[usize::from(is_of_table)].push(element.clone());
        }
    }
    let mut index = 0;
    lists.map(|list| {
        let root = old.iter().find(|part| part.is_of_table == (index == 1)).map(|part| part.element.clone());
        index += 1;
        (!list.is_empty()).then(|| {
            let mut root = root.unwrap_or_else(|| new_part("slicers"));
            root.children = list.into_iter().map(Node::Element).collect();
            root
        })
    })
}

/// The entry of an extension list that leads to parts. `ids` are their relationships.
fn write_list(uri: &str, outer: (Ns, &str), inner: &str, ids: &[SmallStr]) -> Element {
    let mut list = Element::new(outer.0, outer.1).with_declaration(Ns::X14);
    for id in ids {
        list.push(Element::new(Ns::X14, inner).with_attr_ns(Ns::R, "id", id.clone()));
    }
    let mut ext = Element::x("ext").with_attr("uri", uri).with_child(list);
    if outer.0 != Ns::X14 {
        ext = ext.with_declaration(outer.0);
    }
    ext
}

fn is_list(node: &Node, lists: &[&str; 2]) -> bool {
    let Node::Element(ext) = node else { return false };
    ext.attr("uri").is_some_and(|uri| lists.iter().any(|known| known.eq_ignore_ascii_case(uri)))
}

/// Puts the slicers of a worksheet in the place of those that it had. `ids` are the relationships to
/// their parts: of pivot tables, and of tables.
pub(crate) fn replace_sheet_lists(extensions: &mut Element, ids: &[Option<SmallStr>; 2]) {
    extensions.children.retain(|ext| !is_list(ext, &SHEET_LISTS));
    for (uri, id) in SHEET_LISTS.iter().zip(ids) {
        if let Some(id) = id {
            extensions.push(write_list(uri, (Ns::X14, "slicerList"), "slicer", std::slice::from_ref(id)));
        }
    }
}

/// Puts the filters of slicers in the list of the workbook. Those that are not known, and lead
/// somewhere, stay.
pub(crate) fn replace_workbook_lists(root: &mut Element, known: &[(bool, SmallStr)], is_there: &dyn Fn(&str) -> bool) {
    let position = root.children.iter().position(|child| matches!(child, Node::Element(child) if child.local == "extLst"));
    let mut extensions = match position.map(|position| root.children.remove(position)) {
        Some(Node::Element(extensions)) => extensions,
        _ => Element::x("extLst"),
    };
    let mut ids = [Vec::new(), Vec::new()];
    for (list, uri) in ids.iter_mut().zip(WORKBOOK_LISTS) {
        let old = extensions.elements().filter(|ext| ext.attr("uri").is_some_and(|known| known.eq_ignore_ascii_case(uri)));
        let old = old.flat_map(Element::elements).flat_map(Element::elements).filter_map(|item| item.attr_ns(Ns::R, "id"));
        list.extend(old.filter(|id| is_there(id)).map(SmallStr::from));
    }
    for (is_of_table, id) in known {
        if !ids.iter().any(|list| list.contains(id)) {
            ids[usize::from(*is_of_table)].push(id.clone());
        }
    }
    extensions.children.retain(|ext| !is_list(ext, &WORKBOOK_LISTS));
    for ((uri, ids), outer) in WORKBOOK_LISTS.iter().zip(ids).zip([Ns::X14, x15()]) {
        if !ids.is_empty() {
            extensions.push(write_list(uri, (outer, "slicerCaches"), "slicerCache", &ids));
        }
    }
    if !extensions.children.is_empty() {
        root.push(extensions);
    }
}

/// The part of a filter, as a workbook has it. `number` is that of its records, `tabs` are those of
/// the worksheets.
fn write_cache(
    workbook: &Workbook,
    cache: &SlicerCache,
    number: u32,
    tabs: &FxHashMap<SheetId, u32>,
    old: Option<&Element>,
) -> Element {
    let mut root = old.cloned().unwrap_or_else(|| new_part("slicerCacheDefinition"));
    root.set("name", encode_text(&cache.name));
    root.set("sourceName", encode_text(&cache.source_name));
    let set = |element: &mut Element| {
        let order = if cache.is_descending { "descending" } else { "" };
        element.set_text("sortOrder", order);
        element.set_flag("customListSort", cache.uses_custom_lists, true);
        element.set_text(
            "crossFilter",
            match cache.cross_filter {
                CrossFilter::None => "none",
                CrossFilter::DataFirst => "",
                CrossFilter::InPlace => "showItemsWithNoData",
            },
        );
    };
    let take = |root: &mut Element, local: &str| {
        let position = root.children.iter().position(|child| matches!(child, Node::Element(child) if child.local == local));
        position.map(|position| root.children.remove(position)).and_then(|node| match node {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    };
    let mut extensions = take(&mut root, "extLst").unwrap_or_else(|| Element::new(Ns::X14, "extLst"));
    let (old_data, _) = (take(&mut root, "data"), take(&mut root, "pivotTables"));
    let old_table = extension(&Element::x("").with_child(extensions.clone()), TABLE_CACHE).cloned();
    extensions.children.retain(|ext| !is_list(ext, &[TABLE_CACHE, HIDES_ITEMS]));
    let mut extend = |uri: &str, content: Element| {
        extensions.push(Element::x("ext").with_declaration(x15()).with_attr("uri", uri).with_child(content));
    };
    match &cache.source {
        SlicerSource::Table { table, column } => {
            let mut own = old_table.unwrap_or_else(|| Element::new(x15(), "tableSlicerCache"));
            own.set("tableId", table.to_string());
            own.set("column", column.to_string());
            set(&mut own);
            extend(TABLE_CACHE, own);
        }
        SlicerSource::Pivot { .. } => {
            let tables = workbook.sliced_pivots(&cache.name).into_iter().filter_map(|(sheet, name)| {
                let table = Element::new(Ns::X14, "pivotTable").with_attr("tabId", tabs.get(&sheet)?.to_string());
                Some(table.with_attr("name", encode_text(&name)))
            });
            let tables: Vec<Element> = tables.collect();
            if !tables.is_empty() {
                root.push(Element::new(Ns::X14, "pivotTables").with_children(tables));
            }
            let old = old_data.as_ref().and_then(|data| data.child_local("tabular")).cloned();
            let mut own = old.unwrap_or_else(|| Element::new(Ns::X14, "tabular"));
            own.set("pivotCacheId", number.to_string());
            set(&mut own);
            own.set_flag("showMissing", cache.shows_deleted, true);
            let all = SlicerCache { hides_items_without_data: false, ..cache.clone() };
            let items = workbook.slicer_items(&all, &CalculationEnvironment::default());
            let items = items.iter().map(|item| {
                let mut element = Element::new(Ns::X14, "i").with_attr("x", item.place.to_string());
                element.set_flag("s", item.is_selected, false);
                element.set_flag("nd", !item.has_data, false);
                element
            });
            let items: Vec<Element> = items.collect();
            own.children.clear();
            own.push(Element::new(Ns::X14, "items").with_attr("count", items.len().to_string()).with_children(items));
            root.push(Element::new(Ns::X14, "data").with_child(own));
        }
    }
    if cache.hides_items_without_data {
        extend(HIDES_ITEMS, Element::new(x15(), "slicerCacheHideItemsWithNoData"));
    }
    if !extensions.children.is_empty() {
        root.push(extensions);
    }
    root
}

/// What is written of the filters of slicers: the workbook, and its state in the file.
pub(crate) struct CacheWriter<'a> {
    pub workbook: &'a Workbook,
    pub original: Option<&'a Workbook>,
    pub entries: &'a [SlicerEntry],
    /// The numbers of the worksheets in the file.
    pub tabs: FxHashMap<SheetId, u32>,
    pub old_tabs: FxHashMap<SheetId, u32>,
}

impl CacheWriter<'_> {
    /// The parts of filters that are gone.
    pub fn lost(&self) -> Vec<&str> {
        let is_there = |entry: &&SlicerEntry| self.workbook.slicer_cache(&entry.cache.name).is_some();
        self.entries.iter().filter(|entry| !is_there(entry)).map(|entry| &*entry.uri).collect()
    }

    /// Writes the filters that are not as they were. `records` are the parts of the records of pivot
    /// tables. The results are for the list of the workbook: whether it is one of a table, and the
    /// relationship.
    pub fn write(
        &self,
        package: &mut Package,
        workbook_uri: &str,
        records: &FxHashMap<u32, String>,
    ) -> Result<Vec<(bool, SmallStr)>> {
        let mut ids = Vec::new();
        let mut numbers = FxHashMap::default();
        for cache in &*self.workbook.slicer_caches {
            let number = match &cache.source {
                SlicerSource::Table { .. } => 0,
                SlicerSource::Pivot { cache, .. } => match numbers.get(cache) {
                    Some(number) => *number,
                    None => {
                        let Some(uri) = records.get(cache) else { continue };
                        let number = number_records(package, uri, *cache, records)?;
                        numbers.insert(*cache, number);
                        number
                    }
                },
            };
            let entry = self.entries.iter().find(|entry| entry.cache.name == cache.name);
            let uri = match entry {
                Some(entry) => {
                    let old = package.part(&entry.uri).map(|part| part.element()).transpose()?;
                    let data = write_cache(self.workbook, cache, number, &self.tabs, old.as_ref()).to_part();
                    let is_same = self.original.is_some_and(|original| {
                        write_cache(original, &entry.cache, number, &self.old_tabs, old.as_ref()).to_part() == data
                    });
                    if let Some(part) = package.part_mut(&entry.uri).filter(|_| !is_same) {
                        part.set_data(data);
                    }
                    entry.uri.clone()
                }
                None => {
                    let uri = package.free_uri("/xl/slicerCaches/slicerCache", "xml");
                    let data = write_cache(self.workbook, cache, number, &self.tabs, None).to_part();
                    package.add_related(workbook_uri, rel::SLICER_CACHE, &uri, ct::SLICER_CACHE, data);
                    uri
                }
            };
            let target = relative_target(workbook_uri, &uri);
            let id = crate::workbook::find_or_add(package, workbook_uri, rel::SLICER_CACHE, &target, &uri);
            ids.push((matches!(cache.source, SlicerSource::Table { .. }), id));
        }
        Ok(ids)
    }
}

/// The number that slicers have for records, which get one if they have none.
fn number_records(package: &mut Package, uri: &str, id: u32, all: &FxHashMap<u32, String>) -> Result<u32> {
    let root = |package: &Package, uri: &str| package.part(uri).map(|part| part.element()).transpose();
    let Some(mut own) = root(package, uri)? else { return Ok(id) };
    if let Some(number) = records_number(&own) {
        return Ok(number);
    }
    let mut taken = Vec::new();
    for other in all.values().filter(|other| *other != uri) {
        taken.extend(root(package, other)?.and_then(|root| records_number(&root)));
    }
    let number = (id.max(1)..).find(|number| !taken.contains(number)).unwrap_or(id);
    set_extension(&mut own, RECORDS, "pivotCacheDefinition", "pivotCacheId", Some(&number.to_string()));
    if let Some(part) = package.part_mut(uri) {
        part.set_data(own.to_part());
    }
    Ok(number)
}
