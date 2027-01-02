//! Forms and controls that have their state, in a program that runs or in a designer.

mod action;
mod canvas;
mod classic;
mod color;
mod design;
mod file;
pub(crate) mod files;
mod list;
mod node;
mod object;
mod parts;
mod values;

pub use action::{forms_of, timers_of, CloseReason, FormRequest, MenuRequest};
pub(crate) use action::{hide, instead, load, loaded_forms, perform, show, unload};
pub use canvas::{Canvas, Dots, Filling, Mark, Stroke};
pub(crate) use classic::{unload_element, ControlArray, MissingElement};
pub(crate) use color::plain_color;
pub use color::rgb_of;
pub use list::Rows;
pub use node::is_classic;
pub use object::{picture_of, FontObject, FontStyle, PictureObject};
pub use parts::{ClipboardRequest, DataObject, ReturnValue};
pub(crate) use parts::{Collection, CollectionKind};

use crate::schema::{ItemClass, Kind, PropertyInfo, Schema, Setting};
use ferroui_visualbasic_project::{Designer, Property};
use ferroui_visualbasic_runtime::{Connections, Fault, HostObject, Machine, Object, Value};
use std::cell::{Cell, Ref, RefCell};
use std::rc::{Rc, Weak};

/// A form, a control, a page or a tab.
#[derive(Clone)]
pub struct FormItem(Rc<Body>);

struct Body {
    class: &'static ItemClass,
    /// The class of a control of another library, as the files of the form name it.
    foreign: Option<String>,
    name: RefCell<Rc<str>>,
    /// The values of the properties, in the order of those of the class.
    values: RefCell<Vec<Value>>,
    /// What the files of the form have beside the properties.
    others: RefCell<Vec<Property>>,
    parent: RefCell<Weak<Body>>,
    /// The controls, the one at the back first, or the pages or tabs.
    children: RefCell<Vec<FormItem>>,
    rows: RefCell<Rows>,
    connections: Connections,
    /// The place of the control in an array of controls.
    index: Cell<Option<i16>>,
    /// Whether the user changed the value since the focus came.
    is_changed: Cell<bool>,
    form: Option<Box<FormState>>,
    /// What a program draws on, in Visual Basic 6.
    canvas: Option<Box<Canvas>>,
    /// Whether a running program made the control.
    is_added: Cell<bool>,
}

/// What only a form has.
#[derive(Default)]
struct FormState {
    view: RefCell<Option<Weak<dyn FormView>>>,
    active: RefCell<Weak<Body>>,
    data: RefCell<Option<Rc<dyn FormData>>>,
    /// That of the data when it was read.
    revision: Cell<u64>,
    stage: Cell<Stage>,
    /// Whether a form of Visual Basic 6 is there with its controls, shown or not.
    is_loaded: Cell<bool>,
    /// What a form of Visual Basic 6 is when it is loaded.
    design: RefCell<Option<Rc<Designer>>>,
    /// The arrays of controls, by their names.
    arrays: RefCell<Vec<(Rc<str>, Object)>>,
}

/// Whether a form is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// It was made, and no window shows it.
    #[default]
    Hidden,
    Shown,
    /// It is gone.
    Unloaded,
}

/// What of a control changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// A property has another value.
    Property(&'static str),
    /// Controls, pages or tabs came or went, or are in another order.
    Children,
    /// The rows of a list, or which of them are selected.
    Rows,
    /// The form has to be shown, hidden or closed.
    Stage(Stage),
    /// Another control has the focus.
    Focus,
    /// The program wants something to be done that leaves nothing behind.
    Task(Task),
    /// The program drew on the surface.
    Marks,
}

/// What a program can ask of a control that is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Task {
    Copy,
    Cut,
    Paste,
    /// Opens the list.
    DropDown,
    Undo,
    Redo,
    Repaint,
    Print,
    /// Scrolls by steps of `fmScrollAction`, from left to right and from top to bottom.
    Scroll(i32, i32),
}

