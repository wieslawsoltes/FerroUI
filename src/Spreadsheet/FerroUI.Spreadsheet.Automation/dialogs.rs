//! `Application.Dialogs`: the dialogs of the application, which macros open by their number.

use crate::application::{self, Application};
use crate::Excel;
use ferroui_visualbasic_runtime::{ClassBuilder, Fault, HostObject, Library, Object, Request, Value};
use std::rc::Rc;

/// A dialog that a macro opens and waits for. The answer is `Value::TRUE`, or `Value::FALSE` where it is cancelled.
pub struct DialogRequest {
    /// A number of `XlBuiltInDialog`.
    pub number: i32,
    /// The values that the dialog starts with.
    pub arguments: Vec<Value>,
}

struct Dialogs(Excel);

impl HostObject for Dialogs {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Dialogs")
    }
}

struct Dialog {
    excel: Excel,
    number: i32,
}

impl HostObject for Dialog {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Dialog")
    }
}

pub(crate) fn add_to_application(class: &mut ClassBuilder<'_, Application>) {
    class.get("Dialogs([Index As XlBuiltInDialog]) As Object", |call, this| {
        if call.has(0) {
            return Ok(Object::new(Dialog { excel: this.0.clone(), number: call.long(0)? }).into());
        }
        Ok(Object::new(Dialogs(this.0.clone())).into())
    });
}

pub(crate) fn add(library: &mut Library) {
    library.class::<Dialogs>("Dialogs", |class| {
        crate::common(class, |this| &this.0, |this| application::object(&this.0));
        class
            .get("Count As Long", |_, _| {
                let list = ferroui_visualbasic_host::enumerations::EXCEL;
                let own = list.lines().find(|line| line.starts_with("XlBuiltInDialog "));
                Ok(Value::Long(own.map_or(0, |line| line.split(' ').count() as i32 - 1)))
            })
            .get("Item(Index As XlBuiltInDialog) As Dialog", |call, this| {
                Ok(Object::new(Dialog { excel: this.0.clone(), number: call.long(0)? }).into())
            })
            .is_default();
    });
    library.class::<Dialog>("Dialog", |class| {
        crate::common(class, |this| &this.excel, |this| application::object(&this.excel));
        class.function("Show(ParamArray Arguments()) As Boolean", |call, this| {
            let arguments = call.list(0);
            this.excel.settle();
            Err(Fault::ask(Request::Host(Rc::new(DialogRequest { number: this.number, arguments }))))
        });
    });
}
