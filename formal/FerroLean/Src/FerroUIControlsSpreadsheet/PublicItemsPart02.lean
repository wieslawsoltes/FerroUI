/-!
  # FerroUI.Controls.Spreadsheet: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart02

/-- `editor/filter.rs`: it has one public item. -/
theorem editor_filter_public_items : ([
    "SpreadsheetEditor::is_filter_open"] : List String).Nodup := by
  decide

/-- `editor/menus.rs`: its 2 public items have different names. -/
theorem editor_menus_public_items : ([
    "Entry::other", "SpreadsheetEditor::set_tab_color"] : List String).Nodup := by
  decide

/-- `editor/mod.rs`: its 27 public items have different names. -/
theorem editor_mod_public_items : ([
    "EditorRequest", "EditorRequest::handle", "EditorChrome", "SpreadsheetEditor",
    "SpreadsheetEditor::construct", "SpreadsheetEditor::new", "SpreadsheetEditor::grid",
    "SpreadsheetEditor::formula_box", "SpreadsheetEditor::sheet_tabs", "SpreadsheetEditor::search_bar",
    "SpreadsheetEditor::is_read_only", "SpreadsheetEditor::set_is_read_only", "SpreadsheetEditor::session",
    "SpreadsheetEditor::set_session", "SpreadsheetEditor::chrome", "SpreadsheetEditor::set_chrome",
    "SpreadsheetEditor::is_metric", "SpreadsheetEditor::set_is_metric",
    "SpreadsheetEditor::pivot_field_list", "SpreadsheetEditor::shows_pivot_fields",
    "SpreadsheetEditor::set_shows_pivot_fields", "SpreadsheetEditor::focus_cells",
    "SpreadsheetEditor::status", "SpreadsheetEditor::status_changed",
    "SpreadsheetEditor::command_requested", "SpreadsheetEditor::execute", "SpreadsheetEditor::execute_named"] : List String).Nodup := by
  decide

/-- `editor/numbers.rs`: its 8 public items have different names. -/
theorem editor_numbers_public_items : ([
    "EditorNumber", "EditorNumber::label", "EditorNumber::icon", "EditorNumber::unit", "EditorNumber::step",
    "EditorNumber::range", "SpreadsheetEditor::number", "SpreadsheetEditor::set_number"] : List String).Nodup := by
  decide

/-- `editor/objects/characters.rs`: its 8 items for its own crate have different names. -/
theorem editor_objects_characters_public_items : ([
    "change_text", "Objects::text", "Objects::has_text", "Objects::change_texts", "Objects::change_body",
    "Objects::characters", "Objects::cell_style", "Objects::format"] : List String).Nodup := by
  decide

/-- `editor/objects/diagram_pane.rs`: its 4 public items have different names. -/
theorem editor_objects_diagram_pane_public_items : ([
    "DiagramPane::new", "DiagramPane::control", "DiagramPane::update", "DiagramPane::go_to_selected"] : List String).Nodup := by
  decide

/-- `editor/objects/diagrams.rs`: it has one public item. -/
theorem editor_objects_diagrams_public_items : ([
    "SpreadsheetEditor::insert_diagram"] : List String).Nodup := by
  decide

/-- `editor/objects/mod.rs`: its 7 public items have different names. -/
theorem editor_objects_mod_public_items : ([
    "ObjectScope::change", "SpreadsheetEditor::shows_format_pane",
    "SpreadsheetEditor::set_shows_format_pane", "SpreadsheetEditor::shows_selection_pane",
    "SpreadsheetEditor::set_shows_selection_pane", "SpreadsheetEditor::shows_diagram_pane",
    "SpreadsheetEditor::set_shows_diagram_pane"] : List String).Nodup := by
  decide

/-- `editor/objects/pane.rs`: its 3 public items have different names. -/
theorem editor_objects_pane_public_items : ([
    "ObjectPane::new", "ObjectPane::control", "ObjectPane::update"] : List String).Nodup := by
  decide

/-- `editor/objects/selection.rs`: its 4 public items have different names. -/
theorem editor_objects_selection_public_items : ([
    "SelectionPane::new", "SelectionPane::control", "SelectionPane::list", "SelectionPane::update"] : List String).Nodup := by
  decide

/-- `editor/pivots/fields.rs`: its 3 public items have different names. -/
theorem editor_pivots_fields_public_items : ([
    "PivotFieldList", "PivotFieldList::construct", "PivotFieldList::new"] : List String).Nodup := by
  decide

