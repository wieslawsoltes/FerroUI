//! Pivot tables: their records, their fields and how they look.

use super::probe::{self, As, Group};
use super::text::{constant, flag, quoted};
use super::{Part, Scene, Statement};
use ferroui_spreadsheet_core::pivot::{AxisField, PivotCache, PivotSort, PivotTable};
use ferroui_spreadsheet_core::{DateSystem, RangeRef, SheetId, Workbook, Worksheet};

fn changed<'a>(scene: &Scene<'a>) -> impl Iterator<Item = (&'a Worksheet, &'a Worksheet)> + use<'a> {
    super::sheets::changed(scene).filter(|(old, new)| old.pivots != new.pivots)
}

fn cache_of<'a>(workbook: &'a Workbook, table: &PivotTable) -> Option<&'a PivotCache> {
    workbook.pivot_caches.iter().find(|cache| cache.id == table.cache).map(|cache| &**cache)
}

/// Tables that were added or deleted, and the records.
pub(super) fn tables(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    for (old, new) in changed(scene) {
        let sheet = scene.places.sheet(new.id);
        for gone in old.pivots.iter().filter(|table| !new.pivots.iter().any(|own| own.name == table.name)) {
            let object = format!("{sheet}.PivotTables({})", quoted(&gone.name));
            // One whose name changed is where it was.
            let renamed = new.pivots.iter().find(|own| own.range.start == gone.range.start && own.cache == gone.cache);
            statements.push(vec![match renamed {
                Some(own) => format!("{object}.Name = {}", quoted(&own.name)),
                None => format!("{object}.TableRange2.Clear"),
            }]);
        }
        for table in new.pivots.iter() {
            let object = format!("{sheet}.PivotTables({})", quoted(&table.name));
            let named = format!("{}.PivotTables({})", scene.named_sheet(new.id), quoted(&table.name));
            let source = || quoted(&probe::value_in_goal(scene, &named, "SourceData").to_str().unwrap_or_default());
            let create = || format!("ActiveWorkbook.PivotCaches.Create(SourceType:=xlDatabase, SourceData:={})", source());
            let known = old.pivots.iter().find(|own| own.name == table.name);
            let was_there = old.pivots.iter().any(|own| own.range.start == table.range.start && own.cache == table.cache);
            let Some(known) = known else {
                if !was_there {
                    let cell = table.whole_range().start;
                    let target = format!("{}!R{}C{}", quoted_sheet(&new.name), cell.row + 1, cell.column + 1);
                    statements.push(vec![format!(
                        "{}.CreatePivotTable TableDestination:={}, TableName:={}",
                        create(),
                        quoted(&target),
                        quoted(&table.name)
                    )]);
                }
                continue;
            };
            let caches = (cache_of(scene.state, known), cache_of(scene.goal, table));
            if let (Some(was), Some(is)) = caches {
                if was.source != is.source {
                    statements.push(vec![format!("{object}.ChangePivotCache {}", create())]);
                } else if was.count != is.count
                    || was.fields.iter().zip(&is.fields).any(|(was, is)| was.records != is.records || was.values != is.values)
                {
                    statements.push(vec![format!("{object}.PivotCache.Refresh")]);
                }
            }
        }
    }
    statements
}

/// The name of a worksheet as references have it.
fn quoted_sheet(name: &str) -> String {
    let formula = ferroui_openxml_charts::data::formula_of(name, RangeRef::rows(0, 0));
    formula.rsplit_once('!').map_or_else(|| name.to_owned(), |(sheet, _)| sheet.to_owned())
}

