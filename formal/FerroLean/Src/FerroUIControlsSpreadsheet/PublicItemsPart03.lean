/-!
  # FerroUI.Controls.Spreadsheet: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart03

/-- `grid/placing.rs`: its 4 public items have different names. -/
theorem grid_placing_public_items : ([
    "NewDrawing::shape", "NewDrawing::text_box", "NewDrawing::control", "SpreadsheetGrid::is_placing"] : List String).Nodup := by
  decide

/-- `grid/pointer.rs`: its 6 public items have different names. -/
theorem grid_pointer_public_items : ([
    "SpreadsheetGrid::fill", "SpreadsheetGrid::last_fill", "SpreadsheetGrid::refill",
    "SpreadsheetGrid::follow_link", "SpreadsheetGrid::go_to", "SpreadsheetGrid::auto_fit"] : List String).Nodup := by
  decide

/-- `grid/selection.rs`: its 3 public items have different names. -/
theorem grid_selection_public_items : ([
    "SpreadsheetGrid::select_cell", "SpreadsheetGrid::select_range", "SpreadsheetGrid::select_all"] : List String).Nodup := by
  decide

/-- `grid/shape_text.rs`: its 2 public items have different names. -/
theorem grid_shape_text_public_items : ([
    "ShapeCaret::range", "SpreadsheetGrid::is_typing_in_shape"] : List String).Nodup := by
  decide

/-- `grid/shape_view.rs`: its 3 public items have different names. -/
theorem grid_shape_view_public_items : ([
    "ShapeTextView", "ShapeTextView::construct", "ShapeTextView::new"] : List String).Nodup := by
  decide

/-- `grid/slicers.rs`: its 21 items for its own crate have different names. -/
theorem grid_slicers_public_items : ([
    "SlicerDrag", "SpreadsheetGrid::selected_slicer", "SpreadsheetGrid::is_fixed",
    "SpreadsheetGrid::painted_slicer", "SpreadsheetGrid::place_in_slicer", "SpreadsheetGrid::slicer_at",
    "SpreadsheetGrid::hover_slicer", "SpreadsheetGrid::press_slicer", "SpreadsheetGrid::drag_slicer",
    "SpreadsheetGrid::release_slicer", "SpreadsheetGrid::end_slicer_drag", "SpreadsheetGrid::clear_slicer",
    "SpreadsheetGrid::slicer_adds", "SpreadsheetGrid::set_slicer_adds", "SpreadsheetGrid::wheel_slicer",
    "SpreadsheetGrid::slicer_key", "SpreadsheetGrid::leave_slicer", "SpreadsheetGrid::slicer_buttons",
    "SpreadsheetGrid::choose_item", "SpreadsheetGrid::has_handles", "SpreadsheetGrid::movable_frames"] : List String).Nodup := by
  decide

/-- `grid/split.rs`: it has one public item. -/
theorem grid_split_public_items : ([
    "SpreadsheetGrid::toggle_split"] : List String).Nodup := by
  decide

/-- `grid/surface.rs`: its 3 public items have different names. -/
theorem grid_surface_public_items : ([
    "SheetSurface", "SheetSurface::construct", "SheetSurface::new"] : List String).Nodup := by
  decide

/-- `grid/typing.rs`: its 3 public items have different names. -/
theorem grid_typing_public_items : ([
    "Fonts::new", "Fonts::apply", "Fonts::runs"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart03