/-- `editor/pivots/menus.rs`: its 8 items for its own crate have different names. -/
theorem editor_pivots_menus_public_items : ([
    "SpreadsheetEditor::show_pivot_filter", "SpreadsheetEditor::show_chart_filter",
    "SpreadsheetEditor::open_pivot_filter", "SpreadsheetEditor::show_label_filter",
    "SpreadsheetEditor::show_date_filter", "SpreadsheetEditor::show_value_filter",
    "SpreadsheetEditor::show_pivot_top", "show_when"] : List String).Nodup := by
  decide

/-- `editor/pivots/mod.rs`: its 6 public items have different names. -/
theorem editor_pivots_mod_public_items : ([
    "ActivePivot", "ActivePivot::table", "ActivePivot::field", "ActivePivot::value",
    "ActivePivot::target_name", "SpreadsheetEditor::insert_pivot_chart"] : List String).Nodup := by
  decide

/-- `editor/run.rs`: its 26 public items have different names. -/
theorem editor_run_public_items : ([
    "SpreadsheetEditor::format", "SpreadsheetEditor::preview_format", "SpreadsheetEditor::set_font_name",
    "SpreadsheetEditor::set_font_size", "SpreadsheetEditor::set_font_color",
    "SpreadsheetEditor::set_fill_color", "SpreadsheetEditor::set_number_format",
    "SpreadsheetEditor::border_line", "SpreadsheetEditor::set_border_line",
    "SpreadsheetEditor::apply_cell_style", "SpreadsheetEditor::preview_cell_style",
    "SpreadsheetEditor::set_page", "SpreadsheetEditor::apply_table_style",
    "SpreadsheetEditor::preview_table_style", "SpreadsheetEditor::add_rule",
    "SpreadsheetEditor::preview_rule", "SpreadsheetEditor::insert_shape", "SpreadsheetEditor::draw_shape",
    "SpreadsheetEditor::draw_control", "SpreadsheetEditor::draw_text_box",
    "SpreadsheetEditor::insert_chart", "SpreadsheetEditor::insert_chart_sheet",
    "SpreadsheetEditor::move_chart_to_new_sheet", "SpreadsheetEditor::move_chart_to",
    "SpreadsheetEditor::change_chart", "SpreadsheetEditor::paste"] : List String).Nodup := by
  decide

/-- `editor/slicers.rs`: its 6 public items have different names. -/
theorem editor_slicers_public_items : ([
    "SlicerStatus", "SpreadsheetEditor::show_insert_slicers", "SpreadsheetEditor::insert_slicers",
    "SpreadsheetEditor::show_slicer_settings", "SpreadsheetEditor::show_slicer_connections",
    "SpreadsheetEditor::show_pivot_connections"] : List String).Nodup := by
  decide

/-- `editor/status.rs`: its 8 public items have different names. -/
theorem editor_status_public_items : ([
    "EditorStatus", "DiagramStatus", "EditorContext", "EditorStatus::is_toggle", "EditorStatus::is_checked",
    "EditorStatus::is_enabled", "EditorStatus::contexts", "EditorStatus::is_flyout_enabled"] : List String).Nodup := by
  decide

/-- `flyouts/cells.rs`: its 12 items for its own crate have different names. -/
theorem flyouts_cells_public_items : ([
    "number_gallery", "accounting_menu", "style_gallery", "table_gallery", "pivot_gallery", "quick_rules",
    "rule_gallery", "icon_gallery", "font_palette", "fill_palette", "tab_palette", "line_palette"] : List String).Nodup := by
  decide

/-- `flyouts/diagrams.rs`: its 6 items for its own crate have different names. -/
theorem flyouts_diagrams_public_items : ([
    "insert_gallery", "layout_gallery", "style_gallery", "color_gallery", "nodes", "branches"] : List String).Nodup := by
  decide

/-- `flyouts/drawings.rs`: its 18 items for its own crate have different names. -/
theorem flyouts_drawings_public_items : ([
    "shape_picker", "style_gallery", "effect_gallery", "apply_color", "fill_palette", "outline_flyout",
    "picture_style_gallery", "correction_gallery", "recolor_gallery", "transparency_gallery",
    "reset_pictures", "insert_gallery", "kind_gallery", "layout_gallery", "chart_style_gallery",
    "chart_color_gallery", "chart_element_menu", "chart_part_menu"] : List String).Nodup := by
  decide

