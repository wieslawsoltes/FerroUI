//! Pivot tables and the records they sum up.

use crate::cells::parse_iso_date;
use crate::names::Named;
use crate::styles::NumberFormats;
use crate::text::{decode_text, encode_text, number_text, push_integer, push_number, range_text, Attributes, Build};
use ferroui_openxml::xml::{decode, escape_attribute, Node, Reader};
use ferroui_openxml::{Element, Ns, Result, SmallStr};
use ferroui_spreadsheet_core::pivot::{
    AxisField, BaseItem, CacheField, DateUnit, FieldGroup, GroupKind, PageField, PivotCache, PivotCondition, PivotField,
    PivotFilter, PivotFunction, PivotItem, PivotLine, PivotLineKind, PivotOptions, PivotSort, PivotSource, PivotStyleInfo,
    PivotTable, PivotValue, PivotValues, ShowAs, Subtotals, TopUnit, ValueField,
};
use ferroui_spreadsheet_core::validation::ComparisonOperator;
use ferroui_spreadsheet_core::{DateSystem, ErrorKind};
use std::sync::Arc;

/// The records of a file: where they are, and what they were when they were read.
#[derive(Clone, Debug)]
pub(crate) struct CacheEntry {
    pub uri: String,
    pub cache: Arc<PivotCache>,
    /// A cube, or items that are calculated of others. Its tables stay as they are.
    is_fixed: bool,
}

/// A pivot table of a file.
#[derive(Clone, Debug)]
pub(crate) struct PivotEntry {
    pub uri: String,
    pub table: PivotTable,
}

const VALUES: &str = "-2";
/// The same field in references, where it has no sign.
const VALUES_REFERENCE: &str = "4294967294";
const PREVIOUS: u32 = 1_048_828;
const NEXT: u32 = 1_048_829;
const FIELD_EXTENSION: &str = "{2946ED86-A175-432a-8AC1-64E0C546D7DE}";
const VALUE_EXTENSION: &str = "{E15A36E0-9728-4e99-A89B-3F7291B0FE68}";
const TABLE_EXTENSION: &str = "{962EF5D1-5CA2-4c93-8EF4-DBF5C05439D2}";

fn function_names(function: PivotFunction) -> [&'static str; 3] {
    // The names of value fields, of subtotals in fields, and of items.
    match function {
        PivotFunction::Sum => ["sum", "sumSubtotal", "sum"],
        PivotFunction::Count => ["count", "countASubtotal", "countA"],
        PivotFunction::Average => ["average", "avgSubtotal", "avg"],
        PivotFunction::Maximum => ["max", "maxSubtotal", "max"],
        PivotFunction::Minimum => ["min", "minSubtotal", "min"],
        PivotFunction::Product => ["product", "productSubtotal", "product"],
        PivotFunction::CountNumbers => ["countNums", "countSubtotal", "count"],
        PivotFunction::StandardDeviation => ["stdDev", "stdDevSubtotal", "stdDev"],
        PivotFunction::StandardDeviationOfAll => ["stdDevp", "stdDevPSubtotal", "stdDevP"],
        PivotFunction::Variance => ["var", "varSubtotal", "var"],
        PivotFunction::VarianceOfAll => ["varp", "varPSubtotal", "varP"],
    }
}

fn function_named(place: usize, name: &str) -> Option<PivotFunction> {
    PivotFunction::ALL.into_iter().find(|function| function_names(*function)[place] == name)
}

fn read_value(local: &str, text: Option<&str>, dates: DateSystem) -> Option<PivotValue> {
    let text = text.unwrap_or_default();
    Some(match local {
        "s" => PivotValue::Text(decode_text(text).as_ref().into()),
        "n" => PivotValue::Number(text.trim().parse().ok()?),
        "d" => PivotValue::Date(parse_iso_date(text.trim(), dates)?),
        "b" => PivotValue::Boolean(crate::text::parse_flag(text)),
        "e" => PivotValue::Error(text.parse().unwrap_or(ErrorKind::NotAvailable)),
        "m" => PivotValue::Blank,
        _ => return None,
    })
}

fn read_values(element: Option<&Element>, dates: DateSystem) -> Vec<PivotValue> {
    // Each child is an item, and what refers to them counts all of them.
    let value = |item: &Element| read_value(&item.local, item.attr("v"), dates).unwrap_or_default();
    element.into_iter().flat_map(Element::elements).map(value).collect()
}

fn read_group(element: &Element, own: u32, dates: DateSystem) -> Option<FieldGroup> {
    let base = element.parsed("base").unwrap_or(own);
    let items = read_values(element.child_local("groupItems"), dates);
    if let Some(list) = element.child_local("discretePr") {
        let places = list.elements().map(|place| place.parsed("v").unwrap_or(0)).collect();
        return Some(FieldGroup { base, kind: GroupKind::Items(places), is_auto: (false, false), items });
    }
    let range = element.child_local("rangePr")?;
    let is_auto = (range.flag("autoStart", true), range.flag("autoEnd", true));
    let interval = range.parsed("groupInterval").unwrap_or(1.0);
    let unit = range.attr("groupBy").and_then(DateUnit::from_name);
    let kind = match unit {
        Some(unit) => {
            let day = |name: &str| range.attr(name).and_then(|date| parse_iso_date(date, dates));
            GroupKind::Dates { unit, start: day("startDate")?, end: day("endDate")?, interval }
        }
        None => GroupKind::Numbers {
            start: range.parsed("startNum").unwrap_or(0.0),
            end: range.parsed("endNum").unwrap_or(0.0),
            interval,
        },
    };
    Some(FieldGroup { base, kind, is_auto, items })
}

fn read_source(root: &Element) -> PivotSource {
    let source = root.child_local("cacheSource").filter(|source| source.attr("type") == Some("worksheet"));
    let Some(source) = source.and_then(|source| source.child_local("worksheetSource")) else { return PivotSource::External };
    if source.attr_ns(Ns::R, "id").is_some() {
        // The cells of another file.
        return PivotSource::External;
    }
    match (source.shared("name"), source.shared("sheet"), source.parsed("ref")) {
        (Some(name), ..) => PivotSource::Name(name),
        (_, Some(sheet), Some(range)) => PivotSource::Range { sheet, range },
        _ => PivotSource::External,
    }
}

