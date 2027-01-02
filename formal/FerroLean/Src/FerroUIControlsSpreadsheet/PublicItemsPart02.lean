/-!
  # FerroUI.Controls.Spreadsheet: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart02

/-- `editor/menus.rs`: its 9 public items have different names. -/
theorem editor_menus_public_items : ([
    "Entry", "Entry::other", "commands", "SpreadsheetEditor::items", "SpreadsheetEditor::show_menu",
    "SpreadsheetEditor::show_grid_menu", "SpreadsheetEditor::grid_menu", "SpreadsheetEditor::show_tab_menu",
    "SpreadsheetEditor::set_tab_color"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `editor/mod.rs`: its 31 public items have different names. -/
theorem editor_mod_public_items : ([
    "EditorRequest", "EditorRequest::handle", "EditorChrome", "SpreadsheetEditor",
    "SpreadsheetEditor::is_read_only_property", "SpreadsheetEditor::construct", "SpreadsheetEditor::new",
    "SpreadsheetEditor::grid", "SpreadsheetEditor::formula_box", "SpreadsheetEditor::sheet_tabs",
    "SpreadsheetEditor::search_bar", "SpreadsheetEditor::is_read_only", "SpreadsheetEditor::set_is_read_only",
    "SpreadsheetEditor::session", "SpreadsheetEditor::set_session", "SpreadsheetEditor::chrome",
    "SpreadsheetEditor::set_chrome", "SpreadsheetEditor::is_metric", "SpreadsheetEditor::set_is_metric",
    "SpreadsheetEditor::pivot_field_list", "SpreadsheetEditor::shows_pivot_fields",
    "SpreadsheetEditor::set_shows_pivot_fields", "SpreadsheetEditor::focus_cells",
    "SpreadsheetEditor::last_colors", "SpreadsheetEditor::last_functions", "SpreadsheetEditor::status",
    "SpreadsheetEditor::status_changed", "SpreadsheetEditor::post_status",
    "SpreadsheetEditor::command_requested", "SpreadsheetEditor::execute", "SpreadsheetEditor::execute_named"] : List String).Nodup := by
  decide

/-- `editor/numbers.rs`: its 8 public items have different names. -/
theorem editor_numbers_public_items : ([
    "EditorNumber", "EditorNumber::label", "EditorNumber::icon", "EditorNumber::unit", "EditorNumber::step",
    "EditorNumber::range", "SpreadsheetEditor::number", "SpreadsheetEditor::set_number"] : List String).Nodup := by
  decide

/-- `editor/pivots/fields.rs`: its 13 public items have different names. -/
theorem editor_pivots_fields_public_items : ([
    "PivotFieldList", "PivotFieldList::construct", "PivotFieldList::new", "PivotFieldList::set_editor",
    "PivotFieldList::show", "PivotFieldList::check", "PivotFieldList::area_names",
    "PivotFieldList::field_places", "PivotFieldList::area_place", "PivotFieldList::defer_check",
    "PivotFieldList::run_update", "PivotFieldList::search_box", "SpreadsheetEditor::update_fields"] : List String).Nodup := by
  decide

/-- `editor/pivots/menus.rs`: its 7 public items have different names. -/
theorem editor_pivots_menus_public_items : ([
    "SpreadsheetEditor::show_pivot_filter", "SpreadsheetEditor::open_pivot_filter",
    "SpreadsheetEditor::show_label_filter", "SpreadsheetEditor::show_date_filter",
    "SpreadsheetEditor::show_value_filter", "SpreadsheetEditor::show_pivot_top", "show_when"] : List String).Nodup := by
  decide

/-- `editor/pivots/mod.rs`: its 22 public items have different names. -/
theorem editor_pivots_mod_public_items : ([
    "ActivePivot", "ActivePivot::new", "ActivePivot::table", "ActivePivot::field", "ActivePivot::value",
    "ActivePivot::target_name", "ActivePivot::has_inner_field", "SpreadsheetEditor::active_pivot",
    "SpreadsheetEditor::edit_covering", "SpreadsheetEditor::stay_in_pivot", "SpreadsheetEditor::change_pivot",
    "SpreadsheetEditor::change_pivot_style", "SpreadsheetEditor::toggle_pivot_item",
    "SpreadsheetEditor::sort_pivot", "SpreadsheetEditor::group_pivot", "SpreadsheetEditor::show_pivot_details",
    "SpreadsheetEditor::run_for_pivot", "SpreadsheetEditor::summarize_menu", "SpreadsheetEditor::show_as_menu",
    "SpreadsheetEditor::pivot_menu", "SpreadsheetEditor::clear_field_filter", "SpreadsheetEditor::filter_pivot"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `editor/run.rs`: its 41 public items have different names. -/
theorem editor_run_public_items : ([
    "Preview", "lines_of", "SpreadsheetEditor::target", "SpreadsheetEditor::edit",
    "SpreadsheetEditor::preview_with", "SpreadsheetEditor::format", "SpreadsheetEditor::preview_format",
    "SpreadsheetEditor::set_font_name", "SpreadsheetEditor::set_font_size", "SpreadsheetEditor::set_font_color",
    "SpreadsheetEditor::set_fill_color", "SpreadsheetEditor::set_number_format",
    "SpreadsheetEditor::border_line", "SpreadsheetEditor::set_border_line",
    "SpreadsheetEditor::apply_cell_style", "SpreadsheetEditor::preview_cell_style",
    "SpreadsheetEditor::change_lines", "SpreadsheetEditor::list_range", "SpreadsheetEditor::whole_list",
    "SpreadsheetEditor::sorted_range", "SpreadsheetEditor::select_like", "SpreadsheetEditor::change_page",
    "SpreadsheetEditor::set_page", "SpreadsheetEditor::with_table", "SpreadsheetEditor::change_table_style",
    "SpreadsheetEditor::apply_table_style", "SpreadsheetEditor::preview_table_style",
    "SpreadsheetEditor::add_rule", "SpreadsheetEditor::preview_rule", "SpreadsheetEditor::change_drawings",
    "SpreadsheetEditor::insert_object", "SpreadsheetEditor::insert_shape", "SpreadsheetEditor::draw_shape",
    "SpreadsheetEditor::draw_text_box", "SpreadsheetEditor::chart_series", "SpreadsheetEditor::insert_chart",
    "SpreadsheetEditor::insert_chart_of", "SpreadsheetEditor::change_chart", "SpreadsheetEditor::run",
    "SpreadsheetEditor::paste", "SpreadsheetEditor::group_lines"] : List String).Nodup := by
  decide

/-- `editor/status.rs`: its 9 public items have different names. -/
theorem editor_status_public_items : ([
    "EditorStatus", "EditorContext", "number_category", "EditorStatus::new", "EditorStatus::is_toggle",
    "EditorStatus::is_checked", "EditorStatus::is_enabled", "EditorStatus::contexts",
    "EditorStatus::is_flyout_enabled"] : List String).Nodup := by
  decide

/-- `flyouts/cells.rs`: its 12 public items have different names. -/
theorem flyouts_cells_public_items : ([
    "number_gallery", "accounting_menu", "style_gallery", "table_gallery", "pivot_gallery", "quick_rules",
    "rule_gallery", "icon_gallery", "font_palette", "fill_palette", "tab_palette", "line_palette"] : List String).Nodup := by
  decide

/-- `flyouts/drawings.rs`: its 17 public items have different names. -/
theorem flyouts_drawings_public_items : ([
    "shape_picker", "style_gallery", "effect_gallery", "apply_color", "fill_palette", "outline_flyout",
    "picture_style_gallery", "correction_gallery", "recolor_gallery", "transparency_gallery", "reset_pictures",
    "insert_gallery", "kind_gallery", "layout_gallery", "chart_style_gallery", "chart_color_gallery",
    "chart_element_menu"] : List String).Nodup := by
  decide

/-- `flyouts/formulas.rs`: its 3 public items have different names. -/
theorem flyouts_formulas_public_items : ([
    "menu", "names", "SpreadsheetEditor::ask_function"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `flyouts/gallery.rs`: its 33 public items have different names. -/
theorem flyouts_gallery_public_items : ([
    "Act", "Run", "Choice", "Choice::new", "Choice::act", "Part", "Row", "Row::other", "Gallery",
    "Gallery::new", "Gallery::part", "Gallery::labels", "Gallery::selected", "Gallery::fitting_rows",
    "Gallery::rows", "Gallery::row", "Gallery::commands", "Gallery::control", "FlyoutRow", "FlyoutChoices",
    "FlyoutChoices::new", "FlyoutChoices::groups", "FlyoutChoices::count", "FlyoutChoices::tile_size",
    "FlyoutChoices::labels", "FlyoutChoices::selected", "FlyoutChoices::rows", "FlyoutChoices::pick_row",
    "FlyoutChoices::preview", "FlyoutChoices::pick", "add_rows", "SetColor", "palette"] : List String).Nodup := by
  decide

/-- `flyouts/menus.rs`: its 1 public item has a name. -/
theorem flyouts_menus_public_items : ([
    "SpreadsheetEditor::flyout_menu"] : List String).Nodup := by
  decide

/-- `flyouts/mod.rs`: its 15 public items have different names. -/
theorem flyouts_mod_public_items : ([
    "EditorFlyout", "EditorFlyout::name", "EditorFlyout::label", "EditorFlyout::icon",
    "EditorFlyout::from_name", "EditorFlyout::is_palette", "SpreadsheetEditor::flyout_choices",
    "SpreadsheetEditor::flyout_commands", "SpreadsheetEditor::flyout_content", "SpreadsheetEditor::flyout",
    "SpreadsheetEditor::show_flyout", "SpreadsheetEditor::last_color", "SpreadsheetEditor::last_color_shown",
    "SpreadsheetEditor::apply_last_color", "SpreadsheetEditor::reset_pictures"] : List String).Nodup := by
  decide

/-- `flyouts/page.rs`: its 7 public items have different names. -/
theorem flyouts_page_public_items : ([
    "theme_gallery", "color_gallery", "font_gallery", "margin_gallery", "paper_menu", "fit_menu",
    "orientation_menu"] : List String).Nodup := by
  decide

/-- `flyouts/sample.rs`: its 12 public items have different names. -/
theorem flyouts_sample_public_items : ([
    "workbook_tile", "Form", "CellSamples", "CellSamples::new", "CellSamples::tile", "drawing_of",
    "DrawingSamples", "DrawingSamples::new", "DrawingSamples::tile", "DrawingSamples::picture",
    "DrawingSamples::small_copy", "DrawingSamples::chart"] : List String).Nodup := by
  decide

/-- `flyouts/sparklines.rs`: its 5 public items have different names. -/
theorem flyouts_sparklines_public_items : ([
    "group_of", "style_gallery", "marker_menu", "axis_menu", "color_palette"] : List String).Nodup := by
  decide

/-- `flyouts/symbols.rs`: its 1 public item has a name. -/
theorem flyouts_symbols_public_items : ([
    "gallery"] : List String).Nodup := by
  decide

/-- `grid/assist.rs`: its 12 public items have different names. -/
theorem grid_assist_public_items : ([
    "Assist", "popup_with", "presenter", "SpreadsheetGrid::close_assist", "SpreadsheetGrid::is_list_open",
    "SpreadsheetGrid::list_items", "SpreadsheetGrid::assist_key", "SpreadsheetGrid::open_list",
    "SpreadsheetGrid::update_assist", "SpreadsheetGrid::hover", "SpreadsheetGrid::close_note",
    "SpreadsheetGrid::show_prompt"] : List String).Nodup := by
  decide

/-- `grid/clipboard.rs`: its 10 public items have different names. -/
theorem grid_clipboard_public_items : ([
    "picture_of", "SpreadsheetGrid::copy", "SpreadsheetGrid::cut", "SpreadsheetGrid::paste",
    "SpreadsheetGrid::paste_on_enter", "SpreadsheetGrid::can_repaste", "SpreadsheetGrid::repaste",
    "SpreadsheetGrid::paste_text", "SpreadsheetGrid::insert_picture", "SpreadsheetGrid::insert_drawing"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `grid/drawings.rs`: its 31 public items have different names. -/
theorem grid_drawings_public_items : ([
    "DrawingHandle", "DrawingFrame", "DrawingFrame::at", "DrawingFrame::turn_handle", "DrawingFrame::corners",
    "DrawingFrame::around", "SpreadsheetGrid::selected_drawings", "SpreadsheetGrid::select_drawings",
    "SpreadsheetGrid::forget_lost_drawings", "SpreadsheetGrid::drawing_under", "SpreadsheetGrid::frame_of",
    "SpreadsheetGrid::size_of", "SpreadsheetGrid::can_turn", "SpreadsheetGrid::press_drawing",
    "SpreadsheetGrid::picks_drawings", "SpreadsheetGrid::set_picks_drawings",
    "SpreadsheetGrid::writes_pivot_queries", "SpreadsheetGrid::set_writes_pivot_queries",
    "SpreadsheetGrid::select_drawings_in", "SpreadsheetGrid::drawing_cursor", "SpreadsheetGrid::dragged_frames",
    "SpreadsheetGrid::anchor_in", "SpreadsheetGrid::place_drawings", "SpreadsheetGrid::angle_of",
    "SpreadsheetGrid::size_drawings", "SpreadsheetGrid::set_drawing_angle", "SpreadsheetGrid::turn_drawings",
    "SpreadsheetGrid::move_drawings", "SpreadsheetGrid::size_drawing", "SpreadsheetGrid::drawing_key",
    "SpreadsheetGrid::remove_drawings"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `grid/editing.rs`: its 32 public items have different names. -/
theorem grid_editing_public_items : ([
    "CellEditMode", "GridAnswer", "GridQuestion", "Commit", "Editing", "make_plain", "register",
    "SpreadsheetGrid::set_up_cell_box", "SpreadsheetGrid::set_formula_bar", "SpreadsheetGrid::edit_mode",
    "SpreadsheetGrid::edit_text", "SpreadsheetGrid::begin_edit", "SpreadsheetGrid::active_box",
    "SpreadsheetGrid::typed", "SpreadsheetGrid::replace_typed", "SpreadsheetGrid::measure_cell_box",
    "SpreadsheetGrid::arrange_cell_box", "SpreadsheetGrid::place_cell_box", "SpreadsheetGrid::edited_area",
    "SpreadsheetGrid::show_cell_in_bar", "SpreadsheetGrid::edit_frames", "SpreadsheetGrid::shown_references",
    "SpreadsheetGrid::move_reference", "SpreadsheetGrid::is_pointing", "SpreadsheetGrid::point_at",
    "SpreadsheetGrid::pointed_cells", "SpreadsheetGrid::edit_key", "SpreadsheetGrid::finish_edit",
    "SpreadsheetGrid::cancel_edit", "SpreadsheetGrid::commit", "SpreadsheetGrid::set_question_handler",
    "SpreadsheetGrid::format_typed"] : List String).Nodup := by
  decide

/-- `grid/keyboard.rs`: its 10 public items have different names. -/
theorem grid_keyboard_public_items : ([
    "platform_keys", "register", "SpreadsheetGrid::focus_cells", "SpreadsheetGrid::is_mirrored",
    "SpreadsheetGrid::ready_key", "SpreadsheetGrid::extends", "SpreadsheetGrid::set_extends",
    "SpreadsheetGrid::is_end_mode", "SpreadsheetGrid::clear_contents", "rows_of"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `grid/mod.rs`: its 32 public items have different names. -/
theorem grid_mod_public_items : ([
    "GridMenu", "GridRequest", "SpreadsheetGrid", "Extends", "SpreadsheetGrid::heading_background_property",
    "SpreadsheetGrid::heading_foreground_property", "SpreadsheetGrid::heading_border_brush_property",
    "SpreadsheetGrid::accent_brush_property", "SpreadsheetGrid::construct", "SpreadsheetGrid::new",
    "SpreadsheetGrid::session", "SpreadsheetGrid::set_session", "SpreadsheetGrid::cell_box",
    "SpreadsheetGrid::overlay", "SpreadsheetGrid::is_read_only", "SpreadsheetGrid::set_is_read_only",
    "SpreadsheetGrid::requested", "SpreadsheetGrid::state_changed", "SpreadsheetGrid::last_work",
    "SpreadsheetGrid::accent", "SpreadsheetGrid::layout", "SpreadsheetGrid::place_of", "SpreadsheetGrid::hit",
    "SpreadsheetGrid::scroll_by", "SpreadsheetGrid::show_range", "SpreadsheetGrid::show_at_corner",
    "SpreadsheetGrid::set_scroll_bars", "SpreadsheetGrid::zoom_percent", "SpreadsheetGrid::set_zoom_percent",
    "SpreadsheetGrid::zoom_at", "SpreadsheetGrid::zoom_to_selection", "luminance"] : List String).Nodup := by
  decide

/-- `grid/overlay.rs`: its 4 public items have different names. -/
theorem grid_overlay_public_items : ([
    "GridOverlay", "GridOverlay::construct", "GridOverlay::new", "GridOverlay::set_grid"] : List String).Nodup := by
  decide

/-- `grid/placing.rs`: its 8 public items have different names. -/
theorem grid_placing_public_items : ([
    "NewDrawing", "NewDrawing::shape", "NewDrawing::text_box", "SpreadsheetGrid::set_new_drawing",
    "SpreadsheetGrid::is_placing", "SpreadsheetGrid::press_new", "SpreadsheetGrid::placed",
    "SpreadsheetGrid::place_new"] : List String).Nodup := by
  decide

/-- `grid/pointer.rs`: its 15 public items have different names. -/
theorem grid_pointer_public_items : ([
    "Line", "Drag", "Keys", "register", "SpreadsheetGrid::cancel_drag", "SpreadsheetGrid::start_drag",
    "SpreadsheetGrid::fill", "SpreadsheetGrid::last_fill", "SpreadsheetGrid::refill",
    "SpreadsheetGrid::pivot_button", "SpreadsheetGrid::list_button", "SpreadsheetGrid::follow_link",
    "SpreadsheetGrid::go_to", "SpreadsheetGrid::auto_fit", "SpreadsheetGrid::drag_frames"] : List String).Nodup := by
  decide

/-- `grid/selection.rs`: its 16 public items have different names. -/
theorem grid_selection_public_items : ([
    "between", "SpreadsheetGrid::select_cell", "SpreadsheetGrid::select_range",
    "SpreadsheetGrid::set_selection", "SpreadsheetGrid::extend_to", "SpreadsheetGrid::move_by_key",
    "SpreadsheetGrid::go", "SpreadsheetGrid::page", "SpreadsheetGrid::select_lines",
    "SpreadsheetGrid::select_all", "SpreadsheetGrid::advance", "SpreadsheetGrid::next_corner",
    "SpreadsheetGrid::go_to_end", "SpreadsheetGrid::copied_frames", "SpreadsheetGrid::update_marches",
    "SpreadsheetGrid::start_marching"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart02