/-- `flyouts/formulas.rs`: its 3 items for its own crate have different names. -/
theorem flyouts_formulas_public_items : ([
    "menu", "names", "SpreadsheetEditor::ask_function"] : List String).Nodup := by
  decide

/-- `flyouts/gallery.rs`: its 23 public items have different names. -/
theorem flyouts_gallery_public_items : ([
    "Choice::new", "Choice::act", "Row::other", "Gallery::new", "Gallery::part", "Gallery::labels",
    "Gallery::selected", "Gallery::fitting_rows", "Gallery::rows", "Gallery::row", "Gallery::commands",
    "Gallery::control", "FlyoutRow", "FlyoutChoices", "FlyoutChoices::groups", "FlyoutChoices::count",
    "FlyoutChoices::tile_size", "FlyoutChoices::labels", "FlyoutChoices::selected", "FlyoutChoices::rows",
    "FlyoutChoices::pick_row", "FlyoutChoices::preview", "FlyoutChoices::pick"] : List String).Nodup := by
  decide

/-- `flyouts/menus.rs`: it has one item for its own crate. -/
theorem flyouts_menus_public_items : ([
    "SpreadsheetEditor::flyout_menu"] : List String).Nodup := by
  decide

/-- `flyouts/mod.rs`: its 10 public items have different names. -/
theorem flyouts_mod_public_items : ([
    "EditorFlyout::from_name", "EditorFlyout::is_palette", "SpreadsheetEditor::flyout_choices",
    "SpreadsheetEditor::flyout_commands", "SpreadsheetEditor::flyout_content", "SpreadsheetEditor::flyout",
    "SpreadsheetEditor::last_color", "SpreadsheetEditor::last_color_shown",
    "SpreadsheetEditor::apply_last_color", "SpreadsheetEditor::reset_pictures"] : List String).Nodup := by
  decide

/-- `flyouts/page.rs`: its 7 items for its own crate have different names. -/
theorem flyouts_page_public_items : ([
    "theme_gallery", "color_gallery", "font_gallery", "margin_gallery", "paper_menu", "fit_menu",
    "orientation_menu"] : List String).Nodup := by
  decide

/-- `flyouts/sample.rs`: its 9 public items have different names. -/
theorem flyouts_sample_public_items : ([
    "workbook_tile", "CellSamples::new", "CellSamples::tile", "DrawingSamples::new", "DrawingSamples::tile",
    "DrawingSamples::picture", "DrawingSamples::small_copy", "DrawingSamples::diagram",
    "DrawingSamples::chart"] : List String).Nodup := by
  decide

/-- `flyouts/slicers.rs`: it has one item for its own crate. -/
theorem flyouts_slicers_public_items : ([
    "style_gallery"] : List String).Nodup := by
  decide

/-- `flyouts/sparklines.rs`: its 5 items for its own crate have different names. -/
theorem flyouts_sparklines_public_items : ([
    "group_of", "style_gallery", "marker_menu", "axis_menu", "color_palette"] : List String).Nodup := by
  decide

/-- `flyouts/symbols.rs`: it has one item for its own crate. -/
theorem flyouts_symbols_public_items : ([
    "gallery"] : List String).Nodup := by
  decide

/-- `grid/assist.rs`: its 3 public items have different names. -/
theorem grid_assist_public_items : ([
    "SpreadsheetGrid::is_list_open", "SpreadsheetGrid::list_items", "SpreadsheetGrid::open_list"] : List String).Nodup := by
  decide

/-- `grid/auditing.rs`: its 6 public items have different names. -/
theorem grid_auditing_public_items : ([
    "SpreadsheetGrid::trace", "SpreadsheetGrid::trace_error", "SpreadsheetGrid::remove_traces",
    "SpreadsheetGrid::clear_traces", "SpreadsheetGrid::traces", "SpreadsheetGrid::problem"] : List String).Nodup := by
  decide

/-- `grid/charts.rs`: its 6 public items have different names. -/
theorem grid_charts_public_items : ([
    "ShownFrame::to_grid", "ShownFrame::to_drawing", "ChartDrag::follow", "SpreadsheetGrid::chart_part",
    "SpreadsheetGrid::select_chart_part", "SpreadsheetGrid::chart_parts"] : List String).Nodup := by
  decide

