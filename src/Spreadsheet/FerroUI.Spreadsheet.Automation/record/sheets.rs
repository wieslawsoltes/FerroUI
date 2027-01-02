//! Worksheets as a whole: their list, sizes of rows and columns, pages, views and protection.

use super::text::{block, color, constant, flag, names, number, quoted};
use super::{Kind, Scene, Statement};
use crate::format::number_of;
use crate::page;
use ferroui_spreadsheet_core::page::{HeaderFooter, PageSetup};
use ferroui_spreadsheet_core::workbook::{CalculationMode, PRINT_AREA, PRINT_TITLES};
use ferroui_spreadsheet_core::worksheet::{Axis, AxisEntry, SheetProtection, ViewMode};
use ferroui_spreadsheet_core::{CellRef, RangeRef, SheetId, SheetKind, Visibility, Workbook, Worksheet};
use std::sync::Arc;

/// Rows or columns with what they had and what they have.
pub(super) type Span = (u32, u32, AxisEntry, AxisEntry);

/// The parts of two lists of rows or columns that are not the same.
pub(super) fn spans_between(old: &Arc<Axis>, new: &Arc<Axis>) -> Vec<Span> {
    if Arc::ptr_eq(old, new) {
        return Vec::new();
    }
    let mut starts = vec![0];
    for axis in [old, new] {
        for (from, to, _) in axis.spans_in(0, u32::MAX) {
            starts.extend([from, to.saturating_add(1)]);
        }
    }
    starts.sort_unstable();
    starts.dedup();
    let mut found: Vec<Span> = Vec::new();
    for (at, first) in starts.iter().enumerate() {
        let last = starts.get(at + 1).map_or(*first, |next| next - 1);
        let (was, is) = (old.get(*first), new.get(*first));
        if was == is {
            continue;
        }
        match found.last_mut() {
            Some(known) if known.1 + 1 == *first && (known.2, known.3) == (was, is) => known.1 = last,
            _ => found.push((*first, last, was, is)),
        }
    }
    found
}

/// The size that was set by hand.
fn size_of(entry: &AxisEntry, is_rows: bool) -> Option<f64> {
    // The height of rows follows their content until it is set.
    entry.size.filter(|_| entry.is_custom_size || !is_rows)
}

/// The rows and the columns whose size, group or visibility differs.
pub(super) fn sizes_between(old: &Worksheet, new: &Worksheet) -> [(bool, Vec<Span>); 2] {
    [(true, &old.rows, &new.rows), (false, &old.columns, &new.columns)].map(|(is_rows, old, new)| {
        let mut spans = spans_between(old, new);
        spans.retain(|(_, _, was, is)| {
            (was.is_hidden, was.outline_level) != (is.is_hidden, is.outline_level)
                || size_of(was, is_rows) != size_of(is, is_rows)
        });
        (is_rows, spans)
    })
}

/// The pairs of a worksheet before and after.
pub(super) fn changed<'a>(scene: &Scene<'a>) -> impl Iterator<Item = (&'a Worksheet, &'a Worksheet)> + use<'a> {
    let (state, goal) = (scene.state, scene.goal);
    goal.sheets().filter_map(|new| Some((state.sheet(new.id)?, new))).filter(|(old, new)| !std::ptr::eq(*old, *new))
}

// ---- the list ----

