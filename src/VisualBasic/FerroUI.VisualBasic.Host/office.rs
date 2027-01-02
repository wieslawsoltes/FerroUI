//! The library `Office`: what the applications of Office share.

use crate::{enumerations, FileFilter, FileRequest, FileRequestKind};
use ferroui_visualbasic_runtime::{Call, Fault, HostObject, Items, Library, Object, Outcome, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// `Application.FileDialog`
pub struct FileDialog(Rc<Dialog>);

struct Dialog {
    kind: i32,
    title: RefCell<String>,
    button: RefCell<String>,
    name: RefCell<String>,
    is_several: Cell<bool>,
    filters: RefCell<Vec<FileFilter>>,
    filter: Cell<i32>,
    chosen: RefCell<Vec<String>>,
}

impl FileDialog {
    /// A dialog of a kind of `MsoFileDialogType`.
    pub fn object(kind: i32) -> Outcome<Object> {
        let title = match kind {
            1 => "File Open",
            2 => "Save As",
            3 => "Browse",
            4 => "Browse",
            _ => return Err(Fault::argument()),
        };
        let filters = if kind == 4 { "" } else { "All Files,*.*" };
        Ok(Object::new(Self(Rc::new(Dialog {
            kind,
            title: RefCell::new(title.to_owned()),
            button: RefCell::default(),
            name: RefCell::default(),
            is_several: Cell::new(kind == 1 || kind == 3),
            filters: RefCell::new(FileFilter::parse(filters)),
            filter: Cell::new(1),
            chosen: RefCell::default(),
        }))))
    }

    /// Shows the dialog. The value is -1 when the user chose something, and 0 otherwise.
    fn show(&self) -> Fault {
        let dialog = self.0.clone();
        let kind = match (self.0.kind, self.0.is_several.get()) {
            (2, _) => FileRequestKind::Save,
            (4, _) => FileRequestKind::Folder,
            (_, true) => FileRequestKind::OpenSeveral,
            (_, false) => FileRequestKind::Open,
        };
        let mut request = FileRequest::new(kind, self.0.title.borrow().as_str(), move |chosen| {
            let answer = if chosen.is_some() { -1 } else { 0 };
            *dialog.chosen.borrow_mut() = chosen.unwrap_or_default();
            Ok(Value::Long(answer))
        });
        request.filters.clone_from(&self.0.filters.borrow());
        request.filter = usize::try_from(self.0.filter.get() - 1).unwrap_or(0);
        request.name.clone_from(&self.0.name.borrow());
        request.ask()
    }
}

impl HostObject for FileDialog {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "FileDialog")
    }
}

struct Chosen(Rc<Dialog>);

impl HostObject for Chosen {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "FileDialogSelectedItems")
    }
}

struct Filters(Rc<Dialog>);

impl HostObject for Filters {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "FileDialogFilters")
    }
}

struct Filter(FileFilter);

impl HostObject for Filter {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "FileDialogFilter")
    }
}

fn place(call: &mut Call<'_>, length: usize) -> Outcome<usize> {
    let index = call.long(0)?;
    usize::try_from(index - 1).ok().filter(|at| *at < length).ok_or_else(|| Fault::error(9))
}

