/-!
  # FerroUI.Controls.Presentation: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.FerroUIControlsPresentation.PublicItemsPart03

/-- `macros/mod.rs`: its 17 public items have different names. -/
theorem macros_mod_public_items : ([
    "PresentationApplication", "PresentationMacros", "PresentationMacros::new",
    "PresentationMacros::powerpoint", "PresentationMacros::changed", "PresentationMacros::security",
    "PresentationMacros::set_security", "PresentationMacros::add", "PresentationMacros::remove",
    "PresentationMacros::follow", "PresentationMacros::macros_of", "PresentationMacros::is_blocked",
    "PresentationMacros::enable_content", "PresentationMacros::name_of", "PresentationMacros::documents",
    "PresentationMacros::names_of", "PresentationMacros::is_running"] : List String).Nodup := by
  decide

/-- `macros/runner.rs`: its 14 public items have different names. -/
theorem macros_runner_public_items : ([
    "Running", "Running::new", "PresentationMacros::runner", "PresentationMacros::running",
    "PresentationMacros::title", "PresentationMacros::place_desk", "PresentationMacros::place_desk_in",
    "PresentationMacros::run", "PresentationMacros::run_of", "PresentationMacros::run_in",
    "PresentationMacros::run_for_shape", "PresentationMacros::show_list", "PresentationMacros::show_list_with",
    "PresentationMacros::show_security"] : List String).Nodup := by
  decide

/-- `macros/show.rs`: its 1 public item has a name. -/
theorem macros_show_public_items : ([
    "RunningShow"] : List String).Nodup := by
  decide

/-- `macros/visual_basic.rs`: its 4 public items have different names. -/
theorem macros_visual_basic_public_items : ([
    "Projects", "PresentationMacros::place_for_editor", "PresentationMacros::visual_basic",
    "PresentationMacros::show_visual_basic"] : List String).Nodup := by
  decide

/-- `objects/cells.rs`: its 3 public items have different names. -/
theorem objects_cells_public_items : ([
    "empty_workbook", "Cells", "Cells::open_file"] : List String).Nodup := by
  decide

/-- `objects/mod.rs`: its 9 public items have different names. -/
theorem objects_mod_public_items : ([
    "ObjectEditor", "ObjectEditorFactory", "ObjectHost", "ObjectHost::new", "ObjectHost::changed",
    "ObjectHost::execute", "ObjectHost::renderer", "built_in", "empty_workbook"] : List String).Nodup := by
  decide

/-- `objects/slides.rs`: its 2 public items have different names. -/
theorem objects_slides_public_items : ([
    "Slides", "Slides::open_file"] : List String).Nodup := by
  decide

/-- `panes/accessibility.rs`: its 2 public items have different names. -/
theorem panes_accessibility_public_items : ([
    "AccessibilityPane", "AccessibilityPane::create"] : List String).Nodup := by
  decide

/-- `panes/animation.rs`: its 2 public items have different names. -/
theorem panes_animation_public_items : ([
    "AnimationPane", "AnimationPane::create"] : List String).Nodup := by
  decide

/-- `panes/comments.rs`: its 2 public items have different names. -/
theorem panes_comments_public_items : ([
    "CommentsPane", "CommentsPane::create"] : List String).Nodup := by
  decide

/-- `panes/compare.rs`: its 2 public items have different names. -/
theorem panes_compare_public_items : ([
    "ComparePane", "ComparePane::create"] : List String).Nodup := by
  decide

/-- `panes/diagram.rs`: its 2 public items have different names. -/
theorem panes_diagram_public_items : ([
    "DiagramPane", "DiagramPane::create"] : List String).Nodup := by
  decide

/-- `panes/form.rs`: its 2 public items have different names. -/
theorem panes_form_public_items : ([
    "Form", "first"] : List String).Nodup := by
  decide

/-- `panes/format.rs`: its 4 public items have different names. -/
theorem panes_format_public_items : ([
    "FormatPane", "FormatPane::create", "inches", "from_inches"] : List String).Nodup := by
  decide

/-- `panes/mod.rs`: its 4 public items have different names. -/
theorem panes_mod_public_items : ([
    "Pane", "create", "flat_button", "frame"] : List String).Nodup := by
  decide

/-- `panes/quiet.rs`: its 4 public items have different names. -/
theorem panes_quiet_public_items : ([
    "WhenQuiet", "WhenQuiet::new", "WhenQuiet::changed", "WhenQuiet::stop"] : List String).Nodup := by
  decide

/-- `panes/reuse.rs`: its 2 public items have different names. -/
theorem panes_reuse_public_items : ([
    "ReusePane", "ReusePane::create"] : List String).Nodup := by
  decide

/-- `panes/rows.rs`: its 4 public items have different names. -/
theorem panes_rows_public_items : ([
    "Rows", "Rows::new", "Rows::item", "Rows::set"] : List String).Nodup := by
  decide

/-- `panes/selection.rs`: its 2 public items have different names. -/
theorem panes_selection_public_items : ([
    "SelectionPane", "SelectionPane::create"] : List String).Nodup := by
  decide

