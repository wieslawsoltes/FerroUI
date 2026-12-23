//! The shape of a Rust type at the C boundary: what the type is, as far as the ABI is concerned,
//! with the paths of the definitions it names. The generator picks the C form of a parameter or a
//! result from its shape (docs/c-abi-generator.md, section 3).

use crate::json::Json;

/// How a class is named in a signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClassUse {
    /// `Ref<Class>`: a counted reference (a handle).
    Ref,
    /// `WeakRef<Class>`.
    Weak,
    /// The class itself, behind a reference (`&Class`).
    Object,
}

/// The shape of a type.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Unit,
    Never,
    /// `bool`, `char`, the integers and the floating-point numbers.
    Prim(&'static str),
    /// `str` (behind a reference).
    Str,
    /// Owned text: `String`, `Box<str>`, `Rc<str>`, `Cow<str>`, paths.
    String,
    Duration,
    Ref {
        mutable: bool,
        inner: Box<Shape>,
    },
    /// `[T]` (behind a reference).
    Slice(Box<Shape>),
    Array(Box<Shape>, String),
    Vec(Box<Shape>),
    Option(Box<Shape>),
    Result(Box<Shape>, Box<Shape>),
    Tuple(Vec<Shape>),
    Map(Box<Shape>, Box<Shape>),
    /// `Rc<T>`, `Arc<T>`, `Box<T>` of a value that is not text, a closure or an interface.
    Shared(Box<Shape>),
    /// A class of the object model: a handle.
    Class {
        path: String,
        by: ClassUse,
    },
    /// An enumeration whose members are all units: an integer.
    Enum(String),
    /// An enumeration with data.
    DataEnum(String),
    /// A struct of the workspace.
    Struct(String),
    /// A trait of the workspace (`dyn Trait`, `impl Trait`, `Rc<dyn Trait>`).
    Interface(String),
    /// A closure or a function pointer.
    Callback {
        kind: &'static str,
        params: Vec<Shape>,
        output: Box<Shape>,
    },
    Future(Box<Shape>),
    Iter(Box<Shape>),
    /// The key of a property of the object model (`StyledProperty<T>`, ...): its ID.
    PropertyKey(String),
    /// The key of a routed event: its ID.
    EventKey(String),
    /// A type parameter with no concrete type.
    Generic(String),
    RawPointer,
    /// A type the ABI has no form for yet, by its path.
    Opaque(String),
}

impl Shape {
    /// Whether the shape names the type parameter `name`.
    pub fn mentions_generic(&self, name: &str) -> bool {
        match self {
            Shape::Generic(generic) => generic == name,
            Shape::Ref { inner, .. }
            | Shape::Slice(inner)
            | Shape::Array(inner, _)
            | Shape::Vec(inner)
            | Shape::Option(inner)
            | Shape::Shared(inner)
            | Shape::Future(inner)
            | Shape::Iter(inner) => inner.mentions_generic(name),
            Shape::Result(ok, error) | Shape::Map(ok, error) => {
                ok.mentions_generic(name) || error.mentions_generic(name)
            }
            Shape::Tuple(items) => items.iter().any(|item| item.mentions_generic(name)),
            Shape::Callback { params, output, .. } => {
                params.iter().any(|param| param.mentions_generic(name))
                    || output.mentions_generic(name)
            }
            _ => false,
        }
    }

    /// The shape behind references and shared pointers.
    pub fn behind_pointers(&self) -> &Shape {
        match self {
            Shape::Ref { inner, .. } | Shape::Shared(inner) => inner.behind_pointers(),
            other => other,
        }
    }

    /// Visits the shape and every shape inside it.
    pub fn visit<'a>(&'a self, visit: &mut impl FnMut(&'a Shape)) {
        visit(self);
        match self {
            Shape::Ref { inner, .. }
            | Shape::Slice(inner)
            | Shape::Array(inner, _)
            | Shape::Vec(inner)
            | Shape::Option(inner)
            | Shape::Shared(inner)
            | Shape::Future(inner)
            | Shape::Iter(inner) => inner.visit(visit),
            Shape::Result(ok, error) | Shape::Map(ok, error) => {
                ok.visit(visit);
                error.visit(visit);
            }
            Shape::Tuple(items) => items.iter().for_each(|item| item.visit(visit)),
            Shape::Callback { params, output, .. } => {
                params.iter().for_each(|param| param.visit(visit));
                output.visit(visit);
            }
            _ => {}
        }
    }