fn add_dialogs(library: &mut Library) {
    library.class::<FileDialog>("FileDialog", |class| {
        class
            .function("Show As Long", |_, this| Err(this.show()))
            .get("Title As String", |_, this| Ok(Value::text(this.0.title.borrow().as_str())))
            .set("Title(Value As String)", |call, this| {
                let text = call.string(0)?;
                *this.0.title.borrow_mut() = text;
                Ok(())
            })
            .get("ButtonName As String", |_, this| Ok(Value::text(this.0.button.borrow().as_str())))
            .set("ButtonName(Value As String)", |call, this| {
                let text = call.string(0)?;
                *this.0.button.borrow_mut() = text;
                Ok(())
            })
            .get("InitialFileName As String", |_, this| Ok(Value::text(this.0.name.borrow().as_str())))
            .set("InitialFileName(Value As String)", |call, this| {
                let text = call.string(0)?;
                *this.0.name.borrow_mut() = text;
                Ok(())
            })
            .get("AllowMultiSelect As Boolean", |_, this| Ok(Value::Boolean(this.0.is_several.get())))
            .set("AllowMultiSelect(Value As Boolean)", |call, this| {
                this.0.is_several.set(call.flag(0)?);
                Ok(())
            })
            .get("FilterIndex As Long", |_, this| Ok(Value::Long(this.0.filter.get())))
            .set("FilterIndex(Value As Long)", |call, this| {
                this.0.filter.set(call.long(0)?);
                Ok(())
            })
            .get("DialogType As MsoFileDialogType", |_, this| Ok(Value::Long(this.0.kind)))
            .get("InitialView As MsoFileDialogView", |_, _| Ok(Value::Long(2)))
            .set("InitialView(Value As MsoFileDialogView)", |call, _| call.long(0).map(drop))
            .get("Filters As FileDialogFilters", |_, this| Ok(Object::new(Filters(this.0.clone())).into()))
            .get("SelectedItems As FileDialogSelectedItems", |_, this| Ok(Object::new(Chosen(this.0.clone())).into()))
            // The file is opened by what the macro does with the chosen items.
            .method("Execute", |_, _| Ok(()));
    });
    library.class::<Chosen>("FileDialogSelectedItems", |class| {
        class
            .function("Item(Index As Long) As String", |call, this| {
                let at = place(call, this.0.chosen.borrow().len())?;
                Ok(Value::text(this.0.chosen.borrow()[at].as_str()))
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.0.chosen.borrow().len() as i32)))
            .items(|_, this| {
                let mut chosen = this.0.chosen.borrow().clone().into_iter();
                let items: Items = Box::new(move |_| Ok(chosen.next().map(Value::text)));
                Ok(items)
            });
    });
    library.class::<Filters>("FileDialogFilters", |class| {
        class
            .function("Item(Index As Long) As FileDialogFilter", |call, this| {
                let at = place(call, this.0.filters.borrow().len())?;
                Ok(Object::new(Filter(this.0.filters.borrow()[at].clone())).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.0.filters.borrow().len() as i32)))
            .method("Clear", |_, this| {
                this.0.filters.borrow_mut().clear();
                Ok(())
            })
            .function("Add(Description As String, Extensions As String, [Position]) As FileDialogFilter", |call, this| {
                let patterns = call.string(1)?.split([';', ',']).map(str::trim).collect::<Vec<_>>().join(";");
                let filter = FileFilter { name: call.string(0)?, patterns };
                let count = this.0.filters.borrow().len();
                let position = call.long_or(2, count as i32 + 1)?;
                let at = usize::try_from(position - 1).ok().filter(|at| *at <= count).ok_or_else(Fault::argument)?;
                this.0.filters.borrow_mut().insert(at, filter.clone());
                Ok(Object::new(Filter(filter)).into())
            })
            .items(|_, this| {
                let mut filters = this.0.filters.borrow().clone().into_iter();
                let items: Items = Box::new(move |_| Ok(filters.next().map(|filter| Object::new(Filter(filter)).into())));
                Ok(items)
            });
    });
    library.class::<Filter>("FileDialogFilter", |class| {
        class
            .get("Description As String", |_, this| Ok(Value::text(this.0.name.as_str())))
            .is_default()
            .get("Extensions As String", |_, this| Ok(Value::text(this.0.patterns.as_str())));
    });
}

/// The library `Office`, which every application of Office has beside its own.
pub fn office_library() -> Rc<Library> {
    let mut library = Library::new("Office", "Microsoft Office 16.0 Object Library");
    add_dialogs(&mut library);
    crate::bars::add(&mut library);
    crate::properties::add(&mut library);
    enumerations::add(&mut library, enumerations::OFFICE);
    #[cfg(feature = "drawing")]
    crate::drawing::add(&mut library);
    Rc::new(library)
}
