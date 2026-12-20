//! Selectors that look at more than one element, at a position, a property or a container, and nested ones.

use crate::harness::{Case, Run};
use crate::scene::{style, Scene, Theme};
use ferroui_base::styling::{
    Container, ContainerQuery, ContainerSizing, Selector, Selectors, Setter, Style, StyleQueries, StyleQueryComparisonOperator,
};
use ferroui_base::{Ref, Visual};
use ferroui_controls::{Border, Canvas, Control, StackPanel};
use std::rc::Rc;

const COUNT: usize = 1_000;

fn setters() -> Vec<Rc<Setter>> {
    vec![Setter::new(Visual::opacity_property(), 0.5), Setter::new(Visual::z_index_property(), 2)]
}

/// Borders below `levels` panels, the outermost of class `top`, and one style of the window.
struct Rows {
    scene: Rc<Scene>,
    borders: Rc<Vec<Ref<Border>>>,
    panel: Ref<StackPanel>,
}

impl Rows {
    fn new(levels: usize, count: usize, style: &Ref<Style>) -> Self {
        let scene = Scene::new(Theme::None);
        scene.root.styles().add(style);
        let mut panel = scene.panel.clone();
        for level in 0..levels {
            let next = StackPanel::new();
            if level == 0 {
                next.classes().add("top");
            }
            panel.children().add(&next);
            panel = next;
        }
        let borders: Vec<_> = (0..count).map(|_| Border::new()).collect();
        borders.iter().for_each(|border| { panel.children().add(border); });
        scene.lay_out();
        Self { scene, borders: Rc::new(borders), panel }
    }

    fn restyle(self) -> Case {
        let off = self.borders.clone();
        let (scene, borders) = (self.scene, self.borders);
        Case::new(
            borders.len(),
            move || {
                scene.lay_out();
                off.iter().for_each(|border| border.invalidate_styles(false));
            },
            move || borders.iter().for_each(|border| { border.apply_styling(); }),
        )
    }
}

fn border() -> Selector {
    Selectors::of_type::<Border>()
}

/// A change of the children of a panel whose children have stripes, and back.
fn striped(change: impl Fn(&StackPanel, &[Ref<Border>]) + 'static, back: impl Fn(&StackPanel, &[Ref<Border>]) + 'static) -> Case {
    let rows = Rows::new(1, COUNT, &style(border().nth_child(2, 1), setters()));
    let more: Rc<Vec<Ref<Border>>> = Rc::new((0..100).map(|_| Border::new()).collect());
    let before = (rows.panel.clone(), more.clone());
    let scene = rows.scene;
    let is_first = std::cell::Cell::new(true);
    Case::new(
        COUNT,
        move || {
            if !is_first.replace(false) {
                back(&before.0, &before.1);
            }
            scene.lay_out();
        },
        move || change(&rows.panel, &more),
    )
}

fn container() -> Case {
    let scene = Scene::new(Theme::None);
    let query = ContainerQuery::with_query_fn(|query| StyleQueries::width(query, StyleQueryComparisonOperator::GreaterThanOrEquals, 500.0), None);
    query.children().add(&style(border(), setters()));
    scene.root.styles().add(&query);
    let host = Border::new();
    Container::set_sizing(&host, ContainerSizing::Width);
    let canvas = Canvas::new();
    for _ in 0..COUNT {
        canvas.children().add(&Border::new());
    }
    host.set_child(&canvas);
    host.set_width(400.0);
    scene.panel.children().add(&host);
    scene.lay_out();
    let before = (scene.clone(), host.clone());
    Case::new(
        COUNT,
        move || {
            before.1.set_width(400.0);
            before.0.lay_out();
        },
        move || {
            host.set_width(600.0);
            scene.lay_out();
        },
    )
}

pub fn run(run: &Run) {
    let restyle = |levels: usize, selector: Selector| Rows::new(levels, COUNT, &style(selector, setters())).restyle();
    run.case("selector: child, match", || restyle(3, Selectors::of_type::<StackPanel>().child().of_type::<Border>()));
    run.case("selector: child, no match", || restyle(3, Selectors::of_type::<Canvas>().child().of_type::<Border>()));
    for levels in [3, 10, 50] {
        let top = || Selectors::of_type::<StackPanel>();
        run.case(&format!("selector: descendant at {levels} levels, match"), || restyle(levels, top().descendant().of_type::<Border>()));
        run.case(&format!("selector: descendant at {levels} levels, no match"), || {
            restyle(levels, Selectors::of_type::<Canvas>().descendant().of_type::<Border>())
        });
        run.case(&format!("selector: descendant of a class at {levels} levels, match"), || {
            restyle(levels, top().class("top").descendant().of_type::<Border>())
        });
        run.case(&format!("selector: descendant of a class at {levels} levels, no match"), || {
            restyle(levels, top().class("none").descendant().of_type::<Border>())
        });
    }
    run.case("selector: nth-child, attach", || restyle(1, border().nth_child(2, 1)));
    run.case("selector: nth-child, one inserted before 1,000", || {
        striped(|panel, more| panel.children().insert(0, &more[0]), |panel, more| { panel.children().remove(&more[0]); })
    });
    run.case("selector: nth-child, one moved behind 1,000", || {
        striped(|panel, _| panel.children().move_item(0, COUNT - 1), |panel, _| panel.children().move_item(COUNT - 1, 0))
    });
    run.case("selector: nth-child, 100 inserted in one call", || {
        striped(
            |panel, more| panel.children().insert_range(0, more.iter().map(|border| border.clone().upcast::<Control>())),
            |panel, _| panel.children().remove_range(0, 100),
        )
    });
    run.case("selector: a property, attach", || restyle(1, border().property_equals(Visual::is_visible_property(), true)));
    run.case("selector: a property, changed", || {
        let rows = Rows::new(1, COUNT, &style(border().property_equals(Control::tag_property(), None), setters()));
        let before = rows.borders.clone();
        Case::new(
            COUNT,
            move || {
                before.iter().for_each(|border| border.set_tag(Some(Rc::new(1) as ferroui_base::BoxedValue)));
                rows.scene.lay_out();
            },
            move || rows.borders.iter().for_each(|border| border.set_tag(None)),
        )
    });
    run.case("selector: a container gets wider, 1,000 in it", container);
    for depth in [2, 3] {
        run.case(&format!("selector: nested {depth} deep, attach"), || {
            let outer = style(border(), setters());
            let mut within = outer.clone();
            for level in 1..depth {
                let next = style(Selectors::nesting(None).class(["", "a", "b"][level]), setters());
                within.children().add(&next);
                within = next;
            }
            Rows::new(1, COUNT, &outer).restyle()
        });
    }
    run.case("selector: :is, attach", || restyle(1, Selectors::is::<Control>()));
    run.case("selector: :not, attach", || restyle(1, border().not_with(|selector| Selectors::class(selector, "x"))));
    run.case("selector: one or the other, attach", || restyle(1, Selectors::or([border().class("a"), border().class("b")])));
    run.case("selector: 100 rules for the type, attach", || {
        let outer = style(border(), setters());
        for index in 0..100 {
            outer.children().add(&style(Selectors::nesting(None).class(&format!("c{index}")), setters()));
        }
        Rows::new(1, COUNT, &outer).restyle()
    });
}
