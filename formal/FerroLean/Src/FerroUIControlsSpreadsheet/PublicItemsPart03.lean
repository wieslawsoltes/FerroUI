/-!
  # FerroUI.Controls.Spreadsheet: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart03

/-- `flyouts/slicers.rs`: its 1 public item has a name. -/
theorem flyouts_slicers_public_items : ([
    "style_gallery"] : List String).Nodup := by
  decide

/-- `flyouts/sparklines.rs`: its 5 public items have different names. -/
theorem flyouts_sparklines_public_items : ([
    "group_of", "style_gallery", "marker_menu", "axis_menu", "color_palette"] : List String).Nodup := by
  decide

/-- `flyouts/symbols.rs`: its 1 public item has a name. -/
theorem flyouts_symbols_public_items : ([
    "gallery"] : List String).Nodup := by
  decide

/-- `grid/assist.rs`: its 14 public items have different names. -/
theorem grid_assist_public_items : ([
    "Assist", "popup_with", "presenter", "SpreadsheetGrid::close_assist", "SpreadsheetGrid::close_control_list",
    "SpreadsheetGrid::is_list_open", "SpreadsheetGrid::list_items", "SpreadsheetGrid::assist_key",
    "SpreadsheetGrid::open_control_list", "SpreadsheetGrid::open_list", "SpreadsheetGrid::update_assist",
    "SpreadsheetGrid::hover", "SpreadsheetGrid::close_note", "SpreadsheetGrid::show_prompt"] : List String).Nodup := by
  decide

/-- `grid/auditing.rs`: its 12 public items have different names. -/
theorem grid_auditing_public_items : ([
    "SpreadsheetGrid::trace", "SpreadsheetGrid::trace_error", "SpreadsheetGrid::remove_traces",
    "SpreadsheetGrid::clear_traces", "SpreadsheetGrid::traces", "SpreadsheetGrid::update_traces",
    "SpreadsheetGrid::draw_arrows", "SpreadsheetGrid::follow_arrow", "SpreadsheetGrid::problem",
    "SpreadsheetGrid::problem_button", "SpreadsheetGrid::draw_problem_button", "SpreadsheetGrid::press_problem"] : List String).Nodup := by
  decide

/-- `grid/charts.rs`: its 21 public items have different names. -/
theorem grid_charts_public_items : ([
    "ShownFrame", "ShownFrame::to_grid", "ShownFrame::to_drawing", "ShownChart", "ChartDrag",
    "ChartDrag::follow", "SpreadsheetGrid::painted_chart", "SpreadsheetGrid::shown_chart",
    "SpreadsheetGrid::chart_part", "SpreadsheetGrid::chart_total", "SpreadsheetGrid::select_chart_part",
    "SpreadsheetGrid::chart_parts", "SpreadsheetGrid::press_chart", "SpreadsheetGrid::press_field_button",
    "SpreadsheetGrid::press_chart_right", "SpreadsheetGrid::chart_cursor", "SpreadsheetGrid::release_chart",
    "SpreadsheetGrid::change_shown_chart", "SpreadsheetGrid::delete_chart_part",
    "SpreadsheetGrid::step_chart_part", "SpreadsheetGrid::draw_chart_part"] : List String).Nodup := by
  decide

/-- `grid/clipboard.rs`: its 11 public items have different names. -/
theorem grid_clipboard_public_items : ([
    "SpreadsheetGrid::clipboard", "SpreadsheetGrid::copy", "SpreadsheetGrid::cut", "SpreadsheetGrid::put_text",
    "SpreadsheetGrid::paste", "SpreadsheetGrid::paste_on_enter", "SpreadsheetGrid::can_repaste",
    "SpreadsheetGrid::repaste", "SpreadsheetGrid::paste_text", "SpreadsheetGrid::insert_picture",
    "SpreadsheetGrid::insert_drawing"] : List String).Nodup := by
  decide

/-- `grid/controls.rs`: its 14 public items have different names. -/
theorem grid_controls_public_items : ([
    "ControlDrag", "SpreadsheetGrid::selected_controls", "SpreadsheetGrid::painted_control",
    "SpreadsheetGrid::is_used_by_press", "SpreadsheetGrid::set_control_open", "SpreadsheetGrid::press_control",
    "SpreadsheetGrid::drag_control", "SpreadsheetGrid::release_control", "SpreadsheetGrid::end_control_drag",
    "SpreadsheetGrid::use_control", "SpreadsheetGrid::value_of_control",
    "SpreadsheetGrid::set_value_of_control", "SpreadsheetGrid::wheel_control",
    "SpreadsheetGrid::place_in_control"] : List String).Nodup := by
  decide

