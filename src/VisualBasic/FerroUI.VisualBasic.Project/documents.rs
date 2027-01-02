//! The modules that belong to a document: that of a workbook and its sheets, and that of a text.

use crate::{ProjectError, VisualBasicProject, CHART_BASE, DOCUMENT_BASE, SHEET_BASE, WORKBOOK_BASE};
use ferroui_openxml::{ct, Ns, Package, SmallStr};

/// The name of the first element of a part with what is before its local name, such as `x:`, and the
/// place behind its tag.
fn root_of(text: &str) -> Option<(&str, usize)> {
    let mut at = 0;
    loop {
        at += text[at..].find('<')?;
        if !text[at..].starts_with("<?") && !text[at..].starts_with("<!") {
            break;
        }
        at += text[at..].find('>')?;
    }
    let end = at + text[at..].find('>')?;
    if text[..end].ends_with('/') {
        return None;
    }
    let name = text[at + 1..end].split([' ', '\t', '\r', '\n']).next()?;
    Some((name.rsplit_once(':').map_or("", |(prefix, _)| &name[..=prefix.len()]), end + 1))
}

/// The name of a sheet for macros. The first element of a sheet has it.
fn code_name_of_sheet(text: &str) -> Option<String> {
    let (prefix, start) = root_of(text)?;
    let first = text[start..].trim_start();
    let tag = first.strip_prefix('<')?.strip_prefix(prefix)?.strip_prefix("sheetPr")?;
    let tag = &tag[..tag.find('>')?];
    let value = tag.split("codeName=\"").nth(1)?;
    value.split('"').next().map(str::to_owned).filter(|name| !name.is_empty())
}

/// A sheet with a name for macros.
fn with_code_name(text: &str, name: &str) -> Option<String> {
    let (prefix, start) = root_of(text)?;
    let room = text[start..].len() - text[start..].trim_start().len();
    let element = format!("<{prefix}sheetPr");
    let has_element =
        text[start + room..].strip_prefix(&element).is_some_and(|rest| rest.starts_with([' ', '/', '>', '\r', '\n', '\t']));
    Some(if has_element {
        let at = start + room + element.len();
        format!("{} codeName=\"{name}\"{}", &text[..at], &text[at..])
    } else {
        format!("{}{element} codeName=\"{name}\"/>{}", &text[..start], &text[start..])
    })
}

impl VisualBasicProject {
    /// Adds the modules of a document that are not there yet, and gives the sheets of a workbook the
    /// names that macros know them by.
    pub fn add_document_modules(&mut self, package: &mut Package) -> Result<(), ProjectError> {
        let damaged = |_| ProjectError::Damaged("the document");
        let main = package.main_document().ok_or(ProjectError::NotAProject)?;
        let kind = package.part(&main).map(|part| part.content_type().to_owned()).unwrap_or_default();
        let word = [ct::WORD_DOCUMENT, ct::WORD_TEMPLATE, ct::WORD_MACRO_DOCUMENT, ct::WORD_MACRO_TEMPLATE];
        let excel = [ct::WORKBOOK, ct::WORKBOOK_TEMPLATE, ct::WORKBOOK_MACRO, ct::WORKBOOK_MACRO_TEMPLATE, ct::WORKBOOK_ADD_IN];
        if word.contains(&kind.as_str()) {
            self.add_document("ThisDocument", DOCUMENT_BASE);
        }
        if !excel.contains(&kind.as_str()) {
            return Ok(());
        }
        let mut workbook = package.part(&main).ok_or(ProjectError::NotAProject)?.element().map_err(damaged)?;
        let sheets: Vec<String> = workbook
            .child_local("sheets")
            .into_iter()
            .flat_map(|sheets| sheets.elements())
            .filter_map(|sheet| package.resolve(&main, sheet.attr_ns(Ns::R, "id")?))
            .collect();
        let own = workbook.child_local("workbookPr").and_then(|own| own.attr("codeName")).filter(|name| !name.is_empty());
        let name = own.map_or_else(|| "ThisWorkbook".to_owned(), str::to_owned);
        if own.is_none() {
            let at = workbook.elements().take_while(|own| ["fileVersion", "fileSharing"].contains(&own.local.as_str())).count();
            if workbook.child_local("workbookPr").is_none() {
                let element = ferroui_openxml::Element::new(workbook.ns, "workbookPr");
                workbook.children.insert(at, ferroui_openxml::xml::Node::Element(element));
            }
            let found = workbook.elements_mut().find(|own| own.local == "workbookPr");
            if let Some(element) = found {
                element.set_attr(Ns::NONE, "codeName", SmallStr::from(name.as_str()));
            }
            if let Some(part) = package.part_mut(&main) {
                part.set_data(workbook.to_part());
            }
        }
        self.add_document(&name, WORKBOOK_BASE);
        for uri in sheets {
            let Some(part) = package.part_mut(&uri) else { continue };
            if ![ct::WORKSHEET, ct::CHARTSHEET].contains(&part.content_type()) {
                continue;
            }
            let base = if part.content_type() == ct::CHARTSHEET { CHART_BASE } else { SHEET_BASE };
            let data = part.data().map_err(damaged)?;
            let text = String::from_utf8_lossy(&data);
            if let Some(name) = code_name_of_sheet(&text) {
                self.add_document(&name, base);
                continue;
            }
            let name = self.free_name("Sheet");
            if let Some(text) = with_code_name(&text, &name) {
                part.set_data(text.into_bytes());
                self.add_document(&name, base);
            }
        }
        Ok(())
    }

