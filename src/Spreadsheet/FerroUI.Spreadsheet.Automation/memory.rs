//! An application without a window, for programs that only run macros and for tests.

use crate::{Appearance, Book, Excel, Host, OpenRequest, SaveRequest};
use ferroui_spreadsheet_core::worksheet::DigitWidth;
use ferroui_spreadsheet_core::{CalculationEnvironment, CellRef, Document, RangeRef, SheetId, Workbook};
use ferroui_visualbasic_host::{FileRequest, Macros, Prompt, Question};
use ferroui_visualbasic_runtime::{Environment, ErrorInfo, NoEnvironment, Progress, Request, Value};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// Reads a file for [`MemoryHost`], and gives its name.
type Opener = Box<dyn Fn(&OpenRequest) -> Result<(Workbook, String), String>>;
/// Writes the file of a workbook.
type Saver = Box<dyn Fn(&MemoryBook, &SaveRequest) -> Result<(), String>>;

/// The workbooks of a program without a window.
pub struct MemoryHost {
    books: RefCell<Vec<Rc<MemoryBook>>>,
    active: Cell<u64>,
    next: Cell<u64>,
    excel: RefCell<Option<Weak<crate::excel::State>>>,
    environment: RefCell<Rc<dyn Environment>>,
    appearance: RefCell<Appearance>,
    opener: RefCell<Option<Opener>>,
    saver: RefCell<Option<Rc<Saver>>>,
}

impl Default for MemoryHost {
    fn default() -> Self {
        Self {
            books: RefCell::default(),
            active: Cell::new(0),
            next: Cell::new(1),
            excel: RefCell::default(),
            environment: RefCell::new(Rc::new(NoEnvironment)),
            appearance: RefCell::default(),
            opener: RefCell::default(),
            saver: RefCell::default(),
        }
    }
}

/// A workbook of [`MemoryHost`].
pub struct MemoryBook {
    id: u64,
    name: RefCell<String>,
    folder: RefCell<String>,
    document: RefCell<Document>,
    macros: Rc<Macros>,
    saver: RefCell<Option<Rc<Saver>>>,
    is_closed: Cell<bool>,
    drawings: RefCell<Vec<u32>>,
    part: Cell<Option<ferroui_openxml_charts::Part>>,
    digit: Cell<DigitWidth>,
    /// Answers for the questions of macros; without one, OK is the answer.
    answers: RefCell<Vec<Value>>,
    questions: RefCell<Vec<String>>,
}

impl MemoryHost {
    /// Sets what macros can use of the world.
    pub fn set_environment(&self, environment: Rc<dyn Environment>) {
        *self.environment.borrow_mut() = environment;
    }

    /// Sets how files are read and written.
    pub fn set_files(
        &self,
        open: impl Fn(&OpenRequest) -> Result<(Workbook, String), String> + 'static,
        save: impl Fn(&MemoryBook, &SaveRequest) -> Result<(), String> + 'static,
    ) {
        *self.opener.borrow_mut() = Some(Box::new(open));
        *self.saver.borrow_mut() = Some(Rc::new(Box::new(save)));
    }

    /// Adds a workbook, which is the active one then.
    pub fn add_book(&self, excel: &Excel, name: &str, workbook: Workbook) -> Rc<MemoryBook> {
        *self.excel.borrow_mut() = Some(Rc::downgrade(&excel.0));
        let id = self.next.replace(self.next.get() + 1);
        let environment = CalculationEnvironment::default();
        let book = Rc::new(MemoryBook {
            id,
            name: RefCell::new(name.to_owned()),
            folder: RefCell::default(),
            document: RefCell::new(Document::new(workbook, environment)),
            macros: Macros::new(excel.application_of(id)),
            saver: RefCell::new(self.saver.borrow().clone()),
            is_closed: Cell::new(false),
            drawings: RefCell::default(),
            part: Cell::default(),
            digit: Cell::default(),
            answers: RefCell::default(),
            questions: RefCell::default(),
        });
        self.books.borrow_mut().push(book.clone());
        self.active.set(id);
        book
    }

