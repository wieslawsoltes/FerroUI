//! stub
use crate::range::Range;
use crate::sheets::SheetObject;
use crate::workbook::WorkbookObject;
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Library, Machine, Outcome, Value};
pub(crate) fn group_field(_call: &mut Call<'_>, _this: &Range) -> Outcome<Option<Value>> {
    Ok(None)
}
pub(crate) fn ungroup_field(_this: &Range) -> Outcome<bool> {
    Ok(false)
}
pub(crate) fn show_records(_machine: &mut Machine, _this: &Range) -> Outcome<bool> {
    Ok(false)
}
pub(crate) fn layout_of(_place: &crate::sheets::SheetPlace, _sheet: &str, _table: &str) -> Outcome {
    Ok(Value::NOTHING)
}
pub(crate) fn add_to_sheet(_class: &mut ClassBuilder<'_, SheetObject>) {}
pub(crate) fn add_to_workbook(_class: &mut ClassBuilder<'_, WorkbookObject>) {}
pub(crate) fn add(_library: &mut Library) {}
