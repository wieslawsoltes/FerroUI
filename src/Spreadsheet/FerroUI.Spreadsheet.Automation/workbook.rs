//! Workbooks: `Workbooks` and `Workbook`.

use crate::excel::failed;
use crate::sheets::{Sheets, SheetsKind};
use crate::{application, listed, place_of, Book, Excel, OpenRequest, SaveRequest};
use ferroui_spreadsheet_core::workbook::WorkbookProtection;
use ferroui_spreadsheet_core::worksheet::Hyperlink as Link;
use ferroui_spreadsheet_core::{DateSystem, SheetId, Workbook};
use ferroui_visualbasic_host::{DocumentProperties, Question};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Connections, Fault, HostObject, Library, Machine, Object, Outcome, Value};
use std::any::Any;
use std::rc::Rc;
use std::sync::Arc;

/// `Workbooks`
pub(crate) struct Workbooks(pub Excel);

impl HostObject for Workbooks {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Workbooks")
    }
}

/// `Workbook`
pub(crate) struct WorkbookObject {
    pub excel: Excel,
    pub book: Rc<dyn Book>,
    connections: Rc<Connections>,
}

impl WorkbookObject {
    pub(crate) fn new(excel: &Excel, book: &Rc<dyn Book>) -> Self {
        let connections = excel.state_of(book.id()).connections.clone();
        Self { excel: excel.clone(), book: book.clone(), connections }
    }

    fn read<T>(&self, read: impl FnOnce(&Workbook) -> T) -> Outcome<T> {
        self.excel.read(&self.book, read)
    }

    fn write(&self, change: impl FnOnce(&mut Workbook)) -> Outcome<()> {
        self.excel.write(&self.book, |workbook| {
            change(workbook);
            Ok(())
        })
    }

    fn sheets(&self, kind: SheetsKind) -> Outcome {
        Ok(Object::new(Sheets::new(&self.excel, &self.book, kind)).into())
    }

    fn all_sheets(&self) -> Outcome<Vec<SheetId>> {
        self.read(|workbook| workbook.sheets().map(|sheet| sheet.id).collect())
    }
}

impl HostObject for WorkbookObject {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Workbook")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        (other as &dyn Any).downcast_ref::<Self>().is_some_and(|other| other.book.id() == self.book.id())
    }

    fn connections(&self) -> Option<&Connections> {
        Some(&self.connections)
    }
}

/// The path of a file with that of its folder.
pub(crate) fn full_name(book: &dyn Book) -> String {
    let (folder, name) = (book.folder(), book.name());
    match folder.chars().next_back() {
        None => name,
        Some('/' | '\\') => format!("{folder}{name}"),
        Some(_) => format!("{folder}{}{name}", if folder.contains('\\') { '\\' } else { '/' }),
    }
}

/// Goes to the target of a link.
pub(crate) fn follow_link(machine: &mut Machine, excel: &Excel, book: &Rc<dyn Book>, link: &Link) -> Outcome<()> {
    if let Some(address) = link.target.as_deref().filter(|address| !address.is_empty()) {
        return book.follow(address).map_err(failed);
    }
    let Some(location) = link.location.as_deref() else { return Ok(()) };
    let sheet = excel.read(book, |workbook| workbook.active_sheet)?;
    let found = crate::reference::cells_named(excel, book, sheet, location.trim_start_matches('#'))?;
    let (sheet, areas) = found.ok_or_else(crate::comments::no_place)?;
    crate::range::Range::new(excel, book, sheet, areas).go_to(machine, false)
}

/// Shows another workbook, with the events for it.
pub(crate) fn activate(machine: &mut Machine, excel: &Excel, book: &Rc<dyn Book>) {
    let old = excel.0.host.active_book();
    if old.as_ref().is_some_and(|old| old.id() == book.id()) {
        return;
    }
    if let Some(old) = old {
        let window: Value = crate::windows::window_object(excel, &old).into();
        excel.raise_for_book(machine, &old, "WindowDeactivate", &[window]);
        excel.raise_for_book(machine, &old, "Deactivate", &[]);
    }
    excel.0.host.activate(&**book);
    excel.raise_for_book(machine, book, "Activate", &[]);
    let window: Value = crate::windows::window_object(excel, book).into();
    excel.raise_for_book(machine, book, "WindowActivate", &[window]);
}