/// Sheets that were deleted, added or copied.
pub(super) fn collection(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    let gone: Vec<&Worksheet> = scene.state.sheets().filter(|sheet| scene.goal.sheet(sheet.id).is_none()).collect();
    let added: Vec<(usize, &Worksheet)> =
        scene.goal.sheets().enumerate().filter(|(_, sheet)| scene.state.sheet(sheet.id).is_none()).collect();
    let add = |statements: &mut Vec<Statement>| {
        for (at, sheet) in &added {
            // Behind the sheet before it, which is there already.
            let place = match at.checked_sub(1).and_then(|at| scene.goal.sheets().nth(at)) {
                Some(before) => format!("After:=Sheets({})", quoted(&before.name)),
                None => "Before:=Sheets(1)".to_owned(),
            };
            statements.push(vec![match original(scene, sheet) {
                Some(original) => format!("Sheets({}).Copy {place}", quoted(original)),
                None if sheet.kind == SheetKind::Chart => format!("Charts.Add {place}"),
                None => format!("Sheets.Add {place}"),
            }]);
        }
    };
    add(&mut statements);
    if !gone.is_empty() {
        let selected = scene.state.grouped_sheets();
        let is_selected = gone.len() == selected.len() && gone.iter().all(|sheet| selected.contains(&sheet.id));
        let list = names(gone.iter().map(|sheet| &*sheet.name));
        statements.push(vec![match is_selected {
            true => "ActiveWindow.SelectedSheets.Delete".to_owned(),
            false => format!("Sheets({list}).Delete"),
        }]);
    }
    statements
}

/// The sheet that a new one is a copy of: `Data (2)` of `Data`.
fn original<'a>(scene: &Scene<'a>, copy: &Worksheet) -> Option<&'a str> {
    if scene.step.name != "Copy Sheet" {
        return None;
    }
    let (stem, number) = copy.name.strip_suffix(')')?.rsplit_once(" (")?;
    number.parse::<u32>().ok()?;
    let is_original = |sheet: &&Worksheet| {
        sheet.cells.used_range() == copy.cells.used_range()
            && (*sheet.name == *stem || sheet.name.starts_with(&format!("{stem} (")))
    };
    scene.state.sheets().find(is_original).map(|sheet| &*sheet.name)
}

/// Names and the order.
pub(super) fn arrangement(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    for (old, new) in changed(scene) {
        if old.name != new.name {
            statements.push(vec![format!("Sheets({}).Name = {}", quoted(&old.name), quoted(&new.name))]);
        }
    }
    let goal: Vec<SheetId> = scene.goal.sheets().map(|sheet| sheet.id).collect();
    let mut order: Vec<SheetId> = scene.state.sheets().map(|sheet| sheet.id).collect();
    if order.len() != goal.len() || !goal.iter().all(|id| order.contains(id)) {
        return statements;
    }
    let name = |id: SheetId| scene.goal.sheet(id).map(|sheet| quoted(&sheet.name)).unwrap_or_default();
    while order != goal {
        // One sheet whose move brings all others into place, or else the next that is wrong.
        let without = |list: &[SheetId], id: SheetId| list.iter().copied().filter(|own| *own != id).collect::<Vec<_>>();
        let single = goal.iter().copied().find(|id| without(&goal, *id) == without(&order, *id));
        let wrong = || goal.iter().zip(&order).find(|(a, b)| a != b).map(|(id, _)| *id);
        let Some(id) = single.or_else(wrong) else { break };
        let at = goal.iter().position(|own| *own == id).unwrap_or_default();
        order.retain(|own| *own != id);
        let place = match goal.get(at + 1).filter(|next| single.is_some() || order.get(at) == Some(next)) {
            Some(next) => format!("Before:=Sheets({})", name(*next)),
            None if at > 0 => format!("After:=Sheets({})", name(order[at - 1])),
            None => format!("Before:=Sheets({})", name(order[0])),
        };
        order.insert(at, id);
        statements.push(vec![format!("Sheets({}).Move {place}", name(id))]);
    }
    statements
}

/// The sheet whose tab was clicked, or several.
pub(super) fn activation(scene: &Scene<'_>) -> Vec<Statement> {
    let (old, new) = (scene.state.grouped_sheets(), scene.goal.grouped_sheets());
    let active = scene.goal.active_sheet;
    let has_group = new.len() > 1;
    if scene.state.active_sheet == active && (old == new || !(has_group || old.len() > 1)) {
        return Vec::new();
    }
    let name = |id: &SheetId| scene.goal.sheet(*id).map_or("", |sheet| &*sheet.name);
    if !has_group {
        return vec![vec![format!("Sheets({}).Select", quoted(name(&active)))]];
    }
    let mut lines = vec![format!("Sheets({}).Select", names(new.iter().map(name)))];
    if new.first() != Some(&active) {
        lines.push(format!("Sheets({}).Activate", quoted(name(&active))));
    }
    vec![lines]
}

