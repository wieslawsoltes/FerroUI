/-!
  # FerroUI.OpenXml.Charts: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXmlCharts.PublicItemsPart02

/-- `edit/series.rs`: its 22 public items have different names. -/
theorem edit_series_public_items : ([
    "ChartEditor::chart", "ChartEditor::plot", "ChartEditor::groups", "ChartEditor::groups_mut",
    "ChartEditor::axes_mut", "ChartEditor::all_series", "ChartEditor::series_mut", "ChartEditor::series_number",
    "ChartEditor::group_kinds", "ChartEditor::kind", "ChartEditor::color", "ChartEditor::new_series",
    "ChartEditor::build", "ChartEditor::add_title_and_legend", "ChartEditor::set_kind",
    "ChartEditor::set_series_kind", "ChartEditor::set_data", "ChartEditor::remove_series",
    "ChartEditor::move_series", "ChartEditor::set_colors", "ChartEditor::change_layout",
    "ChartEditor::set_style"] : List String).Nodup := by
  decide

/-- `extended/hidden.rs`: its 1 public item has a name. -/
theorem extended_hidden_public_items : ([
    "with_all_series"] : List String).Nodup := by
  decide

/-- `extended/lower.rs`: its 4 public items have different names. -/
theorem extended_lower_public_items : ([
    "lower", "open", "is_on", "series_in"] : List String).Nodup := by
  decide

/-- `extended/mod.rs`: its 5 public items have different names. -/
theorem extended_mod_public_items : ([
    "is_extended", "Opened", "Opened::new", "Opened::finish", "Opened::complete"] : List String).Nodup := by
  decide

/-- `extended/raise.rs`: its 1 public item has a name. -/
theorem extended_raise_public_items : ([
    "raise"] : List String).Nodup := by
  decide

/-- `extended/style.rs`: its 5 public items have different names. -/
theorem extended_style_public_items : ([
    "Style", "over", "gathered", "Style::shape", "Style::text"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIOpenXmlCharts.PublicItemsPart02