/// Saves a workbook with the events for it.
fn save(machine: &mut Machine, excel: &Excel, book: &Rc<dyn Book>, request: SaveRequest) -> Outcome {
    let (own, home) = (excel.clone(), book.clone());
    let has_dialog = Value::Boolean(request.path.is_some());
    excel.ask_for_book(machine, book, "BeforeSave", &[has_dialog], move |machine| {
        own.settled(machine, &home, |_| ())?;
        let saved = home.save(&request);
        own.raise_for_book(machine, &home, "AfterSave", &[Value::Boolean(saved.is_ok())]);
        saved.map_err(failed)?;
        Ok(Value::Empty)
    })
}

/// Closes a workbook: after `BeforeClose`, and after a question where it has changes.
pub(crate) fn close(call: &mut Call<'_>, excel: &Excel, book: &Rc<dyn Book>) -> Outcome {
    let saves = if call.has(0) { Some(call.flag(0)?) } else { None };
    let path = call.optional_text(1)?.map(|text| text.to_str()).filter(|path| !path.is_empty());
    let (own, home) = (excel.clone(), book.clone());
    let done = move |machine: &mut Machine, is_saved: bool| -> Outcome {
        if is_saved {
            own.settled(machine, &home, |_| ())?;
            home.save(&SaveRequest { path: path.clone(), ..SaveRequest::default() }).map_err(failed)?;
        }
        own.raise_for_book(machine, &home, "Deactivate", &[]);
        home.close().map_err(failed)?;
        own.forget(home.id());
        Ok(Value::TRUE)
    };
    let (own, home) = (excel.clone(), book.clone());
    excel.ask_for_book(call.machine, book, "BeforeClose", &[], move |machine| {
        if let Some(saves) = saves {
            return done(machine, saves);
        }
        if !own.0.shows_alerts.get() || !own.with(&home, |document| document.is_modified())? {
            return done(machine, false);
        }
        let done = Rc::new(done);
        let text = format!("Do you want to save the changes you made to '{}'?", home.name());
        let question = Question::new(text, "Spreadsheet", 0x33, move |button| {
            if button == 2 {
                return Ok(Value::FALSE);
            }
            let done = done.clone();
            Err(Fault::after(Vec::new(), move |machine, _| done(machine, button == 6)))
        });
        Err(question.ask())
    })
}

const CLOSE: &str = "Close([SaveChanges], [FileName], [RouteWorkbook])";
const OPEN: &str = "Open(FileName As String, [UpdateLinks], [ReadOnly], [Format], [Password], [WriteResPassword], \
                    [IgnoreReadOnlyRecommended], [Origin], [Delimiter], [Editable], [Notify], [Converter], [AddToMru], \
                    [Local], [CorruptLoad]) As Workbook";
const OPEN_TEXT: &str = "OpenText(FileName As String, [Origin], [StartRow], [DataType], [TextQualifier], \
                         [ConsecutiveDelimiter], [Tab], [Semicolon], [Comma], [Space], [Other], [OtherChar], [FieldInfo], \
                         [TextVisualLayout], [DecimalSeparator], [ThousandsSeparator], [TrailingMinusNumbers], [Local])";

impl Workbooks {
    fn item(&self, call: &mut Call<'_>, at: usize) -> Outcome {
        let books = self.0 .0.host.books();
        // A name also counts without its extension.
        let named = |at: usize| books[at].name();
        let at = match place_of(call, at, books.len(), named) {
            Ok(at) => at,
            Err(fault) => {
                let Value::String(name) = call.plain(at)? else { return Err(fault) };
                let stem = |book: &Rc<dyn Book>| book.name().rsplit_once('.').map(|(stem, _)| stem.to_lowercase());
                let wanted = name.to_str().to_lowercase();
                books.iter().position(|book| stem(book).as_ref() == Some(&wanted)).ok_or(fault)?
            }
        };
        Ok(self.0.book_object(&books[at]).into())
    }