// ---- protection ----

pub(super) fn protection_off(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    if scene.state.protection.structure && !scene.goal.protection.structure {
        statements.push(vec!["ActiveWorkbook.Unprotect".to_owned()]);
    }
    for (old, new) in changed(scene) {
        if old.protection.is_enabled && !new.protection.is_enabled {
            statements.push(vec![format!("{}.Unprotect", scene.places.sheet(new.id))]);
        }
    }
    statements
}

pub(super) fn protection_on(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    for (old, new) in changed(scene) {
        let protection = &new.protection;
        if !protection.is_enabled || old.protection == *protection {
            continue;
        }
        let mut arguments = vec![
            format!("DrawingObjects:={}", flag(!protection.edit_objects)),
            "Contents:=True".to_owned(),
            format!("Scenarios:={}", flag(!protection.edit_scenarios)),
        ];
        let allowed = |own: &SheetProtection| {
            [
                ("AllowFormattingCells", own.format_cells),
                ("AllowFormattingColumns", own.format_columns),
                ("AllowFormattingRows", own.format_rows),
                ("AllowInsertingColumns", own.insert_columns),
                ("AllowInsertingRows", own.insert_rows),
                ("AllowInsertingHyperlinks", own.insert_hyperlinks),
                ("AllowDeletingColumns", own.delete_columns),
                ("AllowDeletingRows", own.delete_rows),
                ("AllowSorting", own.sort),
                ("AllowFiltering", own.auto_filter),
                ("AllowUsingPivotTables", own.pivot_tables),
            ]
        };
        arguments.extend(allowed(protection).iter().filter(|(_, is_on)| *is_on).map(|(name, _)| format!("{name}:=True")));
        let sheet = scene.places.sheet(new.id);
        statements.push(vec![format!("{sheet}.Protect {}", arguments.join(", "))]);
        if !protection.select_locked_cells {
            let what = if protection.select_unlocked_cells { "xlUnlockedCells" } else { "xlNoSelection" };
            statements.push(vec![format!("{sheet}.EnableSelection = {what}")]);
        }
    }
    let (old, new) = (&scene.state.protection, &scene.goal.protection);
    if new.structure && (old.structure, old.windows) != (new.structure, new.windows) {
        statements.push(vec![format!("ActiveWorkbook.Protect Structure:=True, Windows:={}", flag(new.windows))]);
    }
    statements
}

// ---- rows and columns ----

pub(super) fn sizes(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    for (old, new) in changed(scene) {
        if old.columns.default_size != new.columns.default_size {
            let width = scene.digit.shown_width(new.columns.default_size);
            statements.push(vec![format!("{}.StandardWidth = {}", scene.places.sheet(new.id), super::cells::size(width))]);
        }
        for (is_rows, spans) in sizes_between(old, new) {
            // Rows or columns that change in the same way go into one statement.
            let mut groups: Vec<(Vec<String>, Vec<RangeRef>)> = Vec::new();
            for (first, last, was, is) in spans {
                let range = if is_rows { RangeRef::rows(first, last) } else { RangeRef::columns(first, last) };
                let members = lane_members(scene, is_rows, &was, &is);
                match groups.iter_mut().find(|(own, _)| *own == members) {
                    Some((_, ranges)) => ranges.push(range),
                    None => groups.push((members, vec![range])),
                }
            }
            for (members, ranges) in groups {
                for ranges in super::text::chunks(&ranges) {
                    let whole = if is_rows { "EntireRow" } else { "EntireColumn" };
                    let place = scene.places.selection(new.id, &ranges);
                    // A property of whole rows needs them.
                    let of = |member: &str| {
                        let is_lanes = ranges.len() == 1 && !scene.places.is_relative || place == "Selection";
                        let is_whole = is_lanes && !member.starts_with("Hidden");
                        if is_whole {
                            format!("{place}.{member}")
                        } else {
                            format!("{place}.{whole}.{member}")
                        }
                    };
                    statements.extend(members.iter().map(|member| vec![of(member)]));
                }
            }
        }
    }
    statements
}

