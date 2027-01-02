/-!
  # FerroUI.Spreadsheet.Core: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.Spreadsheet.FerroUISpreadsheetCore.PublicItemsPart03

set_option maxRecDepth 4000 in
/-- `pivot/mod.rs`: its 49 public items have different names. -/
theorem pivot_mod_public_items : ([
    "PivotValue", "PivotValue::number", "PivotValue::to_cell", "PivotValue::key", "PivotValue::compare",
    "PivotSource", "GroupKind", "FieldGroup", "CacheField", "CacheField::items", "PivotCache", "PivotFunction",
    "PivotFunction::name", "Subtotals", "PivotSort", "PivotItem", "PivotField", "PivotField::has_hidden_items",
    "AxisField", "PageField", "ShowAs", "BaseItem", "ValueField", "PivotCondition", "TopUnit", "PivotFilter",
    "PivotLineKind", "PivotLine", "PivotStyleInfo", "PivotOptions", "PivotTable", "PivotTable::new",
    "PivotTable::field_name", "PivotTable::is_on_axis", "PivotTable::complete_items", "PivotTable::add_to_axis",
    "PivotTable::add_to_pages", "PivotTable::remove_from_axis", "PivotTable::add_value",
    "PivotTable::remove_value", "PivotTable::move_value", "PivotTable::place_values",
    "PivotTable::free_value_name", "PivotTable::page_places", "PivotTable::page_range",
    "PivotTable::whole_range", "PivotTable::is_empty", "PivotTable::contains", "PivotTable::change_structure"] : List String).Nodup := by
  decide

/-- `pivot/query.rs`: its 8 public items have different names. -/
theorem pivot_query_public_items : ([
    "PivotTarget", "FieldItems", "PivotTable::target_at", "PivotTable::result_at", "PivotTable::result_cell",
    "PivotTable::query", "PivotTable::query_of", "PivotTable::formula_of"] : List String).Nodup := by
  decide

/-- `pivot/show.rs`: its 9 public items have different names. -/
theorem pivot_show_public_items : ([
    "Number", "FieldFormula", "FieldFormula::new", "check_field_formula", "value", "shown",
    "ShowAs::is_percentage", "ShowAs::has_base_item", "ShowAs::has_base_field"] : List String).Nodup := by
  decide

end FerroLean.Src.Spreadsheet.FerroUISpreadsheetCore.PublicItemsPart03
