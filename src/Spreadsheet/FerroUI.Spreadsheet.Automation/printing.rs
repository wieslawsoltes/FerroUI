//! `PrintOut`, `PrintPreview` and `ExportAsFixedFormat` of workbooks, sheets, cells and windows.

use crate::excel::failed;
use crate::{Book, Excel};
use ferroui_spreadsheet_core::{RangeRef, SheetId};
use ferroui_visualbasic_runtime::{Call, CallKind, ClassBuilder, Fault, HostObject, Outcome, Value};
use std::rc::Rc;

/// What a macro prints, or writes as a PDF file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Printed {
    pub sheets: Vec<SheetId>,
    /// Only these cells of the one worksheet, where there are some.
    pub cells: Vec<RangeRef>,
    /// The first and the last page, from 1 on.
    pub first_page: Option<u32>,
    pub last_page: Option<u32>,
    pub copies: u32,
    /// Print areas of the worksheets do not count.
    pub ignores_areas: bool,
}

/// Where the thing to print is, and which sheets and cells it has.
pub(crate) type Source = (Excel, Rc<dyn Book>, Vec<SheetId>, Vec<RangeRef>);

const PRINT_OUT: &str = "PrintOut([From], [To], [Copies], [Preview], [ActivePrinter], [PrintToFile], [Collate], \
                         [PrToFileName], [IgnorePrintAreas]) As Variant";
const EXPORT: &str = "ExportAsFixedFormat(Type As XlFixedFormatType, [Filename], [Quality], [IncludeDocProperties], \
                      [IgnorePrintAreas], [From], [To], [OpenAfterPublish], [FixedFormatExtClassPtr])";

fn page(call: &mut Call<'_>, at: usize) -> Outcome<Option<u32>> {
    if !call.has(at) {
        return Ok(None);
    }
    Ok(Some(u32::try_from(call.long(at)?).ok().filter(|page| *page > 0).ok_or_else(Fault::argument)?))
}

fn print(call: &mut Call<'_>, (excel, book, sheets, cells): Source, is_preview: bool, has_options: bool) -> Outcome {
    let mut what = Printed { sheets, cells, copies: 1, ..Printed::default() };
    let mut is_preview = is_preview;
    if has_options {
        (what.first_page, what.last_page) = (page(call, 0)?, page(call, 1)?);
        what.copies = u32::try_from(call.long_or(2, 1)?).unwrap_or(1).max(1);
        is_preview = call.flag_or(3, false)?;
        what.ignores_areas = call.flag_or(8, false)?;
    }
    let own = excel.clone();
    excel.ask_for_book(call.machine, &book.clone(), "BeforePrint", &[], move |machine| {
        own.settled(machine, &book, |_| ())?;
        book.print(&what, is_preview).map_err(failed)?;
        Ok(Value::TRUE)
    })
}

fn export(call: &mut Call<'_>, (excel, book, sheets, cells): Source) -> Outcome {
    if call.long(0)? != 0 {
        return Err(failed("Only PDF files can be written."));
    }
    let (first_page, last_page) = (page(call, 5)?, page(call, 6)?);
    let what = Printed { sheets, cells, first_page, last_page, copies: 1, ignores_areas: call.flag_or(4, false)? };
    let path = match call.optional_text(1)? {
        Some(path) if path.to_str().contains('.') => path.to_str(),
        Some(path) => format!("{}.pdf", path.to_str()),
        None => {
            let name = crate::workbook::full_name(&*book);
            format!("{}.pdf", name.rsplit_once('.').map_or(&*name, |(stem, _)| stem))
        }
    };
    excel.settled(call.machine, &book, |_| ())?;
    book.export(&path, &what).map_err(failed)?;
    Ok(Value::Empty)
}

fn source_of<T: HostObject>(call: &Call<'_>, of: fn(&T) -> Outcome<Source>) -> Outcome<Source> {
    let object = call.this.clone().ok_or_else(|| Fault::error(91))?;
    of(object.downcast::<T>().ok_or_else(|| Fault::error(438))?)
}

pub(crate) fn add_to<T: HostObject>(class: &mut ClassBuilder<'_, T>, of: fn(&T) -> Outcome<Source>) {
    class
        .member(CallKind::Method, PRINT_OUT, move |call| {
            let source = source_of(call, of)?;
            print(call, source, false, true)
        })
        .member(CallKind::Method, "PrintPreview([EnableChanges]) As Variant", move |call| {
            let source = source_of(call, of)?;
            print(call, source, true, false)
        });
}

pub(crate) fn add_export<T: HostObject>(class: &mut ClassBuilder<'_, T>, of: fn(&T) -> Outcome<Source>) {
    class.member(CallKind::Method, EXPORT, move |call| {
        let source = source_of(call, of)?;
        export(call, source)
    });
}