/// Reads a cache. The records are a part of their own, which can be missing.
pub(crate) fn read_cache(
    id: u32,
    uri: &str,
    root: &Element,
    records: Option<&[u8]>,
    formats: &NumberFormats,
    dates: DateSystem,
) -> Result<CacheEntry> {
    let is_cube = root.child_local("cacheHierarchies").is_some_and(|list| list.elements().next().is_some());
    let is_fixed = is_cube || root.child_local("calculatedItems").is_some();
    let list = || root.child_local("cacheFields").into_iter().flat_map(Element::elements);
    let mut fields: Vec<CacheField> = Vec::new();
    for (element, own) in list().zip(0..) {
        let group = element.child_local("fieldGroup");
        fields.push(CacheField {
            name: element.shared("name").unwrap_or_default(),
            values: read_values(element.child_local("sharedItems"), dates),
            records: Vec::new(),
            format: element.parsed("numFmtId").and_then(|number| formats.code(number)),
            formula: element.shared("formula"),
            parent: group.and_then(|group| group.parsed("par")),
            group: group.and_then(|group| read_group(group, own, dates)),
        });
    }
    let limit = fields.len() as u32;
    for field in &mut fields {
        field.parent = field.parent.filter(|parent| *parent < limit);
        field.group = field.group.take().filter(|group| group.base < limit);
    }
    let mut count = root.parsed("recordCount").unwrap_or(0);
    if let Some(records) = records {
        // Fields that are computed of others are not among the records.
        let places: Vec<usize> =
            list().zip(0..).filter(|(field, _)| field.flag("databaseField", true)).map(|(_, place)| place).collect();
        count = read_records(records, &mut fields, &places, dates)?;
    }
    let cache = PivotCache {
        id,
        source: read_source(root),
        fields,
        count,
        refresh_on_open: root.flag("refreshOnLoad", false),
        saves_records: root.flag("saveData", true),
    };
    Ok(CacheEntry { uri: uri.to_owned(), cache: Arc::new(cache), is_fixed })
}

fn read_records(bytes: &[u8], fields: &mut [CacheField], places: &[usize], dates: DateSystem) -> Result<usize> {
    let text = decode(bytes)?;
    let mut reader = Reader::new(text.strip_prefix('\u{FEFF}').unwrap_or(&text));
    reader.root()?;
    let mut pools: Vec<PivotValues> =
        places.iter().map(|place| PivotValues::new(std::mem::take(&mut fields[*place].values))).collect();
    let mut records: Vec<Vec<u32>> = vec![Vec::new(); places.len()];
    let mut count = 0;
    while reader.next_child()?.is_some() {
        let mut column = 0;
        while let Some(item) = reader.next_child()? {
            if let (Some(pool), Some(list)) = (pools.get_mut(column), records.get_mut(column)) {
                let place = if item.local == "x" {
                    let place = reader.raw_attr("v").and_then(|place| place.parse().ok()).unwrap_or(0);
                    if place as usize >= pool.len() {
                        pool.place(PivotValue::Blank)
                    } else {
                        place
                    }
                } else {
                    let text = reader.attr("v");
                    pool.place(read_value(item.local, text.as_deref(), dates).unwrap_or_default())
                };
                list.push(place);
            }
            column += 1;
            reader.skip_element()?;
        }
        count += 1;
        for (pool, list) in pools.iter_mut().zip(&mut records) {
            if list.len() < count {
                list.push(pool.place(PivotValue::Blank));
            }
        }
    }
    for ((place, pool), records) in places.iter().zip(pools).zip(records) {
        fields[*place].values = pool.into_values();
        fields[*place].records = records;
    }
    Ok(count)
}

pub(crate) fn extension<'a>(element: &'a Element, uri: &str) -> Option<&'a Element> {
    let list = element.child_local("extLst")?;
    list.elements().find(|ext| ext.attr("uri").is_some_and(|known| known.eq_ignore_ascii_case(uri)))?.elements().next()
}

fn read_field(element: &Element, formats: &NumberFormats) -> PivotField {
    let functions: Vec<PivotFunction> =
        PivotFunction::ALL.into_iter().filter(|function| element.flag(function_names(*function)[1], false)).collect();
    let items = element.child_local("items").into_iter().flat_map(Element::elements);
    let is_item = |item: &&Element| item.attr("t").is_none_or(|kind| kind == "data") && item.attr("x").is_some();
    let sort_by = element.child_local("autoSortScope").and_then(|scope| {
        let references = scope.child_local("pivotArea")?.child_local("references")?;
        let own = references.elements().find(|reference| reference.attr("field") == Some(VALUES_REFERENCE))?;
        own.child_local("x")?.parsed("v").or(Some(0))
    });
    PivotField {
        caption: element.shared("name"),
        items: items
            .filter(is_item)
            .map(|item| PivotItem {
                value: item.parsed("x").unwrap_or(0),
                caption: item.shared("n"),
                is_hidden: item.flag("h", false),
                is_collapsed: !item.flag("sd", true),
            })
            .collect(),
        is_outline: element.flag("outline", true),
        is_compact: element.flag("compact", true),
        subtotals: if !functions.is_empty() {
            Subtotals::Functions(functions)
        } else if element.flag("defaultSubtotal", true) {
            Subtotals::Automatic
        } else {
            Subtotals::None
        },
        subtotals_on_top: element.flag("subtotalTop", true),
        repeats_labels: extension(element, FIELD_EXTENSION).is_some_and(|own| own.flag("fillDownLabels", false)),
        has_blank_rows: element.flag("insertBlankRow", false),
        has_page_breaks: element.flag("insertPageBreak", false),
        shows_empty_items: element.flag("showAll", true),
        sort: match element.attr("sortType") {
            Some("ascending") => PivotSort::Ascending,
            Some("descending") => PivotSort::Descending,
            _ => PivotSort::Manual,
        },
        sort_by,
        has_several_items: element.flag("multipleItemSelectionAllowed", false),
        shows_new_items: element.flag("includeNewItemsInFilter", false),
        format: element.parsed("numFmtId").and_then(|number| formats.code(number)),
    }
}

fn read_axis(root: &Element, local: &str) -> Vec<AxisField> {
    let fields = root.child_local(local).into_iter().flat_map(Element::elements);
    fields
        .filter_map(|field| match field.parsed::<i64>("x")? {
            place if place < 0 => Some(AxisField::Values),
            place => Some(AxisField::Field(place as u32)),
        })
        .collect()
}

/// `values` is the place of the values among the fields of the axis.
fn read_lines(root: &Element, local: &str, values: Option<usize>) -> Vec<PivotLine> {
    let mut before: Vec<u32> = Vec::new();
    let lines = root.child_local(local).into_iter().flat_map(Element::elements);
    lines
        .map(|line| {
            before.truncate(line.parsed("r").unwrap_or(0));
            before.extend(line.elements().map(|item| item.parsed("v").unwrap_or(0)));
            let kind = match line.attr("t") {
                None | Some("data") => PivotLineKind::Item,
                Some("grand") => PivotLineKind::GrandTotal,
                Some("blank") => PivotLineKind::Blank,
                Some(name) => PivotLineKind::Subtotal(function_named(2, name)),
            };
            let path = if kind == PivotLineKind::GrandTotal { Vec::new() } else { before.clone() };
            // Older files have only the items.
            let value = values.and_then(|place| path.get(place)).copied();
            PivotLine { kind, value: value.or_else(|| line.parsed("i")).unwrap_or(0), path }
        })
        .collect()
}

const SHOW_AS: [(ShowAs, &str); 9] = [
    (ShowAs::Normal, "normal"),
    (ShowAs::Difference, "difference"),
    (ShowAs::PercentOf, "percent"),
    (ShowAs::PercentDifference, "percentDiff"),
    (ShowAs::RunningTotal, "runTotal"),
    (ShowAs::PercentOfRow, "percentOfRow"),
    (ShowAs::PercentOfColumn, "percentOfCol"),
    (ShowAs::PercentOfTotal, "percentOfTotal"),
    (ShowAs::Index, "index"),
];