fn lane_members(scene: &Scene<'_>, is_rows: bool, was: &AxisEntry, is: &AxisEntry) -> Vec<String> {
    let mut members = Vec::new();
    if was.outline_level != is.outline_level {
        let member = if is.outline_level > was.outline_level { "Group" } else { "Ungroup" };
        members.extend((0..was.outline_level.abs_diff(is.outline_level)).map(|_| member.to_owned()));
    }
    let (old, new) = (size_of(was, is_rows), size_of(is, is_rows));
    if old != new {
        members.push(match (new, is_rows) {
            (Some(size), true) => format!("RowHeight = {}", super::cells::size(size)),
            (Some(size), false) => format!("ColumnWidth = {}", super::cells::size(scene.digit.shown_width(size))),
            (None, true) => "UseStandardHeight = True".to_owned(),
            (None, false) => "UseStandardWidth = True".to_owned(),
        });
    }
    if was.is_hidden != is.is_hidden {
        members.push(format!("Hidden = {}", flag(is.is_hidden)));
    }
    members
}

// ---- pages and others ----

/// Visibility, tabs, pages, outlines and scenarios.
pub(super) fn settings(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    // What is printed is in names of the workbook.
    let has_same_names = Arc::ptr_eq(&scene.state.names, &scene.goal.names);
    let sheets = scene.goal.sheets().filter_map(|new| Some((scene.state.sheet(new.id)?, new)));
    for (old, new) in sheets.filter(|(old, new)| !has_same_names || !std::ptr::eq(*old, *new)) {
        let sheet = scene.places.sheet(new.id);
        if old.visibility != new.visibility {
            statements.push(vec![match new.visibility {
                Visibility::Visible => format!("Sheets({}).Visible = True", quoted(&new.name)),
                Visibility::Hidden if new.id == scene.state.active_sheet => {
                    "ActiveWindow.SelectedSheets.Visible = False".to_owned()
                }
                Visibility::Hidden => format!("Sheets({}).Visible = False", quoted(&new.name)),
                Visibility::VeryHidden => format!("Sheets({}).Visible = xlSheetVeryHidden", quoted(&new.name)),
            }]);
        }
        if old.tab_color != new.tab_color {
            let properties = new.tab_color.map_or_else(|| vec![("ColorIndex", "xlNone".to_owned())], |own| color(own, "xlNone"));
            statements.push(block(&format!("{sheet}.Tab"), &properties));
        }
        if old.summary_below != new.summary_below {
            let place = if new.summary_below { "xlSummaryBelow" } else { "xlSummaryAbove" };
            statements.push(vec![format!("{sheet}.Outline.SummaryRow = {place}")]);
        }
        if old.summary_right != new.summary_right {
            let place = if new.summary_right { "xlSummaryOnRight" } else { "xlSummaryOnLeft" };
            statements.push(vec![format!("{sheet}.Outline.SummaryColumn = {place}")]);
        }
        statements.extend(pages(scene, old, new, &sheet));
        statements.extend(scenarios(scene, old, new, &sheet));
    }
    statements
}