    /// A file is open now: its macros learn of it.
    fn opened(&self, machine: &mut Machine, old: Option<Rc<dyn Book>>, book: &Rc<dyn Book>) -> Object {
        if let Some(old) = old.filter(|old| old.id() != book.id()) {
            self.0.raise_for_book(machine, &old, "Deactivate", &[]);
        }
        self.0.raise_for_book(machine, book, "Open", &[]);
        self.0.raise_for_book(machine, book, "Activate", &[]);
        self.0.book_object(book)
    }
}

fn add_workbooks(library: &mut Library) {
    library.class::<Workbooks>("Workbooks", |class| {
        crate::common(class, |this| &this.0, |this| application::object(&this.0));
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.0 .0.host.books().len() as i32)))
            .get("Item(Index) As Workbook", |call, this| this.item(call, 0))
            .is_default()
            .function("Add([Template]) As Workbook", |call, this| {
                let host = &this.0 .0.host;
                let template = match call.plain(0)? {
                    Value::String(path) => Some(path.to_str()),
                    _ => None,
                };
                let old = host.active_book();
                let book = match template {
                    Some(path) => host.open_book(&OpenRequest { path, is_template: true, ..OpenRequest::default() }),
                    None => host.create_book(),
                };
                let book = book.map_err(failed)?;
                if let Some(old) = old {
                    this.0.raise_for_book(call.machine, &old, "Deactivate", &[]);
                }
                let object = this.0.book_object(&book);
                this.0.raise_new_book(call.machine, &object);
                this.0.raise_for_book(call.machine, &book, "Activate", &[]);
                Ok(object.into())
            })
            .function(OPEN, |call, this| {
                let text = |call: &mut Call<'_>, at: usize| -> Outcome<Option<String>> {
                    Ok(call.optional_text(at)?.map(|text| text.to_str()).filter(|text| !text.is_empty()))
                };
                let delimiter = match call.long_or(3, 5)? {
                    1 => Some('\t'),
                    2 => Some(','),
                    3 => Some(' '),
                    4 => Some(';'),
                    6 => text(call, 8)?.and_then(|text| text.chars().next()),
                    _ => None,
                };
                let request = OpenRequest {
                    path: call.string(0)?,
                    is_read_only: call.flag_or(2, false)?,
                    password: text(call, 4)?,
                    delimiter,
                    is_template: false,
                };
                let host = &this.0 .0.host;
                // A workbook that is open already is only shown.
                let is_it = |book: &Rc<dyn Book>| full_name(&**book).eq_ignore_ascii_case(&request.path);
                if let Some(book) = host.books().into_iter().find(is_it) {
                    activate(call.machine, &this.0, &book);
                    return Ok(this.0.book_object(&book).into());
                }
                let old = host.active_book();
                let book = host.open_book(&request).map_err(failed)?;
                Ok(this.opened(call.machine, old, &book).into())
            })
            .method(OPEN_TEXT, |call, this| {
                let other = call.optional_text(11)?.and_then(|text| text.to_str().chars().next());
                let signs = [(6, Some('\t')), (7, Some(';')), (8, Some(',')), (9, Some(' ')), (10, other)];
                let mut delimiter = None;
                for (at, sign) in signs {
                    if delimiter.is_none() && call.flag_or(at, false)? {
                        delimiter = sign;
                    }
                }
                let path = call.string(0)?;
                let request = OpenRequest { path, delimiter: delimiter.or(Some('\t')), ..OpenRequest::default() };
                let old = this.0 .0.host.active_book();
                let book = this.0 .0.host.open_book(&request).map_err(failed)?;
                this.opened(call.machine, old, &book);
                Ok(())
            })
            .method("Close", |call, this| {
                for book in this.0 .0.host.books() {
                    this.0.settled(call.machine, &book, |_| ())?;
                    book.close().map_err(failed)?;
                    this.0.forget(book.id());
                }
                Ok(())
            })
            .items(|_, this| {
                let books = this.0 .0.host.books();
                Ok(listed(books.iter().map(|book| this.0.book_object(book).into()).collect()))
            });
    });
}

