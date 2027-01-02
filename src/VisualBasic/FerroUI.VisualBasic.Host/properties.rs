//! The properties of a document, such as its title.

use ferroui_visualbasic_runtime::{Fault, HostObject, Items, Library, Object, Outcome, Value};
use std::rc::Rc;

/// Where the properties of a document are.
pub trait PropertyStore {
    /// The names of the properties in their order.
    fn names(&self) -> Vec<String>;
    /// The value of a property, which is empty where the document has none.
    fn get(&self, name: &str) -> Value;
    /// Gives a property a value; one that is not there is added where that is possible.
    fn set(&self, name: &str, value: &Value) -> Outcome<()>;
    /// Removes a property; the built-in ones stay.
    fn remove(&self, _name: &str) -> Outcome<()> {
        Err(Fault::error(445))
    }
}

/// The list of the properties of a document: the built-in ones, or those of the user.
pub struct DocumentProperties(Rc<dyn PropertyStore>);

impl DocumentProperties {
    pub fn new(store: Rc<dyn PropertyStore>) -> Self {
        Self(store)
    }

    fn find(&self, index: &Value) -> Outcome<Value> {
        let names = self.0.names();
        let name = match index {
            Value::String(text) => {
                let text = text.to_str();
                names.into_iter().find(|name| name.eq_ignore_ascii_case(&text))
            }
            index => usize::try_from(index.to_i32()? - 1).ok().and_then(|at| names.into_iter().nth(at)),
        };
        let name = name.ok_or_else(Fault::argument)?;
        Ok(Object::new(DocumentProperty { store: self.0.clone(), name }).into())
    }
}

impl HostObject for DocumentProperties {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "DocumentProperties")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        other.class() == self.class()
    }
}

struct DocumentProperty {
    store: Rc<dyn PropertyStore>,
    name: String,
}

impl HostObject for DocumentProperty {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "DocumentProperty")
    }
}

pub(crate) fn add(library: &mut Library) {
    library.class::<DocumentProperties>("DocumentProperties", |class| {
        class
            .get("Item(Index) As DocumentProperty", |call, this| {
                let index = call.plain(0)?;
                this.find(&index)
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(Value::Long(this.0.names().len() as i32)))
            .function(
                "Add(Name As String, LinkToContent As Boolean, [Type], [Value], [LinkSource]) As DocumentProperty",
                |call, this| {
                    let name = call.string(0)?;
                    let value = call.plain(3)?;
                    this.0.set(&name, if value.is_missing() { &Value::Empty } else { &value })?;
                    Ok(Object::new(DocumentProperty { store: this.0.clone(), name }).into())
                },
            )
            .items(|_, this| {
                let store = this.0.clone();
                let mut names = store.names().into_iter();
                let items: Items = Box::new(move |_| {
                    Ok(names.next().map(|name| Object::new(DocumentProperty { store: store.clone(), name }).into()))
                });
                Ok(items)
            });
    });
    library.class::<DocumentProperty>("DocumentProperty", |class| {
        class
            .get("Value As Variant", |_, this| Ok(this.store.get(&this.name)))
            .is_default()
            .set("Value(Value)", |call, this| {
                let value = call.plain(0)?;
                this.store.set(&this.name, &value)
            })
            .get("Name As String", |_, this| Ok(Value::text(this.name.as_str())))
            .get("Type As MsoDocProperties", |_, this| {
                Ok(Value::Long(match this.store.get(&this.name) {
                    Value::Boolean(_) => 2,
                    Value::Date(_) => 3,
                    Value::Double(_) | Value::Single(_) => 5,
                    value if value.is_number() => 1,
                    _ => 4,
                }))
            })
            .get("LinkToContent As Boolean", |_, _| Ok(Value::FALSE))
            .method("Delete", |_, this| this.store.remove(&this.name));
    });
}
