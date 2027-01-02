/-!
  # FerroUI.Controls.Spreadsheet: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.FerroUIControlsSpreadsheet.PublicItemsPart03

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