    /// The references that a new project of the application of a document has; see
    /// [`Self::add_references`].
    pub fn add_usual_references(&mut self, package: &Package) {
        let uri = package.main_document().unwrap_or_default();
        self.add_references(match uri.trim_start_matches('/').split('/').next() {
            Some("xl") => "Excel",
            Some("word") => "Word",
            Some("ppt") => "PowerPoint",
            _ => "",
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_openxml::rel;

    #[test]
    fn sheets_get_names_for_macros() {
        let plain = "<?xml version=\"1.0\"?>\n<worksheet xmlns=\"a\"><sheetData/></worksheet>";
        let named = with_code_name(plain, "Sheet1").unwrap_or_default();
        assert!(named.contains("<worksheet xmlns=\"a\"><sheetPr codeName=\"Sheet1\"/><sheetData/>"));
        assert_eq!(code_name_of_sheet(&named).as_deref(), Some("Sheet1"));
        assert_eq!(code_name_of_sheet(plain), None);
        let other = "<x:worksheet xmlns:x=\"a\">\n<x:sheetPr><x:tabColor/></x:sheetPr></x:worksheet>";
        let named = with_code_name(other, "S").unwrap_or_default();
        assert!(named.contains("<x:sheetPr codeName=\"S\"><x:tabColor/>"));
        assert_eq!(code_name_of_sheet(&named).as_deref(), Some("S"));
    }

    #[test]
    fn a_workbook_gets_its_modules() -> Result<(), ProjectError> {
        let mut package = Package::new();
        let workbook = "<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
            xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><fileVersion/>\
            <sheets><sheet name=\"A\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>";
        package.add_part("/xl/workbook.xml", ct::WORKBOOK, workbook.as_bytes().to_vec());
        package.rels_mut("/").add(rel::OFFICE_DOCUMENT, "xl/workbook.xml", false);
        let sheet = b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>";
        package.add_part("/xl/worksheets/sheet1.xml", ct::WORKSHEET, sheet.to_vec());
        package.rels_mut("/xl/workbook.xml").add(rel::WORKSHEET, "worksheets/sheet1.xml", false);
        for _ in 0..2 {
            let mut project = VisualBasicProject::new("VBAProject");
            project.add_document_modules(&mut package)?;
            project.add_usual_references(&package);
            let names: Vec<_> = project.modules.iter().map(|module| module.name.as_str()).collect();
            assert_eq!(names, ["ThisWorkbook", "Sheet1"]);
            let names: Vec<_> = project.references.iter().map(|own| own.name.as_str()).collect();
            assert_eq!(names, ["VBA", "Excel", "stdole", "Office"]);
        }
        Ok(())
    }
}