/-- `grid/clipboard.rs`: its 7 public items have different names. -/
theorem grid_clipboard_public_items : ([
    "SpreadsheetGrid::copy", "SpreadsheetGrid::cut", "SpreadsheetGrid::paste",
    "SpreadsheetGrid::can_repaste", "SpreadsheetGrid::repaste", "SpreadsheetGrid::paste_text",
    "SpreadsheetGrid::insert_picture"] : List String).Nodup := by
  decide

/-- `grid/controls.rs`: its 14 items for its own crate have different names. -/
theorem grid_controls_public_items : ([
    "ControlDrag", "SpreadsheetGrid::selected_controls", "SpreadsheetGrid::painted_control",
    "SpreadsheetGrid::is_used_by_press", "SpreadsheetGrid::set_control_open",
    "SpreadsheetGrid::press_control", "SpreadsheetGrid::drag_control", "SpreadsheetGrid::release_control",
    "SpreadsheetGrid::end_control_drag", "SpreadsheetGrid::use_control",
    "SpreadsheetGrid::value_of_control", "SpreadsheetGrid::set_value_of_control",
    "SpreadsheetGrid::wheel_control", "SpreadsheetGrid::place_in_control"] : List String).Nodup := by
  decide

/-- `grid/diagrams.rs`: its 3 public items have different names. -/
theorem grid_diagrams_public_items : ([
    "NodeDrag::follow", "SpreadsheetGrid::diagram_node", "SpreadsheetGrid::select_diagram_node"] : List String).Nodup := by
  decide

/-- `grid/drawings.rs`: its 11 public items have different names. -/
theorem grid_drawings_public_items : ([
    "DrawingFrame::at", "DrawingFrame::turn_handle", "DrawingFrame::corners", "DrawingFrame::around",
    "SpreadsheetGrid::selected_drawings", "SpreadsheetGrid::select_drawings",
    "SpreadsheetGrid::picks_drawings", "SpreadsheetGrid::set_picks_drawings",
    "SpreadsheetGrid::writes_pivot_queries", "SpreadsheetGrid::set_writes_pivot_queries",
    "SpreadsheetGrid::remove_drawings"] : List String).Nodup := by
  decide

/-- `grid/editing.rs`: its 11 public items have different names. -/
theorem grid_editing_public_items : ([
    "CellEditMode", "GridAnswer", "GridQuestion", "SpreadsheetGrid::set_formula_bar",
    "SpreadsheetGrid::edit_mode", "SpreadsheetGrid::edit_text", "SpreadsheetGrid::begin_edit",
    "SpreadsheetGrid::is_pointing", "SpreadsheetGrid::finish_edit", "SpreadsheetGrid::cancel_edit",
    "SpreadsheetGrid::set_question_handler"] : List String).Nodup := by
  decide

/-- `grid/keyboard.rs`: its 5 public items have different names. -/
theorem grid_keyboard_public_items : ([
    "SpreadsheetGrid::focus_cells", "SpreadsheetGrid::extends", "SpreadsheetGrid::set_extends",
    "SpreadsheetGrid::is_end_mode", "SpreadsheetGrid::clear_contents"] : List String).Nodup := by
  decide

/-- `grid/mod.rs`: its 27 public items have different names. -/
theorem grid_mod_public_items : ([
    "GridMenu", "GridRequest", "SpreadsheetGrid", "Extends", "SpreadsheetGrid::construct",
    "SpreadsheetGrid::new", "SpreadsheetGrid::session", "SpreadsheetGrid::set_session",
    "SpreadsheetGrid::cell_box", "SpreadsheetGrid::shape_view", "SpreadsheetGrid::overlay",
    "SpreadsheetGrid::is_read_only", "SpreadsheetGrid::set_is_read_only", "SpreadsheetGrid::requested",
    "SpreadsheetGrid::state_changed", "SpreadsheetGrid::shows_chart_sheet", "SpreadsheetGrid::last_work",
    "SpreadsheetGrid::layout", "SpreadsheetGrid::place_of", "SpreadsheetGrid::hit",
    "SpreadsheetGrid::scroll_by", "SpreadsheetGrid::show_range", "SpreadsheetGrid::show_at_corner",
    "SpreadsheetGrid::set_scroll_bars", "SpreadsheetGrid::zoom_percent",
    "SpreadsheetGrid::set_zoom_percent", "SpreadsheetGrid::zoom_to_selection"] : List String).Nodup := by
  decide

/-- `grid/overlay.rs`: its 3 public items have different names. -/
theorem grid_overlay_public_items : ([
    "GridOverlay", "GridOverlay::construct", "GridOverlay::new"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart02
