//! Application ribbon for the reusable graph editor. All controls keep their
//! built-in themes; the graph package does not depend on this optional chrome.

mod catalog;
mod commands;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use ferroribbon::controls::{
    Ribbon, RibbonContextualTabGroup, RibbonGroup, RibbonSearchBox, RibbonTab,
};
use ferroribbon_core::{
    RibbonContextualActivation, RibbonDensity, RibbonDisplayMode, RibbonGroupItemsLayout,
};
use ferroui_base::{
    controls::{resource_provider_ptr_eq, IResourceProvider, ResourceDictionary},
    data::core::ValueTypes,
    media::{FontFamily, FontManagerOptions},
    Ref, WeakRef,
};
use ferroui_controls::{automation::AutomationProperties, Application, Control};
use ferroui_nodegraph::{AlignMode, GraphEditorCommand as Command, GraphEditorContext};
use ferroui_view::prelude::*;

use commands::{command_button, properties_button, Binding};

const SYMBOL_FONT: &str = "ferres://FerroRibbon/Assets/Fonts/uno-fluentui-assets.ttf#Symbols";

/// Configures the symbol font bundled and registered by FerroRibbon, including
/// native popup/scroll glyphs that request the platform font family by name.
/// Supply these options to AppBuilder before platform startup.
pub fn font_options() -> FontManagerOptions {
    FontManagerOptions {
        font_family_mappings: Some(HashMap::from([
            ("Segoe Fluent Icons".into(), FontFamily::new(SYMBOL_FONT)),
            ("Segoe MDL2 Assets".into(), FontFamily::new(SYMBOL_FONT)),
        ])),
        ..Default::default()
    }
}

ferroui_base::ferro_thread_local! {
    // Application-scoped weak entries also support headless hosts that create
    // more than one Application on the same UI thread.
    static THEMES: RefCell<Vec<(WeakRef<Application>, WeakRef<ResourceDictionary>)>> = const { RefCell::new(Vec::new()) };
}

/// Adds the Ribbon component's own default resource dictionary to an application
/// that already has WinUITheme. Call during application initialization.
pub fn install_theme(app: &Application) {
    let installed = THEMES.with_borrow_mut(|entries| {
        entries.retain(|(application, resources)| {
            application.upgrade().is_some() && resources.upgrade().is_some()
        });
        entries.iter().any(|(application, _)| {
            application
                .upgrade()
                .is_some_and(|application| application.ptr_eq(&app.to_ref()))
        })
    });
    if !installed {
        ferroribbon::register_types();
        // Native FontIcon uses this standard theme resource. This is the
        // component's bundled symbol font, also used by its own sample host.
        app.resources().set(
            "SymbolThemeFontFamily",
            Some(Rc::new(FontFamily::new(SYMBOL_FONT))),
        );
        let value = ferroribbon::compiled_shared::try_load(
            None,
            "ferres://FerroRibbon/Themes/Generic.xaml",
        )
        .expect("built-in Ribbon theme loads")
        .expect("built-in Ribbon theme dictionary exists");
        let resources = ValueTypes::as_object(&*value)
            .and_then(|value| value.cast::<ResourceDictionary>())
            .expect("Ribbon theme is a resource dictionary");
        app.resources().add_merged_dictionary(resources.clone());
        THEMES.with_borrow_mut(|entries| {
            entries.push((app.to_ref().downgrade(), resources.downgrade()))
        });
    }

    // RibbonTheme caches its palette per UI thread. A later Application on the
    // same thread still needs that palette in its own resource lookup tree.
    // Check identity through providers/includes before adding it: dictionaries
    // enforce single ownership, even when a duplicate has the same owner.
    let palette: Rc<dyn IResourceProvider> =
        ferroribbon::theming::RibbonTheme::ensure_resources().into();
    if !contains_merged_provider(&app.resources(), &palette) {
        app.resources().add_merged_dictionary(palette);
    }
}

fn contains_merged_provider(
    dictionary: &ResourceDictionary,
    target: &Rc<dyn IResourceProvider>,
) -> bool {
    let mut pending = dictionary.merged_dictionaries().snapshot().as_ref().clone();
    let mut visited: Vec<Rc<dyn IResourceProvider>> = Vec::new();
    while let Some(provider) = pending.pop() {
        if resource_provider_ptr_eq(&provider, target) {
            return true;
        }
        if visited
            .iter()
            .any(|entry| resource_provider_ptr_eq(entry, &provider))
        {
            continue;
        }
        if let Some(nested) = provider.resource_dictionary() {
            pending.extend(nested.merged_dictionaries_snapshot().iter().cloned());
        }
        visited.push(provider);
    }
    false
}