/// What a program can ask a control that is shown about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// The number of lines of a text.
    LineCount,
    /// The line with the caret.
    CurrentLine,
    /// How far the caret is from the left edge.
    CaretX,
    CanUndo,
    CanRedo,
    CanPaste,
    /// The size of a control that is as large as its content needs.
    ContentSize,
    /// The place for the controls beside the tabs: left, top, width and height.
    ClientArea,
}

/// A window of a form. The form tells it what changes.
pub trait FormView {
    fn changed(&self, item: &FormItem, change: Change);

    /// Answers a question about a control with up to four numbers.
    fn answer(&self, _item: &FormItem, _question: Question) -> Option<[f64; 4]> {
        None
    }

    /// The width and the height of a text in the font of a control, in points.
    fn measure(&self, _item: &FormItem, _text: &str) -> Option<[f64; 2]> {
        None
    }
}

/// What controls are bound to, such as the cells of a workbook.
pub trait FormData {
    /// The values of a `ControlSource` or a `RowSource`, row by row.
    fn read(&self, source: &str) -> Option<Vec<Vec<Value>>>;

    /// What is above a `RowSource`: the headings of its columns.
    fn heads(&self, _source: &str) -> Vec<Value> {
        Vec::new()
    }

    /// Changes the value of a `ControlSource`.
    fn write(&self, machine: &mut Machine, source: &str, value: Value) -> Result<(), Fault>;

    /// Another number each time that something changed.
    fn revision(&self) -> u64 {
        0
    }
}

impl PartialEq for FormItem {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for FormItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{} {}>", self.0.class.name, self.name())
    }
}

/// The value of a description for a program.
fn value_of(property: &PropertyInfo, setting: Setting) -> Value {
    match (property.kind, setting) {
        (Kind::Flag, Setting::Flag(flag)) => Value::Boolean(flag),
        (Kind::Short, Setting::Whole(number)) => Value::Integer(number as i16),
        (Kind::Number, Setting::Whole(number)) => Value::Single(number as f32),
        (Kind::Number, Setting::Number(number)) => Value::Single(number as f32),
        (Kind::Money, Setting::Whole(number)) => Value::Currency(i64::from(number) * 10_000),
        (Kind::Money, Setting::Number(number)) => Value::Currency((number * 10_000.0).round() as i64),
        (Kind::Any, Setting::Flag(flag)) => Value::Boolean(flag),
        (_, Setting::Whole(number)) => Value::Long(number),
        (_, Setting::Text(text)) => Value::text(text),
        (Kind::Font, _) => FontObject::object(FontStyle::default()).into(),
        (Kind::Picture | Kind::Object, _) => Value::NOTHING,
        (Kind::Any, _) => Value::Null,
        _ => Value::text(""),
    }
}

impl FormItem {
    fn with(class: &'static ItemClass, name: &str, setting: impl Fn(&PropertyInfo) -> Setting) -> Self {
        Self::foreign(class, name, None, setting)
    }

    fn foreign(
        class: &'static ItemClass,
        name: &str,
        foreign: Option<String>,
        setting: impl Fn(&PropertyInfo) -> Setting,
    ) -> Self {
        let own = Self(Rc::new(Body {
            class,
            foreign,
            name: RefCell::new(name.into()),
            values: RefCell::new(class.properties.iter().map(|own| value_of(own, setting(own))).collect()),
            others: RefCell::default(),
            parent: RefCell::default(),
            children: RefCell::default(),
            rows: RefCell::default(),
            connections: Connections::default(),
            index: Cell::new(None),
            is_changed: Cell::new(false),
            form: class.is_form().then(Box::default),
            canvas: class.property("ScaleMode").map(|_| Box::default()),
            is_added: Cell::new(false),
        }));
        own.own_fonts();
        own
    }

    /// Tells the fonts whose they are.
    fn own_fonts(&self) {
        for value in &*self.0.values.borrow() {
            if let Value::Object(Some(font)) = value {
                if let Some(font) = font.downcast::<FontObject>() {
                    font.belongs_to(self);
                }
            }
        }
    }

