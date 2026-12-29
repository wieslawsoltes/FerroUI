//! What the setters of a style give, and values beside them.

use crate::harness::{Case, Run};
use crate::scene::{style, Scene, Theme};
use ferroui_base::data::BindingBase;
use ferroui_base::layout::Layoutable;
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Color, IBrush};
use ferroui_base::reactive::Observable;
use ferroui_base::styling::{ITemplate, Selectors, Setter};
use ferroui_base::{BoxedValue, Ref, Visual};
use ferroui_controls::{Border, StackPanel, TextBlock};
use ferroui_markup_xaml::markup_extensions::DynamicResourceExtension;
use std::rc::Rc;

struct Opacity;

impl ITemplate for Opacity {
    fn build(&self) -> BoxedValue {
        Rc::new(0.5_f64)
    }
}

const COUNT: usize = 1_000;

fn borders(styles: Vec<(Option<&str>, Vec<Rc<Setter>>)>) -> (Rc<Scene>, Rc<Vec<Ref<Border>>>) {
    let scene = Scene::new(Theme::None);
    scene.root.resources().add("Accent", Some(Rc::new(0.5_f64) as BoxedValue));
    for (class, setters) in styles {
        let selector = Selectors::of_type::<Border>();
        scene.root.styles().add(&style(class.map_or(selector.clone(), |class| selector.class(class)), setters));
    }
    let borders: Vec<_> = (0..COUNT).map(|_| Border::new()).collect();
    let panel = StackPanel::new();
    borders.iter().for_each(|border| { panel.children().add(border); });
    scene.panel.children().add(&panel);
    scene.lay_out();
    (scene, Rc::new(borders))
}

fn attach(setters: Vec<Rc<Setter>>) -> Case {
    let (scene, borders) = borders(vec![(None, setters)]);
    let off = borders.clone();
    Case::new(
        COUNT,
        move || {
            scene.lay_out();
            off.iter().for_each(|border| border.invalidate_styles(false));
        },
        move || borders.iter().for_each(|border| { border.apply_styling(); }),
    )
}

fn opacity(value: f64) -> Rc<Setter> {
    Setter::new(Visual::opacity_property(), value)
}

/// A step over all borders, after another one that brings them to where it begins.
fn step(back: impl Fn(&Border) + 'static, change: impl Fn(&Border) + 'static) -> Case {
    let (scene, borders) = borders(vec![(None, vec![opacity(0.5)]), (Some("a"), vec![opacity(0.6)]), (Some("b"), vec![opacity(0.7)])]);
    let before = borders.clone();
    Case::new(
        COUNT,
        move || {
            before.iter().for_each(|border| back(border));
            scene.lay_out();
        },
        move || borders.iter().for_each(|border| change(border)),
    )
}

fn dynamic(property: &'static ferroui_base::FerroProperty) -> Rc<Setter> {
    let key: BoxedValue = Rc::new("Accent".to_string());
    let resource: Rc<dyn BindingBase> = DynamicResourceExtension::with_resource_key(Some(key));
    Setter::new_binding_base(property, resource)
}

/// The resource that 1,000 borders take by a dynamic resource is given another value.
fn resource_changed() -> Case {
    let (scene, _borders) = borders(vec![(None, vec![dynamic(Visual::opacity_property().as_property())])]);
    let root = scene.root.clone();
    Case::new(
        COUNT,
        move || {
            scene.root.resources().set("Accent", Some(Rc::new(0.5_f64) as BoxedValue));
            scene.lay_out();
        },
        move || root.resources().set("Accent", Some(Rc::new(0.6_f64) as BoxedValue)),
    )
}

