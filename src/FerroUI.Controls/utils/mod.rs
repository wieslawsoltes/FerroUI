//! Helpers shared by the controls.

use ferroui_base::{FerroObject, FerroProperty, FerroPropertyChangedEventArgs, FerroPropertyRegistry, Ref, Visual, WeakRef};
use std::rc::Rc;

mod ancestor_finder;
mod border_render_helper;

pub use ancestor_finder::AncestorFinder;
pub use border_render_helper::BorderRenderHelper;
pub(crate) use border_render_helper::LazyBorderRenderHelper;

mod string_utils;
mod undo_redo_helper;
pub use string_utils::StringUtils;
pub use undo_redo_helper::{IUndoRedoHost, UndoRedoHelper};

mod masked_text_provider;
pub use masked_text_provider::*;

mod binding_evaluator;
mod collection_changed_event_manager;
mod collection_utils;
mod realized_stack_elements;
mod virtualizing_snap_points_list;

pub use binding_evaluator::{BindingEvaluator};
pub use collection_changed_event_manager::{ICollectionChangedListener, CollectionChangedEventManager};
pub use collection_utils::{CollectionUtils};
pub(crate) use realized_stack_elements::{RealizedStackElements};
pub(crate) use virtualizing_snap_points_list::{VirtualizingSnapPointsList};

#[cfg(test)]
mod ancestor_finder_tests;
#[cfg(test)]
mod binding_evaluator_tests;
#[cfg(test)]
mod collection_changed_event_manager_tests;

mod clipboard_helper;
mod primary_selection_helper;
#[cfg(feature = "language-binding")]
pub use clipboard_helper::set_clipboard_error_raiser;
pub(crate) use clipboard_helper::ClipboardHelper;
pub(crate) use primary_selection_helper::PrimarySelectionHelper;

/// What hears some properties of one or several objects with one handler, until it is dropped.
///
/// An object asks whether a listener of its own hears a property before it tells a change, and does not raise an inherited
/// change that nobody hears: a listener of every property ([`FerroObject::property_changed`]) hears all of them.
#[derive(Default)]
pub(crate) struct HeardProperties(Vec<(WeakRef<FerroObject>, u64)>);

