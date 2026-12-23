//! Exercises the real Ribbon controls, keyboard routing and responsive inspector.

use super::*;
use ferroribbon::controls::{Ribbon, RibbonButton, RibbonDropDownButton, RibbonSearchBox};
use ferroribbon_core::{RibbonDensity, RibbonDisplayMode};
use ferroui_controls::{Dock, DockPanel};

fn ribbon(window: &Window) -> Result<Ref<Ribbon>, Box<dyn Error>> {
    require_control(window, "GraphRibbon")?
        .cast::<Ribbon>()
        .ok_or_else(|| "GraphRibbon is not the native FerroRibbon control".into())
}

fn quick_access(ribbon: &Ribbon, id: &str) -> Result<Ref<RibbonButton>, Box<dyn Error>> {
    ribbon
        .find_item(Some(id.into()))
        .and_then(|source| ribbon.find_quick_access_copy(Some(source)))
        .and_then(|copy| copy.cast::<RibbonButton>())
        .ok_or_else(|| format!("Quick Access has no linked '{id}' command").into())
}

fn selection_available(ribbon: &Ribbon) -> bool {
    ribbon
        .visible_tabs()
        .iter()
        .any(|tab| tab.id().as_deref() == Some("selection"))
}

fn insert_addition(window: &Window) -> Result<(), Box<dyn Error>> {
    press(window, Key::F4);
    pump(80);
    search_input(window)?;
    window.key_text_input("Addition");
    pump(60);
    press(window, Key::Return);
    pump(120);
    Ok(())
}

pub(super) fn commands(
    window: &Window,
    canvas: &Control,
    nodes: &Canvas,
) -> Result<(), Box<dyn Error>> {
    let ribbon = ribbon(window)?;
    if ribbon.display_mode() != RibbonDisplayMode::Simplified
        || ribbon.density() != RibbonDensity::Compact
        || !ribbon.is_adaptive_layout_enabled()
    {
        return Err("the graph ribbon did not start in its compact adaptive layout".into());
    }
    for id in ["home", "components", "view", "selection"] {
        if ribbon.find_tab(id).is_none() {
            return Err(format!("the graph ribbon is missing its '{id}' tab").into());
        }
    }
    if selection_available(&ribbon) {
        return Err("Selection commands appeared before any component was selected".into());
    }
    let undo = quick_access(&ribbon, "graph.undo")?;
    let redo = quick_access(&ribbon, "graph.redo")?;
    if undo.is_enabled() || redo.is_enabled() {
        return Err("Quick Access did not reflect the initial empty undo history".into());
    }
    let initial = nodes.children().count();
    insert_addition(window)?;
    require_dismissed(window, canvas, "component insertion with ribbon mounted")?;
    if nodes.children().count() != initial + 1
        || !undo.is_enabled()
        || redo.is_enabled()
        || !selection_available(&ribbon)
    {
        return Err("insertion did not synchronize Quick Access and Selection availability".into());
    }
    if ribbon.selected_tab().and_then(|tab| tab.id()).as_deref() != Some("home") {
        return Err("selecting a component unexpectedly changed the active ribbon tab".into());
    }
    if !require_control(window, "GraphRibbon")?.ptr_eq(&ribbon) {
        return Err("a graph edit replaced the native ribbon instance".into());
    }
    activate(window, &undo)?;
    if nodes.children().count() != initial || !redo.is_enabled() || !canvas.is_focused() {
        return Err("Quick Access Undo failed to restore graph history or canvas focus".into());
    }
    if selection_available(&ribbon) {
        return Err("Selection stayed visible after Undo cleared the selection".into());
    }
    activate(window, &redo)?;
    if nodes.children().count() != initial + 1 || !undo.is_enabled() || !canvas.is_focused() {
        return Err("Quick Access Redo failed to restore the component and command state".into());
    }

    let header = ribbon
        .tab_headers()
        .into_iter()
        .find(|header| header.tab().id().as_deref() == Some("home"))
        .ok_or("the native Home tab header is missing")?;
    if !header.focus() {
        return Err("the ribbon tab could not receive keyboard focus".into());
    }
    press_with_modifiers(window, Key::Z, RawInputModifiers::CONTROL);
    pump(100);
    if nodes.children().count() != initial || !canvas.is_focused() {
        return Err("Ctrl+Z from a ribbon tab did not execute exactly one graph Undo".into());
    }
    activate(window, &redo)?;
    if nodes.children().count() != initial + 1 {
        return Err("Redo after a focused-ribbon shortcut did not restore the component".into());
    }

    press(window, Key::F10);
    pump(80);
    if !ribbon.is_key_tip_mode() || ribbon.current_key_tips().count() == 0 {
        return Err("F10 did not activate the native ribbon KeyTips".into());
    }
    press(window, Key::Escape);
    pump(80);
    if ribbon.is_key_tip_mode() || !canvas.is_focused() {
        eprintln!(
            "KeyTips active={} canvas focused={} focus={:?} home header focused={}",
            ribbon.is_key_tip_mode(),
            canvas.is_focused(),
            window
                .focus_manager()
                .get_focused_element()
                .and_then(|input| input.cast::<Control>())
                .map(|control| (control.name(), control.bounds())),
            header.is_focused()
        );
        return Err("Escape did not leave KeyTips and restore the editing canvas".into());
    }

    let expanded_height = canvas.bounds().height;
    press_with_modifiers(window, Key::F1, RawInputModifiers::CONTROL);
    pump(100);
    if !ribbon.is_minimized() || canvas.bounds().height <= expanded_height {
        return Err("Ctrl+F1 did not collapse the ribbon and recover canvas space".into());
    }
    press_with_modifiers(window, Key::F1, RawInputModifiers::CONTROL);
    pump(100);
    if ribbon.is_minimized() || !require_control(window, "GraphRibbon")?.ptr_eq(&ribbon) {
        return Err("restoring the ribbon lost its layout state or control identity".into());
    }
    if !ribbon.select_tab_id("components") {
        return Err("the native Components tab cannot be opened".into());
    }
    pump(100);
    let category = require_control(window, "GraphRibbonCategorymath")?
        .cast::<RibbonDropDownButton>()
        .ok_or("the component category is not a native RibbonDropDownButton")?;
    activate(window, &category)?;
    let flyout = category
        .flyout()
        .ok_or("the component category has no flyout")?;
    if !flyout.is_open() {
        return Err("keyboard activation did not open the native component menu".into());
    }
    let item = require_control(window, "GraphRibbonComponent_math_add")?;
    item.bring_into_view();
    if !item.focus() {
        return Err("the component menu item cannot receive keyboard focus".into());
    }
    press(window, Key::Return);
    pump(150);
    if flyout.is_open() || nodes.children().count() != initial + 2 || !canvas.is_focused() {
        return Err(
            "native category insertion did not close its menu and restore canvas focus".into(),
        );
    }
    activate(window, &undo)?;
    if nodes.children().count() != initial + 1 {
        return Err("native category insertion was not one graph Undo transaction".into());
    }
    press_with_modifiers(window, Key::A, RawInputModifiers::CONTROL);
    pump(80);
    if !ribbon.select_tab_id("selection") {
        return Err("the contextual Selection tab cannot be opened".into());
    }
    pump(100);
    Ok(())
}

