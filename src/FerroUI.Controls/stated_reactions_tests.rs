//! What a class states its change handler reacts to (`binding_reactions`, `inherited_reactions`), held against the handler: a property the
//! handler compares with and the statement leaves out would not reach it from a language binding, without a sign of it.

use crate::documents::TextElement;
use crate::presenters::ContentPresenter;
use crate::primitives::TemplatedControlImpl;
use crate::test_support::{boxed_str, string_of, test_scope};
use crate::{Button, ButtonImpl, ContentControlImpl, Control, ControlImpl, StackPanel, TextBox, TextBoxImpl};
use ferroui_base::data::{CompiledBinding, CompiledBindingPathBuilder};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{Layoutable, LayoutableImpl};
use ferroui_base::media::{Brushes, FlowDirection, IBrush};
use ferroui_base::reactive::Subscription;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, ObjectType, Ref,
    StyledElement, StyledElementImpl, Visual, VisualImpl,
};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Accessors whose property has another name than they do.
const NAMES: [(&str, &str); 1] = [("ListViewSelectionMode", "SelectionMode")];

fn sources(folder: &Path, all: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("the folder of the crate").map(|entry| entry.expect("an entry").path()) {
        if entry.is_dir() {
            sources(&entry, all);
        } else if entry.extension().is_some_and(|extension| extension == "rs") {
            all.push(entry);
        }
    }
}

/// `is_drop_down_open` as `IsDropDownOpen`.
fn property_name(accessor: &str) -> String {
    let words = accessor.split('_').filter_map(|word| word.split_at_checked(1));
    let name = words.map(|(first, rest)| first.to_uppercase() + rest).collect::<String>();
    NAMES.iter().find(|(own, _)| *own == name).map_or(name, |(_, registered)| (*registered).into())
}

/// The names between quotes that begin as those of properties do.
fn quoted(text: &str) -> impl Iterator<Item = &str> {
    let is_name = |text: &&str| text.starts_with(|first: char| first.is_ascii_uppercase()) && text.chars().all(|letter| letter.is_ascii_alphanumeric());
    text.split('"').skip(1).step_by(2).filter(is_name)
}