fn add_file(class: &mut ClassBuilder<'_, WorkbookObject>) {
    class
        .get("Name As String", |_, this| Ok(Value::text(this.book.name())))
        .get("FullName As String", |_, this| Ok(Value::text(full_name(&*this.book))))
        .get("FullNameURLEncoded As String", |_, this| Ok(Value::text(full_name(&*this.book))))
        .get("Path As String", |_, this| {
            let folder = this.book.folder();
            let plain = folder.trim_end_matches(['/', '\\']);
            Ok(Value::text(if plain.is_empty() { &folder } else { plain }))
        })
        .get("CodeName As String", |_, this| Ok(Value::text(this.book.code_name())))
        .get("ReadOnly As Boolean", |_, this| Ok(Value::Boolean(this.book.is_read_only())))
        .get("HasVBProject As Boolean", |_, this| Ok(Value::Boolean(this.book.macros().is_some_and(|macros| macros.has_code()))))
        .get("FileFormat As XlFileFormat", |_, this| Ok(Value::Long(this.book.file_format())))
        .get("IsAddin As Boolean", |_, this| Ok(Value::Boolean(matches!(this.book.file_format(), 18 | 55))))
        .get("HasPassword As Boolean", |_, _| Ok(Value::FALSE))
        .get("Saved As Boolean", |_, this| Ok(Value::Boolean(!this.excel.with(&this.book, |document| document.is_modified())?)))
        .set("Saved(Value As Boolean)", |call, this| {
            let is_saved = call.flag(0)?;
            this.excel.settled(call.machine, &this.book, |_| ())?;
            this.excel.with(&this.book, |document| if is_saved { document.mark_saved() } else { document.mark_changed() })
        })
        .function("Save As Variant", |call, this| save(call.machine, &this.excel, &this.book, SaveRequest::default()))
        .function(SAVE_AS, |call, this| {
            let text = |call: &mut Call<'_>, at: usize| -> Outcome<Option<String>> {
                Ok(call.optional_text(at)?.map(|text| text.to_str()).filter(|text| !text.is_empty()))
            };
            let format = if call.has(1) { Some(call.long(1)?) } else { None };
            let path = text(call, 0)?.unwrap_or_else(|| full_name(&*this.book));
            let request = SaveRequest { path: Some(path), format, password: text(call, 2)?, is_copy: false };
            save(call.machine, &this.excel, &this.book, request)
        })
        .method("SaveCopyAs([FileName])", |call, this| {
            let request = SaveRequest { path: Some(call.string(0)?), is_copy: true, ..SaveRequest::default() };
            this.excel.settled(call.machine, &this.book, |_| ())?;
            this.book.save(&request).map_err(failed)
        })
        .function(CLOSE, |call, this| close(call, &this.excel, &this.book))
        .method(EXPORT, |call, this| {
            if call.long(0)? != 0 {
                return Err(failed("Only PDF files can be written."));
            }
            let path = match call.optional_text(1)? {
                Some(path) => path.to_str(),
                None => format!("{}.pdf", full_name(&*this.book)),
            };
            this.excel.settled(call.machine, &this.book, |_| ())?;
            this.book.export(&path, &this.all_sheets()?).map_err(failed)
        })
        .function(PRINT_OUT, |call, this| {
            let (excel, book, is_preview) = (this.excel.clone(), this.book.clone(), call.flag_or(3, false)?);
            let sheets = this.all_sheets()?;
            this.excel.ask_for_book(call.machine, &this.book, "BeforePrint", &[], move |machine| {
                excel.settled(machine, &book, |_| ())?;
                book.print(&sheets, is_preview).map_err(failed)?;
                Ok(Value::TRUE)
            })
        })
        .method("PrintPreview([EnableChanges])", |_, this| this.book.print(&this.all_sheets()?, true).map_err(failed))
        .get("BuiltinDocumentProperties As Object", |_, this| properties(this, false))
        .get("CustomDocumentProperties As Object", |_, this| properties(this, true));
    for (name, property) in [("Title", "Title"), ("Author", "Author"), ("Subject", "Subject"), ("Keywords", "Keywords")] {
        class.member(ferroui_visualbasic_runtime::CallKind::Get, format!("{name} As String"), move |call| {
            let store = this_of(call)?.book.properties(false).ok_or_else(|| Fault::error(445))?;
            Ok(store.get(property))
        });
        class.member(ferroui_visualbasic_runtime::CallKind::Let, format!("{name}(Value As String)"), move |call| {
            let store = this_of(call)?.book.properties(false).ok_or_else(|| Fault::error(445))?;
            store.set(property, call.argument(0))?;
            Ok(Value::Empty)
        });
    }
}