fn search_editor(search: &RibbonSearchBox) -> Result<Ref<TextBox>, Box<dyn Error>> {
    search
        .find_descendant_of_type::<TextBox>(false)
        .ok_or_else(|| "the native RibbonSearchBox did not create its TextBox".into())
}

pub(super) fn search(
    window: &Window,
    canvas: &Control,
    nodes: &Canvas,
) -> Result<(), Box<dyn Error>> {
    let ribbon = ribbon(window)?;
    let search = require_control(window, "GraphRibbonSearch")?
        .cast::<RibbonSearchBox>()
        .ok_or("the graph command search is not a native RibbonSearchBox")?;
    let initial = nodes.children().count();
    press_with_modifiers(window, Key::Q, RawInputModifiers::ALT);
    pump(100);
    let input = search_editor(&search)?;
    if !input.is_focused() {
        return Err("Alt+Q did not focus native ribbon search".into());
    }
    let mut typed = String::new();
    for character in "Addition".chars() {
        typed.push(character);
        window.key_text_input(&character.to_string());
        pump(25);
        if !search_editor(&search)?.ptr_eq(&input)
            || !input.is_focused()
            || input.text().as_deref() != Some(typed.as_str())
        {
            return Err("ribbon search replaced its input or lost typing focus".into());
        }
    }
    if !search.is_results_open() {
        return Err("native ribbon search did not expose matching components".into());
    }
    press(window, Key::Return);
    pump(120);
    if nodes.children().count() != initial + 1 || search.is_results_open() || !canvas.is_focused() {
        return Err("ribbon search did not insert exactly one component and restore focus".into());
    }
    activate(window, &*quick_access(&ribbon, "graph.undo")?)?;
    if nodes.children().count() != initial {
        return Err("ribbon component search was not one undo transaction".into());
    }
    activate(window, &*quick_access(&ribbon, "graph.redo")?)?;
    if nodes.children().count() != initial + 1 {
        return Err("Redo did not restore the component added through ribbon search".into());
    }
    // Make Duplicate executable before checking that native text input owns
    // Ctrl+D; a disabled graph command would not expose a routing regression.
    press_with_modifiers(window, Key::A, RawInputModifiers::CONTROL);
    pump(80);
    press_with_modifiers(window, Key::Q, RawInputModifiers::ALT);
    pump(80);
    window.key_text_input("Fit all");
    pump(80);
    press_with_modifiers(window, Key::D, RawInputModifiers::CONTROL);
    pump(60);
    if nodes.children().count() != initial + 1 || !search_editor(&search)?.is_focused() {
        return Err("a graph shortcut hijacked the native ribbon search TextBox".into());
    }
    press(window, Key::Return);
    pump(120);
    if search.is_results_open() || !canvas.is_focused() || nodes.children().count() != initial + 1 {
        return Err(
            "executing an editor command from ribbon search broke focus or graph identity".into(),
        );
    }
    // Leave an actual populated result popup in the capture after also checking
    // that Escape returns to the canvas without mutating the document.
    press_with_modifiers(window, Key::Q, RawInputModifiers::ALT);
    pump(80);
    window.key_text_input("Analysis");
    pump(80);
    press(window, Key::Escape);
    pump(80);
    if search.is_results_open() || !canvas.is_focused() || nodes.children().count() != initial + 1 {
        return Err("canceling ribbon search changed the graph or lost canvas focus".into());
    }
    press_with_modifiers(window, Key::Q, RawInputModifiers::ALT);
    pump(80);
    window.key_text_input("Analysis");
    pump(100);
    if !search.is_results_open() || !search_editor(&search)?.is_focused() {
        return Err("ribbon search could not be reopened after cancellation".into());
    }
    Ok(())
}

