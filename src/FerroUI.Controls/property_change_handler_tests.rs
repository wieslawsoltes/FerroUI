//! The properties `Control` names for its `on_property_changed` (`PropertyChangeHandler`,
//! desktop-performance.md section 9.59).

use crate::{Border, Control, ControlImpl, TextBlock};
use ferroui_base::input::{InputElement, InputElementImpl};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{Layoutable, LayoutableImpl};
use ferroui_base::styling::ControlTheme;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_overrides, ferro_property, instantiate, AttachedProperty, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, PropertyChangeHandler as Handler, Rect, Ref, Size, StyledElement, StyledElementImpl, StyledElementImplExt, Visual,
    VisualImpl,
};
use std::cell::RefCell;
use std::rc::Rc;

const HANDLERS: [Handler; 6] = [
    Handler::Animatable,
    Handler::StyledElement,
    Handler::Visual,
    Handler::Layoutable,
    Handler::InputElement,
    Handler::Control,
];

fn handlers_of(property: &'static FerroProperty) -> Vec<Handler> {
    HANDLERS.into_iter().filter(|handler| property.has_change_handler(*handler)).collect()
}

#[test]
fn control_names_the_bounds_for_its_handler_and_no_class_names_a_text() {
    // The first instance of a class runs the static constructors of the class and its bases.
    let _text = TextBlock::new();

    assert_eq!(handlers_of(Visual::bounds_property().as_property()), [Handler::Control]);
    assert!(handlers_of(TextBlock::text_property().as_property()).is_empty());
    assert!(handlers_of(Layoutable::width_property().as_property()).is_empty());
    assert_eq!(
        handlers_of(Visual::is_visible_property().as_property()),
        [Handler::Visual, Handler::Layoutable, Handler::InputElement]
    );
}

#[test]
fn a_change_of_the_bounds_still_raises_size_changed() {
    let target = Border::new();
    let sizes = Rc::new(RefCell::new(Vec::new()));
    let seen = sizes.clone();
    let _token = target.size_changed(move |_, e| {
        seen.borrow_mut().push((e.previous_size(), e.new_size()));
    });

    target.measure(Size::new(100.0, 50.0));
    target.arrange(Rect::new(0.0, 0.0, 100.0, 50.0));
    assert_eq!(*sizes.borrow(), [(Size::new(0.0, 0.0), Size::new(100.0, 50.0))]);

    // The same size at another position is a change of the bounds and no change of the size.
    target.arrange(Rect::new(10.0, 20.0, 100.0, 50.0));
    assert_eq!(sizes.borrow().len(), 1);

    target.arrange(Rect::new(10.0, 20.0, 60.0, 50.0));
    assert_eq!(
        *sizes.borrow(),
        [(Size::new(0.0, 0.0), Size::new(100.0, 50.0)), (Size::new(100.0, 50.0), Size::new(60.0, 50.0))]
    );
}