fn pages(scene: &Scene<'_>, old: &Worksheet, new: &Worksheet, sheet: &str) -> Vec<Statement> {
    let mut properties: Vec<(String, String)> = Vec::new();
    let environment = ferroui_spreadsheet_core::CalculationEnvironment::default();
    let ranges = |workbook: &Workbook, name: &str| workbook.ranges_of_name(&environment, new.id, name);
    let address = |ranges: &[RangeRef]| quoted(&crate::reference::address_of(ranges, Default::default()));
    let (area, old_area) = (ranges(scene.goal, PRINT_AREA), ranges(scene.state, PRINT_AREA));
    if area != old_area {
        properties.push(("PrintArea".to_owned(), address(&area)));
    }
    let titles = |workbook: &Workbook, is_rows: bool| {
        let mut ranges = ranges(workbook, PRINT_TITLES);
        ranges.retain(|range| if is_rows { range.is_whole_rows() } else { range.is_whole_columns() });
        ranges
    };
    for (name, is_rows) in [("PrintTitleRows", true), ("PrintTitleColumns", false)] {
        let own = titles(scene.goal, is_rows);
        if own != titles(scene.state, is_rows) {
            properties.push((name.to_owned(), address(&own)));
        }
    }
    let mut statements = Vec::new();
    if old.page != new.page {
        page_properties(&old.page, &new.page, &mut properties);
        for (is_rows, was, is) in
            [(true, &old.page.row_breaks, &new.page.row_breaks), (false, &old.page.column_breaks, &new.page.column_breaks)]
        {
            let (list, member) = if is_rows { ("HPageBreaks", "Rows") } else { ("VPageBreaks", "Columns") };
            for at in is.iter().filter(|at| !was.contains(at)) {
                let cell = CellRef::new(if is_rows { *at } else { 0 }, if is_rows { 0 } else { *at });
                let cell = crate::reference::address_of(&[RangeRef::cell(cell)], Default::default()).replace('$', "");
                statements.push(vec![format!("{sheet}.{list}.Add Before:={sheet}.Range(\"{cell}\")")]);
            }
            for at in was.iter().filter(|at| !is.contains(at)) {
                statements.push(vec![format!("{sheet}.{member}({}).PageBreak = xlPageBreakNone", at + 1)]);
            }
        }
    }
    statements.insert(0, block(&format!("{sheet}.PageSetup"), &properties));
    statements.retain(|lines| !lines.is_empty());
    statements
}

fn page_properties(old: &PageSetup, new: &PageSetup, properties: &mut Vec<(String, String)>) {
    let mut add = |name: &str, value: String| properties.push((name.to_owned(), value));
    texts(&old.header_footer, &new.header_footer, &mut add);
    for (at, name) in page::MARGINS.into_iter().enumerate() {
        if old.margins[at] != new.margins[at] {
            add(name, format!("Application.InchesToPoints({})", number(new.margins[at])));
        }
    }
    let (mut was, mut is) = (old.clone(), new.clone());
    for (name, own) in page::FLAGS {
        if own(&mut was) != own(&mut is) {
            add(name, flag(*own(&mut is)).to_owned());
        }
    }
    let number_in = |list: &[(_, i32)], value| number_of(list, value).to_i32().unwrap_or_default();
    if old.comments != new.comments {
        add("PrintComments", constant("XlPrintLocation", number_in(&page::COMMENTS, new.comments)));
    }
    if old.errors != new.errors {
        let value = number_of(&page::ERRORS, new.errors).to_i32().unwrap_or_default();
        add("PrintErrors", constant("XlPrintErrors", value));
    }
    if old.is_landscape != new.is_landscape {
        add("Orientation", if new.is_landscape { "xlLandscape" } else { "xlPortrait" }.to_owned());
    }
    if old.paper_size != new.paper_size {
        add("PaperSize", constant("XlPaperSize", new.paper_size as i32));
    }
    if old.first_page_number != new.first_page_number {
        add("FirstPageNumber", new.first_page_number.map_or_else(|| "xlAutomatic".to_owned(), |number| number.to_string()));
    }
    if old.over_then_down != new.over_then_down {
        add("Order", if new.over_then_down { "xlOverThenDown" } else { "xlDownThenOver" }.to_owned());
    }
    if (old.fit_to, old.scale) != (new.fit_to, new.scale) {
        match new.fit_to {
            Some((wide, tall)) => {
                let pages = |count: u32| if count == 0 { "False".to_owned() } else { count.to_string() };
                add("Zoom", "False".to_owned());
                add("FitToPagesWide", pages(wide));
                add("FitToPagesTall", pages(tall));
            }
            None => add("Zoom", new.scale.to_string()),
        }
    }
}