fn verify_inspector_layout(window: &Window, canvas: &Control) -> Result<(), Box<dyn Error>> {
    let workspace = require_control(window, "GraphWorkspace")?;
    let inspector = require_control(window, "GraphSelectionProperties")?;
    let wide = workspace.bounds().width >= 980.0;
    if DockPanel::get_dock(&inspector) != if wide { Dock::Right } else { Dock::Bottom } {
        return Err("the properties inspector did not follow the workspace width".into());
    }
    if wide && (inspector.bounds().width - 340.0).abs() > 1.0 {
        return Err("the side inspector did not use its bounded width".into());
    }
    if !wide && (inspector.bounds().height > 301.0 || canvas.bounds().height < 127.0) {
        return Err(
            "the compact inspector exceeded its bound or consumed the editing canvas".into(),
        );
    }
    Ok(())
}

pub(super) fn layout(window: &Window, canvas: &Control) -> Result<(), Box<dyn Error>> {
    let ribbon = ribbon(window)?;
    press(window, Key::F3);
    pump(80);
    verify_search_query(window)?;
    press(window, Key::Return);
    pump(100);
    press(window, Key::F2);
    pump(100);
    let input = require_control(window, "GraphSelectionName")?
        .cast::<TextBox>()
        .ok_or("the inspector name is not a native TextBox")?;
    window.key_text_input("Uncommitted resize draft");
    pump(50);
    let draft = input.text();
    verify_inspector_layout(window, canvas)?;
    let initial_width = window.width();
    window.set_width(if initial_width >= 1200.0 {
        900.0
    } else {
        1600.0
    });
    pump(150);
    verify_inspector_layout(window, canvas)?;
    if !require_control(window, "GraphSelectionName")?.ptr_eq(&input)
        || input.text() != draft
        || !input.is_focused()
        || !require_control(window, "GraphRibbon")?.ptr_eq(&ribbon)
    {
        return Err(
            "changing inspector dock lost the pending edit, focus, or ribbon identity".into(),
        );
    }
    window.set_width(initial_width);
    pump(150);
    verify_inspector_layout(window, canvas)?;
    if !require_control(window, "GraphSelectionName")?.ptr_eq(&input) || input.text() != draft {
        return Err("restoring the workspace width rebuilt the inspector draft".into());
    }
    let search = require_control(window, "GraphRibbonSearch")?;
    let origin = search
        .translate_point(ferroui_base::Point::default(), window)
        .ok_or("the ribbon search is detached after resizing")?;
    let invalid_search = !search.is_effectively_visible()
        || search.bounds().width < 100.0
        || search.bounds().height < 20.0
        || origin.x < 0.0
        || origin.x + search.bounds().width > window.client_size().width + 1.0;
    if invalid_search {
        let mut current = Some(search);
        while let Some(control) = current {
            eprintln!(
                "ribbon layout: {:?} bounds={:?} desired={:?} visible={} effective={} opacity={} clip_to_bounds={} origin={:?}",
                control.name(),
                control.bounds(),
                control.desired_size(),
                control.is_visible(),
                control.is_effectively_visible(),
                control.opacity(),
                control.clip_to_bounds(),
                control.translate_point(ferroui_base::Point::default(), window)
            );
            current = control
                .visual_parent()
                .and_then(|parent| parent.cast::<Control>());
        }
    }
    if invalid_search {
        return Err("resizing moved ribbon search outside the window".into());
    }
    Ok(())
}