/// The properties a handler compares with: `== Self::text_property()`, and the names it matches.
fn compared(handler: &str) -> Vec<String> {
    let code: String = handler.lines().filter(|line| !line.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    let accessors = code.split("== ").skip(1).filter_map(|rest| {
        let path = rest.split_once("_property()")?.0;
        let is_path = path.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_' || letter == ':');
        path.rsplit("::").next().filter(|_| is_path).map(property_name)
    });
    accessors.chain(quoted(&code).map(Into::into)).collect()
}

/// The names of the properties that a source registers as inherited ones: the last name before each `.inherits(true)`.
fn inherited(source: &str) -> Vec<&str> {
    let mut before = 0;
    let places = source.match_indices(".inherits(true)").map(|(at, _)| &source[std::mem::replace(&mut before, at)..at]);
    places.filter_map(|text| quoted(text).last()).collect()
}

/// A class that states that it does nothing with an inherited value has a handler that compares with none: neither by its name nor by its accessor. One that
/// has a property of its own with such a name, which does not inherit, is no exception as long as the handler compares by the accessor of the class.
#[test]
fn a_class_without_inherited_reactions_compares_with_no_inherited_property() {
    let mut files = Vec::new();
    sources(Path::new(env!("CARGO_MANIFEST_DIR")), &mut files);
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../FerroUI.Base"), &mut files);
    files.retain(|file| !file.iter().rev().take(3).any(|part| part.to_string_lossy().contains("test")));
    let sources: Vec<_> = files.iter().map(|file| std::fs::read_to_string(file).expect("a source")).collect();
    let names: Vec<&str> = sources.iter().flat_map(|source| inherited(source)).collect();
    for known in ["DataContext", "FlowDirection", "FontSize", "Foreground", "ActualThemeVariant", "UseLayoutRounding", "MaxLines", "Cursor"] {
        assert!(names.contains(&known), "{known} inherits");
    }
    let mut stated = 0;
    for (file, source) in files.iter().zip(&sources) {
        for block in source.split("ferro_overrides! { impl FerroObjectImpl for ").skip(1) {
            let block = block.split("\n} }").next().unwrap_or_default();
            let Some((_, rest)) = block.split_once("inherited_reactions: ferroui_base::InheritedReactions::") else { continue };
            let reacts: &[&str] = match rest.split(';').next() {
                Some("NONE") => &[],
                Some("LAYOUT_ROUNDING") => &["UseLayoutRounding"],
                _ => continue,
            };
            let class = block.split(' ').next().unwrap_or_default();
            let handler = rest.split_once("fn on_property_changed(").expect("a statement is of a handler").1.split("\n    }").next().unwrap_or_default();
            let code: String = source.split_whitespace().collect();
            for name in compared(handler).iter().filter(|name| names.contains(&name.as_str()) && !reacts.contains(&name.as_str())) {
                let is_own = ["register", "register_with"].iter().any(|how| code.contains(&format!("FerroProperty::{how}::<{class},_>(\"{name}\"")));
                let is_by_name = quoted(handler).any(|quoted| quoted == name);
                assert!(is_own && !is_by_name && !inherited(source).contains(&name.as_str()), "{}: {class} reacts to {name}, which inherits", file.display());
            }
            stated += 1;
        }
    }
    assert!(stated >= 28, "{stated} classes with such a statement were found");
}

#[test]
fn a_statement_names_all_that_the_handler_compares_with() {
    let mut files = Vec::new();
    sources(Path::new(env!("CARGO_MANIFEST_DIR")), &mut files);
    let mut stated = 0;
    for file in files {
        let source = std::fs::read_to_string(&file).expect("a source");
        for block in source.split("ferro_overrides! { impl FerroObjectImpl for ").skip(1) {
            let block = block.split("\n} }").next().unwrap_or_default();
            // The names are those of the properties; a class that uses the list of a layer has its own check (`PropertyChangeHandler`).
            // The last one before the handlers: one of inherited values alone may stand before one of all properties.
            let Some((statements, rest)) = block.split_once("_reactions: ").and_then(|(_, rest)| rest.split_once(";\n\n")) else { continue };
            let statement = statements.rsplit("_reactions: ").next().unwrap_or(statements);
            if statement.contains("PropertyChangeHandler") {
                continue;
            }
            let handler = rest.split_once("fn on_property_changed(").expect("a statement is of a handler").1.split("\n    }").next().unwrap_or_default();
            let names: Vec<&str> = quoted(statement).collect();
            for name in compared(handler) {
                assert!(names.contains(&name.as_str()), "{}: the handler looks at {name}, which its statement does not name", file.display());
            }
            stated += 1;
        }
    }
    assert!(stated >= 30, "{stated} classes with a statement were found");
}

/// The inherited properties of the tests below, as `hear` keeps their names: in the order of the alphabet.
fn inherited_properties() -> [&'static FerroProperty; 5] {
    [
        StyledElement::data_context_property().as_property(),
        Visual::flow_direction_property().as_property(),
        TextElement::font_size_property().as_property(),
        TextElement::foreground_property().as_property(),
        Layoutable::use_layout_rounding_property().as_property(),
    ]
}

ferroui_base::ferro_thread_local! {
    static HEARD: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn hear(change: &FerroPropertyChangedEventArgs<'_>) {
    if inherited_properties().iter().any(|property| *property == change.property()) {
        HEARD.with_borrow_mut(|heard| heard.push(change.property().name().to_string()));
    }
}

/// Gives a panel a new value of each of the inherited properties. An odd turn gives none its default value.
fn change_all(panel: &StackPanel, turn: usize) {
    let is_odd = turn % 2 == 1;
    let foreground: Rc<dyn IBrush> = if is_odd { Brushes::red() } else { Brushes::blue() };
    panel.set_data_context(boxed_str(&format!("context {turn}")));
    panel.set_flow_direction(if is_odd { FlowDirection::RightToLeft } else { FlowDirection::LeftToRight });
    TextElement::set_font_size_on(panel, 20.0 + turn as f64);
    TextElement::set_foreground_on(panel, Some(foreground));
    panel.set_use_layout_rounding(!is_odd);
}

/// The values of an element: the text of its data context, and the address of its brush.
fn values(element: &Control) -> (Option<String>, FlowDirection, f64, Option<*const ()>, bool) {
    let foreground = element.get_value(TextElement::foreground_property());
    (
        element.data_context().as_ref().and_then(string_of),
        element.get_value(Visual::flow_direction_property()),
        element.get_value(TextElement::font_size_property()),
        foreground.as_ref().map(|brush| Rc::as_ptr(brush).cast::<()>()),
        element.use_layout_rounding(),
    )
}

/// The element comes under a parent that has all values, the values change there, and it leaves: `check` runs after each.
fn come_change_and_leave(element: &Ref<Control>, mut check: impl FnMut(&str)) {
    let panel = StackPanel::new();
    change_all(&panel, 1);
    panel.children().add(element.clone());
    assert_eq!(values(&panel), values(element));
    check("comes");
    for turn in 2..5 {
        change_all(&panel, turn);
        assert_eq!(values(&panel), values(element));
        check("has other values above it");
    }
    change_all(&panel, 5);
    check("has other values above it");
    panel.children().clear();
    assert_eq!(values(&StackPanel::new()), values(element));
    check("leaves");
}

/// Each of the five changes is heard once, or none is.
fn hears(element: &Ref<Control>, class: &str, all: bool) {
    let expected: Vec<&str> = if all { inherited_properties().map(FerroProperty::name).to_vec() } else { Vec::new() };
    come_change_and_leave(element, |when| {
        let mut heard = HEARD.with_borrow_mut(std::mem::take);
        heard.sort();
        assert_eq!(expected, heard, "{class} {when}");
    });
}

/// Classes of a program below a control that states that its handler reacts to no inherited value: one that adds nothing, one with a change handler that
/// states nothing, and one below that.
macro_rules! program_classes {
    ($module:ident, $base:ident: $($layer:path),+) => {
        mod $module {
            use super::*;

            #[repr(C)]
            pub struct Plain {
                base: $base,
            }
            ferro_class!(Plain: $base);
            ferro_impl_classes!(Plain: FerroObjectImpl, $($layer),+);

            #[repr(C)]
            pub struct Reacting {
                base: $base,
            }
            ferro_class!(Reacting: $base);
            ferro_impl_classes!(Reacting: $($layer),+);

            #[ferroui_base::ferro_override]
            impl FerroObjectImpl for Reacting {
                fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
                    Self::parent_on_property_changed(this, change);
                    hear(change);
                }
            }

            #[repr(C)]
            pub struct Further {
                base: Reacting,
            }
            ferro_class!(Further: Reacting);
            ferro_impl_classes!(Further: FerroObjectImpl, $($layer),+);

            pub fn plain() -> Ref<Control> {
                instantiate(Plain { base: $base::construct() }).upcast()
            }

            pub fn reacting() -> Ref<Control> {
                instantiate(Reacting { base: $base::construct() }).upcast()
            }

            pub fn further() -> Ref<Control> {
                instantiate(Further { base: Reacting { base: $base::construct() } }).upcast()
            }

            /// A class handler of all five properties.
            pub fn handle_plain() -> Vec<Subscription> {
                handle::<Plain>()
            }
        }
    };
}

program_classes!(button, Button: StyledElementImpl, VisualImpl, LayoutableImpl, InteractiveImpl, InputElementImpl, ControlImpl, TemplatedControlImpl, ContentControlImpl, ButtonImpl);
program_classes!(text_box, TextBox: StyledElementImpl, VisualImpl, LayoutableImpl, InteractiveImpl, InputElementImpl, ControlImpl, TemplatedControlImpl, TextBoxImpl);
program_classes!(presenter, ContentPresenter: StyledElementImpl, VisualImpl, LayoutableImpl, InteractiveImpl, InputElementImpl, ControlImpl);

fn handle<T: ObjectType>() -> Vec<Subscription> {
    inherited_properties().iter().map(|property| property.changed().add_class_handler::<T>(|_, change| hear(change))).collect()
}

/// A class that states nothing about its handler is told every inherited change, also below a class that states that it reacts to none.
#[test]
fn a_handler_without_a_statement_hears_every_inherited_change() {
    let _scope = test_scope();
    hears(&button::reacting(), "a class below Button", true);
    hears(&button::further(), "a class two below Button", true);
    hears(&text_box::reacting(), "a class below TextBox", true);
    hears(&text_box::further(), "a class two below TextBox", true);
    hears(&presenter::reacting(), "a class below ContentPresenter", true);
    hears(&presenter::further(), "a class two below ContentPresenter", true);
}

/// A handler of a property for a class is told every change on the class and on those below it, and none on another.
#[test]
fn a_class_handler_hears_every_inherited_change() {
    let _scope = test_scope();
    let controls: [(&str, Ref<Control>, Ref<Control>); 3] = [
        ("Button", Button::new().upcast(), button::plain()),
        ("TextBox", TextBox::new().upcast(), text_box::plain()),
        ("ContentPresenter", ContentPresenter::new().upcast(), presenter::plain()),
    ];
    let of_the_class: [fn() -> Vec<Subscription>; 3] = [handle::<Button>, handle::<TextBox>, handle::<ContentPresenter>];
    let of_the_one_below: [fn() -> Vec<Subscription>; 3] = [button::handle_plain, text_box::handle_plain, presenter::handle_plain];
    for (index, (class, control, below)) in controls.iter().enumerate() {
        hears(control, class, false);
        hears(below, class, false);
        let handlers = of_the_class[index]();
        hears(control, class, true);
        hears(below, class, true);
        hears(&controls[(index + 1) % 3].1, "another class", false);
        drop(handlers);
        let handlers = of_the_one_below[index]();
        hears(control, class, false);
        hears(below, class, true);
        drop(handlers);
        hears(below, class, false);
    }
}

/// A listener of an element is told every change on it while it listens, and one of a single property the changes of that one.
#[test]
fn a_listener_hears_every_inherited_change() {
    let _scope = test_scope();
    let elements =
        [Button::new().upcast(), button::plain(), TextBox::new().upcast(), text_box::plain(), ContentPresenter::new().upcast(), presenter::plain()];
    for element in &elements {
        let listener = element.property_changed(hear);
        hears(element, "with a listener", true);
        drop(listener);
        hears(element, "without a listener", false);
        for property in inherited_properties() {
            let listener = element.property_changed_for(property.id(), hear);
            come_change_and_leave(element, |when| assert_eq!([property.name()], *HEARD.with_borrow_mut(std::mem::take), "with a listener of one property {when}"));
            drop(listener);
        }
    }
}

/// Bindings whose source is an inherited value of an element have the value it has: those of another object to each property, and one of the element itself to
/// its data context.
#[test]
fn a_binding_to_an_inherited_value_follows_it() {
    let _scope = test_scope();
    let elements =
        [Button::new().upcast(), button::plain(), TextBox::new().upcast(), text_box::plain(), ContentPresenter::new().upcast(), presenter::plain()];
    for element in &elements {
        let target: Ref<Control> = StackPanel::new().upcast();
        for property in inherited_properties() {
            let path = CompiledBindingPathBuilder::new().ferro_property(property).build();
            target.bind_binding(property, &*CompiledBinding::new(path).with_source(Some(Control::boxed(element.clone()))));
        }
        element.bind_binding(Control::tag_property().as_property(), &*CompiledBinding::new(CompiledBindingPathBuilder::new().build()));
        come_change_and_leave(element, |when| {
            assert_eq!(values(element), values(&target), "the element {when}");
            assert_eq!(element.data_context().as_ref().and_then(string_of), element.tag().as_ref().and_then(string_of), "the element {when}");
        });
    }
}
