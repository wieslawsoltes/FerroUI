//! Table parts.

use crate::filters::{read_auto_filter, read_sort, write_auto_filter, write_sort};
use crate::names::Named;
use crate::styles::Dxfs;
use crate::text::{encode_text, formula_of, range_text, text_element, Attributes, Build};
use ferroui_openxml::xml::Node;
use ferroui_openxml::{Element, Ns};
use ferroui_spreadsheet_core::filter::{Table, TableColumn, TableStyleInfo, TotalsFunction};
use ferroui_spreadsheet_core::Expression;

/// A table part as it was read. What the model does not know of it is written again: the query it
/// comes from, the formats of its parts.
#[derive(Clone, Debug)]
pub(crate) struct TableSource {
    pub uri: String,
    pub table: Table,
    pub element: Element,
}

pub(crate) fn read_table(element: &Element, dxfs: &Dxfs) -> Option<Table> {
    let columns = element.child_local("tableColumns")?.elements().filter(|column| column.local == "tableColumn");
    let style = element.child_local("tableStyleInfo");
    let mut filter = element.child_local("autoFilter").and_then(|filter| read_auto_filter(filter, dxfs));
    if let (Some(filter), Some(sort)) = (&mut filter, element.child_local("sortState")) {
        filter.sort = read_sort(sort, dxfs);
    }
    Some(Table {
        id: element.parsed("id")?,
        name: element.shared("displayName").or_else(|| element.shared("name"))?,
        comment: element.shared("comment"),
        range: element.parsed("ref")?,
        has_header: element.parsed::<u32>("headerRowCount") != Some(0),
        has_totals: element.parsed::<u32>("totalsRowCount").is_some_and(|count| count > 0),
        columns: columns.map(read_column).collect(),
        filter,
        style: TableStyleInfo {
            name: style.and_then(|style| style.shared("name")),
            first_column: style.is_some_and(|style| style.flag("showFirstColumn", false)),
            last_column: style.is_some_and(|style| style.flag("showLastColumn", false)),
            row_stripes: style.is_some_and(|style| style.flag("showRowStripes", false)),
            column_stripes: style.is_some_and(|style| style.flag("showColumnStripes", false)),
        },
    })
}

fn read_column(element: &Element) -> TableColumn {
    let totals_function = match element.attr("totalsRowFunction") {
        Some("custom") => element
            .child_local("totalsRowFormula")
            .and_then(formula_of)
            .map_or(TotalsFunction::None, TotalsFunction::Custom),
        Some(name) => TotalsFunction::from_name(name).unwrap_or_default(),
        None => TotalsFunction::None,
    };
    TableColumn {
        id: element.parsed("id").unwrap_or(0),
        name: element.shared("name").unwrap_or_else(|| "".into()),
        totals_label: element.shared("totalsRowLabel"),
        totals_function,
        formula: element.child_local("calculatedColumnFormula").and_then(formula_of),
    }
}

/// The child with a name, taken out of its parent or new.
fn take(element: &mut Element, local: &str) -> Option<Element> {
    let position = element.children.iter().position(|child| matches!(child, Node::Element(child) if child.local == local))?;
    match element.children.remove(position) {
        Node::Element(child) => Some(child),
        Node::Text(_) => None,
    }
}

/// Puts the formula of a column into an element that may have attributes of its own.
fn formula_element(old: Option<Element>, local: &str, formula: &Expression) -> Element {
    let mut element = old.unwrap_or_else(|| Element::x(local));
    element.children = text_element(Ns::X, local, &formula.to_file_text()).children;
    element
}

fn write_column(column: &TableColumn, old: Option<Element>) -> Element {
    let mut element = old.unwrap_or_else(|| Element::x("tableColumn"));
    element.set("id", column.id.to_string());
    element.set("name", encode_text(&column.name).as_ref());
    match &column.totals_label {
        Some(label) => element.set_text("totalsRowLabel", label),
        None => {
            element.remove_attr(Ns::NONE, "totalsRowLabel");
        }
    }
    let (calculated, totals) = (take(&mut element, "calculatedColumnFormula"), take(&mut element, "totalsRowFormula"));
    element.remove_attr(Ns::NONE, "totalsRowFunction");
    let mut formulas = Vec::new();
    if let Some(formula) = &column.formula {
        formulas.push(formula_element(calculated, "calculatedColumnFormula", formula));
    }
    match &column.totals_function {
        TotalsFunction::None => {}
        TotalsFunction::Custom(formula) => {
            element.set("totalsRowFunction", "custom");
            formulas.push(formula_element(totals, "totalsRowFormula", formula));
        }
        function => element.set("totalsRowFunction", function.to_name()),
    }
    element.children.splice(0..0, formulas.into_iter().map(Node::Element));
    element
}

pub(crate) fn write_table(table: &Table, old: Option<&Element>, dxfs: &mut Dxfs) -> Element {
    let mut element = old.cloned().unwrap_or_else(|| {
        let mut element = Element::x("table");
        element.declarations.push((ferroui_openxml::SmallStr::EMPTY, Ns::X));
        element
    });
    element.set("id", table.id.to_string());
    element.set("name", encode_text(&table.name).as_ref());
    element.set("displayName", encode_text(&table.name).as_ref());
    element.set_text("comment", table.comment.as_deref().unwrap_or_default());
    element.set("ref", range_text(table.range));
    element.set_flag("headerRowCount", table.has_header, true);
    if table.has_totals {
        element.set("totalsRowCount", "1");
        element.remove_attr(Ns::NONE, "totalsRowShown");
    } else {
        element.remove_attr(Ns::NONE, "totalsRowCount");
        element.set("totalsRowShown", "0");
    }
    for local in ["autoFilter", "sortState"] {
        take(&mut element, local);
    }
    let mut known = take(&mut element, "tableColumns");
    let mut columns = Element::x("tableColumns");
    columns.set("count", table.columns.len().to_string());
    for column in &table.columns {
        let old = known.as_mut().and_then(|known| {
            let position = known.children.iter().position(
                |child| matches!(child, Node::Element(child) if child.parsed::<u32>("id") == Some(column.id)),
            )?;
            match known.children.remove(position) {
                Node::Element(child) => Some(child),
                Node::Text(_) => None,
            }
        });
        columns.push(write_column(column, old));
    }
    let mut style = take(&mut element, "tableStyleInfo").unwrap_or_else(|| Element::x("tableStyleInfo"));
    style.set_text("name", table.style.name.as_deref().unwrap_or_default());
    for (name, value) in [
        ("showFirstColumn", table.style.first_column),
        ("showLastColumn", table.style.last_column),
        ("showRowStripes", table.style.row_stripes),
        ("showColumnStripes", table.style.column_stripes),
    ] {
        style.set(name, if value { "1" } else { "0" });
    }
    let mut children = Vec::new();
    if let Some(filter) = &table.filter {
        children.push(write_auto_filter(filter, dxfs, false));
        children.extend(filter.sort.as_ref().map(|sort| write_sort(sort, dxfs)));
    }
    children.push(columns);
    children.push(style);
    element.children.splice(0..0, children.into_iter().map(Node::Element));
    element
}
