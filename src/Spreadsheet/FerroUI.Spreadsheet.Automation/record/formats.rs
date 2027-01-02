//! How cells look.

use super::cells::underline;
use super::text::{block, chunks, color, constant, flag, joined, number, quoted, ranges_of};
use super::{sheets, Scene, Statement};
use crate::format::{self, number_of, Side};
use ferroui_spreadsheet_core::style::{Border, Fill, Font, FontPosition, FontScheme, GradientFill, PatternType, Underline};
use ferroui_spreadsheet_core::{CellStyle, Color, RangeRef, StyleChange, StyleId, Workbook, Worksheet};
use ferroui_visualbasic_runtime::Value;
use rustc_hash::FxHashMap;
use std::sync::Arc;

type Property = (&'static str, String);

/// Whether two styles look the same. What a solid fill has behind it is not seen.
fn looks_same(a: &CellStyle, b: &CellStyle) -> bool {
    a.font == b.font
        && is_same_fill(&a.fill, &b.fill)
        && a.borders == b.borders
        && a.alignment == b.alignment
        && a.protection == b.protection
        && a.number_format == b.number_format
}

fn is_same_fill(a: &Fill, b: &Fill) -> bool {
    use PatternType::{None, Solid};
    match (a, b) {
        (Fill::Pattern { pattern: Solid, foreground: a, .. }, Fill::Pattern { pattern: Solid, foreground: b, .. }) => a == b,
        (Fill::Pattern { pattern: None, .. }, Fill::Pattern { pattern: None, .. }) => true,
        _ => a == b,
    }
}

pub(super) fn is_same((old, a): (&Workbook, StyleId), (new, b): (&Workbook, StyleId)) -> bool {
    if a == b && Arc::ptr_eq(&old.styles, &new.styles) {
        return true;
    }
    let (a, b) = (old.styles.get(a), new.styles.get(b));
    Arc::ptr_eq(a, b) || looks_same(a, b)
}

/// Whole rows and columns whose formats differ, with the format before and after.
pub(super) fn lanes_between(old: (&Workbook, &Worksheet), new: (&Workbook, &Worksheet)) -> Vec<(RangeRef, StyleId, StyleId)> {
    let mut found = Vec::new();
    for (is_rows, a, b) in [(true, &old.1.rows, &new.1.rows), (false, &old.1.columns, &new.1.columns)] {
        for (first, last, was, is) in sheets::spans_between(a, b) {
            let (was, is) = (was.style.unwrap_or_default(), is.style.unwrap_or_default());
            if !is_same((old.0, was), (new.0, is)) {
                let range = if is_rows { RangeRef::rows(first, last) } else { RangeRef::columns(first, last) };
                found.push((range, was, is));
            }
        }
    }
    found
}

// ---- what differs ----

/// The properties without borders that a style needs to become another one.
fn difference(old: &CellStyle, new: &CellStyle) -> StyleChange {
    let (a, b) = (StyleChange::all_of(old), StyleChange::all_of(new));
    fn changed<T: PartialEq + Clone>(a: &Option<T>, b: &Option<T>) -> Option<T> {
        if a == b {
            None
        } else {
            b.clone()
        }
    }
    StyleChange {
        font_name: changed(&a.font_name, &b.font_name),
        font_size: changed(&a.font_size, &b.font_size),
        font_color: changed(&a.font_color, &b.font_color),
        font_scheme: changed(&a.font_scheme, &b.font_scheme),
        bold: changed(&a.bold, &b.bold),
        italic: changed(&a.italic, &b.italic),
        strikethrough: changed(&a.strikethrough, &b.strikethrough),
        underline: changed(&a.underline, &b.underline),
        position: changed(&a.position, &b.position),
        fill: if is_same_fill(&old.fill, &new.fill) { None } else { b.fill.clone() },
        diagonal: changed(&a.diagonal, &b.diagonal),
        horizontal: changed(&a.horizontal, &b.horizontal),
        vertical: changed(&a.vertical, &b.vertical),
        wrap: changed(&a.wrap, &b.wrap),
        shrink_to_fit: changed(&a.shrink_to_fit, &b.shrink_to_fit),
        indent: changed(&a.indent, &b.indent),
        rotation: changed(&a.rotation, &b.rotation),
        is_stacked: changed(&a.is_stacked, &b.is_stacked),
        reading_order: changed(&a.reading_order, &b.reading_order),
        number_format: changed(&a.number_format, &b.number_format),
        locked: changed(&a.locked, &b.locked),
        formula_hidden: changed(&a.formula_hidden, &b.formula_hidden),
        ..StyleChange::default()
    }
}

/// The borders of a cell of its own that differ.
fn border_difference(old: &CellStyle, new: &CellStyle) -> StyleChange {
    let changed = |a: Border, b: Border| (a != b).then_some(b);
    let (a, b) = (&old.borders, &new.borders);
    StyleChange {
        left: changed(a.left, b.left),
        right: changed(a.right, b.right),
        top: changed(a.top, b.top),
        bottom: changed(a.bottom, b.bottom),
        ..StyleChange::default()
    }
}

/// What both changes have in common; a property that differs is left out.
fn merge(known: &mut StyleChange, other: &StyleChange, lost: &mut StyleChange) {
    macro_rules! merge {
        ($($name:ident)*) => {$(
            match (&known.$name, &other.$name) {
                _ if lost.$name.is_some() => {}
                (Some(a), Some(b)) if a != b => lost.$name = known.$name.take(),
                (None, Some(_)) => known.$name.clone_from(&other.$name),
                _ => {}
            }
        )*};
    }
    merge!(font_name font_size font_color font_scheme bold italic strikethrough underline position fill diagonal);
    merge!(horizontal vertical wrap shrink_to_fit indent rotation is_stacked reading_order number_format locked);
    merge!(formula_hidden);
}

/// The cells of a worksheet whose look differs, and whole rows and columns.
fn for_each_change(
    (from, old): (&Workbook, &Worksheet),
    (to, new): (&Workbook, &Worksheet),
    mut visit: impl FnMut(RangeRef, StyleId, StyleId),
) {
    for (range, was, is) in lanes_between((from, old), (to, new)) {
        visit(range, was, is);
    }
    let pivots: Vec<RangeRef> = new.pivots.iter().map(|pivot| pivot.whole_range()).collect();
    new.cells.for_each_difference(&old.cells, |block| {
        for at in block.cells() {
            let (was, is) = (old.style(at), new.style(at));
            if !is_same((from, was), (to, is)) && !pivots.iter().any(|range| range.contains(at)) {
                visit(RangeRef::cell(at), was, is);
            }
        }
    });
}

fn count_changes(old: (&Workbook, &Worksheet), new: (&Workbook, &Worksheet)) -> u64 {
    let mut count = 0;
    for_each_change(old, new, |_, _, _| count += 1);
    count
}

/// The borders that a range has on its sides and has not had before.
fn range_borders(state: (&Workbook, &Worksheet), goal: (&Workbook, &Worksheet), range: RangeRef) -> StyleChange {
    let common = |side: Side| {
        let of = |(workbook, sheet): (&Workbook, &Worksheet)| crate::range::borders_of(workbook, sheet, range, side);
        let new = of(goal);
        let first = *new.first()?;
        let is_new = new.iter().all(|border| *border == first) && of(state).iter().any(|border| *border != first);
        is_new.then_some(first)
    };
    StyleChange {
        left: common(Side::Left),
        right: common(Side::Right),
        top: common(Side::Top),
        bottom: common(Side::Bottom),
        inner_vertical: common(Side::InnerVertical),
        inner_horizontal: common(Side::InnerHorizontal),
        ..StyleChange::default()
    }
}

// ---- statements ----

/// A change of all selected cells at once, where the step was that.
pub(super) fn whole(scene: &Scene<'_>) -> Vec<Statement> {
    let Some((active, _)) = scene.active() else { return Vec::new() };
    let selected = scene.selected(active);
    let mut statements = Vec::new();
    for new in scene.goal.sheets() {
        let Some(old) = scene.state.sheet(new.id).filter(|old| !std::ptr::eq(*old, new)) else { continue };
        let goal = (scene.goal, new);
        let far = count_changes((scene.state, old), goal);
        if far == 0 {
            continue;
        }
        let target = scene.places.selection(new.id, &selected);
        let mut tried = scene.state.clone();
        if let Some(name) = common_name((scene.state, old), goal) {
            let mut named = tried.clone();
            let is_done = named.apply_named_style(new.id, &selected, &name).is_ok();
            let rest = named.sheet(new.id).map_or(far, |sheet| count_changes((&named, sheet), goal));
            if is_done && rest < far {
                statements.push(vec![format!("{target}.Style = {}", quoted(&name))]);
                tried = named;
            }
        }
        let Some(own) = tried.sheet(new.id) else { continue };
        let far = count_changes((&tried, own), goal);
        let (mut change, mut lost) = (StyleChange::default(), StyleChange::default());
        for_each_change((&tried, own), goal, |_, was, is| {
            let (was, is) = (tried.styles.get(was), scene.goal.styles.get(is));
            merge(&mut change, &difference(was, is), &mut lost);
        });
        if let [range] = selected[..] {
            let borders = range_borders((&tried, own), goal, range);
            change = borders.or(&change);
        }
        if far == 0 || change.is_empty() {
            continue;
        }
        let mut formatted = tried.clone();
        if formatted.format(new.id, &selected, &change).is_err() {
            continue;
        }
        let rest = formatted.sheet(new.id).map_or(far, |sheet| count_changes((&formatted, sheet), goal));
        if rest == 0 || rest * 4 < far {
            statements.extend(change_statements(&target, &change, true));
        }
    }
    statements
}

/// The named style that all changed cells have now.
fn common_name(old: (&Workbook, &Worksheet), new: (&Workbook, &Worksheet)) -> Option<Arc<str>> {
    let (mut found, mut is_common) = (None, true);
    for_each_change(old, new, |_, was, is| {
        let (was, is) = (old.0.styles.get(was).named, new.0.styles.get(is).named);
        is_common &= was != is && *found.get_or_insert(is) == is;
    });
    let named = new.0.styles.named.get(found.filter(|_| is_common)? as usize)?;
    Some(named.name.clone())
}

/// So many groups of cells with a look of their own are written.
const MOST_GROUPS: usize = 500;

/// What is left: each look with its cells.
pub(super) fn parts(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    for new in scene.goal.sheets() {
        let Some(old) = scene.state.sheet(new.id).filter(|old| !std::ptr::eq(*old, new)) else { continue };
        let mut known: FxHashMap<(StyleId, StyleId), usize> = FxHashMap::default();
        let mut groups: Vec<(StyleChange, Vec<RangeRef>, Vec<_>)> = Vec::new();
        for_each_change((scene.state, old), (scene.goal, new), |range, was, is| {
            let at = *known.entry((was, is)).or_insert_with(|| {
                let (was, is) = (scene.state.styles.get(was), scene.goal.styles.get(is));
                let change = border_difference(was, is).or(&difference(was, is));
                groups.iter().position(|(own, ..)| *own == change).unwrap_or_else(|| {
                    groups.push((change, Vec::new(), Vec::new()));
                    groups.len() - 1
                })
            });
            if super::text::is_lane(&range) {
                groups[at].1.push(range);
            } else if !groups[at].1.iter().any(|lane| lane.contains_range(&range)) {
                groups[at].2.push(range.start);
            }
        });
        let count = groups.len();
        for (change, mut ranges, cells) in groups.into_iter().take(MOST_GROUPS) {
            ranges = joined(ranges);
            ranges.extend(ranges_of(cells));
            for ranges in chunks(&ranges) {
                statements.extend(change_statements(&scene.places.selection(new.id, &ranges), &change, false));
            }
        }
        if count > MOST_GROUPS {
            statements.push(vec![format!("' {} more formats of {} are not written.", count - MOST_GROUPS, new.name)]);
        }
    }
    statements
}

/// The properties of a font that differ.
pub(super) fn font_properties(old: &Font, new: &Font) -> Vec<Property> {
    let of = |font: &Font| CellStyle { font: font.clone(), ..CellStyle::default() };
    fonts(&difference(&of(old), &of(new)))
}

fn fonts(change: &StyleChange) -> Vec<Property> {
    let mut properties: Vec<Property> = Vec::new();
    let scheme = change.font_scheme.filter(|scheme| *scheme != FontScheme::None);
    if let Some(name) = change.font_name.as_ref().filter(|_| scheme.is_none()) {
        properties.push(("Name", quoted(name)));
    }
    if let Some(size) = change.font_size {
        properties.push(("Size", number(size.0)));
    }
    let flags = [("Bold", change.bold), ("Italic", change.italic), ("Strikethrough", change.strikethrough)];
    properties.extend(flags.into_iter().filter_map(|(name, value)| Some((name, flag(value?).to_owned()))));
    match change.position {
        Some(FontPosition::Superscript) => properties.push(("Superscript", "True".to_owned())),
        Some(FontPosition::Subscript) => properties.push(("Subscript", "True".to_owned())),
        Some(FontPosition::Baseline) => properties.push(("Superscript", "False".to_owned())),
        None => {}
    }
    if let Some(value) = change.underline {
        properties.push(("Underline", underline(underline_number(value))));
    }
    if let Some(value) = change.font_color {
        properties.extend(color(value, "xlAutomatic"));
    }
    if let Some(scheme) = scheme {
        let scheme = if scheme == FontScheme::Major { "xlThemeFontMajor" } else { "xlThemeFontMinor" };
        properties.push(("ThemeFont", scheme.to_owned()));
    }
    properties
}

fn underline_number(value: Underline) -> i32 {
    match value {
        Underline::None => format::NONE,
        Underline::Single => 2,
        Underline::Double => -4119,
        Underline::SingleAccounting => 4,
        Underline::DoubleAccounting => 5,
    }
}

fn long(value: &Value) -> i32 {
    value.to_i32().unwrap_or_default()
}

/// The statements that give cells another look.
pub(super) fn change_statements(target: &str, change: &StyleChange, is_range: bool) -> Vec<Statement> {
    let mut statements = Vec::new();
    let mut add = |lines: Statement| {
        if !lines.is_empty() {
            statements.push(lines);
        }
    };
    if let Some(code) = &change.number_format {
        add(vec![format!("{target}.NumberFormat = {}", quoted(code))]);
    }
    add(block(&format!("{target}.Font"), &fonts(change)));
    if let Some(fill) = &change.fill {
        add(fills(target, fill));
    }
    borders(target, change, is_range).into_iter().for_each(&mut add);
    add(block(target, &alignments(change)));
    let protection = [("Locked", change.locked), ("FormulaHidden", change.formula_hidden)];
    let protection = protection.into_iter().filter_map(|(name, value)| Some((name, flag(value?).to_owned())));
    add(block(target, &protection.collect::<Vec<_>>()));
    statements
}

fn alignments(change: &StyleChange) -> Vec<Property> {
    let mut properties: Vec<Property> = Vec::new();
    let plain = |enumeration: &str, prefix: &str, value: i32| constant(enumeration, value).replacen(prefix, "xl", 1);
    if let Some(value) = change.horizontal {
        let value = long(&number_of(&format::HORIZONTAL, value));
        properties.push(("HorizontalAlignment", plain("XlHAlign", "xlHAlign", value)));
    }
    if let Some(value) = change.vertical {
        let value = long(&number_of(&format::VERTICAL, value));
        properties.push(("VerticalAlignment", plain("XlVAlign", "xlVAlign", value)));
    }
    if let Some(value) = change.wrap {
        properties.push(("WrapText", flag(value).to_owned()));
    }
    if change.is_stacked == Some(true) {
        properties.push(("Orientation", "xlVertical".to_owned()));
    } else if change.is_stacked.is_some() || change.rotation.is_some() {
        properties.push(("Orientation", change.rotation.unwrap_or_default().to_string()));
    }
    if let Some(value) = change.indent {
        properties.push(("IndentLevel", value.to_string()));
    }
    if let Some(value) = change.shrink_to_fit {
        properties.push(("ShrinkToFit", flag(value).to_owned()));
    }
    if let Some(value) = change.reading_order {
        properties.push(("ReadingOrder", constant("Constants", long(&number_of(&format::READING_ORDER, value)))));
    }
    properties
}

/// The properties of a color with names that begin with a word, such as `PatternColor`.
fn pattern_color(value: Color) -> Vec<(String, String)> {
    color(value, "xlAutomatic").into_iter().map(|(name, value)| (format!("Pattern{name}"), value)).collect()
}

/// The fill of cells.
fn fills(target: &str, fill: &Fill) -> Statement {
    let object = format!("{target}.Interior");
    let properties = |list: Vec<Property>| list.into_iter().map(|(name, value)| (name.to_owned(), value));
    match fill {
        Fill::Pattern { pattern: PatternType::None, .. } => vec![format!("{object}.Pattern = xlNone")],
        Fill::Pattern { pattern: PatternType::Solid, foreground, .. } => {
            let mut all =
                vec![("Pattern".to_owned(), "xlSolid".to_owned()), ("PatternColorIndex".to_owned(), "xlAutomatic".to_owned())];
            all.extend(properties(color(*foreground, "xlAutomatic")));
            block(&object, &all)
        }
        Fill::Pattern { pattern, foreground, background } => {
            let name = constant("XlPattern", long(&number_of(&format::PATTERNS, *pattern)));
            let mut all = vec![("Pattern".to_owned(), name.replacen("xlPattern", "xl", 1))];
            all.extend(pattern_color(*foreground));
            all.extend(properties(color(*background, "xlAutomatic")));
            block(&object, &all)
        }
        Fill::Gradient(gradient) => gradients(&object, gradient),
    }
}

fn gradients(object: &str, gradient: &GradientFill) -> Statement {
    let kind = if gradient.path.is_some() { "xlPatternRectangularGradient" } else { "xlPatternLinearGradient" };
    let mut lines = vec![format!("With {object}"), format!("    .Pattern = {kind}")];
    match gradient.path {
        Some(edges) => {
            let names = ["RectangleLeft", "RectangleTop", "RectangleRight", "RectangleBottom"];
            let edges = names.iter().zip(edges);
            lines.extend(edges.map(|(name, value)| format!("    .Gradient.{name} = {}", number(value.0))));
        }
        None => lines.push(format!("    .Gradient.Degree = {}", number(gradient.angle.0))),
    }
    lines.push("    .Gradient.ColorStops.Clear".to_owned());
    lines.push("End With".to_owned());
    for (position, value) in &gradient.stops {
        let stop = format!("{object}.Gradient.ColorStops.Add({})", number(position.0));
        lines.extend(block(&stop, &color(*value, "xlAutomatic")));
    }
    lines
}

/// The borders, each with a block of its own, or all of them with one.
fn borders(target: &str, change: &StyleChange, is_range: bool) -> Vec<Statement> {
    let mut statements = Vec::new();
    if let Some((line, up, down)) = change.diagonal {
        for (name, is_on) in [("xlDiagonalDown", down), ("xlDiagonalUp", up)] {
            let border = if is_on { line } else { Border::default() };
            statements.push(block(&format!("{target}.Borders({name})"), &border_properties(border)));
        }
    }
    // A cell alone has no border between cells.
    let names: [(&str, &str, Option<Border>); 6] = [
        ("xlEdgeLeft", "xlLeft", change.left),
        ("xlEdgeTop", "xlTop", change.top),
        ("xlEdgeBottom", "xlBottom", change.bottom),
        ("xlEdgeRight", "xlRight", change.right),
        ("xlInsideVertical", "", change.inner_vertical),
        ("xlInsideHorizontal", "", change.inner_horizontal),
    ];
    let given: Vec<Border> = names.iter().filter_map(|(.., border)| *border).collect();
    if given.len() == names.len() && given.iter().all(|border| *border == given[0]) {
        statements.push(block(&format!("{target}.Borders"), &border_properties(given[0])));
        return statements;
    }
    for (of_range, of_cells, border) in names {
        let Some(border) = border else { continue };
        let name = if is_range { of_range } else { of_cells };
        statements.push(block(&format!("{target}.Borders({name})"), &border_properties(border)));
    }
    statements
}

fn border_properties(border: Border) -> Vec<Property> {
    if border.is_none() {
        return vec![("LineStyle", "xlNone".to_owned())];
    }
    let (line, weight) = format::line_of(border.style);
    let mut properties = vec![("LineStyle", constant("XlLineStyle", line))];
    properties.extend(color(border.color, "0"));
    properties.push(("Weight", constant("XlBorderWeight", weight)));
    properties
}