const TABLE: Group = (
    "",
    &[
        ("ColumnGrand", As::Flag),
        ("RowGrand", As::Flag),
        ("HasAutoFormat", As::Flag),
        ("PreserveFormatting", As::Flag),
        ("MergeLabels", As::Flag),
        ("ShowDrillIndicators", As::Flag),
        ("DisplayFieldCaptions", As::Flag),
        ("DisplayErrorString", As::Flag),
        ("ErrorString", As::Text),
        ("DisplayNullString", As::Flag),
        ("NullString", As::Text),
        ("GrandTotalName", As::Text),
        ("CompactLayoutRowHeader", As::Text),
        ("CompactLayoutColumnHeader", As::Text),
        ("CompactRowIndent", As::Number),
        ("PageFieldOrder", As::Excel("XlOrder")),
        ("PageFieldWrapCount", As::Number),
        ("TableStyle2", As::Text),
        ("ShowTableStyleRowHeaders", As::Flag),
        ("ShowTableStyleColumnHeaders", As::Flag),
        ("ShowTableStyleRowStripes", As::Flag),
        ("ShowTableStyleColumnStripes", As::Flag),
    ],
);

const FIELD: Group = (
    "",
    &[
        ("LayoutForm", As::Excel("XlLayoutFormType")),
        ("LayoutCompactRow", As::Flag),
        ("LayoutSubtotalLocation", As::Excel("XlSubtotalLocationType")),
        ("LayoutBlankLine", As::Flag),
        ("LayoutPageBreak", As::Flag),
        ("RepeatLabels", As::Flag),
        ("ShowAllItems", As::Flag),
        ("IncludeNewItemsInFilter", As::Flag),
        ("Subtotals(1)", As::Flag),
        ("Subtotals(2)", As::Flag),
        ("Subtotals(3)", As::Flag),
        ("Subtotals(4)", As::Flag),
        ("Subtotals(5)", As::Flag),
        ("Subtotals(6)", As::Flag),
        ("Subtotals(7)", As::Flag),
        ("Subtotals(8)", As::Flag),
        ("Subtotals(9)", As::Flag),
        ("Subtotals(10)", As::Flag),
        ("Subtotals(11)", As::Flag),
        ("Subtotals(12)", As::Flag),
    ],
);

const VALUE: Group = (
    "",
    &[
        ("Function", As::Excel("XlConsolidationFunction")),
        ("Calculation", As::Excel("XlPivotFieldCalculation")),
        ("BaseField", As::Text),
        ("BaseItem", As::Text),
        ("NumberFormat", As::Text),
    ],
);

/// A table of both states while it is compared.
struct Pair<'a> {
    old: &'a PivotTable,
    new: &'a PivotTable,
    cache: &'a PivotCache,
    dates: DateSystem,
    /// The table as both states name it, and as the statements do.
    place: String,
    object: String,
}

impl<'a> Pair<'a> {
    fn of(scene: &Scene<'a>, sheet: SheetId, name: &str) -> Option<Self> {
        let of = |workbook: &'a Workbook| workbook.sheet(sheet)?.pivots.iter().find(|own| &*own.name == name);
        let (old, new) = (of(scene.state)?, of(scene.goal)?);
        let cache = cache_of(scene.goal, new)?;
        let table = format!("PivotTables({})", quoted(name));
        let place = format!("{}.{table}", scene.named_sheet(sheet));
        let object = format!("{}.{table}", scene.places.sheet(sheet));
        (old != new).then_some(Self { old, new, cache, dates: scene.goal.dates, place, object })
    }

    fn compare(&self, scene: &Scene<'_>, path: &str, group: Group) -> Vec<Statement> {
        let of = |place: &str| if path.is_empty() { place.to_owned() } else { format!("{place}.{path}") };
        let place = of(&self.place);
        probe::changes(scene, (&place, &place), &of(&self.object), &[group])
    }

    fn field(&self, field: usize) -> String {
        format!("PivotFields({})", quoted(self.new.field_name(self.cache, field as u32)))
    }
}

/// Statements for what differs between two states of a table.
type Compare = Box<dyn Fn(&Scene<'_>, &Pair<'_>) -> Vec<Statement>>;