/// Those that files have in an extension.
const NEWER_SHOW_AS: [(ShowAs, &str); 6] = [
    (ShowAs::PercentOfParentRow, "percentOfParentRow"),
    (ShowAs::PercentOfParentColumn, "percentOfParentCol"),
    (ShowAs::PercentOfParent, "percentOfParent"),
    (ShowAs::PercentRunningTotal, "percentOfRunningTotal"),
    (ShowAs::RankAscending, "rankAscending"),
    (ShowAs::RankDescending, "rankDescending"),
];

fn read_value_field(element: &Element, formats: &NumberFormats) -> Option<ValueField> {
    let newer = extension(element, VALUE_EXTENSION).and_then(|own| own.attr("pivotShowAs"));
    let newer = newer.and_then(|name| NEWER_SHOW_AS.iter().find(|(_, known)| *known == name));
    let name = element.attr("showDataAs").unwrap_or("normal");
    let show_as = newer.or_else(|| SHOW_AS.iter().find(|(_, known)| *known == name)).map_or(ShowAs::Normal, |(kind, _)| *kind);
    Some(ValueField {
        field: element.parsed("fld")?,
        name: element.shared("name").unwrap_or_default(),
        function: element.attr("subtotal").and_then(|name| function_named(0, name)).unwrap_or_default(),
        show_as,
        base_field: if show_as.has_base_field() { element.parsed("baseField").unwrap_or(0) } else { 0 },
        base_item: match element.parsed("baseItem") {
            Some(NEXT) if show_as.has_base_item() => BaseItem::Next,
            Some(item) if show_as.has_base_item() && item != PREVIOUS => BaseItem::Item(item),
            _ => BaseItem::Previous,
        },
        format: element.parsed("numFmtId").and_then(|number| formats.code(number)),
    })
}

/// The names of filters by labels and by totals, without the word they begin with.
const COMPARISONS: [(ComparisonOperator, &str); 8] = [
    (ComparisonOperator::Equal, "Equal"),
    (ComparisonOperator::NotEqual, "NotEqual"),
    (ComparisonOperator::GreaterThan, "GreaterThan"),
    (ComparisonOperator::GreaterThanOrEqual, "GreaterThanOrEqual"),
    (ComparisonOperator::LessThan, "LessThan"),
    (ComparisonOperator::LessThanOrEqual, "LessThanOrEqual"),
    (ComparisonOperator::Between, "Between"),
    (ComparisonOperator::NotBetween, "NotBetween"),
];

const DATE_COMPARISONS: [(ComparisonOperator, &str); 8] = [
    (ComparisonOperator::Equal, "dateEqual"),
    (ComparisonOperator::NotEqual, "dateNotEqual"),
    (ComparisonOperator::GreaterThan, "dateNewerThan"),
    (ComparisonOperator::GreaterThanOrEqual, "dateNewerThanOrEqual"),
    (ComparisonOperator::LessThan, "dateOlderThan"),
    (ComparisonOperator::LessThanOrEqual, "dateOlderThanOrEqual"),
    (ComparisonOperator::Between, "dateBetween"),
    (ComparisonOperator::NotBetween, "dateNotBetween"),
];

fn comparison(name: &str) -> Option<ComparisonOperator> {
    COMPARISONS.iter().find(|(_, known)| *known == name).map(|(operator, _)| *operator)
}

fn read_filter(element: &Element) -> Option<PivotFilter> {
    let field = element.parsed("fld")?;
    let name = element.attr("type")?;
    let column = element.child_local("autoFilter").and_then(|filter| filter.child_local("filterColumn"));
    let numbers: Vec<f64> = column
        .and_then(|column| column.child_local("customFilters"))
        .into_iter()
        .flat_map(Element::elements)
        .filter_map(|filter| filter.parsed("val"))
        .collect();
    let (number, other) = (numbers.first().copied().unwrap_or(0.0), numbers.get(1).copied().unwrap_or(0.0));
    let value = element.parsed("iMeasureFld").unwrap_or(0);
    let condition = if let Some(rest) = name.strip_prefix("caption") {
        let text = element.shared("stringValue1").unwrap_or_default();
        let other = element.shared("stringValue2").unwrap_or_default();
        let (is_not, kind) = rest.strip_prefix("Not").map_or((false, rest), |kind| (true, kind));
        let text: Option<Arc<str>> = match kind {
            "BeginsWith" => Some(format!("{text}*").into()),
            "EndsWith" => Some(format!("*{text}").into()),
            "Contains" => Some(format!("*{text}*").into()),
            _ => None,
        }
        .or_else(|| {
            comparison(rest)?;
            None
        });
        match text {
            Some(text) => {
                let operator = if is_not { ComparisonOperator::NotEqual } else { ComparisonOperator::Equal };
                PivotCondition::Label { operator, text, other: "".into() }
            }
            None => PivotCondition::Label {
                operator: comparison(rest)?,
                text: element.shared("stringValue1").unwrap_or_default(),
                other,
            },
        }
    } else if let Some(rest) = name.strip_prefix("value") {
        PivotCondition::Value { value, operator: comparison(rest)?, number, other }
    } else if let Some((operator, _)) = DATE_COMPARISONS.iter().find(|(_, known)| *known == name) {
        PivotCondition::Date { operator: *operator, day: number, other }
    } else if let Some(unit) = top_unit(name) {
        let top = column.and_then(|column| column.child_local("top10"));
        PivotCondition::Top {
            value,
            count: top.and_then(|top| top.parsed("val")).unwrap_or(10.0),
            unit,
            is_bottom: top.is_some_and(|top| !top.flag("top", true)),
        }
    } else if name == "unknown" {
        return None;
    } else {
        PivotCondition::Period(name.into())
    };
    Some(PivotFilter { field, condition })
}

fn top_unit(name: &str) -> Option<TopUnit> {
    match name {
        "count" => Some(TopUnit::Items),
        "percent" => Some(TopUnit::Percent),
        "sum" => Some(TopUnit::Sum),
        _ => None,
    }
}

