/-!
  # FerroUI.Controls.VisualBasic: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.FerroUIControlsVisualBasic.PublicItems

/-- `build.rs`: its 1 item has a name. -/
theorem build_items : ([
    "main"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `desk.rs`: its 31 public items have different names. -/
theorem desk_public_items : ([
    "Desk", "WindowOptions", "WindowOptions::new", "WindowOptions::first", "WindowOptions::accept",
    "WindowOptions::closing", "DeskWindow", "Desk::construct", "Desk::new", "Desk::windows", "Desk::front",
    "Desk::is_blocked", "Desk::set_shield", "Desk::cover", "Desk::uncover", "Desk::open",
    "DeskWindow::position", "DeskWindow::place", "DeskWindow::center", "DeskWindow::size",
    "DeskWindow::set_size", "DeskWindow::title", "DeskWindow::set_title", "DeskWindow::set_visible",
    "DeskWindow::align_right", "DeskWindow::let_through", "DeskWindow::heading_height", "DeskWindow::is_open",
    "DeskWindow::bring_to_front", "DeskWindow::request_close", "DeskWindow::close"] : List String).Nodup := by
  decide

/-- `environment.rs`: its 3 public items have different names. -/
theorem environment_public_items : ([
    "RunnerEnvironment", "RunnerEnvironment::new", "RunnerEnvironment::follow"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 12 items have different names. -/
theorem lib_items : ([
    "boxes", "desk", "editor", "environment", "list", "record", "register_types", "runner", "rust_paths",
    "security", "style", "tests"] : List String).Nodup := by
  decide

/-- `list.rs`: its 7 public items have different names. -/
theorem list_public_items : ([
    "MacroAction", "Act", "MacroListOptions", "MacroList", "MacroList::show", "MacroList::names", "is_name"] : List String).Nodup := by
  decide

/-- `record.rs`: its 4 public items have different names. -/
theorem record_public_items : ([
    "NewMacro", "NameCheck", "RecordOptions", "RecordOptions::ask"] : List String).Nodup := by
  decide

/-- `register_types.rs`: its 1 public item has a name. -/
theorem register_types_public_items : ([
    "register_types"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `runner.rs`: its 25 public items have different names. -/
theorem runner_public_items : ([
    "MacroSurface", "MacroDebugger", "MacroRunner", "now", "MacroRunner::new", "MacroRunner::desk",
    "MacroRunner::main_desk", "MacroRunner::add_desk", "MacroRunner::surface", "MacroRunner::set_debugger",
    "MacroRunner::is_running", "MacroRunner::current", "MacroRunner::run", "MacroRunner::run_then",
    "MacroRunner::go_on", "MacroRunner::go_on_then", "MacroRunner::print", "MacroRunner::tell_start",
    "MacroRunner::tell", "MacroRunner::answer", "MacroRunner::resume", "MacroRunner::is_standing",
    "MacroRunner::break_off", "MacroRunner::stop", "MacroRunner::interrupt"] : List String).Nodup := by
  decide

/-- `rust_paths.rs`: its 1 path has a name. -/
theorem rust_paths_paths : ([
    "crate::Desk"] : List String).Nodup := by
  decide

/-- `security.rs`: its 9 public items have different names. -/
theorem security_public_items : ([
    "MacroSecurity", "MacroSecurity::choose", "MacroBar", "MacroBar::new", "MacroBar::control",
    "MacroBar::show", "MacroBar::hide", "MacroBar::is_shown", "MacroBar::message"] : List String).Nodup := by
  decide

/-- `style.rs`: its 9 public items have different names. -/
theorem style_public_items : ([
    "Role", "Role::of", "brush", "themed", "label", "button", "stack", "button_row", "frame"] : List String).Nodup := by
  decide

/-- `editor/assist.rs`: its 9 public items have different names. -/
theorem editor_assist_public_items : ([
    "CodeWindow::attach_help", "CodeWindow::show_names", "CodeWindow::show_constants",
    "CodeWindow::close_lists", "CodeWindow::show_signature", "CodeWindow::follow_signature",
    "CodeWindow::has_insight", "CodeWindow::hide_insight", "CodeWindow::show_hint"] : List String).Nodup := by
  decide

/-- `editor/browser.rs`: its 3 public items have different names. -/
theorem editor_browser_public_items : ([
    "ObjectBrowser", "ObjectBrowser::control", "VisualBasicEditor::show_browser"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `editor/code.rs`: its 28 public items have different names. -/
theorem editor_code_public_items : ([
    "CodeWindow", "CodeWindow::new", "CodeWindow::control", "CodeWindow::area", "CodeWindow::take_options",
    "CodeWindow::caret", "CodeWindow::line", "CodeWindow::focus", "CodeWindow::select", "CodeWindow::go_to",
    "CodeWindow::show_span", "CodeWindow::later", "CodeWindow::refresh", "CodeWindow::procedure",
    "CodeWindow::place_of", "CodeWindow::show_procedure", "CodeWindow::toggle_breakpoint",
    "CodeWindow::toggle_bookmark", "CodeWindow::redraw_marks", "CodeWindow::statement_on",
    "CodeWindow::comment", "CodeWindow::indent", "CodeWindow::delete", "CodeWindow::insert",
    "CodeWindow::takes_key", "is_syntax", "statement_on", "focus"] : List String).Nodup := by
  decide

/-- `editor/commands.rs`: its 6 public items have different names. -/
theorem editor_commands_public_items : ([
    "Keys", "VisualBasicCommand", "VisualBasicCommand::label", "VisualBasicCommand::keys",
    "VisualBasicCommand::name", "Entry"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `editor/debug.rs`: its 28 public items have different names. -/
theorem editor_debug_public_items : ([
    "State", "Debugging", "Debugging::state", "Debugging::is_standing", "Debugging::line_is_over",
    "Debugging::level", "VisualBasicEditor::begin_debugging", "VisualBasicEditor::debugger",
    "VisualBasicEditor::print", "VisualBasicEditor::running", "VisualBasicEditor::standing",
    "VisualBasicEditor::breakpoints_changed", "VisualBasicEditor::update_running", "VisualBasicEditor::calls",
    "VisualBasicEditor::scope", "VisualBasicEditor::show_call", "VisualBasicEditor::show_values",
    "VisualBasicEditor::value_of", "VisualBasicEditor::run", "VisualBasicEditor::step",
    "VisualBasicEditor::start", "VisualBasicEditor::run_to_cursor", "VisualBasicEditor::reset",
    "VisualBasicEditor::ask_to_reset", "VisualBasicEditor::set_next_statement", "VisualBasicEditor::compile",
    "VisualBasicEditor::show_macros", "VisualBasicEditor::act"] : List String).Nodup := by
  decide

/-- `editor/demand.rs`: its 6 public items have different names. -/
theorem editor_demand_public_items : ([
    "EditorOnDemand", "EditorOnDemand::new", "EditorOnDemand::made", "EditorOnDemand::editor",
    "EditorOnDemand::refresh", "EditorOnDemand::actions"] : List String).Nodup := by
  decide

/-- `editor/dialogs.rs`: its 4 public items have different names. -/
theorem editor_dialogs_public_items : ([
    "VisualBasicEditor::ask_procedure", "VisualBasicEditor::show_references", "VisualBasicEditor::show_options",
    "VisualBasicEditor::show_project_properties"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `editor/files.rs`: its 25 public items have different names. -/
theorem editor_files_public_items : ([
    "CodeFile", "Mark", "CodeFile::name", "CodeFile::revision", "CodeFile::text", "CodeFile::index",
    "CodeFile::kind", "CodeFile::lines_with", "CodeFile::has_mark", "CodeFile::set_mark",
    "CodeFile::clear_marks", "OpenProject", "OpenProject::new", "OpenProject::title", "OpenProject::set_title",
    "OpenProject::name", "OpenProject::is_locked", "OpenProject::file", "OpenProject::files",
    "OpenProject::is_behind", "OpenProject::follow", "OpenProject::is_newer", "OpenProject::apply",
    "OpenProject::compilation", "OpenProject::rename"] : List String).Nodup := by
  decide

/-- `editor/host.rs`: its 5 public items have different names. -/
theorem editor_host_public_items : ([
    "EditorDocument", "EditorProperty", "EditorProperty::new", "EditorProperty::with_choices", "EditorHost"] : List String).Nodup := by
  decide

/-- `editor/icons.rs`: its 8 public items have different names. -/
theorem editor_icons_public_items : ([
    "icon_of_kind", "VisualBasicIcon", "VisualBasicIcon::icon_property", "VisualBasicIcon::construct",
    "VisualBasicIcon::new", "VisualBasicIcon::of", "VisualBasicIcon::icon", "VisualBasicIcon::set_icon"] : List String).Nodup := by
  decide

/-- `editor/layout.rs`: its 11 public items have different names. -/
theorem editor_layout_public_items : ([
    "EditorPane", "EditorPane::title", "Layout", "icon_button", "pane", "strip", "tab", "Layout::new",
    "Layout::arrange", "gesture_of", "entries"] : List String).Nodup := by
  decide

/-- `editor/mod.rs`: its 21 public items have different names. -/
theorem editor_mod_public_items : ([
    "VisualBasicEditor", "VisualBasicEditor::new", "VisualBasicEditor::control", "VisualBasicEditor::runner",
    "VisualBasicEditor::host", "VisualBasicEditor::desk", "VisualBasicEditor::options",
    "VisualBasicEditor::set_options", "VisualBasicEditor::options_changed", "VisualBasicEditor::tell",
    "VisualBasicEditor::show", "VisualBasicEditor::is_shown", "VisualBasicEditor::hide",
    "VisualBasicEditor::refresh", "VisualBasicEditor::apply", "VisualBasicEditor::show_module",
    "VisualBasicEditor::show_macro", "VisualBasicEditor::is_pane_shown", "VisualBasicEditor::show_pane",
    "VisualBasicEditor::is_enabled", "VisualBasicEditor::execute"] : List String).Nodup := by
  decide

/-- `editor/options.rs`: its 1 public item has a name. -/
theorem editor_options_public_items : ([
    "CodeOptions"] : List String).Nodup := by
  decide

/-- `editor/paint.rs`: its 13 public items have different names. -/
theorem editor_paint_public_items : ([
    "Ink", "inks_of_line", "goes_on_comment", "Palette", "Palette::new", "Flaw", "Paint", "Paint::new",
    "Paint::attach", "MarkMargin", "MarkMargin::construct", "MarkMargin::new", "MarkMargin::attach"] : List String).Nodup := by
  decide

/-- `editor/projects.rs`: its 23 public items have different names. -/
theorem editor_projects_public_items : ([
    "icon_of_module", "ProjectTree", "ProjectTree::new", "ProjectTree::control", "ProjectTree::buttons",
    "ProjectTree::focus", "ProjectTree::selected_project", "ProjectTree::selected_module",
    "ProjectTree::select", "ProjectTree::follow_captions", "ProjectTree::fill", "fill_menu",
    "VisualBasicEditor::module_chosen", "VisualBasicEditor::add_module", "VisualBasicEditor::insert_module",
    "VisualBasicEditor::can_remove_module", "VisualBasicEditor::ask_to_remove",
    "VisualBasicEditor::rename_module", "VisualBasicEditor::import_file", "VisualBasicEditor::import_module",
    "VisualBasicEditor::export_file", "VisualBasicEditor::insert_file", "VisualBasicEditor::ask_password"] : List String).Nodup := by
  decide

/-- `editor/properties.rs`: its 8 public items have different names. -/
theorem editor_properties_public_items : ([
    "PropertyList", "PropertyList::new", "PropertyList::control", "PropertyList::focus", "PropertyList::fill",
    "PropertyList::show", "VisualBasicEditor::rename_project", "VisualBasicEditor::is_program"] : List String).Nodup := by
  decide

/-- `editor/search.rs`: its 9 public items have different names. -/
theorem editor_search_public_items : ([
    "SearchScope", "Direction", "SearchOptions", "Search", "Search::has_text", "places_of",
    "VisualBasicEditor::show_search", "VisualBasicEditor::find_next", "VisualBasicEditor::show_definition"] : List String).Nodup := by
  decide

/-- `editor/text.rs`: its 10 public items have different names. -/
theorem editor_text_public_items : ([
    "SourceText", "SourceText::new", "SourceText::byte_of", "SourceText::offset_of", "SourceText::range_of",
    "SourceText::line", "SourceText::line_span", "SourceText::line_at", "SourceText::expression_at",
    "difference"] : List String).Nodup := by
  decide

/-- `editor/tools.rs`: its 17 public items have different names. -/
theorem editor_tools_public_items : ([
    "Tools", "Tools::new", "Tools::attach", "Tools::take_options", "Tools::show", "Tools::focus",
    "Tools::print", "Tools::printed", "Tools::watches", "Tools::set_watch", "Tools::remove_watch",
    "Tools::selected_watch", "Tools::show_values", "Tools::fill_errors", "VisualBasicEditor::fill_errors",
    "VisualBasicEditor::errors_changed", "VisualBasicEditor::show_calls"] : List String).Nodup := by
  decide

/-- `editor/watches.rs`: its 8 public items have different names. -/
theorem editor_watches_public_items : ([
    "is_checked", "WatchKind", "Watch", "Watch::context", "VisualBasicEditor::value_of_watch",
    "VisualBasicEditor::ask_watch", "VisualBasicEditor::show_quick_watch", "fill"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsVisualBasic.PublicItems
