//! Registry-driven component menus and native Ribbon search contributions.

use std::rc::Rc;

use ferroribbon::{
    compat::MenuFlyoutItem,
    controls::{
        Ribbon, RibbonDropDownButton, RibbonMenu, RibbonSearch, RibbonSimplifiedLabel, RibbonTab,
    },
    mvvm::model_values,
};
use ferroribbon_core::{
    collections::{RibbonFixedItems, RibbonReadOnlyList},
    search::{RibbonSearchEntry, RibbonSearchEntryOptions},
    RibbonItemSize,
};
use ferroui_base::{input::ICommand, metadata::MarkupDelegate, Ref};
use ferroui_controls::{automation::AutomationProperties, Control, MenuFlyout, ToolTip};
use ferroui_nodegraph::{GraphEditorCommand as Command, GraphEditorContext, NodeCategory};

use super::{
    commands::{self, Action, Binding},
    group,
};
use crate::icons::Icons;

pub(super) fn add_components(
    ribbon: &Ribbon,
    tab: &RibbonTab,
    context: &GraphEditorContext,
    bindings: &mut Vec<Binding>,
) -> Vec<Ref<MenuFlyout>> {
    let insert = group("component-search", "Insert", 5);
    insert.items().add(Some(commands::command_button(
        context,
        bindings,
        Command::Search,
    )));
    tab.groups().add(Some(insert));

    let categories = group("component-categories", "Component library", 40);
    let registry = context.registry();
    // Registry metadata is immutable for this document. Index it only once;
    // evaluation and selection changes never rebuild or rescan the catalogue.
    let mut metadata = registry.all_meta();
    metadata.sort_by_cached_key(|component| component.display_name.to_lowercase());
    let mut flyouts = Vec::new();
    for (index, category) in registry.categories().iter().enumerate() {
        let icon = category_icon(category);
        let category_id = category_id(category);
        let dropdown = dropdown(
            &format!("graph.category.{category_id}"),
            category.label(),
            &format!("{:02}", index + 1),
            icon,
        );
        dropdown.set_name(Some(format!("GraphRibbonCategory{category_id}")));
        let flyout = MenuFlyout::new();
        for component in metadata
            .iter()
            .filter(|component| &component.category == category)
        {
            let target_context = context.clone();
            let type_id = component.type_id.clone();
            // A typed System.Action is a first-class Ribbon search target. It
            // avoids allocating invisible RibbonButtons for every component.
            let action = MarkupDelegate::action(move || {
                target_context.add_component(&type_id);
            });
            let item = RibbonMenu::item(
                Some(component.display_name.clone()),
                Some(action.clone()),
                commands::icon(icon),
                None,
            )
            .expect("component menu item uses a native vector icon");
            item.set_name(Some(format!(
                "GraphRibbonComponent_{}",
                component.type_id.replace('.', "_")
            )));
            ToolTip::set_tip(&item, Some(Rc::new(component.description.clone())));
            flyout.items().add(Some(Control::boxed(item)));

            let keywords = RibbonFixedItems::new(vec![
                Some(component.type_id.as_str().into()),
                Some(component.nickname.as_str().into()),
                Some(category.label().into()),
            ]) as RibbonReadOnlyList<_>;
            ribbon
                .additional_search_entries()
                .add(Some(RibbonSearchEntry::with_options(
                    Some(format!("component/{}", component.type_id).into()),
                    Some(format!("Add {}", component.display_name).into()),
                    RibbonSearchEntryOptions {
                        path: Some(format!("Components › {}", category.label()).into()),
                        description: Some(component.description.as_str().into()),
                        keywords: Some(keywords),
                        target: model_values::from_native(Some(Rc::new(action))),
                        ..Default::default()
                    },
                )));
        }
        dropdown.set_flyout(Some(flyout.clone().upcast()));
        categories.items().add(Some(dropdown.upcast()));
        flyouts.push(flyout);
    }
    tab.groups().add(Some(categories));
    flyouts
}