/// The parts of headers and footers.
fn texts(old: &HeaderFooter, new: &HeaderFooter, add: &mut impl FnMut(&str, String)) {
    let pages = [
        ("", (&old.odd_header, &old.odd_footer), (&new.odd_header, &new.odd_footer)),
        ("EvenPage", (&old.even_header, &old.even_footer), (&new.even_header, &new.even_footer)),
        ("FirstPage", (&old.first_header, &old.first_footer), (&new.first_header, &new.first_footer)),
    ];
    for (pages, was, is) in pages {
        for (name, (is_header, at)) in page::PARTS {
            let pick = |(header, footer): (&String, &String)| page::parts(if is_header { header } else { footer })[at].clone();
            let (was, is) = (pick(was), pick(is));
            if was != is {
                match pages {
                    "" => add(name, quoted(&is)),
                    pages => add(&format!("{pages}.{name}.Text"), quoted(&is)),
                }
            }
        }
    }
}

fn scenarios(scene: &Scene<'_>, old: &Worksheet, new: &Worksheet, sheet: &str) -> Vec<Statement> {
    let mut statements = Vec::new();
    for gone in old.scenarios.iter().filter(|own| !new.scenarios.contains(own)) {
        statements.push(vec![format!("{sheet}.Scenarios({}).Delete", quoted(&gone.name))]);
    }
    for added in new.scenarios.iter().filter(|own| !old.scenarios.contains(own)) {
        let cells: Vec<RangeRef> = added.cells.iter().map(|(cell, _)| RangeRef::cell(*cell)).collect();
        let values: Vec<String> = added.cells.iter().map(|(_, value)| quoted(value)).collect();
        statements.push(vec![format!(
            "{sheet}.Scenarios.Add Name:={}, ChangingCells:={}, Values:=Array({}), Comment:={}, Locked:={}, Hidden:={}",
            quoted(&added.name),
            scene.places.range(&cells),
            values.join(", "),
            quoted(&added.comment),
            flag(added.is_locked),
            flag(added.is_hidden)
        )]);
    }
    statements
}

// ---- names, the view and what is selected ----

pub(super) fn names_and_view(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = defined_names(scene);
    let (old, new) = (&scene.state.calculation, &scene.goal.calculation);
    if old.mode != new.mode {
        let mode = match new.mode {
            CalculationMode::Automatic => "xlCalculationAutomatic",
            CalculationMode::AutomaticExceptTables => "xlCalculationSemiautomatic",
            CalculationMode::Manual => "xlCalculationManual",
        };
        statements.push(vec![format!("Application.Calculation = {mode}")]);
    }
    if old.is_iterative != new.is_iterative {
        statements.push(vec![format!("Application.Iteration = {}", flag(new.is_iterative))]);
    }
    let Some((old, new)) = scene.active() else { return statements };
    let (mut was, mut is) = (old.view.clone(), new.view.clone());
    let mut properties = Vec::new();
    for (name, own) in crate::windows::FLAGS {
        if own(&mut was) != own(&mut is) {
            properties.push((name, flag(*own(&mut is)).to_owned()));
        }
    }
    if was.mode != is.mode {
        let mode = match is.mode {
            ViewMode::Normal => "xlNormalView",
            ViewMode::PageBreakPreview => "xlPageBreakPreview",
            ViewMode::PageLayout => "xlPageLayoutView",
        };
        properties.push(("View", mode.to_owned()));
    }
    if was.zoom != is.zoom {
        properties.push(("Zoom", is.zoom.to_string()));
    }
    if (was.frozen, was.split) != (is.frozen, is.split) {
        let (rows, columns) = crate::windows::split_of(&is);
        if was.frozen != (0, 0) {
            properties.push(("FreezePanes", "False".to_owned()));
        }
        properties.push(("SplitColumn", columns.to_string()));
        properties.push(("SplitRow", rows.to_string()));
        if is.frozen != (0, 0) {
            properties.push(("FreezePanes", "True".to_owned()));
        }
    }
    statements.push(block("ActiveWindow", &properties));
    statements.retain(|lines| !lines.is_empty());
    statements
}