    fn excel(&self) -> Result<Excel, String> {
        let excel = self.excel.borrow().as_ref().and_then(Weak::upgrade);
        excel.map(Excel).ok_or_else(|| "The application is closed.".to_owned())
    }

    /// How macros wanted the application to look last.
    pub fn appearance(&self) -> Appearance {
        self.appearance.borrow().clone()
    }

    /// The open workbooks.
    pub fn open_books(&self) -> Vec<Rc<MemoryBook>> {
        self.books.borrow().iter().filter(|book| !book.is_closed.get()).cloned().collect()
    }
}

impl Host for MemoryHost {
    fn books(&self) -> Vec<Rc<dyn Book>> {
        self.open_books().into_iter().map(|book| -> Rc<dyn Book> { book }).collect()
    }

    fn active_book(&self) -> Option<Rc<dyn Book>> {
        let books = self.books();
        books.iter().find(|book| book.id() == self.active.get()).or(books.last()).cloned()
    }

    fn activate(&self, book: &dyn Book) {
        self.active.set(book.id());
    }

    fn create_book(&self) -> Result<Rc<dyn Book>, String> {
        let excel = self.excel()?;
        let name = (1..).map(|number| format!("Book{number}"));
        let is_free = |name: &String| !self.books.borrow().iter().any(|book| *book.name.borrow() == *name);
        let name = name.into_iter().find(is_free).unwrap_or_default();
        Ok(self.add_book(&excel, &name, Workbook::default()))
    }

    fn open_book(&self, request: &OpenRequest) -> Result<Rc<dyn Book>, String> {
        let excel = self.excel()?;
        let opener = self.opener.borrow();
        let opener = opener.as_ref().ok_or("Opening a workbook is not possible here.")?;
        let (workbook, name) = opener(request)?;
        let book = self.add_book(&excel, &name, workbook);
        let folder = request.path.strip_suffix(&name).unwrap_or_default();
        folder.trim_end_matches(['/', '\\']).clone_into(&mut book.folder.borrow_mut());
        Ok(book)
    }

    fn environment(&self) -> Rc<dyn Environment> {
        self.environment.borrow().clone()
    }

    fn changed(&self, what: &Appearance) {
        self.appearance.borrow_mut().clone_from(what);
    }
}

impl MemoryBook {
    pub fn macros(&self) -> &Rc<Macros> {
        &self.macros
    }