/-- `grid/diagrams.rs`: its 16 public items have different names. -/
theorem grid_diagrams_public_items : ([
    "ShownDiagram", "NodeDrag", "NodeDrag::follow", "SpreadsheetGrid::shown_diagram",
    "SpreadsheetGrid::selected_diagram", "SpreadsheetGrid::diagram_node",
    "SpreadsheetGrid::select_diagram_node", "SpreadsheetGrid::press_diagram",
    "SpreadsheetGrid::press_diagram_right", "SpreadsheetGrid::diagram_cursor", "SpreadsheetGrid::release_node",
    "SpreadsheetGrid::change_diagram", "SpreadsheetGrid::add_diagram_node",
    "SpreadsheetGrid::delete_diagram_node", "SpreadsheetGrid::step_diagram_node",
    "SpreadsheetGrid::draw_diagram_node"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `grid/drawings.rs`: its 35 public items have different names. -/
theorem grid_drawings_public_items : ([
    "DrawingHandle", "DrawingFrame", "DrawingFrame::at", "DrawingFrame::turn_handle", "DrawingFrame::corners",
    "DrawingFrame::around", "SpreadsheetGrid::selected_drawings", "SpreadsheetGrid::select_drawings",
    "SpreadsheetGrid::forget_lost_drawings", "SpreadsheetGrid::drawing_under",
    "SpreadsheetGrid::bounds_of_drawing", "SpreadsheetGrid::frame_of", "SpreadsheetGrid::place_in_grid",
    "SpreadsheetGrid::size_of", "SpreadsheetGrid::can_turn", "SpreadsheetGrid::press_drawing",
    "SpreadsheetGrid::picks_drawings", "SpreadsheetGrid::set_picks_drawings",
    "SpreadsheetGrid::writes_pivot_queries", "SpreadsheetGrid::set_writes_pivot_queries",
    "SpreadsheetGrid::select_drawings_in", "SpreadsheetGrid::drawing_cursor", "SpreadsheetGrid::dragged_frames",
    "SpreadsheetGrid::anchor_in", "SpreadsheetGrid::resize_joined", "SpreadsheetGrid::place_drawings",
    "SpreadsheetGrid::angle_of", "SpreadsheetGrid::size_drawings", "SpreadsheetGrid::set_drawing_widths",
    "SpreadsheetGrid::set_drawing_angle", "SpreadsheetGrid::turn_drawings", "SpreadsheetGrid::move_drawings",
    "SpreadsheetGrid::size_drawing", "SpreadsheetGrid::drawing_key", "SpreadsheetGrid::remove_drawings"] : List String).Nodup := by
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
/-- `grid/mod.rs`: its 35 public items have different names. -/
theorem grid_mod_public_items : ([
    "GridMenu", "GridRequest", "SpreadsheetGrid", "Extends", "SpreadsheetGrid::heading_background_property",
    "SpreadsheetGrid::heading_foreground_property", "SpreadsheetGrid::heading_border_brush_property",
    "SpreadsheetGrid::accent_brush_property", "SpreadsheetGrid::construct", "SpreadsheetGrid::new",
    "SpreadsheetGrid::session", "SpreadsheetGrid::set_session", "SpreadsheetGrid::cell_box",
    "SpreadsheetGrid::shape_view", "SpreadsheetGrid::overlay", "SpreadsheetGrid::is_read_only",
    "SpreadsheetGrid::set_is_read_only", "SpreadsheetGrid::requested", "SpreadsheetGrid::state_changed",
    "SpreadsheetGrid::shows_chart_sheet", "SpreadsheetGrid::sheet_chart", "SpreadsheetGrid::last_work",
    "SpreadsheetGrid::accent", "SpreadsheetGrid::layout", "SpreadsheetGrid::place_of", "SpreadsheetGrid::hit",
    "SpreadsheetGrid::scroll_by", "SpreadsheetGrid::show_range", "SpreadsheetGrid::show_at_corner",
    "SpreadsheetGrid::set_scroll_bars", "SpreadsheetGrid::zoom_percent", "SpreadsheetGrid::set_zoom_percent",
    "SpreadsheetGrid::zoom_at", "SpreadsheetGrid::zoom_to_selection", "luminance"] : List String).Nodup := by
  decide

/-- `grid/overlay.rs`: its 4 public items have different names. -/
theorem grid_overlay_public_items : ([
    "GridOverlay", "GridOverlay::construct", "GridOverlay::new", "GridOverlay::set_grid"] : List String).Nodup := by
  decide

/-- `grid/placing.rs`: its 9 public items have different names. -/
theorem grid_placing_public_items : ([
    "NewDrawing", "NewDrawing::shape", "NewDrawing::text_box", "NewDrawing::control",
    "SpreadsheetGrid::set_new_drawing", "SpreadsheetGrid::is_placing", "SpreadsheetGrid::press_new",
    "SpreadsheetGrid::placed", "SpreadsheetGrid::place_new"] : List String).Nodup := by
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

/-- `grid/shape_text.rs`: its 22 public items have different names. -/
theorem grid_shape_text_public_items : ([
    "ShapeCaret", "ShapeCaret::range", "SpreadsheetGrid::shape_caret", "SpreadsheetGrid::is_typing_in_shape",
    "SpreadsheetGrid::set_typed_characters", "SpreadsheetGrid::type_in_shape",
    "SpreadsheetGrid::end_shape_text", "SpreadsheetGrid::keep_shape_caret", "SpreadsheetGrid::caret_line",
    "SpreadsheetGrid::takes_shape_text", "SpreadsheetGrid::type_shape_text",
    "SpreadsheetGrid::select_all_in_shape", "SpreadsheetGrid::shape_key", "SpreadsheetGrid::copy_shape_text",
    "SpreadsheetGrid::paste_in_shape", "SpreadsheetGrid::press_shape_text", "SpreadsheetGrid::put_caret",
    "SpreadsheetGrid::has_text_cursor", "SpreadsheetGrid::draw_shape_text", "SpreadsheetGrid::surrounding_text",
    "SpreadsheetGrid::select_surrounding", "SpreadsheetGrid::compose_in_shape"] : List String).Nodup := by
  decide

/-- `grid/shape_view.rs`: its 7 public items have different names. -/
theorem grid_shape_view_public_items : ([
    "ShapeTextView", "ShapeTextView::construct", "ShapeTextView::new", "ShapeTextView::set_grid",
    "ShapeTextView::update", "ShapeTextView::notify_client", "ShapeTextView::text_client"] : List String).Nodup := by
  decide

/-- `grid/slicers.rs`: its 21 public items have different names. -/
theorem grid_slicers_public_items : ([
    "SlicerDrag", "SpreadsheetGrid::selected_slicer", "SpreadsheetGrid::is_fixed",
    "SpreadsheetGrid::painted_slicer", "SpreadsheetGrid::place_in_slicer", "SpreadsheetGrid::slicer_at",
    "SpreadsheetGrid::hover_slicer", "SpreadsheetGrid::press_slicer", "SpreadsheetGrid::drag_slicer",
    "SpreadsheetGrid::release_slicer", "SpreadsheetGrid::end_slicer_drag", "SpreadsheetGrid::clear_slicer",
    "SpreadsheetGrid::slicer_adds", "SpreadsheetGrid::set_slicer_adds", "SpreadsheetGrid::wheel_slicer",
    "SpreadsheetGrid::slicer_key", "SpreadsheetGrid::leave_slicer", "SpreadsheetGrid::slicer_buttons",
    "SpreadsheetGrid::choose_item", "SpreadsheetGrid::has_handles", "SpreadsheetGrid::movable_frames"] : List String).Nodup := by
  decide

/-- `grid/split.rs`: its 7 public items have different names. -/
theorem grid_split_public_items : ([
    "SpreadsheetGrid::toggle_split", "SpreadsheetGrid::enter_part", "SpreadsheetGrid::step_part",
    "SpreadsheetGrid::press_split", "SpreadsheetGrid::split_cursor", "SpreadsheetGrid::move_split",
    "SpreadsheetGrid::drop_split"] : List String).Nodup := by
  decide

/-- `grid/surface.rs`: its 5 public items have different names. -/
theorem grid_surface_public_items : ([
    "SheetSurface", "SheetSurface::construct", "SheetSurface::new", "SheetSurface::compositor",
    "SheetSurface::host"] : List String).Nodup := by
  decide

/-- `grid/typing.rs`: its 14 public items have different names. -/
theorem grid_typing_public_items : ([
    "text_of", "to_byte", "to_units", "difference", "replace", "references", "text_of_reference", "closed",
    "Fonts", "family", "Fonts::new", "Fonts::apply", "Fonts::runs", "decorations"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart03