impl HeardProperties {
    /// Hears the properties of an object too.
    pub(crate) fn hear(
        &mut self,
        object: &FerroObject,
        properties: &[&'static FerroProperty],
        handler: &Rc<dyn Fn(&FerroPropertyChangedEventArgs<'_>)>,
    ) {
        self.0.extend(properties.iter().map(|property| {
            (object.to_weak(), object.add_property_changed_handler_for(property.id(), handler.clone()))
        }));
    }

    /// Hears those of an object that have one of the names, for an object that need not be of one class.
    pub(crate) fn of_names(object: &FerroObject, names: &[&str], handler: impl Fn(&FerroPropertyChangedEventArgs<'_>) + 'static) -> Self {
        let mut heard = Self::default();
        let registry = FerroPropertyRegistry::instance();
        let properties: Vec<_> = names.iter().filter_map(|name| registry.find_registered_for(object, name)).collect();
        let handler: Rc<dyn Fn(&FerroPropertyChangedEventArgs<'_>)> = Rc::new(handler);
        heard.hear(object, &properties, &handler);
        heard
    }

    /// Hears the properties of a visual and of everything it is in, from the visual up.
    pub(crate) fn of_visual_and_ancestors(
        visual: Option<Ref<Visual>>,
        properties: &[&'static FerroProperty],
        handler: impl Fn(&FerroPropertyChangedEventArgs<'_>) + 'static,
    ) -> Self {
        let mut heard = Self::default();
        let handler: Rc<dyn Fn(&FerroPropertyChangedEventArgs<'_>)> = Rc::new(handler);
        let mut current = visual;
        while let Some(visual) = current {
            heard.hear(&visual, properties, &handler);
            current = visual.visual_parent();
        }
        heard
    }
}

impl Drop for HeardProperties {
    fn drop(&mut self) {
        for (object, token) in self.0.drain(..) {
            if let Some(object) = object.upgrade() {
                object.remove_property_changed_handler(token);
            }
        }
    }
}

// --- autocomplete ---
mod i_selection_adapter;
mod selecting_items_control_selection_adapter;
pub use i_selection_adapter::ISelectionAdapter;
pub use selecting_items_control_selection_adapter::{
    SelectingItemsControlSelectionAdapter, SelectingItemsControlSelectionAdapterOverrides,
};

// --- datetimepickers ---
mod time_utils;
pub(crate) use time_utils::TimeUtils;

// --- the expressions of WinUI's NumberBox (docs/porting/winui-controls.md) ---
pub mod number_expression;
pub(crate) mod initials_generator;
#[cfg(test)]
mod number_expression_tests;

// --- debug display (native menu, table view) ---
pub(crate) mod debug_display;

#[cfg(test)]
mod heard_properties_tests {
    use super::HeardProperties;
    use crate::{Border, Panel};
    use ferroui_base::layout::Layoutable;
    use ferroui_base::{FerroPropertyChangedEventArgs, Ref, Visual};
    use std::cell::RefCell;
    use std::rc::Rc;

    type Handler = Rc<dyn Fn(&FerroPropertyChangedEventArgs<'_>)>;

    fn names() -> (Rc<RefCell<Vec<String>>>, impl Fn(&str) -> Handler) {
        let told = Rc::new(RefCell::new(Vec::new()));
        let of = told.clone();
        (told, move |who| {
            let (told, who) = (of.clone(), who.to_string());
            Rc::new(move |e| told.borrow_mut().push(format!("{who} {}", e.property().name())))
        })
    }

    #[test]
    fn they_hear_what_they_name_until_they_are_dropped() {
        let (told, handler) = names();
        let border = Border::new();
        let mut heard = HeardProperties::default();
        heard.hear(&border, &[Layoutable::width_property().as_property(), Visual::opacity_property().as_property()], &handler("it"));
        border.set_height(1.0);
        border.set_width(2.0);
        border.set_opacity(0.5);
        assert_eq!(told.take(), ["it Width", "it Opacity"]);
        drop(heard);
        border.set_width(3.0);
        assert!(told.borrow().is_empty());
        assert_eq!(border.property_changed_subscriber_count(), 0);
    }

    #[test]
    fn listeners_are_told_in_the_order_they_came_whether_they_hear_one_property_or_all() {
        let (told, handler) = names();
        let border = Border::new();
        let _first = border.add_property_changed_handler(handler("first"));
        let mut second = HeardProperties::default();
        second.hear(&border, &[Layoutable::width_property().as_property()], &handler("second"));
        let _third = border.add_property_changed_handler(handler("third"));
        border.set_width(2.0);
        assert_eq!(told.take(), ["first Width", "second Width", "third Width"]);
    }

    #[test]
    fn a_property_is_found_by_its_name_and_one_that_is_not_there_is_left_out() {
        let border = Border::new();
        let told = Rc::new(RefCell::new(0));
        let of = told.clone();
        let _heard = HeardProperties::of_names(&border, &["Width", "NoSuchProperty"], move |_| *of.borrow_mut() += 1);
        assert_eq!(border.property_changed_subscriber_count(), 1);
        border.set_width(2.0);
        assert_eq!(*told.borrow(), 1);
    }

    #[test]
    fn a_visual_and_all_it_is_in_are_heard() {
        let (outer, inner, border) = (Panel::new(), Panel::new(), Border::new());
        inner.children().add(&border);
        outer.children().add(&inner);
        let told = Rc::new(RefCell::new(Vec::<Ref<Visual>>::new()));
        let of = told.clone();
        let heard = HeardProperties::of_visual_and_ancestors(
            Some(border.clone().upcast()),
            &[Visual::opacity_property().as_property()],
            move |e| of.borrow_mut().extend(e.sender().to_ref().downcast::<Visual>()),
        );
        inner.set_opacity(0.5);
        outer.set_opacity(0.5);
        border.set_width(3.0);
        border.set_opacity(0.5);
        assert_eq!(told.take(), [inner.upcast::<Visual>(), outer.clone().upcast(), border.upcast()]);
        drop(heard);
        assert_eq!(outer.property_changed_subscriber_count(), 0);
    }

    /// An object with one listener of every property tells it each change and raises every inherited one. These have one for each
    /// element, item or ancestor, and look at a few properties.
    #[test]
    fn what_follows_a_few_properties_hears_no_others() {
        for (name, source) in [
            ("virtualizing_stack_panel.rs", include_str!("../virtualizing_stack_panel.rs")),
            ("hotkey_manager.rs", include_str!("../hotkey_manager.rs")),
            ("ancestor_finder.rs", include_str!("ancestor_finder.rs")),
            ("text_box.rs", include_str!("../text_box.rs")),
            ("text_box_text_input_method_client.rs", include_str!("../text_box_text_input_method_client.rs")),
            ("table_view_column_headers_presenter.rs", include_str!("../presenters/table_view_column_headers_presenter.rs")),
            ("table_view_cells_presenter.rs", include_str!("../presenters/table_view_cells_presenter.rs")),
            ("popup.rs", include_str!("../primitives/popup.rs")),
            ("native_control_host.rs", include_str!("../native_control_host.rs")),
            ("adorner_helper.rs", include_str!("../primitives/adorner_helper.rs")),
            ("title_bar.rs", include_str!("../title_bar.rs")),
            ("state_triggers.rs", include_str!("../visual_state/state_triggers.rs")),
            ("presentation_source_cursor.rs", include_str!("../presentation_source/presentation_source_cursor.rs")),
        ] {
            let of_every_property = source.lines().filter(|line| line.contains(".property_changed(") && !line.trim_start().starts_with("//"));
            assert_eq!(of_every_property.collect::<Vec<_>>(), Vec::<&str>::new(), "{name}");
        }
    }
}