    /// The shape as a short text (docs/c-abi-generator.md, section 3): `f64`, `str` (borrowed
    /// text), `string` (owned text), `&T`, `&mut T`, `[T]`, `[T; N]`, `vec<T>`, `option<T>`,
    /// `result<T, E>`, `(A, B)`, `map<K, V>`, `shared<T>`, `class:<path>` (a class behind a
    /// reference), `ref:<path>` (`Ref<Class>`), `weak:<path>`, `enum:<path>`, `data_enum:<path>`,
    /// `struct:<path>`, `interface:<path>`, `Fn(A) -> R` (and `FnMut`, `FnOnce`, `fn`),
    /// `future<T>`, `iter<T>`, `property_key:<kind>`, `event_key`, `generic:<T>`, `raw_pointer`,
    /// `duration`, `unit`, `never`, `opaque:<path>`.
    pub fn text(&self) -> String {
        match self {
            Shape::Unit => "unit".to_string(),
            Shape::Never => "never".to_string(),
            Shape::Prim(name) => name.to_string(),
            Shape::Str => "str".to_string(),
            Shape::String => "string".to_string(),
            Shape::Duration => "duration".to_string(),
            Shape::Ref { mutable, inner } => {
                format!("&{}{}", if *mutable { "mut " } else { "" }, inner.text())
            }
            Shape::Slice(inner) => format!("[{}]", inner.text()),
            Shape::Array(inner, length) => format!("[{}; {length}]", inner.text()),
            Shape::Vec(inner) => format!("vec<{}>", inner.text()),
            Shape::Option(inner) => format!("option<{}>", inner.text()),
            Shape::Result(ok, error) => format!("result<{}, {}>", ok.text(), error.text()),
            Shape::Tuple(items) => format!(
                "({})",
                items.iter().map(Shape::text).collect::<Vec<_>>().join(", ")
            ),
            Shape::Map(key, value) => format!("map<{}, {}>", key.text(), value.text()),
            Shape::Shared(inner) => format!("shared<{}>", inner.text()),
            Shape::Class { path, by } => format!(
                "{}:{path}",
                match by {
                    ClassUse::Ref => "ref",
                    ClassUse::Weak => "weak",
                    ClassUse::Object => "class",
                }
            ),
            Shape::Enum(path) => format!("enum:{path}"),
            Shape::DataEnum(path) => format!("data_enum:{path}"),
            Shape::Struct(path) => format!("struct:{path}"),
            Shape::Interface(path) => format!("interface:{path}"),
            Shape::Callback {
                kind,
                params,
                output,
            } => {
                let params = params
                    .iter()
                    .map(Shape::text)
                    .collect::<Vec<_>>()
                    .join(", ");
                match &**output {
                    Shape::Unit => format!("{kind}({params})"),
                    output => format!("{kind}({params}) -> {}", output.text()),
                }
            }
            Shape::Future(output) => format!("future<{}>", output.text()),
            Shape::Iter(item) => format!("iter<{}>", item.text()),
            Shape::PropertyKey(kind) => format!("property_key:{kind}"),
            Shape::EventKey(_) => "event_key".to_string(),
            Shape::Generic(name) => format!("generic:{name}"),
            Shape::RawPointer => "raw_pointer".to_string(),
            Shape::Opaque(path) => format!("opaque:{path}"),
        }
    }

    /// The shape in a file of the model: its text.
    pub fn to_json(&self) -> Json {
        Json::Str(self.text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_read_as_short_texts() {
        let shape = Shape::Option(Box::new(Shape::Class {
            path: "ferroui_controls::Button".to_string(),
            by: ClassUse::Ref,
        }));
        assert_eq!(shape.text(), "option<ref:ferroui_controls::Button>");
        let callback = Shape::Callback {
            kind: "Fn",
            params: vec![Shape::Ref {
                mutable: false,
                inner: Box::new(Shape::Str),
            }],
            output: Box::new(Shape::Prim("bool")),
        };
        assert_eq!(callback.text(), "Fn(&str) -> bool");
    }
}
