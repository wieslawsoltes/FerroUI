//! Objects: those of classes that are written in Visual Basic, and those of the host.

use crate::{Fault, Machine, Outcome, Value};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};

/// A counted reference to an object.
#[derive(Clone)]
pub struct Object(Rc<Body>);

enum Body {
    Instance(Instance),
    Host(Box<dyn HostObject>),
}

/// An object whose members are functions of Rust. They are described in a [`crate::Library`].
pub trait HostObject: Any {
    /// The names of the library and of the class that describe the object.
    fn class(&self) -> (&'static str, &'static str);

    /// Whether both stand for the same thing. An object that is made anew each time can compare
    /// what it stands for.
    fn is(&self, _other: &dyn HostObject) -> bool {
        false
    }

    /// Whether the object is also one of another class of its library, as a button is a control.
    fn is_also(&self, _class: &str) -> bool {
        false
    }

    /// An object that is a member by its name, such as a control of a form. The name is in lower
    /// case.
    fn part(&self, _name: &str) -> Option<Object> {
        None
    }

    /// Who listens to the events of the object.
    fn connections(&self) -> Option<&Connections> {
        None
    }
}

impl Object {
    /// An object of the host.
    pub fn new(object: impl HostObject) -> Self {
        Self(Rc::new(Body::Host(Box::new(object))))
    }

    pub(crate) fn of_instance(instance: Instance) -> Self {
        Self(Rc::new(Body::Instance(instance)))
    }

    /// The object as one of a class of the host. A module that belongs to such an object, such as
    /// that of a sheet or of a form, counts as well.
    pub fn downcast<T: HostObject>(&self) -> Option<&T> {
        match &*self.0 {
            Body::Host(object) => (&**object as &dyn Any).downcast_ref(),
            Body::Instance(instance) => instance.inner.as_ref().and_then(|inner| inner.downcast()),
        }
    }

    pub(crate) fn instance(&self) -> Option<&Instance> {
        match &*self.0 {
            Body::Instance(instance) => Some(instance),
            Body::Host(_) => None,
        }
    }

    /// The host's part of the object.
    pub(crate) fn host(&self) -> Option<&dyn HostObject> {
        match &*self.0 {
            Body::Host(object) => Some(&**object),
            Body::Instance(instance) => instance.inner.as_ref().and_then(Object::host),
        }
    }

    /// `Is`
    pub fn is(&self, other: &Self) -> bool {
        if Rc::ptr_eq(&self.0, &other.0) {
            return true;
        }
        match (self.host(), other.host()) {
            (Some(one), Some(two)) => std::ptr::addr_eq(one, two) || one.is(two),
            _ => false,
        }
    }

    /// The name of the class, as `TypeName` gives it.
    pub fn class_name(&self) -> Rc<str> {
        match &*self.0 {
            Body::Instance(instance) => match &instance.inner {
                Some(inner) if instance.is_document => inner.class_name(),
                _ => instance.name.clone(),
            },
            Body::Host(object) => object.class().1.into(),
        }
    }

    pub(crate) fn connections(&self) -> Option<&Connections> {
        match &*self.0 {
            Body::Instance(instance) => Some(&instance.connections),
            Body::Host(object) => object.connections(),
        }
    }

    /// A number that is the object's own as long as it is there.
    pub fn address(&self) -> usize {
        Rc::as_ptr(&self.0).cast::<u8>() as usize
    }

    fn weak(&self) -> WeakObject {
        WeakObject(Rc::downgrade(&self.0))
    }
}

impl fmt::Debug for Object {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{}>", self.class_name())
    }
}

struct WeakObject(Weak<Body>);

impl WeakObject {
    fn object(&self) -> Option<Object> {
        self.0.upgrade().map(Object)
    }
}

/// An object of a class that is a module of the program.
pub(crate) struct Instance {
    /// The place of the module in the program.
    pub module: u16,
    pub name: Rc<str>,
    pub fields: RefCell<Vec<Value>>,
    /// The object of the host that the module belongs to.
    pub inner: Option<Object>,
    pub is_document: bool,
    pub connections: Connections,
    pub graveyard: Rc<Graveyard>,
    /// Whether `Class_Terminate` has still to run.
    pub terminates: Cell<bool>,
}

