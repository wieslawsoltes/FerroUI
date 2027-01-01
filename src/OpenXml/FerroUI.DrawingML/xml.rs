//! Reading and writing the attributes and children of DrawingML elements.

use ferroui_openxml::{units, Element, Ns, SmallStr};
use std::fmt::Display;
use std::sync::Arc;

/// A simple type whose values are names.
pub trait Named: Copy + Sized + 'static {
    /// The values with their names in the markup.
    const NAMES: &'static [(Self, &'static str)];

    fn from_name(name: &str) -> Option<Self> {
        Self::NAMES.iter().find(|(_, known)| *known == name).map(|(value, _)| *value)
    }

    fn name(self) -> &'static str;
}

/// Declares an enumeration whose values are names of the markup.
#[macro_export]
#[doc(hidden)]
macro_rules! named_enum {
    ($(#[$meta:meta])* $vis:vis enum $type:ident { $($(#[$value_meta:meta])* $value:ident = $name:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        $vis enum $type { $($(#[$value_meta])* $value),+ }

        impl $crate::xml::Named for $type {
            const NAMES: &'static [(Self, &'static str)] = &[$(($type::$value, $name)),+];

            fn name(self) -> &'static str {
                match self { $($type::$value => $name),+ }
            }
        }
    };
}
pub use crate::named_enum;

/// The typed attributes of an element.
pub trait ElementExt {
    /// A length in EMU, or another plain integer.
    fn emu(&self, name: &str) -> Option<i64>;
    /// A percentage in thousandths of a percent.
    fn percent(&self, name: &str) -> Option<i32>;
    /// An angle in 60,000ths of a degree, or another integer of 32 bits.
    fn int(&self, name: &str) -> Option<i32>;
    fn flag(&self, name: &str) -> Option<bool>;
    fn named<T: Named>(&self, name: &str) -> Option<T>;
    /// Sets the attribute when there is a value, and removes it when there is none.
    fn put(&mut self, name: &str, value: Option<impl Display>);
    fn put_flag(&mut self, name: &str, value: Option<bool>);
    fn put_named<T: Named>(&mut self, name: &str, value: Option<T>);
    fn push_some(&mut self, child: Option<Element>);
    /// The extension list, to keep what it holds when the element is written again.
    fn extensions(&self) -> Option<Arc<Element>>;
}

impl ElementExt for Element {
    fn emu(&self, name: &str) -> Option<i64> {
        units::emu(self.attr(name)?)
    }

    fn percent(&self, name: &str) -> Option<i32> {
        units::percent(self.attr(name)?)
    }

    fn int(&self, name: &str) -> Option<i32> {
        let text = self.attr(name)?.trim();
        // Some writers put a fraction where the schema has an integer.
        text.parse()
            .ok()
            .or_else(|| text.parse::<f64>().ok().filter(|value| value.is_finite()).map(|value| value as i32))
    }

    fn flag(&self, name: &str) -> Option<bool> {
        self.attr(name).map(|value| units::on_off(Some(value)))
    }

    fn named<T: Named>(&self, name: &str) -> Option<T> {
        T::from_name(self.attr(name)?)
    }

    fn put(&mut self, name: &str, value: Option<impl Display>) {
        match value {
            Some(value) => self.set_attr(Ns::NONE, name, value.to_string()),
            None => {
                self.remove_attr(Ns::NONE, name);
            }
        }
    }

    fn put_flag(&mut self, name: &str, value: Option<bool>) {
        self.put(name, value.map(u8::from));
    }

    fn put_named<T: Named>(&mut self, name: &str, value: Option<T>) {
        self.put(name, value.map(T::name));
    }

    fn push_some(&mut self, child: Option<Element>) {
        if let Some(child) = child {
            self.push(child);
        }
    }

    fn extensions(&self) -> Option<Arc<Element>> {
        self.child_local("extLst").cloned().map(Arc::new)
    }
}

/// Puts `child` in the place of every child of `parent` named in `slot`, in the order the schema
/// gives (`order`), or removes them when there is none. What `order` does not name stays last.
pub fn set_child(parent: &mut Element, order: &[&str], slot: &[&str], child: Option<Element>) {
    use ferroui_openxml::xml::Node;
    let named = |node: &Node, names: &[&str]| match node {
        Node::Element(element) => names.iter().position(|name| element.local == **name),
        Node::Text(_) => None,
    };
    parent.children.retain(|node| named(node, slot).is_none());
    let Some(child) = child else { return };
    let rank = order.iter().position(|name| child.local == **name).unwrap_or(order.len());
    let index = parent
        .children
        .iter()
        .position(|node| matches!(node, Node::Element(_)) && named(node, order).unwrap_or(order.len()) > rank)
        .unwrap_or(parent.children.len());
    parent.children.insert(index, Node::Element(child));
}

/// The value of an extension (`a:ext`) of an extension list, by its identifier.
pub fn extension<'e>(extensions: &'e Element, uri: &str) -> Option<&'e Element> {
    extensions
        .elements()
        .filter(|extension| extension.local == "ext")
        .find(|extension| extension.attr("uri").is_some_and(|known| known.eq_ignore_ascii_case(uri)))?
        .elements()
        .next()
}

/// The relationship an attribute of the relationships namespace names (`r:embed`, `r:id`).
pub(crate) fn relationship(element: &Element, name: &str) -> Option<SmallStr> {
    element.attr_ns(Ns::R, name).filter(|id| !id.is_empty()).map(SmallStr::new)
}

/// An element of the DrawingML namespace.
pub(crate) fn a(local: &str) -> Element {
    Element::new(Ns::A, local)
}

#[cfg(test)]
pub(crate) fn parse(text: &str) -> Element {
    let text = text.replacen(
        ['/', '>', ' '],
        &format!(
            " xmlns:a=\"{}\" xmlns:r=\"{}\"{}",
            Ns::A.uri(),
            Ns::R.uri(),
            &text[text.find(['/', '>', ' ']).unwrap()..][..1]
        ),
        1,
    );
    Element::parse(&text).unwrap()
}
