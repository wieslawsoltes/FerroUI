//! One read of a property of an element, across ten thousand elements of one of the common
//! classes (section 9.107 of `docs/porting/desktop-performance.md`):
//!
//! - `inherited_held`: the font size, which the panel above the elements holds, kept by the store
//!   of each element between two changes of the tree;
//! - `local_value`: `Opacity`, set on each element beside the other values it holds;
//! - `unset_beside_values`: `Tag`, never set: the values of the element are looked through and the
//!   default is read.
//!
//! `ControlRead` reads borders only. A read that leaves an element for the buffers of its value
//! store depends on how far apart the elements are in memory, which is the allocator block of
//! their class: these read every class that a tree of the default themes is made of most, so a
//! class that leaves its block shows here.
//!
//! The elements are the children of one panel, shown and laid out. Each invocation reads the
//! property of every element once.

use crate::harness::Registry;
use crate::trees::fixture::Fixture;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::documents::TextElement;
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::{Border, Button, Control, Grid, StackPanel, TextBlock};

/// The elements of an invocation.
const OBJECTS: usize = 10_000;

pub struct ElementRead {
    _fixture: Fixture,
    elements: Vec<Ref<Control>>,
}

/// The classes, each with what makes one element of it.
const CLASSES: [(&str, fn() -> Ref<Control>); 5] = [
    ("Border", || Border::new().upcast()),
    ("TextBlock", || {
        let text = TextBlock::new();
        text.set_text(Some("text"));
        text.upcast()
    }),
    ("ContentPresenter", || ContentPresenter::new().upcast()),
    ("Button", || Button::new().upcast()),
    ("Grid", || Grid::new().upcast()),
];

impl ElementRead {
    /// `OBJECTS` elements of `make` in a panel that holds a font size, each with a size, a margin
    /// and an opacity of its own, shown and laid out.
    fn new(make: fn() -> Ref<Control>) -> Self {
        let fixture = Fixture::new();
        let panel = StackPanel::new();
        TextElement::set_font_size_on(&panel, 20.0);
        let elements: Vec<Ref<Control>> = (0..OBJECTS)
            .map(|_| {
                let element = make();
                element.set_width(10.0);
                element.set_height(4.0);
                element.set_margin(Thickness::uniform(1.0));
                element.set_opacity(0.5);
                panel.children().add(&element);
                element
            })
            .collect();
        fixture.show(Some(&panel.upcast()));
        fixture.lay_out();
        Self { _fixture: fixture, elements }
    }

    fn sum(&self, read: impl Fn(&Ref<Control>) -> f64) -> f64 {
        self.elements.iter().map(read).sum()
    }

    fn inherited_held(&mut self) -> f64 {
        self.sum(|element| TextElement::get_font_size(element))
    }

    fn local_value(&mut self) -> f64 {
        self.sum(|element| element.opacity())
    }

    fn unset_beside_values(&mut self) -> f64 {
        self.sum(|element| if element.tag().is_some() { 1.0 } else { 0.0 })
    }
}

type Body = fn(&mut ElementRead) -> f64;

const READERS: [(&str, Body); 3] = [
    ("inherited_held", ElementRead::inherited_held),
    ("local_value", ElementRead::local_value),
    ("unset_beside_values", ElementRead::unset_beside_values),
];

pub fn register(registry: &mut Registry) {
    let mut class = registry.class("property_subsystem", "ElementRead").min_iteration_time(200);
    for (name, body) in READERS {
        for (class_name, make) in CLASSES {
            class
                .benchmark(name, format!("Class={class_name}, Objects={OBJECTS}"), move || ElementRead::new(make), body)
                .operations_per_invoke(OBJECTS as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn smoke() {
        crate::harness::smoke_class(super::register, "ElementRead");
    }
}