fn this_of(call: &Call<'_>) -> Outcome<WorkbookObject> {
    let object = call.this.clone().ok_or_else(|| Fault::error(91))?;
    let this = object.downcast::<WorkbookObject>().ok_or_else(|| Fault::error(438))?;
    Ok(WorkbookObject::new(&this.excel, &this.book))
}

fn properties(this: &WorkbookObject, is_custom: bool) -> Outcome {
    let store = this.book.properties(is_custom).ok_or_else(|| Fault::error(445))?;
    Ok(Object::new(DocumentProperties::new(store)).into())
}

const SAVE_AS: &str = "SaveAs([FileName], [FileFormat], [Password], [WriteResPassword], [ReadOnlyRecommended], \
                       [CreateBackup], [AccessMode], [ConflictResolution], [AddToMru], [TextCodepage], \
                       [TextVisualLayout], [Local]) As Variant";
const EXPORT: &str = "ExportAsFixedFormat(Type As XlFixedFormatType, [FileName], [Quality], [IncludeDocProperties], \
                      [IgnorePrintAreas], [From], [To], [OpenAfterPublish], [FixedFormatExtClassPtr])";
const PRINT_OUT: &str = "PrintOut([From], [To], [Copies], [Preview], [ActivePrinter], [PrintToFile], [Collate], \
                         [PrToFileName], [IgnorePrintAreas]) As Variant";