/-- `panes/spelling.rs`: its 2 public items have different names. -/
theorem panes_spelling_public_items : ([
    "SpellingPane", "SpellingPane::create"] : List String).Nodup := by
  decide

/-- `panes/text.rs`: its 3 public items have different names. -/
theorem panes_text_public_items : ([
    "add_characters", "add_bullets", "add_paragraph"] : List String).Nodup := by
  decide

/-- `show/host.rs`: its 5 public items have different names. -/
theorem show_host_public_items : ([
    "ShowHost", "ShowHost::start", "ShowHost::session", "ShowHost::views", "ShowHost::view"] : List String).Nodup := by
  decide

/-- `show/ink.rs`: its 10 public items have different names. -/
theorem show_ink_public_items : ([
    "InkStroke", "InkStroke::new", "InkStroke::add", "InkStroke::is_near", "Overlay", "ShowInkLayer",
    "ShowInkLayer::construct", "ShowInkLayer::new", "ShowInkLayer::of", "ShowInkLayer::set_session"] : List String).Nodup := by
  decide

/-- `show/media_player.rs`: its 2 public items have different names. -/
theorem show_media_player_public_items : ([
    "MediaElementPlayers", "MediaElementPlayers::new"] : List String).Nodup := by
  decide

/-- `show/mod.rs`: its 9 items have different names. -/
theorem show_mod_items : ([
    "host", "ink", "media", "media_player", "presenter", "session", "surface", "tests", "view"] : List String).Nodup := by
  decide

/-- `show/presenter.rs`: its 9 public items have different names. -/
theorem show_presenter_public_items : ([
    "PresenterView", "time_text", "PresenterView::construct", "PresenterView::new", "PresenterView::view",
    "PresenterView::notes", "PresenterView::counter", "PresenterView::set_swap_handler",
    "PresenterView::set_session"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `show/session.rs`: its 73 public items have different names. -/
theorem show_session_public_items : ([
    "ShowTool", "ShowChange", "ShowPreview", "OpenPlayer", "ShowSession", "ShowSession::new",
    "ShowSession::with_settings", "ShowSession::preview", "ShowSession::start", "ShowSession::begin_rehearsal",
    "ShowSession::is_rehearsing", "ShowSession::rehearsed", "ShowSession::set_clock", "ShowSession::renderer",
    "ShowSession::presentation", "ShowSession::read", "ShowSession::act", "ShowSession::act_quietly",
    "ShowSession::tick", "ShowSession::changed", "ShowSession::link_opened", "ShowSession::macro_asked",
    "ShowSession::look", "ShowSession::look_after_next", "ShowSession::slide", "ShowSession::slide_size",
    "ShowSession::is_over", "ShowSession::next", "ShowSession::previous", "ShowSession::go_to",
    "ShowSession::go_to_following", "ShowSession::go_to_first", "ShowSession::go_to_last", "ShowSession::end",
    "ShowSession::click", "ShowSession::hover", "ShowSession::link_at", "ShowSession::toggle_curtain",
    "ShowSession::toggle_paused", "ShowSession::elapsed", "ShowSession::slide_time",
    "ShowSession::restart_slide_time", "ShowSession::is_timer_running", "ShowSession::set_is_timer_running",
    "ShowSession::restart_timer", "ShowSession::tool", "ShowSession::set_tool", "ShowSession::pen_color",
    "ShowSession::set_pen_color", "ShowSession::highlighter_color", "ShowSession::set_highlighter_color",
    "ShowSession::laser", "ShowSession::set_laser", "ShowSession::focused_link", "ShowSession::focus_link",
    "ShowSession::activate_link", "ShowSession::strokes", "ShowSession::all_strokes",
    "ShowSession::with_current_stroke", "ShowSession::shows_ink", "ShowSession::set_shows_ink",
    "ShowSession::begin_stroke", "ShowSession::extend_stroke", "ShowSession::end_stroke", "ShowSession::erase",
    "ShowSession::clear_ink", "ShowSession::zoom", "ShowSession::set_zoom", "ShowSession::zoom_by",
    "ShowSession::set_media", "ShowSession::players", "ShowSession::media_position", "ShowSession::toggle_media"] : List String).Nodup := by
  decide

/-- `show/surface.rs`: its 9 public items have different names. -/
theorem show_surface_public_items : ([
    "ShowSurface", "ShowSurface::construct", "ShowSurface::new", "ShowSurface::sheet", "ShowSurface::recorded",
    "ShowSurface::show", "ShowSurface::show_slide", "ShowSurface::show_players", "ShowSurface::hide_players"] : List String).Nodup := by
  decide

/-- `show/view.rs`: its 16 public items have different names. -/
theorem show_view_public_items : ([
    "SlideShowView", "SlideShowView::construct", "SlideShowView::new", "SlideShowView::session",
    "SlideShowView::set_session", "SlideShowView::set_is_companion", "SlideShowView::set_has_buttons",
    "SlideShowView::recorded", "SlideShowView::to_slide", "SlideShowView::toggle_zoom",
    "SlideShowView::has_all_slides", "SlideShowView::show_all_slides", "SlideShowView::hide_all_slides",
    "SlideShowView::show_menu", "SlideShowView::link_at", "icon_button"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsPresentation.PublicItemsPart03
