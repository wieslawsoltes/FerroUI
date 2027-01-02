//! The parts of other workbooks that formulas read: `externalLink1.xml`.

use crate::text::{text_element, Build};
use crate::workbook::find_or_add;
use ferroui_openxml::{ct, rel, relative_target, Element, Ns, Package, SmallStr};
use ferroui_spreadsheet_core::workbook::ExternalWorkbook;
use ferroui_spreadsheet_core::{CellValue, RangeRef};

const PATH: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/externalLinkPath";

/// The cells of a linked workbook, as a file keeps them.
fn write_cells(link: &ExternalWorkbook) -> (Element, Element) {
    let (mut names, mut data) = (Element::x("sheetNames"), Element::x("sheetDataSet"));
    for (index, (name, cells)) in link.sheets.iter().enumerate() {
        let mut item = Element::x("sheetName");
        item.set("val", &**name);
        names.push(item);
        let mut sheet = Element::x("sheetData");
        sheet.set("sheetId", index.to_string());
        let mut rows: Vec<(u32, Element)> = Vec::new();
        cells.for_each_by_row(RangeRef::ALL, |at, view| {
            let (kind, text) = match view.value.to_value() {
                CellValue::Empty => return,
                CellValue::Number(number) => (None, number.to_string()),
                CellValue::Boolean(value) => (Some("b"), u8::from(value).to_string()),
                CellValue::Error(error) => (Some("e"), error.to_string()),
                value => (Some("str"), value.to_string()),
            };
            let mut cell = Element::x("cell");
            cell.set("r", at.to_string());
            if let Some(kind) = kind {
                cell.set("t", kind);
            }
            cell.push(text_element(Ns::X, "v", &text));
            if rows.last().is_none_or(|(row, _)| *row != at.row) {
                let mut row = Element::x("row");
                row.set("r", (at.row + 1).to_string());
                rows.push((at.row, row));
            }
            if let Some((_, row)) = rows.last_mut() {
                row.push(cell);
            }
        });
        rows.into_iter().for_each(|(_, row)| sheet.push(row));
        data.push(sheet);
    }
    (names, data)
}

/// The target of a path in a relationship: a file name stays, a full path is an address.
fn target_of(link: &ExternalWorkbook) -> String {
    let text = link.target.replace(' ', "%20");
    let is_drive = text.as_bytes().get(1) == Some(&b':') && text.as_bytes()[0].is_ascii_alphabetic();
    if is_drive || text.starts_with("\\\\") {
        format!("file:///{text}")
    } else {
        text
    }
}

/// Writes the links where they are not those of the file, and gives the list for the workbook part.
pub(crate) fn write(package: &mut Package, workbook_uri: &str, links: &[ExternalWorkbook]) -> Option<Element> {
    let kept: Vec<&str> = links.iter().filter_map(|link| link.id.as_deref()).collect();
    let known = package.rels(workbook_uri).iter().filter(|item| item.rel_type == rel::EXTERNAL_WORKBOOK);
    let gone: Vec<SmallStr> = known.filter(|item| !kept.contains(&&*item.id)).map(|item| item.id.clone()).collect();
    for id in &gone {
        if let Some(uri) = package.resolve(workbook_uri, id) {
            package.remove_part(&uri);
        }
    }
    package.rels_mut(workbook_uri).retain(|item| !gone.contains(&item.id));
    let mut list = Element::x("externalReferences");
    for link in links {
        // The identifier can be one of the file that the cells were copied from.
        let own = link
            .id
            .as_deref()
            .filter(|id| package.rels(workbook_uri).get(id).is_some_and(|item| item.rel_type == rel::EXTERNAL_WORKBOOK));
        let uri = own.and_then(|id| package.resolve(workbook_uri, id));
        let uri = uri.filter(|uri| package.part(uri).is_some()).unwrap_or_else(|| {
            let uri = package.free_uri("/xl/externalLinks/externalLink", "xml");
            package.add_part(&uri, ct::EXTERNAL_WORKBOOK, Vec::new());
            uri
        });
        let old = package.part(&uri).and_then(|part| part.element().ok());
        let mut root = old.filter(|root| root.child_local("externalBook").is_some()).unwrap_or_else(|| {
            let mut root = Element::x("externalLink");
            root.declarations = vec![(SmallStr::EMPTY, Ns::X)];
            let mut book = Element::x("externalBook");
            book.declarations = vec![("r".into(), Ns::R)];
            root.push(book);
            root
        });
        package.rels_mut(&uri).retain(|item| item.rel_type != PATH);
        let id = package.rels_mut(&uri).add(PATH, &target_of(link), true);
        if let Some(book) = root.child_mut(Ns::X, "externalBook") {
            book.set_attr(Ns::R, "id", id);
            let (names, data) = write_cells(link);
            for (at, new) in [names, data].into_iter().enumerate() {
                let local = new.local.clone();
                let place = book
                    .children
                    .iter()
                    .position(|child| matches!(child, ferroui_openxml::xml::Node::Element(child) if child.local == local));
                let new = ferroui_openxml::xml::Node::Element(new);
                match place {
                    Some(place) => book.children[place] = new,
                    None if at == 0 => book.children.insert(0, new),
                    None => book.children.push(new),
                }
            }
        }
        if let Some(part) = package.part_mut(&uri) {
            part.set_data(root.to_part());
        }
        let target = relative_target(workbook_uri, &uri);
        let id = find_or_add(package, workbook_uri, rel::EXTERNAL_WORKBOOK, &target, &uri);
        let mut item = Element::x("externalReference");
        item.set_attr(Ns::R, "id", id);
        list.push(item);
    }
    (!links.is_empty()).then_some(list)
}