fn defined_names(scene: &Scene<'_>) -> Vec<Statement> {
    if Arc::ptr_eq(&scene.state.names, &scene.goal.names) {
        return Vec::new();
    }
    // The names for pages and filters are set with those.
    let own = |workbook: &Workbook| {
        let names = workbook.names.iter().filter(|name| !name.name.starts_with("_xl") && !name.is_hidden);
        names.cloned().collect::<Vec<_>>()
    };
    let (old, new) = (own(scene.state), own(scene.goal));
    let list = |sheet: Option<SheetId>| match sheet {
        Some(id) => format!("{}.Names", scene.places.sheet(id)),
        None => "ActiveWorkbook.Names".to_owned(),
    };
    let same = |a: &ferroui_spreadsheet_core::DefinedName, b: &ferroui_spreadsheet_core::DefinedName| {
        a.name.to_lowercase() == b.name.to_lowercase() && a.sheet == b.sheet
    };
    let mut statements = Vec::new();
    for gone in old.iter().filter(|name| !new.iter().any(|own| same(own, name))) {
        statements.push(vec![format!("{}({}).Delete", list(gone.sheet), quoted(&gone.name))]);
    }
    for name in new.iter().filter(|name| !old.contains(name)) {
        let origin = CellRef::new(0, 0);
        let list = list(name.sheet);
        let known = old.iter().find(|own| same(own, name));
        if known.is_none_or(|known| known.expression != name.expression) {
            let formula = quoted(&format!("={}", name.expression.to_r1c1(origin)));
            statements.push(vec![format!("{list}.Add Name:={}, RefersToR1C1:={formula}", quoted(&name.name))]);
        }
        if known.and_then(|known| known.comment.clone()) != name.comment {
            let comment = quoted(name.comment.as_deref().unwrap_or_default());
            statements.push(vec![format!("{list}({}).Comment = {comment}", quoted(&name.name))]);
        }
    }
    statements
}

/// Selects the cells again, where a shape is selected.
pub(super) fn selecting(workbook: &Workbook) -> Option<String> {
    let view = &workbook.sheet(workbook.active_sheet)?.view;
    let cell = [RangeRef::cell(view.active_cell)];
    let ranges = if view.selection.is_empty() { &cell[..] } else { &view.selection };
    let places = super::text::Places { state: workbook, is_relative: false };
    Some(format!("{}.Select", places.range(ranges)))
}

/// The cells that are selected, and for a step that only scrolls, the first cell that is seen.
pub(super) fn selection(scene: &Scene<'_>) -> Vec<Statement> {
    let Some((old, new)) = scene.active() else { return Vec::new() };
    let mut statements = Vec::new();
    let (was, is) = (scene.selected(old), scene.selected(new));
    let has_selected = was != is || old.view.active_cell != new.view.active_cell;
    if has_selected {
        let mut lines = Vec::new();
        if was != is {
            lines.push(format!("{}.Select", scene.places.range(&is)));
        }
        let begins = is.first().map(|range| range.start);
        let active = new.view.active_cell;
        if if was == is { true } else { begins != Some(active) } {
            // The active cell has moved already where the distance from it counts.
            let places = super::text::Places { is_relative: false, ..scene.places };
            lines.push(format!("{}.Activate", places.range(&[RangeRef::cell(active)])));
        }
        statements.push(lines);
    }
    let (from, to) = (old.view.top_left, new.view.top_left);
    if !has_selected && super::view_change(scene.state, scene.goal) == Kind::Scroll {
        let mut lines = Vec::new();
        if from.row != to.row {
            lines.push(format!("ActiveWindow.ScrollRow = {}", to.row + 1));
        }
        if from.column != to.column {
            lines.push(format!("ActiveWindow.ScrollColumn = {}", to.column + 1));
        }
        statements.push(lines);
    }
    statements
}