/// What differs between tables that both states have.
pub(super) fn parts(scene: &Scene<'_>) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    for (_, new) in changed(scene) {
        let sheet = new.id;
        for table in new.pivots.iter() {
            let Some(pair) = Pair::of(scene, sheet, &table.name) else { continue };
            let mut add = |own: Compare| {
                let name = table.name.clone();
                parts
                    .push(Box::new(move |scene| Pair::of(scene, sheet, &name).map(|pair| own(scene, &pair)).unwrap_or_default()));
            };
            add(Box::new(|_, pair| arrange(pair)));
            add(Box::new(values));
            let fields: Vec<usize> = (0..table.fields.len()).filter(|field| is_changed(&pair, *field)).collect();
            for field in fields {
                add(Box::new(move |scene, pair| pair.compare(scene, &pair.field(field), FIELD)));
                add(Box::new(move |_, pair| items(pair, field)));
            }
            for name in table.values.iter().map(|value| value.name.clone()) {
                let path = format!("PivotFields({})", quoted(&name));
                add(Box::new(move |scene, pair| pair.compare(scene, &path, VALUE)));
            }
            add(Box::new(|scene, pair| pair.compare(scene, "", TABLE)));
        }
    }
    parts
}

fn is_changed(pair: &Pair<'_>, field: usize) -> bool {
    let item = |table: &PivotTable| table.pages.iter().find(|own| own.field as usize == field).map(|own| own.item);
    pair.old.fields.get(field) != pair.new.fields.get(field) || item(pair.old) != item(pair.new)
}

/// Which area the fields are in, and where there.
fn arrange(pair: &Pair<'_>) -> Vec<Statement> {
    let Pair { old, new, cache, object, .. } = pair;
    let mut statements = Vec::new();
    let name = |field: u32| quoted(new.field_name(cache, field));
    let pages = |table: &PivotTable| table.pages.iter().map(|own| AxisField::Field(own.field)).collect::<Vec<_>>();
    let areas = [
        ("xlRowField", old.rows.clone(), new.rows.clone()),
        ("xlColumnField", old.columns.clone(), new.columns.clone()),
        ("xlPageField", pages(old), pages(new)),
    ];
    let of = |own: &AxisField| match own {
        AxisField::Field(field) => format!("{object}.PivotFields({})", name(*field)),
        AxisField::Values => format!("{object}.DataPivotField"),
    };
    for (_, was, _) in &areas {
        for own in was.iter().filter(|own| !areas.iter().any(|(_, _, is)| is.contains(own))) {
            if *own != AxisField::Values {
                statements.push(vec![format!("{}.Orientation = xlHidden", of(own))]);
            }
        }
    }
    for (orientation, was, is) in &areas {
        if was == is {
            continue;
        }
        // The names of the values stand by themselves behind the other fields.
        let list: Vec<&AxisField> = is.iter().filter(|own| **own != AxisField::Values || was.contains(own)).collect();
        for (at, own) in list.iter().enumerate() {
            if was.get(at) != Some(*own) {
                statements.push(vec![
                    format!("With {}", of(own)),
                    format!("    .Orientation = {orientation}"),
                    format!("    .Position = {}", at + 1),
                    "End With".to_owned(),
                ]);
            }
        }
    }
    statements
}

fn values(scene: &Scene<'_>, pair: &Pair<'_>) -> Vec<Statement> {
    let Pair { old, new, cache, place: named, object, .. } = pair;
    let mut statements = Vec::new();
    let field = |object: &str, name: &str| format!("{object}.PivotFields({})", quoted(name));
    let gone: Vec<_> = old.values.iter().filter(|own| !new.values.iter().any(|other| other.name == own.name)).collect();
    let added: Vec<_> = new.values.iter().filter(|own| !old.values.iter().any(|other| other.name == own.name)).collect();
    if let ([was], [is]) = (&*gone, &*added) {
        // The same value with another name or another function.
        if was.field == is.field && old.values.len() == new.values.len() {
            let mut lines = vec![format!("With {}", field(object, &was.name))];
            lines.push(format!("    .Caption = {}", quoted(&is.name)));
            if was.function != is.function {
                let number = probe::value_in_goal(scene, &field(named, &is.name), "Function").to_i32().unwrap_or(-4157);
                lines.push(format!("    .Function = {}", constant("XlConsolidationFunction", number)));
            }
            lines.push("End With".to_owned());
            return vec![lines];
        }
    }
    for own in gone {
        statements.push(vec![format!("{}.Orientation = xlHidden", field(object, &own.name))]);
    }
    for own in &added {
        let number = probe::value_in_goal(scene, &field(named, &own.name), "Function").to_i32().unwrap_or(-4157);
        statements.push(vec![format!(
            "{object}.AddDataField {}, {}, {}",
            field(object, new.field_name(cache, own.field)),
            quoted(&own.name),
            constant("XlConsolidationFunction", number)
        )]);
    }
    statements
}

