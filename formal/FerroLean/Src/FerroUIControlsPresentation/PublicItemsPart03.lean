/-!
  # FerroUI.Controls.Presentation: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.FerroUIControlsPresentation.PublicItemsPart03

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

/-- `show/host.rs`: its 4 public items have different names. -/
theorem show_host_public_items : ([
    "ShowHost", "ShowHost::start", "ShowHost::session", "ShowHost::views"] : List String).Nodup := by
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
/-- `show/session.rs`: its 71 public items have different names. -/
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
    "ShowSession::toggle_paused", "ShowSession::elapsed", "ShowSession::is_timer_running",
    "ShowSession::set_is_timer_running", "ShowSession::restart_timer", "ShowSession::tool",
    "ShowSession::set_tool", "ShowSession::pen_color", "ShowSession::set_pen_color",
    "ShowSession::highlighter_color", "ShowSession::set_highlighter_color", "ShowSession::laser",
    "ShowSession::set_laser", "ShowSession::focused_link", "ShowSession::focus_link",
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
