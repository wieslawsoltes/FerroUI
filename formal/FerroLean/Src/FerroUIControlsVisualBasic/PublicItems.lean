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
/-- `desk.rs`: its 29 public items have different names. -/
theorem desk_public_items : ([
    "Desk", "WindowOptions", "WindowOptions::new", "WindowOptions::first", "WindowOptions::accept",
    "WindowOptions::closing", "DeskWindow", "Desk::construct", "Desk::new", "Desk::windows", "Desk::front",
    "Desk::is_blocked", "Desk::set_shield", "Desk::open", "DeskWindow::position", "DeskWindow::place",
    "DeskWindow::center", "DeskWindow::size", "DeskWindow::set_size", "DeskWindow::title",
    "DeskWindow::set_title", "DeskWindow::set_visible", "DeskWindow::align_right", "DeskWindow::let_through",
    "DeskWindow::heading_height", "DeskWindow::is_open", "DeskWindow::bring_to_front",
    "DeskWindow::request_close", "DeskWindow::close"] : List String).Nodup := by
  decide

/-- `environment.rs`: its 3 public items have different names. -/
theorem environment_public_items : ([
    "RunnerEnvironment", "RunnerEnvironment::new", "RunnerEnvironment::follow"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 11 items have different names. -/
theorem lib_items : ([
    "boxes", "desk", "environment", "list", "record", "register_types", "runner", "rust_paths", "security",
    "style", "tests"] : List String).Nodup := by
  decide

/-- `list.rs`: its 6 public items have different names. -/
theorem list_public_items : ([
    "MacroAction", "MacroListOptions", "MacroList", "MacroList::show", "MacroList::names", "is_name"] : List String).Nodup := by
  decide

/-- `record.rs`: its 4 public items have different names. -/
theorem record_public_items : ([
    "NewMacro", "NameCheck", "RecordOptions", "RecordOptions::ask"] : List String).Nodup := by
  decide

/-- `register_types.rs`: its 1 public item has a name. -/
theorem register_types_public_items : ([
    "register_types"] : List String).Nodup := by
  decide

/-- `runner.rs`: its 21 public items have different names. -/
theorem runner_public_items : ([
    "MacroSurface", "MacroDebugger", "MacroRunner", "now", "MacroRunner::new", "MacroRunner::desk",
    "MacroRunner::surface", "MacroRunner::set_debugger", "MacroRunner::is_running", "MacroRunner::current",
    "MacroRunner::run", "MacroRunner::run_then", "MacroRunner::go_on", "MacroRunner::go_on_then",
    "MacroRunner::print", "MacroRunner::tell_start", "MacroRunner::tell", "MacroRunner::answer",
    "MacroRunner::resume", "MacroRunner::stop", "MacroRunner::interrupt"] : List String).Nodup := by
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

end FerroLean.Src.FerroUIControlsVisualBasic.PublicItems