/// What is left of objects that nothing refers to any more.
#[derive(Default)]
pub(crate) struct Graveyard {
    /// Objects whose `Class_Terminate` has to run.
    pub terminations: RefCell<Vec<Object>>,
    /// Fields that are dropped one after another, as a long chain of objects would overflow the
    /// stack.
    fields: RefCell<Vec<Vec<Value>>>,
    is_busy: Cell<bool>,
    /// The program is over: nothing runs any more.
    pub is_closed: Cell<bool>,
}

impl Drop for Instance {
    fn drop(&mut self) {
        let fields = std::mem::take(&mut *self.fields.borrow_mut());
        let graveyard = self.graveyard.clone();
        if self.terminates.get() && !graveyard.is_closed.get() {
            let again = Instance {
                module: self.module,
                name: self.name.clone(),
                fields: RefCell::new(fields),
                inner: self.inner.take(),
                is_document: self.is_document,
                connections: Connections::default(),
                graveyard: graveyard.clone(),
                terminates: Cell::new(false),
            };
            graveyard.terminations.borrow_mut().push(Object::of_instance(again));
            return;
        }
        graveyard.fields.borrow_mut().push(fields);
        if graveyard.is_busy.replace(true) {
            return;
        }
        loop {
            let next = graveyard.fields.borrow_mut().pop();
            let Some(fields) = next else { break };
            drop(fields);
        }
        graveyard.is_busy.set(false);
    }
}

/// The field of a connection whose receiver is the module of the object itself, such as that of a
/// sheet.
pub(crate) const OWN_MODULE: u16 = u16::MAX;

/// The variables with `WithEvents` that hold an object, and so get its events.
#[derive(Default)]
pub struct Connections(RefCell<Vec<Connection>>);

struct Connection {
    receiver: WeakObject,
    field: u16,
}

impl Connections {
    pub(crate) fn connect(&self, receiver: &Object, field: u16) {
        self.disconnect(receiver, field);
        self.0.borrow_mut().push(Connection { receiver: receiver.weak(), field });
    }

    pub(crate) fn disconnect(&self, receiver: &Object, field: u16) {
        self.0.borrow_mut().retain(|own| {
            let is_same = own.receiver.object().is_some_and(|own| own.address() == receiver.address());
            own.receiver.0.strong_count() > 0 && !(is_same && own.field == field)
        });
    }

    /// Lets the module that belongs to an object, such as that of a sheet, get its events.
    pub fn connect_module(&self, module: &Object) {
        self.connect(module, OWN_MODULE);
    }

    /// The module that belongs to the object, which gets its events.
    pub fn module(&self) -> Option<Object> {
        self.0.borrow().iter().find(|own| own.field == OWN_MODULE)?.receiver.object()
    }

    pub fn is_empty(&self) -> bool {
        self.0.borrow().is_empty()
    }

    /// The objects that listen, each with its variable.
    pub(crate) fn receivers(&self) -> Vec<(Object, u16)> {
        self.0.borrow().iter().filter_map(|own| Some((own.receiver.object()?, own.field))).collect()
    }
}

/// Gives the values of a loop with `For Each` one after another, and `None` at the end.
pub type Items = Box<dyn FnMut(&mut Machine) -> Outcome<Option<Value>>>;

/// What `For Each` goes through.
pub struct Enumerator(RefCell<Items>);

impl Enumerator {
    pub fn object(items: Items) -> Object {
        Object::new(Self(RefCell::new(items)))
    }

    /// An object that goes through these values.
    pub fn of_values(values: Vec<Value>) -> Object {
        let mut values = values.into_iter();
        Self::object(Box::new(move |_| Ok(values.next())))
    }

    pub(crate) fn next(&self, machine: &mut Machine) -> Outcome<Option<Value>> {
        let mut items = self.0.try_borrow_mut().map_err(|_| Fault::error(51))?;
        (*items)(machine)
    }
}

impl HostObject for Enumerator {
    fn class(&self) -> (&'static str, &'static str) {
        ("stdole", "IEnumVARIANT")
    }
}