pub(crate) fn read_pivot(root: &Element, caches: &[CacheEntry], formats: &NumberFormats) -> Option<PivotTable> {
    let id = root.parsed("cacheId")?;
    let entry = caches.iter().find(|entry| entry.cache.id == id)?;
    let location = root.child_local("location")?;
    let list = |local: &str| root.child_local(local).into_iter().flat_map(Element::elements);
    let style = root.child_local("pivotTableStyleInfo");
    let style_flag = |name: &str| style.is_some_and(|style| style.flag(name, false));
    let mut fields: Vec<PivotField> = list("pivotFields").map(|field| read_field(field, formats)).collect();
    fields.resize_with(entry.cache.fields.len(), PivotField::default);
    let is_known = |field: u32| (field as usize) < entry.cache.fields.len();
    let (rows, columns) = (read_axis(root, "rowFields"), read_axis(root, "colFields"));
    let values: Vec<ValueField> = list("dataFields").filter_map(|value| read_value_field(value, formats)).collect();
    let pages: Vec<PageField> =
        list("pageFields").filter_map(|page| Some(PageField { field: page.parsed("fld")?, item: page.parsed("item") })).collect();
    let filters = list("filters");
    let all_filters: Vec<Option<PivotFilter>> = filters.map(read_filter).collect();
    // A table with parts that make no sense is shown, and stays as it is.
    let is_sound = rows.iter().chain(&columns).all(|field| !matches!(field, AxisField::Field(field) if !is_known(*field)))
        && values.iter().all(|value| is_known(value.field) && is_known(value.base_field))
        && pages.iter().all(|page| is_known(page.field))
        && all_filters.iter().all(Option::is_some)
        && fields.iter().zip(&entry.cache.fields).all(|(field, source)| {
            let count = source.items().len();
            field.items.iter().all(|item| (item.value as usize) < count)
        });
    let header_rows = location.parsed("firstDataRow").unwrap_or(1);
    let first_header: u32 = location.parsed("firstHeaderRow").unwrap_or(0);
    let values_at = |axis: &[AxisField]| axis.iter().position(|field| *field == AxisField::Values);
    let caption = |name: &str| root.shared(name).filter(|caption| !caption.is_empty());
    Some(PivotTable {
        name: root.shared("name").unwrap_or_default(),
        cache: id,
        range: location.parsed("ref")?,
        header_rows,
        label_columns: location.parsed("firstDataCol").unwrap_or(0),
        has_caption_row: !columns.is_empty() && first_header > 0,
        fields,
        row_lines: Arc::new(read_lines(root, "rowItems", values_at(&rows))),
        column_lines: Arc::new(read_lines(root, "colItems", values_at(&columns))),
        rows,
        columns,
        pages,
        values,
        filters: all_filters.into_iter().flatten().collect(),
        style: PivotStyleInfo {
            name: style.and_then(|style| style.shared("name")),
            row_headers: style_flag("showRowHeaders"),
            column_headers: style_flag("showColHeaders"),
            row_stripes: style_flag("showRowStripes"),
            column_stripes: style_flag("showColStripes"),
        },
        options: PivotOptions {
            has_total_row: root.flag("colGrandTotals", true),
            has_total_column: root.flag("rowGrandTotals", true),
            error_text: root.flag("showError", false).then(|| root.shared("errorCaption").unwrap_or_default()),
            empty_text: if root.flag("showMissing", true) { caption("missingCaption") } else { Some("0".into()) },
            total_caption: caption("grandTotalCaption"),
            row_caption: caption("rowHeaderCaption"),
            column_caption: caption("colHeaderCaption"),
            values_caption: caption("dataCaption").filter(|caption| &**caption != "Values"),
            // Files count from the indent that every item has.
            indent: match root.parsed::<u32>("indent").unwrap_or(1) {
                127 => 0,
                indent => indent.min(126) + 1,
            },
            has_headers: root.flag("showHeaders", true),
            shares_captions: root.flag("compact", true),
            has_expand_buttons: root.flag("showDrill", true),
            has_values_row: !extension(root, TABLE_EXTENSION).is_some_and(|own| own.flag("hideValuesRow", false)),
            merges_labels: root.flag("mergeItem", false),
            fits_columns: root.flag("useAutoFormatting", false),
            keeps_formats: root.flag("preserveFormatting", true),
            pages_across: root.flag("pageOverThenDown", false),
            page_wrap: root.parsed("pageWrap").unwrap_or(0),
            values_are_compact: root.flag("compactData", true),
            values_are_outline: root.flag("outlineData", false),
        },
        slicers: Vec::new(),
        is_fixed: entry.is_fixed || !is_sound,
    })
}