    /// A new control as it comes from the toolbox.
    pub fn new(class: &'static ItemClass, name: &str) -> Self {
        let own = Self::with(class, name, PropertyInfo::first);
        if class.property("Caption").is_some() {
            own.put("Caption", Value::text(name));
        }
        if class.is_classic() && class.property("Text").is_some_and(|own| !own.is_for_programs) {
            own.put("Text", Value::text(name));
        }
        if matches!(class.name, "MultiPage" | "TabStrip") {
            own.add_part(None, None);
            own.add_part(None, None);
        }
        own
    }

    pub fn class(&self) -> &'static ItemClass {
        self.0.class
    }

    /// The name of the class with that of its library.
    pub fn class_name(&self) -> String {
        self.0.foreign.clone().unwrap_or_else(|| format!("{}.{}", self.0.class.library, self.0.class.name))
    }

    /// Whether the control belongs to a library that is not here. It is only kept.
    pub fn is_foreign(&self) -> bool {
        self.0.foreign.is_some()
    }

    /// The classes that the control can be of.
    pub fn schema(&self) -> &'static Schema {
        if self.is_classic() {
            Schema::classic()
        } else {
            Schema::office()
        }
    }

    pub fn name(&self) -> Rc<str> {
        self.0.name.borrow().clone()
    }

    /// Changes the name, which a program cannot do.
    pub fn set_name(&self, name: &str) {
        *self.0.name.borrow_mut() = name.into();
        self.tell(Change::Property("Name"));
    }

    /// The place of the control in an array of controls with the same name.
    pub fn index(&self) -> Option<i16> {
        self.0.index.get()
    }

    /// A number that is the control's own as long as it is there.
    pub fn address(&self) -> usize {
        Rc::as_ptr(&self.0).cast::<u8>() as usize
    }

    pub fn parent(&self) -> Option<Self> {
        self.0.parent.borrow().upgrade().map(Self)
    }

    /// The form that the control is on, or the outermost item.
    pub fn form(&self) -> Self {
        let mut own = self.clone();
        while let Some(parent) = own.parent() {
            own = parent;
        }
        own
    }

    /// The controls, the one at the back first, or the pages or tabs.
    pub fn children(&self) -> Ref<'_, Vec<Self>> {
        self.0.children.borrow()
    }

    /// All controls in it, each before those in itself. Pages and tabs are no controls, but those
    /// on the pages are.
    pub fn controls(&self) -> Vec<Self> {
        fn collect(own: &FormItem, all: &mut Vec<FormItem>) {
            for child in own.children().iter() {
                if !matches!(child.0.class.name, "Page" | "Tab") {
                    all.push(child.clone());
                }
                collect(child, all);
            }
        }
        let mut all = Vec::new();
        collect(self, &mut all);
        all
    }

    /// The control with a name, however deep it is. Of several in an array it is one of them.
    pub fn find(&self, name: &str) -> Option<Self> {
        self.controls().into_iter().find(|own| own.name().eq_ignore_ascii_case(name))
    }

    /// Puts a control in front of the others, or a page or a tab behind them.
    pub fn add(&self, child: &Self) {
        self.insert(usize::MAX, child);
    }

    pub fn insert(&self, at: usize, child: &Self) {
        if let Some(old) = child.parent() {
            old.0.children.borrow_mut().retain(|own| own != child);
            if old != *self {
                old.tell(Change::Children);
            }
        }
        *child.0.parent.borrow_mut() = Rc::downgrade(&self.0);
        let mut children = self.0.children.borrow_mut();
        let at = at.min(children.len());
        children.insert(at, child.clone());
        drop(children);
        self.tell(Change::Children);
    }

    /// Takes a control away. Says whether it was there.
    pub fn remove(&self, child: &Self) -> bool {
        let mut children = self.0.children.borrow_mut();
        let count = children.len();
        children.retain(|own| own != child);
        let was_there = children.len() < count;
        drop(children);
        if was_there {
            let form = self.form();
            if form.active().is_some_and(|active| active == *child || active.is_in(child)) {
                form.set_active(None);
            }
            *child.0.parent.borrow_mut() = Weak::new();
            self.tell(Change::Children);
        }
        was_there
    }

    /// Whether the control is in another one, however deep.
    pub fn is_in(&self, other: &Self) -> bool {
        std::iter::successors(self.parent(), Self::parent).any(|own| own == *other)
    }

    /// The rows of a list.
    pub fn rows(&self) -> Ref<'_, Rows> {
        self.0.rows.borrow()
    }

    pub fn connections(&self) -> &Connections {
        &self.0.connections
    }

    /// Lets a window follow what changes.
    pub fn set_view(&self, view: Option<Weak<dyn FormView>>) {
        if let Some(state) = &self.0.form {
            *state.view.borrow_mut() = view;
        }
    }

    fn view(&self) -> Option<Rc<dyn FormView>> {
        self.form().0.form.as_ref()?.view.borrow().as_ref()?.upgrade()
    }

    pub(crate) fn tell(&self, change: Change) {
        if let Some(view) = self.view() {
            view.changed(self, change);
        }
    }

    fn measure(&self, text: &str) -> Option<[f64; 2]> {
        self.view()?.measure(self, text)
    }

    /// Asks the window of the form.
    fn ask(&self, question: Question) -> Option<[f64; 4]> {
        self.view()?.answer(self, question)
    }

    /// Gives a form what its controls can be bound to, and fills those that are.
    pub fn set_data(&self, data: Option<Rc<dyn FormData>>) {
        if let Some(state) = &self.0.form {
            *state.data.borrow_mut() = data;
            state.revision.set(0);
        }
        self.read_data();
    }

    /// Fills the controls that are bound to something again, if that changed. What the user is
    /// writing stays.
    pub fn read_data(&self) {
        let Some((state, data)) = self.0.form.as_ref().and_then(|state| Some((state, state.data.borrow().clone()?))) else {
            return;
        };
        let revision = data.revision();
        if revision != 0 && state.revision.replace(revision) == revision {
            return;
        }
        for control in self.controls() {
            control.read_source("RowSource");
            if let Some(value) = control.read_source("ControlSource").filter(|_| !control.0.is_changed.get()) {
                let _ = control.set_value(value);
            }
        }
    }

    fn data(&self) -> Option<Rc<dyn FormData>> {
        self.form().0.form.as_ref()?.data.borrow().clone()
    }

    /// Whether the form is shown.
    pub fn stage(&self) -> Stage {
        self.0.form.as_ref().map_or(Stage::Hidden, |state| state.stage.get())
    }

    /// Shows or hides the form. Its window has to follow.
    pub fn set_stage(&self, stage: Stage) {
        if let Some(state) = &self.0.form {
            if state.stage.replace(stage) != stage {
                self.tell(Change::Stage(stage));
            }
        }
    }

    /// The control with the focus.
    pub fn active(&self) -> Option<Self> {
        self.0.form.as_ref()?.active.borrow().upgrade().map(Self)
    }

    fn set_active(&self, item: Option<&Self>) {
        if let Some(state) = &self.0.form {
            *state.active.borrow_mut() = item.map(|item| Rc::downgrade(&item.0)).unwrap_or_default();
        }
    }

    /// The object for a program. That of a form is the one of its module.
    pub fn object(&self) -> Object {
        self.0.connections.module().unwrap_or_else(|| Object::new(self.clone()))
    }
}

impl HostObject for FormItem {
    fn class(&self) -> (&'static str, &'static str) {
        (self.0.class.library, self.0.class.name)
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        (other as &dyn std::any::Any).downcast_ref::<Self>().is_some_and(|other| self == other)
    }

    fn is_also(&self, class: &str) -> bool {
        class.eq_ignore_ascii_case("Control") && !self.0.class.is_form() && self.0.class.name != "Tab"
    }

    fn part(&self, name: &str) -> Option<Object> {
        self.array_named(name).or_else(|| self.find(name).map(|own| own.object()))
    }

    fn connections(&self) -> Option<&Connections> {
        Some(&self.0.connections)
    }
}

#[cfg(test)]
mod classic_tests;