/// Builds stable native controls once per document. Reactive updates change
/// command state, contextual availability and search width without recreating
/// the ribbon, its customized quick access items, or its current keyboard focus.
pub fn editor_ribbon(context: GraphEditorContext) -> Element {
    let ribbon = Ribbon::new();
    ribbon.set_name(Some("GraphRibbon".into()));
    AutomationProperties::set_name(&ribbon, Some("Node graph commands"));
    ribbon.set_display_mode(RibbonDisplayMode::Simplified);
    ribbon.set_density(RibbonDensity::Compact);
    ribbon.set_is_adaptive_layout_enabled(true);
    ribbon.set_compact_tab_strip_width(840.0);
    ribbon.set_is_application_button_visible(false);
    ribbon.set_is_minimize_button_visible(true);
    ribbon.set_is_display_options_button_visible(true);
    ribbon.set_is_key_tips_enabled(true);
    // The editor already owns these accelerators, including native text-edit
    // exemptions. The ribbon still displays shortcuts and supports Alt/F10.
    ribbon.set_is_shortcut_routing_enabled(false);

    let mut bindings = Vec::new();
    let home = tab("home", "Home", "H", "GraphRibbonHomeTab");
    add_commands(
        &home,
        &context,
        &mut bindings,
        "history",
        "History",
        90,
        &[Command::Undo, Command::Redo],
    );
    add_commands(
        &home,
        &context,
        &mut bindings,
        "clipboard",
        "Clipboard",
        30,
        &[Command::Copy, Command::Paste, Command::Duplicate],
    );
    add_commands(
        &home,
        &context,
        &mut bindings,
        "navigate",
        "Navigate",
        20,
        &[Command::Find, Command::SelectAll],
    );
    add_commands(
        &home,
        &context,
        &mut bindings,
        "definition",
        "Definition",
        70,
        &[Command::CopyDefinition, Command::InsertDefinition],
    );
    add_commands(
        &home,
        &context,
        &mut bindings,
        "solution",
        "Solution",
        10,
        &[Command::Live, Command::Recompute, Command::Diagnostics],
    );
    ribbon.tabs().add(Some(home));

    let components = tab("components", "Components", "C", "GraphRibbonComponentsTab");
    let flyouts = catalog::add_components(&ribbon, &components, &context, &mut bindings);
    ribbon.tabs().add(Some(components));

    let view = tab("view", "View", "V", "GraphRibbonViewTab");
    add_commands(
        &view,
        &context,
        &mut bindings,
        "viewport",
        "Viewport",
        10,
        &[Command::FitAll, Command::FitSelection, Command::ActualSize],
    );
    add_commands(
        &view,
        &context,
        &mut bindings,
        "layout",
        "Layout",
        40,
        &[Command::AutoLayout, Command::Snap],
    );
    add_commands(
        &view,
        &context,
        &mut bindings,
        "display",
        "Display",
        30,
        &[Command::FancyWires, Command::Profiler],
    );
    let panels = group("panels", "Panels", 20);
    panels
        .items()
        .add(Some(properties_button(&context, &mut bindings, true)));
    view.groups().add(Some(panels));
    ribbon.tabs().add(Some(view));

    let selection_context = RibbonContextualTabGroup::new();
    selection_context.set_id(Some("graph-selection".into()));
    selection_context.set_header(Some("Selection".into()));
    selection_context.set_activation(RibbonContextualActivation::None);
    ribbon.contextual_groups().add(Some(selection_context));
    let selection = tab("selection", "Selection", "S", "GraphRibbonSelectionTab");
    selection.set_contextual_group_id(Some("graph-selection".into()));
    let inspect = group("selection-properties", "Component", 10);
    inspect
        .items()
        .add(Some(properties_button(&context, &mut bindings, false)));
    for command in [Command::Enabled, Command::Preview] {
        inspect
            .items()
            .add(Some(command_button(&context, &mut bindings, command)));
    }
    selection.groups().add(Some(inspect));
    add_commands(
        &selection,
        &context,
        &mut bindings,
        "organize",
        "Organize",
        20,
        &[Command::Group, Command::Ungroup],
    );
    let arrange = group("arrange", "Arrange", 30);
    let align = catalog::command_menu(
        &ribbon,
        &context,
        &mut bindings,
        "align",
        "Align",
        "A",
        commands::ALIGN,
        &[
            Command::Align(AlignMode::Left),
            Command::Align(AlignMode::CenterHorizontal),
            Command::Align(AlignMode::Right),
            Command::Align(AlignMode::Top),
            Command::Align(AlignMode::CenterVertical),
            Command::Align(AlignMode::Bottom),
        ],
    );
    let distribute = catalog::command_menu(
        &ribbon,
        &context,
        &mut bindings,
        "distribute",
        "Distribute",
        "D",
        commands::DISTRIBUTE,
        &[
            Command::Align(AlignMode::DistributeHorizontal),
            Command::Align(AlignMode::DistributeVertical),
        ],
    );
    arrange.items().add(Some(align.0.clone().upcast()));
    arrange.items().add(Some(distribute.0.clone().upcast()));
    selection.groups().add(Some(arrange));
    add_commands(
        &selection,
        &context,
        &mut bindings,
        "remove",
        "Remove",
        70,
        &[Command::Delete],
    );
    ribbon.tabs().add(Some(selection));

    let search = RibbonSearchBox::new();
    search.set_name(Some("GraphRibbonSearch".into()));
    AutomationProperties::set_name(&search, Some("Search graph commands and components"));
    search.set_ribbon(ribbon.clone());
    search.set_placeholder_text(Some("Search · Alt+Q".into()));
    search.set_max_results(12);
    search.set_width(250.0);
    ribbon.set_tab_strip_end_content(Some(Control::boxed(search.clone())));

    // Linked copies preserve one command and one state across ribbon, overflow
    // and quick access. Originals must be installed before creating the copies.
    for id in ["graph.undo", "graph.redo", "graph.recompute", "graph.find"] {
        ribbon.add_to_quick_access_id(Some(id.into()));
    }
    ribbon.select_tab_id("home");

    let bindings = Rc::new(bindings);
    {
        let context = context.clone();
        let ribbon = ribbon.clone();
        let bindings = bindings.clone();
        let was_selected = Cell::new(false);
        effect(move || {
            for binding in bindings.iter() {
                binding.refresh(&ribbon);
            }
            let selected = context.selection_count() + context.selected_wire_count() > 0;
            if was_selected.replace(selected) != selected {
                ribbon.set_active_contextual_groups(if selected {
                    &[Some("graph-selection")]
                } else {
                    &[]
                });
            }
        });
    }
    {
        let context = context.clone();
        let search = search.clone();
        let previous_width = Cell::new(250.0);
        effect(move || {
            let width = context.available_size()[0];
            let width = if width <= 0.0 || width >= 1000.0 {
                250.0
            } else if width >= 720.0 {
                200.0
            } else {
                144.0
            };
            if previous_width.replace(width) != width {
                search.set_width(width);
            }
        });
    }
    {
        let context = context.clone();
        let align_button = align.0.clone();
        let distribute_button = distribute.0.clone();
        let previous = Cell::new(None);
        effect(move || {
            let enabled = (
                context.can_execute(Command::Align(AlignMode::Left)),
                context.can_execute(Command::Align(AlignMode::DistributeHorizontal)),
            );
            if previous.replace(Some(enabled)) != Some(enabled) {
                align_button.set_is_enabled(enabled.0);
                distribute_button.set_is_enabled(enabled.1);
            }
        });
    }

    // Detached popup roots must close before the editor's reactive owner ends.
    // No handler retains a visual tree after the document is replaced.
    let cleanup_ribbon = ribbon.clone();
    on_cleanup(move || {
        search.close();
        cleanup_ribbon.suspend_popups();
        for flyout in flyouts {
            flyout.hide();
        }
        align.1.hide();
        distribute.1.hide();
    });
    ribbon.into_element()
}

fn tab(id: &str, label: &str, key_tip: &str, name: &str) -> Ref<RibbonTab> {
    let tab = RibbonTab::new();
    tab.set_id(Some(id.into()));
    tab.set_header(Some(label.into()));
    tab.set_key_tip(Some(key_tip.into()));
    tab.set_name(Some(name.into()));
    tab
}

fn group(id: &str, label: &str, reduction_order: i32) -> Ref<RibbonGroup> {
    let group = RibbonGroup::new();
    group.set_id(Some(id.into()));
    group.set_header(Some(label.into()));
    group.set_items_layout(RibbonGroupItemsLayout::Columns);
    group.set_row_count(3);
    group.set_reduction_order(reduction_order);
    group
}

fn add_commands(
    tab: &RibbonTab,
    context: &GraphEditorContext,
    bindings: &mut Vec<Binding>,
    id: &str,
    label: &str,
    reduction_order: i32,
    commands: &[Command],
) {
    let group = group(id, label, reduction_order);
    for &command in commands {
        group
            .items()
            .add(Some(command_button(context, bindings, command)));
    }
    tab.groups().add(Some(group));
}