ferroui_base::ferro_thread_local! {
    /// Who heard of a change, and whether the element is visible then, where it is known.
    static HEARD: RefCell<Vec<(&'static str, Option<bool>)>> = const { RefCell::new(Vec::new()) };
}

fn heard(who: &'static str, element: &StyledElement) {
    let visible = element.downcast_ref::<Visual>().map(Visual::is_effectively_visible);
    HEARD.with(|heard| heard.borrow_mut().push((who, visible)));
}

/// A property none of the classes of the framework reacts to.
struct Other;

impl Other {
    ferro_property!(
        pub fn number_property() -> AttachedProperty<f64> {
            FerroProperty::register_attached::<Border, StyledElement, _>("HeardNumber", 0.0)
        }
    );
}

fn is_heard(change: &FerroPropertyChangedEventArgs<'_>) -> bool {
    [StyledElement::theme_property().as_property(), Visual::is_visible_property().as_property(), Other::number_property().as_property()]
        .contains(&change.property())
}

/// Classes of a program on a class of the framework: one that overrides `on_property_changed`, one that derives from it and does so too, and one that does not
/// call its base class.
macro_rules! classes_of_a_program {
    ($level:ident: $lower:ident $upper:ident $alone:ident $(, $trait_:ident)*) => {
        #[repr(C)]
        struct $lower {
            base: $level,
        }
        ferro_class!($lower: $level);
        $(ferro_impl_classes!($lower: $trait_);)*

        ferro_overrides! { impl FerroObjectImpl for $lower {
            fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
                if is_heard(change) {
                    heard("lower before", this);
                }
                Self::parent_on_property_changed(this, change);
                if is_heard(change) {
                    heard("lower after", this);
                }
            }
        } }

        ferro_overrides! { impl StyledElementImpl for $lower {
            fn on_control_theme_changed(this: &Self) {
                heard("theme", this);
                Self::parent_on_control_theme_changed(this);
            }
        } }

        #[repr(C)]
        struct $upper {
            base: $lower,
        }
        ferro_class!($upper: $lower);
        ferro_impl_classes!($upper: StyledElementImpl $(, $trait_)*);

        ferro_overrides! { impl FerroObjectImpl for $upper {
            fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
                if is_heard(change) {
                    heard("upper before", this);
                }
                Self::parent_on_property_changed(this, change);
                if is_heard(change) {
                    heard("upper after", this);
                }
            }
        } }

        #[repr(C)]
        struct $alone {
            base: $lower,
        }
        ferro_class!($alone: $lower);
        ferro_impl_classes!($alone: StyledElementImpl $(, $trait_)*);

        ferro_overrides! { impl FerroObjectImpl for $alone {
            fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
                if is_heard(change) {
                    heard("alone", this);
                }
            }
        } }

        impl $lower {
            fn all() -> [(&'static str, Ref<StyledElement>); 3] {
                let lower = || $lower { base: $level::construct() };
                [
                    ("lower", instantiate(lower()).upcast()),
                    ("upper", instantiate($upper { base: lower() }).upcast()),
                    ("alone", instantiate($alone { base: lower() }).upcast()),
                ]
            }
        }
    };
}

classes_of_a_program!(StyledElement: HearsStyled HearsStyledToo HearsStyledAlone);
classes_of_a_program!(Visual: HearsVisual HearsVisualToo HearsVisualAlone, VisualImpl);
classes_of_a_program!(Layoutable: HearsLayout HearsLayoutToo HearsLayoutAlone, VisualImpl, LayoutableImpl);
classes_of_a_program!(InputElement: HearsInput HearsInputToo HearsInputAlone, VisualImpl, LayoutableImpl, InteractiveImpl, InputElementImpl);
classes_of_a_program!(Control: HearsControl HearsControlToo HearsControlAlone, VisualImpl, LayoutableImpl, InteractiveImpl, InputElementImpl, ControlImpl);

/// A class of a program hears every change, whether a class of the framework reacts to it or not, and what those do is done between the call of its base class
/// and the return from it. It is not done where a class does not call its base class.
#[test]
fn a_class_of_a_program_hears_every_change_at_every_level() {
    let levels = [HearsStyled::all(), HearsVisual::all(), HearsLayout::all(), HearsInput::all(), HearsControl::all()];
    for (kind, element) in levels.iter().flatten() {
        let name = element.get_type().name();
        let around = |inner: &[(&'static str, Option<bool>)], (before, after): (Option<bool>, Option<bool>)| {
            let mut all = vec![("lower before", before)];
            all.extend_from_slice(inner);
            all.push(("lower after", after));
            match *kind {
                "alone" => vec![("alone", before)],
                "upper" => [vec![("upper before", before)], all, vec![("upper after", after)]].concat(),
                _ => all,
            }
        };
        let told = || HEARD.with(RefCell::take);
        let visible = element.downcast_ref::<Visual>().map(|_| true);
        assert!(told().is_empty(), "{name}");

        element.set_value(Other::number_property(), 1.0);
        assert_eq!(told(), around(&[], (visible, visible)), "{name}: a property no class reacts to");

        element.set_theme(Some(ControlTheme::with_target_type(element.get_type())));
        assert_eq!(told(), around(&[("theme", visible)], (visible, visible)), "{name}: one that `StyledElement` reacts to");

        if let Some(visual) = element.downcast_ref::<Visual>() {
            visual.set_is_visible(false);
            assert_eq!(told(), around(&[], (Some(true), Some(false))), "{name}: one that three classes react to");
        }
    }
}