/// The items that show, and the order.
fn items(pair: &Pair<'_>, place: usize) -> Vec<Statement> {
    let Pair { old, new, cache, dates, .. } = pair;
    let object = format!("{}.{}", pair.object, pair.field(place));
    let mut statements = Vec::new();
    let (Some(was), Some(is)) = (old.fields.get(place), new.fields.get(place)) else { return statements };
    if (was.sort, was.sort_by) != (is.sort, is.sort_by) {
        let order = match is.sort {
            PivotSort::Manual => "xlManual",
            PivotSort::Ascending => "xlAscending",
            PivotSort::Descending => "xlDescending",
        };
        let by = is.sort_by.and_then(|by| new.values.get(by as usize));
        let by = by.map_or_else(|| new.field_name(cache, place as u32).clone(), |by| by.name.clone());
        statements.push(vec![format!("{object}.AutoSort {order}, {}", quoted(&by))]);
    }
    let hidden = |own: &ferroui_spreadsheet_core::pivot::PivotField, value: u32| {
        own.items.iter().find(|item| item.value == value).is_some_and(|item| item.is_hidden)
    };
    let page = |table: &PivotTable| table.pages.iter().find(|own| own.field as usize == place).cloned();
    let (old_page, new_page) = (page(old), page(new));
    if was.has_several_items != is.has_several_items {
        statements.push(vec![format!("{object}.EnableMultiplePageItems = {}", flag(is.has_several_items))]);
    }
    let caption = |value: u32| {
        let item = is.items.iter().find(|item| item.value == value);
        quoted(&item.map(|item| new.item_text(cache, place as u32, item, *dates)).unwrap_or_default())
    };
    if let (Some(was), Some(is_page)) = (old_page, new_page) {
        if was.item != is_page.item {
            let chosen = is_page.item.and_then(|at| is.items.get(at as usize));
            let value = chosen.map_or_else(|| "\"(All)\"".to_owned(), |item| caption(item.value));
            statements.push(vec![format!("{object}.ClearAllFilters")]);
            if chosen.is_some() {
                statements.push(vec![format!("{object}.CurrentPage = {value}")]);
            }
        }
    }
    let has_hidden = |own: &ferroui_spreadsheet_core::pivot::PivotField| own.items.iter().any(|item| item.is_hidden);
    if has_hidden(was) && !has_hidden(is) {
        statements.push(vec![format!("{object}.ClearManualFilter")]);
    } else {
        // Those that show first, since one of them has to.
        let mut lines = Vec::new();
        for shows in [true, false] {
            for item in is.items.iter().filter(|item| item.is_hidden != shows && hidden(was, item.value) != item.is_hidden) {
                lines.push(format!("    .PivotItems({}).Visible = {}", caption(item.value), flag(shows)));
            }
        }
        if !lines.is_empty() {
            lines.insert(0, format!("With {object}"));
            lines.push("End With".to_owned());
            statements.push(lines);
        }
    }
    for item in &is.items {
        let known = was.items.iter().find(|own| own.value == item.value);
        if known.is_some_and(|known| known.is_collapsed != item.is_collapsed) {
            let shows = flag(!item.is_collapsed);
            statements.push(vec![format!("{object}.PivotItems({}).ShowDetail = {shows}", caption(item.value))]);
        }
    }
    statements
}