/// A style with an animation, applied to 1,000 borders: its animation waits for the clock.
fn animated() -> Case {
    use ferroui_base::animation::{Animation, KeyFrame, SignedDuration};
    let animation = Animation::new();
    animation.set_duration(SignedDuration::from_seconds(1.0));
    for (time, value) in [(0.0, 1.0_f64), (1.0, 0.0)] {
        animation.children().add(KeyFrame::with_key_time(
            SignedDuration::from_seconds(time),
            [Setter::new(Visual::opacity_property(), value) as _],
        ));
    }
    let scene = Scene::new(Theme::None);
    let animated = style(Selectors::of_type::<Border>(), vec![Setter::new(Layoutable::min_width_property(), 1.0)]);
    animated.add_animation(&animation);
    scene.root.styles().add(&animated);
    let borders: Rc<Vec<_>> = Rc::new((0..COUNT).map(|_| Border::new()).collect());
    let panel = StackPanel::new();
    borders.iter().for_each(|border| { panel.children().add(border); });
    scene.panel.children().add(&panel);
    scene.lay_out();
    let off = borders.clone();
    Case::new(
        COUNT,
        move || {
            scene.lay_out();
            off.iter().for_each(|border| border.invalidate_styles(false));
        },
        move || borders.iter().for_each(|border| { border.apply_styling(); }),
    )
}

/// A style of the window gives a panel a font size, which 1,000 texts inherit.
fn inherited() -> Case {
    let scene = Scene::new(Theme::None);
    let size = Setter::new(ferroui_controls::documents::TextElement::font_size_property(), 20.0);
    scene.root.styles().add(&style(Selectors::of_type::<StackPanel>().class("large"), vec![size]));
    let panel = StackPanel::new();
    for _ in 0..COUNT {
        panel.children().add(&TextBlock::new());
    }
    scene.panel.children().add(&panel);
    scene.lay_out();
    let before = panel.clone();
    Case::new(
        COUNT,
        move || {
            before.classes().remove("large");
            scene.lay_out();
        },
        move || panel.classes().add("large"),
    )
}

pub fn run(run: &Run) {
    run.case("value: by two numbers", || attach(vec![opacity(0.5), Setter::new(Layoutable::min_width_property(), 1.0)]));
    run.case("value: by a brush", || {
        let brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_uint32(0xFF1E40AF)));
        attach(vec![Setter::new(Border::background_property(), Some(brush))])
    });
    run.case("value: by a binding", || {
        let value: BoxedValue = Rc::new(0.5_f64);
        attach(vec![Setter::new_binding(Visual::opacity_property(), Observable::single_value(value))])
    });
    run.case("value: by a template", || attach(vec![Setter::new_template(Visual::opacity_property(), Rc::new(Opacity))]));
    run.case("value: by a dynamic resource", || {
        let key: BoxedValue = Rc::new("Accent".to_string());
        let resource: Rc<dyn BindingBase> = DynamicResourceExtension::with_resource_key(Some(key));
        attach(vec![Setter::new_binding_base(Visual::opacity_property().as_property(), resource)])
    });
    run.case("value: by four dynamic resources", || {
        let properties = [Visual::opacity_property().as_property(), Layoutable::min_width_property().as_property(), Layoutable::min_height_property().as_property(), Layoutable::max_width_property().as_property()];
        attach(properties.into_iter().map(dynamic).collect())
    });
    run.case("value: a dynamic resource changed under 1,000", resource_changed);
    run.case("value: by a style with an animation", animated);
    run.case("value: an inherited one, 1,000 texts below", inherited);
    run.case("local: a value over a style", || {
        step(|border| border.clear_value(Visual::opacity_property()), |border| border.set_opacity(0.9))
    });
    run.case("local: cleared", || step(|border| border.set_opacity(0.9), |border| border.clear_value(Visual::opacity_property())));
    run.case("local: a current value over a style", || {
        step(
            |border| {
                border.classes().add("a");
                border.classes().remove("a");
            },
            |border| border.set_current_value(Visual::opacity_property(), 0.9),
        )
    });
    run.case("two styles: the stronger after the weaker", || {
        step(
            |border| border.classes().remove_all(["a", "b"]),
            |border| {
                border.classes().add("a");
                border.classes().add("b");
                border.classes().remove("b");
                border.classes().remove("a");
            },
        )
    });
    run.case("two styles: the weaker after the stronger", || {
        step(
            |border| border.classes().remove_all(["a", "b"]),
            |border| {
                border.classes().add("b");
                border.classes().add("a");
                border.classes().remove("a");
                border.classes().remove("b");
            },
        )
    });
}