fn add_content(class: &mut ClassBuilder<'_, WorkbookObject>) {
    class
        .get("Sheets As Sheets", |_, this| this.sheets(SheetsKind::All))
        .get("Worksheets As Worksheets", |_, this| this.sheets(SheetsKind::Worksheets))
        .get("Charts As Charts", |_, this| this.sheets(SheetsKind::Charts))
        .get("ActiveSheet As Object", |_, this| {
            Ok(this.excel.sheet_object(&this.book, this.read(|workbook| workbook.active_sheet)?).into())
        })
        .get("ActiveChart As Chart", |_, this| crate::charts::active_chart(&this.excel, &this.book))
        .get("Names As Names", |_, this| {
            let names = crate::names::Names { excel: this.excel.clone(), book: this.book.clone(), sheet: None };
            Ok(Object::new(names).into())
        })
        .get("Styles As Styles", |_, this| {
            Ok(Object::new(crate::styles::Styles { excel: this.excel.clone(), book: this.book.clone() }).into())
        })
        .get("Windows As Windows", |_, this| {
            Ok(Object::new(crate::windows::Windows { excel: this.excel.clone(), book: Some(this.book.clone()) }).into())
        })
        .get("Date1904 As Boolean", |_, this| Ok(Value::Boolean(this.read(|workbook| workbook.dates == DateSystem::Date1904)?)))
        .set("Date1904(Value As Boolean)", |call, this| {
            let dates = if call.flag(0)? { DateSystem::Date1904 } else { DateSystem::Date1900 };
            this.write(|workbook| workbook.dates = dates)?;
            this.excel.calculate(call.machine, &this.book, |document| document.calculate_all())
        })
        .get("PrecisionAsDisplayed As Boolean", |_, this| {
            Ok(Value::Boolean(this.read(|workbook| workbook.calculation.precision_as_displayed)?))
        })
        .set("PrecisionAsDisplayed(Value As Boolean)", |call, this| {
            let is_set = call.flag(0)?;
            this.write(|workbook| workbook.calculation.precision_as_displayed = is_set)?;
            this.excel.calculate(call.machine, &this.book, |document| document.calculate_all())
        })
        .get("DefaultTableStyle As Variant", |_, this| {
            Ok(Value::text(this.read(|workbook| workbook.default_table_style.to_string())?))
        })
        .set("DefaultTableStyle(Value)", |call, this| {
            let name = call.string(0)?;
            this.write(|workbook| workbook.default_table_style = name.into())
        })
        .get("Colors([Index]) As Variant", |call, this| {
            let colors = this.read(|workbook| workbook.palette.indexed.clone())?;
            let number = |color: u32| Value::Long(crate::format::color_number(color));
            if !call.has(0) {
                let all = colors.iter().take(56).map(|color| number(*color)).collect();
                return Ok(Value::list(ferroui_visualbasic_runtime::Type::Variant, all));
            }
            let at = usize::try_from(call.long(0)? - 1).map_err(|_| Fault::error(9))?;
            colors.get(at).map(|color| number(*color)).ok_or_else(|| Fault::error(9))
        })
        .set("Colors(Index, Value)", |call, this| {
            let at = usize::try_from(call.long(0)? - 1).ok().filter(|at| *at < 56).ok_or_else(|| Fault::error(9))?;
            let color = crate::format::rgb_of_number(call.long(1)?);
            this.write(|workbook| {
                if let Some(own) = Arc::make_mut(&mut workbook.palette).indexed.get_mut(at) {
                    *own = color;
                }
            })
        })
        .method("ResetColors", |_, this| {
            let usual = ferroui_spreadsheet_core::Palette::default().indexed;
            this.write(|workbook| Arc::make_mut(&mut workbook.palette).indexed = usual)
        })
        .method("RefreshAll", |call, this| {
            this.excel.settled(call.machine, &this.book, |_| ())?;
            let environment = crate::reference::environment_of(&this.excel, &this.book)?;
            this.excel.change(&this.book, |workbook| workbook.refresh_pivots(true, &environment))
        })
        .function("LinkSources([Type]) As Variant", |_, this| {
            let links = this.read(|workbook| workbook.external.iter().map(|own| own.target.to_string()).collect::<Vec<_>>())?;
            if links.is_empty() {
                return Ok(Value::Empty);
            }
            Ok(crate::values::list_from_1(links.into_iter().map(Value::text).collect()))
        })
        .method(FOLLOW, |call, this| {
            let text = |call: &mut Call<'_>, at: usize| -> Outcome<Option<Arc<str>>> {
                let text = call.optional_text(at)?.map(|text| text.to_str());
                Ok(text.filter(|text| !text.is_empty()).map(Into::into))
            };
            let cell = ferroui_spreadsheet_core::RangeRef::cell(ferroui_spreadsheet_core::CellRef::new(0, 0));
            let (target, location) = (text(call, 0)?, text(call, 1)?);
            let link = Link { range: cell, target, location, tooltip: None, display: None };
            follow_link(call.machine, &this.excel, &this.book, &link)
        });
}

const FOLLOW: &str = "FollowHyperlink(Address As String, [SubAddress], [NewWindow], [AddHistory], [ExtraInfo], [Method], \
                      [HeaderInfo])";