/// A date as an attribute has it.
fn iso_date(number: f64, dates: DateSystem) -> String {
    let (mut day, mut seconds) = (number.floor(), ((number - number.floor()) * 86_400.0).round() as u32);
    if seconds >= 86_400 {
        (day, seconds) = (day + 1.0, 0);
    }
    let date = dates.date(day as i64);
    let (year, month, day) = date.map_or((1899, 12, 30), |date| (date.year, date.month, date.day));
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// The name of the element of a value and its text.
fn value_text(value: &PivotValue, dates: DateSystem) -> (&'static str, Option<String>) {
    match value {
        PivotValue::Blank => ("m", None),
        PivotValue::Number(number) => ("n", Some(number_text(*number))),
        // Times and days before the calendar begins are no dates in files.
        PivotValue::Date(number) if *number < 1.0 => ("n", Some(number_text(*number))),
        PivotValue::Date(number) => ("d", Some(iso_date(*number, dates))),
        PivotValue::Text(text) => ("s", Some(encode_text(text).into_owned())),
        PivotValue::Boolean(value) => ("b", Some(if *value { "1" } else { "0" }.to_owned())),
        PivotValue::Error(error) => ("e", Some(error.to_string())),
    }
}

fn value_element(value: &PivotValue, dates: DateSystem) -> Element {
    let (local, text) = value_text(value, dates);
    let mut element = Element::x(local);
    if let Some(text) = text {
        element.set("v", text);
    }
    element
}

fn write_shared_items(field: &CacheField, is_shared: bool, dates: DateSystem) -> Element {
    let mut element = Element::x("sharedItems");
    let has = |is_one: fn(&PivotValue) -> bool| field.values.iter().any(is_one);
    let has_blank = has(|value| *value == PivotValue::Blank);
    let has_number = has(|value| matches!(value, PivotValue::Number(_)));
    let has_date = has(|value| matches!(value, PivotValue::Date(_)));
    let has_text = has(|value| matches!(value, PivotValue::Text(_) | PivotValue::Boolean(_) | PivotValue::Error(_)));
    let kinds = [has_number, has_date, has_text].into_iter().filter(|has| *has).count();
    if field.group.as_ref().is_none_or(|group| !field.values.is_empty() || !matches!(group.kind, GroupKind::Items(_))) {
        if !field.values.is_empty() {
            element.set_flag("containsSemiMixedTypes", has_text || has_blank, true);
            element.set_flag("containsNonDate", has_number || has_text || !has_date && has_blank, true);
            element.set_flag("containsDate", has_date, false);
            element.set_flag("containsString", has_text, true);
            element.set_flag("containsBlank", has_blank, false);
            element.set_flag("containsMixedTypes", kinds > 1, false);
            element.set_flag("containsNumber", has_number, false);
        }
        let limits = |numbers: &mut dyn Iterator<Item = f64>| {
            numbers.fold(None, |limits: Option<(f64, f64)>, number| {
                Some(limits.map_or((number, number), |(least, most)| (least.min(number), most.max(number))))
            })
        };
        let mut numbers = field.values.iter().filter_map(|value| match value {
            PivotValue::Number(number) => Some(*number),
            _ => None,
        });
        if let Some((least, most)) = limits(&mut numbers) {
            let is_whole = |value: &PivotValue| !matches!(value, PivotValue::Number(number) if number.fract() != 0.0);
            element.set_flag("containsInteger", field.values.iter().all(is_whole), false);
            element.set_number("minValue", least);
            element.set_number("maxValue", most);
        }
        let mut days = field.values.iter().filter_map(|value| match value {
            PivotValue::Date(number) => Some(*number),
            _ => None,
        });
        if let Some((least, most)) = limits(&mut days) {
            element.set("minDate", iso_date(least, dates));
            element.set("maxDate", iso_date(most, dates));
        }
        let is_long = |value: &PivotValue| matches!(value, PivotValue::Text(text) if text.chars().nth(255).is_some());
        element.set_flag("longText", field.values.iter().any(is_long), false);
    }
    if is_shared && !field.values.is_empty() {
        element.set("count", field.values.len().to_string());
        element.children.extend(field.values.iter().map(|value| Node::Element(value_element(value, dates))));
    }
    element
}

fn write_group(group: Option<&FieldGroup>, parent: Option<u32>, own: u32, dates: DateSystem) -> Option<Element> {
    if group.is_none() && parent.is_none() {
        return None;
    }
    let mut element = Element::x("fieldGroup");
    if let Some(parent) = parent {
        element.set("par", parent.to_string());
    }
    element.set("base", group.map_or(own, |group| group.base).to_string());
    let Some(group) = group else { return Some(element) };
    let mut range = Element::x("rangePr");
    match &group.kind {
        GroupKind::Items(places) => {
            let mut list = Element::x("discretePr").with_attr("count", places.len().to_string());
            list.children.extend(places.iter().map(|place| Node::Element(Element::x("x").with_attr("v", place.to_string()))));
            element.push(list);
        }
        GroupKind::Numbers { start, end, interval } => {
            range.set_number("startNum", *start);
            range.set_number("endNum", *end);
            range.set_number("groupInterval", *interval);
        }
        GroupKind::Dates { unit, start, end, interval } => {
            range.set("groupBy", unit.to_name());
            range.set("startDate", iso_date(*start, dates));
            range.set("endDate", iso_date(*end, dates));
            if *interval != 1.0 {
                range.set_number("groupInterval", *interval);
            }
        }
    }
    if !range.attributes.is_empty() {
        range.set_flag("autoStart", group.is_auto.0, true);
        range.set_flag("autoEnd", group.is_auto.1, true);
        element.push(range);
    }
    let mut items = Element::x("groupItems").with_attr("count", group.items.len().to_string());
    items.children.extend(group.items.iter().map(|value| Node::Element(value_element(value, dates))));
    element.push(items);
    Some(element)
}

/// Whether the records refer to a list of the values of each field. A table with items needs one.
fn shared_fields(cache: &PivotCache, tables: &[&PivotTable]) -> Vec<bool> {
    let bases: Vec<u32> = cache.fields.iter().filter_map(|field| field.group.as_ref().map(|group| group.base)).collect();
    (0..)
        .zip(&cache.fields)
        .map(|(own, field)| {
            !field.values.iter().all(|value| matches!(value, PivotValue::Number(_)))
                || bases.contains(&own)
                || tables.iter().any(|table| table.fields.get(own as usize).is_some_and(|field| !field.items.is_empty()))
        })
        .collect()
}

/// Takes the children with a name out of an element.
fn take(element: &mut Element, local: &str) -> Option<Element> {
    let place = element.children.iter().position(|child| matches!(child, Node::Element(child) if child.local == local))?;
    match element.children.remove(place) {
        Node::Element(child) => Some(child),
        Node::Text(_) => None,
    }
}

/// Puts the children of an element in the order a file has to have them in.
fn sort_children(element: &mut Element, order: &[&str]) {
    element.children.sort_by_key(|child| match child {
        Node::Element(child) => order.iter().position(|known| child.local == *known).unwrap_or(order.len()),
        Node::Text(_) => 0,
    });
}

/// Writes the definition of a cache, and its records if the file has them. The tables are those that
/// use it.
pub(crate) fn write_cache(
    cache: &PivotCache,
    old: Option<Element>,
    tables: &[&PivotTable],
    formats: &mut NumberFormats,
    dates: DateSystem,
) -> (Element, Option<Vec<u8>>) {
    let is_new = old.is_none();
    let mut root = old.unwrap_or_else(|| {
        let mut root = Element::x("pivotCacheDefinition");
        root.declarations = vec![(SmallStr::EMPTY, Ns::X), ("r".into(), Ns::R)];
        for (name, value) in [("createdVersion", "6"), ("refreshedVersion", "6"), ("minRefreshableVersion", "3")] {
            root.set(name, value);
        }
        root
    });
    for name in ["invalid", "refreshedDate", "refreshedDateIso"] {
        root.remove_attr(Ns::NONE, name);
    }
    root.set("recordCount", cache.count.to_string());
    root.set_flag("refreshOnLoad", cache.refresh_on_open, false);
    root.set_flag("saveData", cache.saves_records, true);
    let old_source = take(&mut root, "cacheSource");
    let source = match (&cache.source, old_source) {
        (PivotSource::External, Some(source)) => source,
        (source, _) => {
            let mut cells = Element::x("worksheetSource");
            match source {
                PivotSource::Range { sheet, range } => {
                    cells.set("ref", range_text(*range));
                    cells.set("sheet", encode_text(sheet).as_ref());
                }
                PivotSource::Name(name) => cells.set("name", encode_text(name).as_ref()),
                PivotSource::External => {}
            }
            Element::x("cacheSource").with_attr("type", "worksheet").with_child(cells)
        }
    };
    let is_shared = shared_fields(cache, tables);
    let old_fields = take(&mut root, "cacheFields");
    let old_field = |name: &str| {
        let fields = old_fields.iter().flat_map(Element::elements);
        fields.into_iter().find(|field| field.shared("name").is_some_and(|known| *known == *name)).filter(|_| !is_new)
    };
    let mut fields = Element::x("cacheFields").with_attr("count", cache.fields.len().to_string());
    for (own, field) in (0..).zip(&cache.fields) {
        let mut element = old_field(&field.name).cloned().unwrap_or_else(|| Element::x("cacheField"));
        take(&mut element, "sharedItems");
        take(&mut element, "fieldGroup");
        element.set("name", encode_text(&field.name).as_ref());
        element.set("numFmtId", field.format.as_ref().map_or(0, |code| formats.number(code)).to_string());
        element.set_text("formula", field.formula.as_deref().unwrap_or_default());
        let is_computed = field.formula.is_some() || field.group.as_ref().is_some_and(|group| group.base != own);
        element.set_flag("databaseField", !is_computed, true);
        if !is_computed {
            element.push(write_shared_items(field, is_shared[own as usize], dates));
        }
        element.children.extend(write_group(field.group.as_ref(), field.parent, own, dates).map(Node::Element));
        sort_children(&mut element, &["sharedItems", "fieldGroup"]);
        fields.push(element);
    }
    root.push(source);
    root.push(fields);
    sort_children(&mut root, &["cacheSource", "cacheFields"]);
    let has_records = cache.saves_records && cache.has_records();
    (root, has_records.then(|| write_records(cache, &is_shared, dates)))
}

fn write_records(cache: &PivotCache, is_shared: &[bool], dates: DateSystem) -> Vec<u8> {
    let fields: Vec<(&CacheField, Vec<Vec<u8>>)> = (0..)
        .zip(&cache.fields)
        .filter(|(_, field)| !field.records.is_empty())
        .map(|(own, field): (usize, _)| {
            // Each value is written once, and the records repeat it.
            let texts = (0..)
                .zip(&field.values)
                .map(|(place, value)| {
                    let mut text = Vec::new();
                    if is_shared[own] {
                        text.extend_from_slice(b"<x v=\"");
                        push_integer(&mut text, place);
                        text.extend_from_slice(b"\"/>");
                        return text;
                    }
                    if let PivotValue::Number(number) = value {
                        text.extend_from_slice(b"<n v=\"");
                        push_number(&mut text, *number);
                        text.extend_from_slice(b"\"/>");
                        return text;
                    }
                    let (local, content) = value_text(value, dates);
                    text.extend_from_slice(format!("<{local}").as_bytes());
                    if let Some(content) = content {
                        text.extend_from_slice(b" v=\"");
                        escape_attribute(&mut text, &content);
                        text.push(b'"');
                    }
                    text.extend_from_slice(b"/>");
                    text
                })
                .collect();
            (field, texts)
        })
        .collect();
    let mut out = Vec::with_capacity(cache.count * (fields.len() * 14 + 8) + 300);
    out.extend_from_slice(b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<pivotCacheRecords xmlns=\"");
    out.extend_from_slice(Ns::X.uri().as_bytes());
    out.extend_from_slice(b"\" count=\"");
    push_integer(&mut out, cache.count as u64);
    out.extend_from_slice(b"\">");
    for record in 0..cache.count {
        out.extend_from_slice(b"<r>");
        for (field, texts) in &fields {
            out.extend_from_slice(texts.get(field.records[record] as usize).map_or(b"<m/>", |text| text));
        }
        out.extend_from_slice(b"</r>");
    }
    out.extend_from_slice(b"</pivotCacheRecords>");
    out
}

const TABLE_ORDER: [&str; 17] = [
    "location",
    "pivotFields",
    "rowFields",
    "rowItems",
    "colFields",
    "colItems",
    "pageFields",
    "dataFields",
    "formats",
    "conditionalFormats",
    "chartFormats",
    "pivotHierarchies",
    "pivotTableStyleInfo",
    "filters",
    "rowHierarchiesUsage",
    "colHierarchiesUsage",
    "extLst",
];

/// Sets or removes an attribute of an extension that has nothing else in this crate.
pub(crate) fn set_extension(element: &mut Element, uri: &str, local: &str, attribute: &str, value: Option<&str>) {
    let mut list = take(element, "extLst").unwrap_or_else(|| Element::x("extLst"));
    let is_own = |child: &Node| matches!(child, Node::Element(child) if child.attr("uri").is_some_and(|known| known.eq_ignore_ascii_case(uri)));
    let known = list.children.iter().position(is_own);
    match (known, value) {
        (Some(at), _) => {
            let mut is_empty = false;
            if let Node::Element(ext) = &mut list.children[at] {
                if let Some(own) = ext.elements_mut().next() {
                    match value {
                        Some(value) => own.set(attribute, value),
                        None => _ = own.remove_attr(Ns::NONE, attribute),
                    }
                    is_empty = own.attributes.is_empty() && own.children.is_empty();
                }
            }
            if is_empty {
                list.children.remove(at);
            }
        }
        (None, Some(value)) => {
            let own = Element::new(Ns::X14, local).with_attr(attribute, value);
            let mut ext = Element::x("ext").with_attr("uri", uri).with_child(own);
            ext.declarations.push(("x14".into(), Ns::X14));
            list.push(ext);
        }
        (None, None) => {}
    }
    if !list.children.is_empty() {
        element.push(list);
    }
}

fn write_field(
    table: &PivotTable,
    cache: &PivotCache,
    place: u32,
    old: Option<&Element>,
    formats: &mut NumberFormats,
) -> Element {
    let field = &table.fields[place as usize];
    let mut element = old.cloned().unwrap_or_else(|| Element::x("pivotField"));
    take(&mut element, "items");
    element.set_text("name", field.caption.as_deref().unwrap_or_default());
    let own = AxisField::Field(place);
    let axis = if table.rows.contains(&own) {
        Some("axisRow")
    } else if table.columns.contains(&own) {
        Some("axisCol")
    } else {
        table.pages.iter().any(|page| page.field == place).then_some("axisPage")
    };
    element.set_text("axis", axis.unwrap_or_default());
    element.set_flag("dataField", table.values.iter().any(|value| value.field == place), false);
    element.remove_attr(Ns::NONE, "numFmtId");
    if let Some(format) = &field.format {
        element.set("numFmtId", formats.number(format).to_string());
    }
    element.set_flag("outline", field.is_outline, true);
    element.set_flag("compact", field.is_compact, true);
    element.set_flag("subtotalTop", field.subtotals_on_top, true);
    element.set_flag("insertBlankRow", field.has_blank_rows, false);
    element.set_flag("insertPageBreak", field.has_page_breaks, false);
    element.set_flag("showAll", field.shows_empty_items, true);
    element.set_flag("multipleItemSelectionAllowed", field.has_several_items, false);
    element.set_flag("includeNewItemsInFilter", field.shows_new_items, false);
    element.set_text(
        "sortType",
        match field.sort {
            PivotSort::Manual => "",
            PivotSort::Ascending => "ascending",
            PivotSort::Descending => "descending",
        },
    );
    element.set_flag("defaultSubtotal", field.subtotals != Subtotals::None, true);
    let functions: &[PivotFunction] = match &field.subtotals {
        Subtotals::Functions(functions) => functions,
        _ => &[],
    };
    for function in PivotFunction::ALL {
        element.set_flag(function_names(function)[1], functions.contains(&function), false);
    }
    if axis.is_some() || !field.items.is_empty() {
        let mut items = Element::x("items");
        for item in &field.items {
            let mut entry = Element::x("item");
            entry.set_text("n", item.caption.as_deref().unwrap_or_default());
            entry.set_flag("h", item.is_hidden, false);
            entry.set_flag("sd", !item.is_collapsed, true);
            entry.set("x", item.value.to_string());
            items.push(entry);
        }
        match &field.subtotals {
            Subtotals::None => {}
            Subtotals::Automatic => items.push(Element::x("item").with_attr("t", "default")),
            Subtotals::Functions(_) => {
                for function in functions {
                    items.push(Element::x("item").with_attr("t", function_names(*function)[2]));
                }
            }
        }
        items.set("count", items.elements().count().to_string());
        element.push(items);
    }
    let old_scope = take(&mut element, "autoSortScope");
    if let Some(value) = field.sort_by {
        let value = value.to_string();
        // The scope may be a column of the table, which the old element has.
        let is_same = |scope: &Element| {
            let mut found = None;
            scope.visit(&mut |element| {
                if element.local == "reference" && element.attr("field") == Some(VALUES_REFERENCE) {
                    found = Some(element.child_local("x").and_then(|x| x.attr("v")).unwrap_or("0").to_owned());
                }
            });
            found.as_deref() == Some(&value)
        };
        element.push(old_scope.filter(is_same).unwrap_or_else(|| {
            let mut reference = Element::x("reference");
            for (name, value) in [("field", VALUES_REFERENCE), ("count", "1"), ("selected", "0")] {
                reference.set(name, value);
            }
            reference.push(Element::x("x").with_attr("v", value.as_str()));
            let mut area = Element::x("pivotArea");
            for (name, value) in [("dataOnly", "0"), ("outline", "0"), ("fieldPosition", "0")] {
                area.set(name, value);
            }
            area.push(Element::x("references").with_attr("count", "1").with_child(reference));
            Element::x("autoSortScope").with_child(area)
        }));
    }
    set_extension(&mut element, FIELD_EXTENSION, "pivotField", "fillDownLabels", field.repeats_labels.then_some("1"));
    sort_children(&mut element, &["items", "autoSortScope", "extLst"]);
    debug_assert!(cache.fields.len() == table.fields.len());
    element
}

fn write_axis(local: &str, fields: &[AxisField]) -> Option<Element> {
    let mut element = Element::x(local).with_attr("count", fields.len().to_string());
    for field in fields {
        let place = match field {
            AxisField::Field(field) => field.to_string(),
            AxisField::Values => VALUES.to_owned(),
        };
        element.push(Element::x("field").with_attr("x", place));
    }
    (!fields.is_empty()).then_some(element)
}

fn write_lines(local: &str, lines: &[PivotLine]) -> Option<Element> {
    let mut element = Element::x(local).with_attr("count", lines.len().to_string());
    let mut before: &[u32] = &[];
    const TOTAL: &[u32] = &[0];
    for line in lines {
        let mut entry = Element::x("i");
        match line.kind {
            PivotLineKind::Item => {}
            PivotLineKind::Subtotal(function) => {
                entry.set("t", function.map_or("default", |function| function_names(function)[2]))
            }
            PivotLineKind::GrandTotal => entry.set("t", "grand"),
            PivotLineKind::Blank => entry.set("t", "blank"),
        }
        let path = if line.kind == PivotLineKind::GrandTotal { TOTAL } else { &line.path };
        let common = path.iter().zip(before).take_while(|(a, b)| a == b).count();
        // A total repeats its own item, and so does the first line of the table.
        let common = if line.kind == PivotLineKind::Item { common } else { common.min(path.len().saturating_sub(1)) };
        if common > 0 {
            entry.set("r", common.to_string());
        }
        if line.value > 0 {
            entry.set("i", line.value.to_string());
        }
        for item in &path[common..] {
            let mut x = Element::x("x");
            if *item > 0 {
                x.set("v", item.to_string());
            }
            entry.push(x);
        }
        element.push(entry);
        before = path;
    }
    (!lines.is_empty()).then_some(element)
}

fn write_value_field(value: &ValueField, old: Option<&Element>, formats: &mut NumberFormats) -> Element {
    let mut element = old.cloned().unwrap_or_else(|| Element::x("dataField"));
    element.set("name", encode_text(&value.name).as_ref());
    element.set("fld", value.field.to_string());
    element.set_text("subtotal", if value.function == PivotFunction::Sum { "" } else { function_names(value.function)[0] });
    let own = SHOW_AS.iter().skip(1).find(|(kind, _)| *kind == value.show_as);
    element.set_text("showDataAs", own.map_or("", |(_, name)| name));
    element.set("baseField", value.base_field.to_string());
    let base_item = match value.base_item {
        _ if !value.show_as.has_base_item() => 0,
        BaseItem::Previous => PREVIOUS,
        BaseItem::Next => NEXT,
        BaseItem::Item(item) => item,
    };
    element.set("baseItem", base_item.to_string());
    element.remove_attr(Ns::NONE, "numFmtId");
    if let Some(format) = &value.format {
        element.set("numFmtId", formats.number(format).to_string());
    }
    let newer = NEWER_SHOW_AS.iter().find(|(kind, _)| *kind == value.show_as).map(|(_, name)| *name);
    set_extension(&mut element, VALUE_EXTENSION, "dataField", "pivotShowAs", newer);
    element
}

fn write_filter(filter: &PivotFilter, number: usize) -> Element {
    let mut element = Element::x("filter");
    element.set("fld", filter.field.to_string());
    let mut column = Element::x("filterColumn").with_attr("colId", "0");
    let custom = |comparisons: &[(&str, String)], is_and: bool| {
        let mut list = Element::x("customFilters");
        list.set_flag("and", is_and, false);
        for (operator, value) in comparisons {
            let mut custom = Element::x("customFilter");
            if *operator != "equal" {
                custom.set("operator", *operator);
            }
            custom.set("val", encode_text(value).as_ref());
            list.push(custom);
        }
        list
    };
    let compared = |operator: ComparisonOperator, first: String, second: String| match operator {
        ComparisonOperator::Between => custom(&[("greaterThanOrEqual", first), ("lessThanOrEqual", second)], true),
        ComparisonOperator::NotBetween => custom(&[("lessThan", first), ("greaterThan", second)], false),
        operator => custom(&[(operator.to_name(), first)], false),
    };
    let name_of = |operator: ComparisonOperator| {
        COMPARISONS.iter().find(|(known, _)| *known == operator).map_or("Equal", |(_, name)| *name)
    };
    let (name, content) = match &filter.condition {
        PivotCondition::Label { operator, text, other } => {
            let is_equality = matches!(operator, ComparisonOperator::Equal | ComparisonOperator::NotEqual);
            let inner = text.trim_matches('*');
            let (starts, ends) = (text.starts_with('*'), text.ends_with('*') && text.len() > 1);
            let kind = match (starts, ends) {
                _ if !is_equality => None,
                (true, true) => Some("Contains"),
                (true, false) => Some("EndsWith"),
                (false, true) => Some("BeginsWith"),
                _ => None,
            };
            let name = match kind {
                Some(kind) => {
                    element.set_text("stringValue1", inner);
                    format!("caption{}{kind}", if *operator == ComparisonOperator::NotEqual { "Not" } else { "" })
                }
                None => {
                    element.set_text("stringValue1", text);
                    element.set_text("stringValue2", other);
                    format!("caption{}", name_of(*operator))
                }
            };
            (name, compared(*operator, text.to_string(), other.to_string()))
        }
        PivotCondition::Date { operator, day, other } => {
            let name = DATE_COMPARISONS.iter().find(|(known, _)| known == operator).map_or("dateEqual", |(_, name)| name);
            (name.to_owned(), compared(*operator, number_text(*day), number_text(*other)))
        }
        PivotCondition::Period(name) => (name.to_string(), Element::x("dynamicFilter").with_attr("type", &**name)),
        PivotCondition::Value { value, operator, number, other } => {
            element.set("iMeasureFld", value.to_string());
            (format!("value{}", name_of(*operator)), compared(*operator, number_text(*number), number_text(*other)))
        }
        PivotCondition::Top { value, count, unit, is_bottom } => {
            element.set("iMeasureFld", value.to_string());
            let mut top = Element::x("top10");
            top.set_flag("top", !is_bottom, true);
            top.set_flag("percent", *unit == TopUnit::Percent, false);
            top.set_number("val", *count);
            top.set_number("filterVal", *count);
            let name = match unit {
                TopUnit::Items => "count",
                TopUnit::Percent => "percent",
                TopUnit::Sum => "sum",
            };
            (name.to_owned(), top)
        }
    };
    element.set("type", name);
    element.set("evalOrder", "-1");
    element.set("id", number.to_string());
    column.push(content);
    element.with_child(Element::x("autoFilter").with_attr("ref", "A1").with_child(column))
}

/// Writes a pivot table. `old` is its element and what it was when it was read.
pub(crate) fn write_pivot(
    table: &PivotTable,
    cache: &PivotCache,
    old: Option<(Element, &PivotTable)>,
    formats: &mut NumberFormats,
) -> Element {
    // Formats name fields and items by their places.
    let has_same_places = old.as_ref().is_some_and(|(_, old)| {
        let counts = |table: &PivotTable| table.fields.iter().map(|field| field.items.len()).collect::<Vec<_>>();
        old.rows == table.rows
            && old.columns == table.columns
            && old.values.len() == table.values.len()
            && counts(old) == counts(table)
    });
    let same_fields = old.as_ref().is_some_and(|(_, old)| old.fields.len() == table.fields.len());
    let mut root = old.map(|(element, _)| element).unwrap_or_else(|| {
        let mut root = Element::x("pivotTableDefinition");
        root.declarations.push((SmallStr::EMPTY, Ns::X));
        for (name, value) in [
            ("applyNumberFormats", "0"),
            ("applyBorderFormats", "0"),
            ("applyFontFormats", "0"),
            ("applyPatternFormats", "0"),
            ("applyAlignmentFormats", "0"),
            ("applyWidthHeightFormats", "1"),
            ("updatedVersion", "6"),
            ("minRefreshableVersion", "3"),
            ("itemPrintTitles", "1"),
            ("createdVersion", "6"),
            ("outline", "1"),
            ("multipleFieldFilters", "0"),
        ] {
            root.set(name, value);
        }
        root
    });
    let options = &table.options;
    root.set("name", encode_text(&table.name).as_ref());
    root.set("cacheId", table.cache.to_string());
    root.set("dataCaption", encode_text(options.values_caption.as_deref().unwrap_or("Values")).as_ref());
    root.set_flag("colGrandTotals", options.has_total_row, true);
    root.set_flag("rowGrandTotals", options.has_total_column, true);
    root.set_flag("showError", options.error_text.is_some(), false);
    root.set_flag("showMissing", true, true);
    for (name, text) in [
        ("errorCaption", &options.error_text),
        ("missingCaption", &options.empty_text),
        ("grandTotalCaption", &options.total_caption),
        ("rowHeaderCaption", &options.row_caption),
        ("colHeaderCaption", &options.column_caption),
    ] {
        root.set_text(name, text.as_deref().unwrap_or_default());
    }
    root.set("indent", options.indent.checked_sub(1).unwrap_or(127).to_string());
    for (name, value, default) in [
        ("showHeaders", options.has_headers, true),
        ("showDrill", options.has_expand_buttons, true),
        ("mergeItem", options.merges_labels, false),
        ("useAutoFormatting", options.fits_columns, false),
        ("preserveFormatting", options.keeps_formats, true),
        ("pageOverThenDown", options.pages_across, false),
        ("compact", options.shares_captions, true),
        ("compactData", options.values_are_compact, true),
        ("outlineData", options.values_are_outline, false),
    ] {
        root.set_flag(name, value, default);
    }
    if options.page_wrap > 0 {
        root.set("pageWrap", options.page_wrap.to_string());
    } else {
        root.remove_attr(Ns::NONE, "pageWrap");
    }
    let values_on_rows = table.rows.iter().position(|field| *field == AxisField::Values);
    root.set_flag("dataOnRows", values_on_rows.is_some(), false);
    root.remove_attr(Ns::NONE, "dataPosition");
    let values = values_on_rows
        .map(|place| (place, table.rows.len()))
        .or_else(|| Some((table.columns.iter().position(|field| *field == AxisField::Values)?, table.columns.len())));
    if let Some((place, _)) = values.filter(|(place, count)| place + 1 < *count) {
        root.set("dataPosition", place.to_string());
    }

    let mut old_fields = take(&mut root, "pivotFields").filter(|_| same_fields);
    let mut old_values = take(&mut root, "dataFields");
    for local in ["location", "rowFields", "rowItems", "colFields", "colItems", "pageFields", "filters"] {
        take(&mut root, local);
    }
    if !has_same_places {
        for local in ["formats", "conditionalFormats", "chartFormats"] {
            take(&mut root, local);
        }
    }

    let mut location = Element::x("location").with_attr("ref", range_text(table.range));
    let first_header = if table.columns.is_empty() { 1 } else { u32::from(table.has_caption_row) };
    location.set("firstHeaderRow", first_header.to_string());
    location.set("firstDataRow", table.header_rows.to_string());
    location.set("firstDataCol", table.label_columns.to_string());
    if !table.pages.is_empty() {
        let (rows, places) = table.page_places();
        location.set("rowPageCount", rows.to_string());
        location.set("colPageCount", (places.iter().map(|(_, column)| column / 3 + 1).max().unwrap_or(1)).to_string());
    }
    root.push(location);
    let mut fields = Element::x("pivotFields").with_attr("count", table.fields.len().to_string());
    let old_fields: Vec<&Element> = old_fields.iter_mut().flat_map(|fields| fields.elements()).collect();
    for place in 0..table.fields.len() as u32 {
        fields.push(write_field(table, cache, place, old_fields.get(place as usize).copied(), formats));
    }
    root.push(fields);
    let axes = [
        write_axis("rowFields", &table.rows),
        write_lines("rowItems", &table.row_lines),
        write_axis("colFields", &table.columns),
        write_lines("colItems", &table.column_lines),
    ];
    root.children.extend(axes.into_iter().flatten().map(Node::Element));
    if !table.pages.is_empty() {
        let mut pages = Element::x("pageFields").with_attr("count", table.pages.len().to_string());
        for page in &table.pages {
            let mut element = Element::x("pageField").with_attr("fld", page.field.to_string());
            if let Some(item) = page.item {
                element.set("item", item.to_string());
            }
            element.set("hier", "-1");
            pages.push(element);
        }
        root.push(pages);
    }
    if !table.values.is_empty() {
        let mut list = Element::x("dataFields").with_attr("count", table.values.len().to_string());
        let old_values: Vec<&Element> = old_values.iter_mut().flat_map(|values| values.elements()).collect();
        for value in &table.values {
            let old = old_values
                .iter()
                .find(|old| old.shared("name").is_some_and(|name| name == value.name) && old.parsed("fld") == Some(value.field));
            list.push(write_value_field(value, old.copied(), formats));
        }
        root.push(list);
    }
    if !table.filters.is_empty() {
        let mut list = Element::x("filters").with_attr("count", table.filters.len().to_string());
        for (number, filter) in (1..).zip(&table.filters) {
            list.push(write_filter(filter, number));
        }
        root.push(list);
    }
    let mut style = take(&mut root, "pivotTableStyleInfo")
        .unwrap_or_else(|| Element::x("pivotTableStyleInfo").with_attr("showLastColumn", "1"));
    style.set_text("name", table.style.name.as_deref().unwrap_or_default());
    for (name, value) in [
        ("showRowHeaders", table.style.row_headers),
        ("showColHeaders", table.style.column_headers),
        ("showRowStripes", table.style.row_stripes),
        ("showColStripes", table.style.column_stripes),
    ] {
        style.set(name, if value { "1" } else { "0" });
    }
    root.push(style);
    set_extension(&mut root, TABLE_EXTENSION, "pivotTableDefinition", "hideValuesRow", (!options.has_values_row).then_some("1"));
    sort_children(&mut root, &TABLE_ORDER);
    root
}
