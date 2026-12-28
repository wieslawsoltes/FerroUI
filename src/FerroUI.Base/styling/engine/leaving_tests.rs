//! What an element that leaves a tree asks memory for. Its styles go, and with those of a panel that leaves with it goes all that the engine knows of
//! them: nobody goes that way again, and what is made for it is made each time.

use crate::layout::Layoutable;
use crate::property_store::undisturbed;
use crate::reactive::{IObserver, LightweightSubject};
use crate::styling::bench::harness::asked_by;
use crate::styling::test_support::*;
use crate::styling::{ControlTheme, Selectors, Setter, Style};
use crate::*;
use std::rc::Rc;

/// A panel with a style of its own, as a template has that brings styles, and an element with that style and a theme: a value of the style follows a
/// source, and a rule of the theme asks for a value of the element.
struct Part {
    panel: Ref<TestPanel>,
    element: Ref<Class1>,
}

impl Part {
    fn new(theme: &Ref<ControlTheme>, source: &LightweightSubject<BoxedValue>) -> Self {
        let (panel, element) = (TestPanel::new(), Class1::new());
        let style = Style::with_selector(Selectors::of_type_info(None, Class1::TYPE));
        style.add_setter(Setter::new_binding(Visual::opacity_property().as_property(), Rc::new(source.clone())));
        panel.styles().add(&style);
        element.set_theme(theme);
        element.set_foo("one");
        panel.add_child(&element);
        Self { panel, element }
    }

    fn values(&self) -> (f64, f64, f64) {
        (self.element.min_width(), self.element.double(), self.element.opacity())
    }
}

#[test]
fn an_element_that_leaves_the_styles_of_one_panel_asks_for_few_blocks() {
    undisturbed(0, || {
        let root = TestRoot::new();
        let outer = TestPanel::new();
        set_child(&root, &outer);
        let theme = ControlTheme::for_type::<Class1>();
        theme.add_setter(Setter::new(Layoutable::min_width_property(), 5.0));
        let nested = Style::with_selector(Selectors::property_equals(Some(Selectors::nesting(None)), Class1::foo_property(), "one".to_string()));
        nested.add_setter(Setter::new(Class1::double_property(), 7.0));
        theme.children().add(nested);
        let source = LightweightSubject::<BoxedValue>::new();
        let leaves = || {
            let part = Part::new(&theme, &source);
            outer.add_child(&part.panel);
            source.on_next(Rc::new(0.5));
            assert_eq!(part.values(), (5.0, 7.0, 0.5));
            let taken = asked_by(|| outer.remove_child(&part.panel));
            // The theme stays, and its rule goes on.
            assert_eq!(part.values(), (5.0, 7.0, 1.0));
            part.element.set_foo("two");
            assert_eq!(part.values(), (5.0, 0.0, 1.0));
            taken
        };
        leaves();
        let taken = leaves();
        assert!(taken.0 <= MOST.0 && taken.1 <= MOST.1, "{} blocks with {} bytes", taken.0, taken.1);
    });
}

/// The blocks and the bytes of the test above.
const MOST: (u64, u64) = (7, if cfg!(feature = "language-binding") { 870 } else { 846 });