#[allow(clippy::too_many_arguments)]
pub(super) fn command_menu(
    ribbon: &Ribbon,
    context: &GraphEditorContext,
    bindings: &mut Vec<Binding>,
    id: &str,
    label: &str,
    key_tip: &str,
    icon: &str,
    commands: &[Command],
) -> (Ref<RibbonDropDownButton>, Ref<MenuFlyout>) {
    let button = dropdown(&format!("graph.{id}"), label, key_tip, icon);
    button.set_name(Some(format!("GraphRibbon{label}")));
    // The selection tab owns availability; menu commands remain searchable
    // independently and carry their current enabled state into search results.
    button.set_can_add_to_quick_access(false);
    let flyout = MenuFlyout::new();
    for &command in commands {
        let spec = commands::spec(command);
        let mut binding = Binding::create(
            context,
            &format!("graph.{}", spec.id),
            Action::Editor(command),
        );
        let item = MenuFlyoutItem::new();
        item.set_text(Some(spec.label.into()));
        item.set_name(Some(format!("GraphRibbon{}", spec.name)));
        item.set_icon(commands::icon(spec.icon));
        item.set_command(Some(binding.command.clone()));
        ToolTip::set_tip(&item, Some(Rc::new(spec.description.to_owned())));
        flyout.items().add(Some(Control::boxed(item)));

        let target = binding.command.clone();
        let action = MarkupDelegate::action(move || target.execute(None));
        let entry = RibbonSearchEntry::with_options(
            Some(format!("graph.{}", spec.id).into()),
            Some(spec.label.into()),
            RibbonSearchEntryOptions {
                path: Some(format!("Selection › {label}").into()),
                description: Some(spec.description.into()),
                target: model_values::from_native(Some(Rc::new(action))),
                is_enabled: binding.command.can_execute(None),
                ..Default::default()
            },
        );
        let entries = ribbon.additional_search_entries();
        binding.track_search_entry(entries.count(), entry.clone());
        entries.add(Some(entry));
        bindings.push(binding);
    }
    button.set_flyout(Some(flyout.clone().upcast()));
    (button, flyout)
}

fn dropdown(id: &str, label: &str, key_tip: &str, icon: &str) -> Ref<RibbonDropDownButton> {
    let button = RibbonDropDownButton::new();
    button.set_id(Some(id.into()));
    button.set_label(Some(label.into()));
    button.set_key_tip(Some(key_tip.into()));
    button.set_icon(commands::icon(icon));
    button.set_size(RibbonItemSize::Medium);
    button.set_simplified_label(RibbonSimplifiedLabel::Show);
    AutomationProperties::set_name(&button, Some(label));
    RibbonSearch::set_keywords(&button, Some(label.into()));
    button
}

fn category_id(category: &NodeCategory) -> String {
    match category {
        NodeCategory::Params => "params".into(),
        NodeCategory::Math => "math".into(),
        NodeCategory::Sets => "sets".into(),
        NodeCategory::Vector => "vector".into(),
        NodeCategory::Geometry => "geometry".into(),
        NodeCategory::Logic => "logic".into(),
        NodeCategory::Physics => "physics".into(),
        NodeCategory::Cluster => "cluster".into(),
        NodeCategory::Custom(name) => format!("custom.{name}"),
    }
}

fn category_icon(category: &NodeCategory) -> &'static str {
    match category {
        NodeCategory::Params => Icons::SLIDER,
        NodeCategory::Math => Icons::WAVE,
        NodeCategory::Sets => Icons::LAYERS,
        NodeCategory::Vector => Icons::TARGET,
        NodeCategory::Geometry => Icons::CUBE,
        NodeCategory::Logic => Icons::NODE_GRAPH,
        NodeCategory::Physics => Icons::ORBIT,
        NodeCategory::Cluster | NodeCategory::Custom(_) => Icons::NODE_GRAPH,
    }
}