/// The events of workbooks. Those of the application have the workbook before the other arguments.
const EVENTS: [&str; 24] = [
    "Activate",
    "AfterSave(Success As Boolean)",
    "BeforeClose(Cancel As Boolean)",
    "BeforePrint(Cancel As Boolean)",
    "BeforeSave(SaveAsUI As Boolean, Cancel As Boolean)",
    "Deactivate",
    "NewChart(Ch As Chart)",
    "NewSheet(Sh As Object)",
    "Open",
    "SheetActivate(Sh As Object)",
    "SheetBeforeDelete(Sh As Object)",
    "SheetBeforeDoubleClick(Sh As Object, Target As Range, Cancel As Boolean)",
    "SheetBeforeRightClick(Sh As Object, Target As Range, Cancel As Boolean)",
    "SheetCalculate(Sh As Object)",
    "SheetChange(Sh As Object, Target As Range)",
    "SheetDeactivate(Sh As Object)",
    "SheetFollowHyperlink(Sh As Object, Target As Hyperlink)",
    "SheetPivotTableAfterValueChange(Sh As Object, TargetPivotTable As PivotTable, TargetRange As Range)",
    "SheetPivotTableUpdate(Sh As Object, Target As PivotTable)",
    "SheetSelectionChange(Sh As Object, Target As Range)",
    "SheetTableUpdate(Sh As Object, Target As Object)",
    "WindowActivate(Wn As Window)",
    "WindowDeactivate(Wn As Window)",
    "WindowResize(Wn As Window)",
];

pub(crate) fn add(library: &mut Library) {
    add_workbooks(library);
    library.class::<WorkbookObject>("Workbook", |class| {
        crate::common(class, |this| &this.excel, |this| application::object(&this.excel));
        add_file(class);
        add_content(class);
        crate::pivots::add_to_workbook(class);
        crate::lists::add_to_workbook(class);
        crate::rules::add_to_workbook(class);
        class
            .method("Activate", |call, this| {
                activate(call.machine, &this.excel, &this.book);
                Ok(())
            })
            .get("ProtectStructure As Boolean", |_, this| {
                Ok(Value::Boolean(this.read(|workbook| workbook.protection.structure)?))
            })
            .get("ProtectWindows As Boolean", |_, this| Ok(Value::Boolean(this.read(|workbook| workbook.protection.windows)?)))
            .method("Protect([Password], [Structure], [Windows])", |call, this| {
                let password = call.optional_text(0)?.map(|text| text.to_str()).filter(|own| !own.is_empty());
                let password = match password {
                    Some(own) => {
                        let hash = this.excel.0.host.password_hash(&own);
                        Some(hash.ok_or_else(|| failed("A password is not possible here."))?)
                    }
                    None => None,
                };
                let windows = call.flag_or(2, false)?;
                let structure = call.flag_or(1, !windows)?;
                this.write(|workbook| workbook.protection = WorkbookProtection { structure, windows, password })
            })
            .method("Unprotect([Password])", |call, this| {
                let known = this.read(|workbook| workbook.protection.password.clone())?;
                crate::sheets::check_password(call, 0, &this.excel, known.as_ref())?;
                this.write(|workbook| workbook.protection = WorkbookProtection::default())
            });
        for event in EVENTS {
            class.event(event);
        }
    });
}

/// The events of the application for workbooks and worksheets.
pub(crate) fn application_events() -> Vec<String> {
    let mut all = vec!["NewWorkbook(Wb As Workbook)".to_owned()];
    for event in EVENTS {
        if event.starts_with("Sheet") {
            all.push(event.to_owned());
            continue;
        }
        let prefix = if event.starts_with("Window") { "" } else { "Workbook" };
        all.push(match event.split_once('(') {
            Some((name, rest)) => format!("{prefix}{name}(Wb As Workbook, {rest}"),
            None => format!("{prefix}{event}(Wb As Workbook)"),
        });
    }
    all
}
