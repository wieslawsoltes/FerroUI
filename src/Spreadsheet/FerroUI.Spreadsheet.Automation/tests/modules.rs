//! The modules of the workbook and its worksheets.

use super::stage;
use crate::{Book, Excel, MemoryHost};
use ferroui_spreadsheet_core::Workbook;
use ferroui_visualbasic_project::ModuleKind;
use std::rc::Rc;

fn names(macros: &ferroui_visualbasic_host::Macros) -> String {
    let project = macros.project();
    let modules = project.as_ref().map(|project| project.modules.iter().map(|own| own.name.clone()).collect::<Vec<_>>());
    modules.unwrap_or_default().join(" ")
}

#[test]
fn worksheets_have_modules() {
    let stage = stage(
        "Sub Main()\nSheets.Add\nCharts.Add\nEnd Sub\nSub Remove()\nApplication.DisplayAlerts = False\nSheet1.Delete\nEnd Sub",
    );
    let book: Rc<dyn Book> = stage.book.clone();
    let macros = stage.book.macros().clone();
    assert!(!stage.excel.follow_sheets(&book, false));
    stage.run("Main");
    assert!(stage.excel.follow_sheets(&book, false));
    assert_eq!(names(&macros), "ThisWorkbook Sheet1 Chart1 Sheet2 Module1");
    let revision = macros.revision();
    assert!(!stage.excel.follow_sheets(&book, false));
    assert_eq!(macros.revision(), revision);

    // The code of a worksheet goes with it, and comes back with it.
    macros.change_project(|project| project.module_mut("Sheet1").unwrap().code = "Public Sub Own()\nEnd Sub\n".into());
    stage.run("Remove");
    assert!(stage.excel.follow_sheets(&book, false));
    assert_eq!(names(&macros), "ThisWorkbook Chart1 Sheet2 Module1");
    book.with(&mut |document| {
        assert!(document.undo());
    });
    assert!(stage.excel.follow_sheets(&book, false));
    assert_eq!(names(&macros), "ThisWorkbook Chart1 Sheet2 Sheet1 Module1");
    assert!(macros.project().as_ref().unwrap().module("Sheet1").unwrap().code.contains("Own"));
}

#[test]
fn a_workbook_gets_a_project() {
    let host = Rc::new(MemoryHost::default());
    let excel = Excel::new(host.clone());
    let own = host.add_book(&excel, "Book1", Workbook::default());
    let book: Rc<dyn Book> = own.clone();
    assert!(!excel.follow_sheets(&book, false));
    assert!(own.macros().project().is_none());
    assert!(excel.follow_sheets(&book, true));
    assert_eq!(names(own.macros()), "ThisWorkbook Sheet1");
    let document = own.document();
    let workbook = document.workbook();
    assert_eq!(workbook.code_name.as_deref(), Some("ThisWorkbook"));
    assert_eq!(workbook.active().unwrap().code_name.as_deref(), Some("Sheet1"));
    assert!(own.macros().project().as_ref().unwrap().modules.iter().all(|module| module.kind == ModuleKind::Document));
}

#[test]
fn events_can_be_cancelled() {
    let stage = super::stage_with(
        "",
        "Private Sub Workbook_BeforeSave(ByVal SaveAsUI As Boolean, Cancel As Boolean)\nCancel = SaveAsUI\nEnd Sub",
        "Private Sub Worksheet_BeforeDoubleClick(ByVal Target As Range, Cancel As Boolean)\n\
         If Target.Address = \"$A$1\" Then Cancel = True: Target = 5\nEnd Sub",
    );
    let (book, macros): (Rc<dyn Book>, _) = (stage.book.clone(), stage.book.macros());
    // The modules listen as soon as there is a program.
    macros.with_machine(|_| ());
    assert!(stage.excel.has_listeners(book.id()));
    let given = || stage.book.drive().ok().and_then(|value| value.to_bool().ok());
    for is_elsewhere in [true, false] {
        assert_eq!(stage.excel.ask(&book, None, "BeforeSave", &[is_elsewhere.into()]), None);
        assert_eq!(given(), Some(is_elsewhere));
    }
    assert_eq!(stage.excel.ask(&book, None, "BeforeClose", &[]), Some(false));
    let sheet = ferroui_spreadsheet_core::SheetId(1);
    for (cell, is_cancelled) in [("A1", true), ("A2", false)] {
        let range = stage.excel.range_object(&book, sheet, vec![cell.parse().unwrap()]);
        assert_eq!(stage.excel.ask(&book, Some(sheet), "BeforeDoubleClick", &[range.into()]), None);
        assert_eq!(given(), Some(is_cancelled));
    }
    assert_eq!(stage.texts("A1 A2"), ["5", ""]);
}

#[test]
fn keys_have_one_name() {
    for (key, normal) in
        [("^+c", "+^c"), ("%{F5}", "%{F5}"), ("^{Del}", "^{DELETE}"), ("~", "{ENTER}"), ("+{+}", "++"), ("Q", "q")]
    {
        assert_eq!(crate::excel::normal_key(key), normal);
    }
}