    /// The document with its workbook.
    pub fn document(&self) -> std::cell::Ref<'_, Document> {
        self.document.borrow()
    }

    /// Puts another workbook in the place of this one.
    pub(crate) fn set_workbook(&self, workbook: Workbook) {
        *self.document.borrow_mut() = Document::new(workbook, CalculationEnvironment::default());
    }

    /// Sets the width of a digit in the font of the workbook, which columns are measured by.
    pub fn set_digit_width(&self, digit: DigitWidth) {
        self.digit.set(digit);
    }

    /// The text that a cell of the active worksheet shows, such as that of `B2`.
    pub fn text(&self, cell: &str) -> String {
        let document = self.document.borrow();
        let workbook = document.workbook();
        cell.parse::<CellRef>().map(|cell| workbook.shown_text(workbook.active_sheet, cell)).unwrap_or_default()
    }

    /// Sets the answers for the next questions of macros, such as 6 for a click on Yes.
    pub fn set_answers(&self, answers: Vec<Value>) {
        *self.answers.borrow_mut() = answers;
    }

    /// The texts that macros showed or asked.
    pub fn take_questions(&self) -> Vec<String> {
        self.questions.take()
    }

    /// Runs a macro to its end. It is one step for undo.
    pub fn run(&self, excel: &Excel, name: &str) -> Result<Value, ErrorInfo> {
        let failed = |text: String| ErrorInfo { number: 1004, description: text.into(), ..ErrorInfo::default() };
        let parsed = ferroui_visualbasic_host::parse_macro_name(name);
        self.macros.start(&parsed.name, parsed.arguments).map_err(|error| failed(error.to_string()))?;
        excel.name_step(&parsed.name);
        let result = self.drive();
        excel.finish();
        result
    }

    /// Runs what was started, such as the procedures for events.
    pub fn drive(&self) -> Result<Value, ErrorInfo> {
        loop {
            match self.macros.step(1_000_000) {
                Progress::Finished(value) => return Ok(value),
                Progress::Waiting(request) => self.macros.answer(self.answer(&request)),
                Progress::Yielded | Progress::Paused => {}
                Progress::Failed(error) => {
                    self.macros.stop();
                    return Err(error);
                }
                Progress::Ended | Progress::Idle => return Ok(Value::Empty),
            }
        }
    }

    fn answer(&self, request: &Request) -> ferroui_visualbasic_runtime::Outcome {
        let next = |text: String| {
            self.questions.borrow_mut().push(text);
            let mut answers = self.answers.borrow_mut();
            (!answers.is_empty()).then(|| answers.remove(0))
        };
        match request {
            Request::Message { text, .. } => Ok(next(text.to_str().to_string()).unwrap_or(Value::Long(1))),
            Request::Input { text, usual, .. } => {
                Ok(next(text.to_str().to_string()).unwrap_or_else(|| Value::String(usual.clone())))
            }
            Request::Host(request) => {
                if let Some(question) = request.downcast_ref::<Question>() {
                    let button = next(question.text.clone()).map_or(Ok(1), |value| value.to_i32())?;
                    return question.finish(button);
                }
                if let Some(prompt) = request.downcast_ref::<Prompt>() {
                    let text = match next(prompt.text.clone()) {
                        Some(value) => value.to_str()?,
                        None => return prompt.finish(None),
                    };
                    return prompt.finish(Some(&text));
                }
                if let Some(files) = request.downcast_ref::<FileRequest>() {
                    let chosen = next(files.title.clone()).map(|value| value.to_str()).transpose()?;
                    return files.finish(chosen.map(|path| vec![path.to_string()]));
                }
                if request.is::<crate::DialogRequest>() {
                    return Ok(next("dialog".to_owned()).unwrap_or(Value::TRUE));
                }
                Err(ferroui_visualbasic_runtime::Fault::error(398))
            }
            Request::Form(_) => Err(ferroui_visualbasic_runtime::Fault::error(398)),
            _ => Ok(Value::TRUE),
        }
    }
}

impl Book for MemoryBook {
    fn id(&self) -> u64 {
        self.id
    }

    fn name(&self) -> String {
        self.name.borrow().clone()
    }

    fn folder(&self) -> String {
        self.folder.borrow().clone()
    }

    fn with(&self, work: &mut dyn FnMut(&mut Document)) {
        work(&mut self.document.borrow_mut());
    }

    fn macros(&self) -> Option<Rc<Macros>> {
        Some(self.macros.clone())
    }

    fn save(&self, request: &SaveRequest) -> Result<(), String> {
        let saver = self.saver.borrow().clone().ok_or("Saving is not possible here.")?;
        saver(self, request)?;
        if let Some(path) = request.path.as_deref().filter(|_| !request.is_copy) {
            let at = path.rfind(['/', '\\']).map_or(0, |at| at + 1);
            path[at..].clone_into(&mut self.name.borrow_mut());
            path[..at.saturating_sub(1)].clone_into(&mut self.folder.borrow_mut());
        }
        if !request.is_copy {
            self.document.borrow_mut().mark_saved();
        }
        Ok(())
    }

    fn close(&self) -> Result<(), String> {
        self.is_closed.set(true);
        Ok(())
    }

    fn digit_width(&self) -> DigitWidth {
        self.digit.get()
    }

    fn fit(&self, _sheet: SheetId, _range: RangeRef, _is_columns: bool) {}

    fn selected_drawings(&self) -> Vec<u32> {
        self.drawings.borrow().clone()
    }

    fn select_drawings(&self, ids: &[u32]) {
        *self.drawings.borrow_mut() = ids.to_vec();
        self.part.set(None);
    }

    fn selected_part(&self) -> Option<ferroui_openxml_charts::Part> {
        self.part.get()
    }

    fn select_part(&self, part: ferroui_openxml_charts::Part) {
        self.part.set(Some(part));
    }
}
