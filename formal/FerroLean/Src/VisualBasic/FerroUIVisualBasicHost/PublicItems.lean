/-!
  # FerroUI.VisualBasic.Host: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.VisualBasic.FerroUIVisualBasicHost.PublicItems

/-- `bars.rs`: its 21 public items have different names. -/
theorem bars_public_items : ([
    "CommandBars", "CommandBar", "BarControlKind", "BarControl", "CommandBars::new", "CommandBars::set_execute",
    "CommandBars::bar", "CommandBars::bars", "CommandBars::toolbars", "CommandBar::name",
    "CommandBar::commands", "BarControl::caption", "BarControl::macro_name", "BarControl::tooltip",
    "BarControl::is_enabled", "BarControl::is_down", "BarControl::begins_group", "BarControl::items",
    "BarControl::text", "BarControl::set_text", "add"] : List String).Nodup := by
  decide

/-- `enumerations.rs`: its 1 public item has a name. -/
theorem enumerations_public_items : ([
    "add"] : List String).Nodup := by
  decide

/-- `files.rs`: its 7 public items have different names. -/
theorem files_public_items : ([
    "FileFilter", "FileFilter::parse", "FileRequestKind", "FileRequest", "FileRequest::new", "FileRequest::ask",
    "FileRequest::finish"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 11 items have different names. -/
theorem lib_items : ([
    "bars", "charts", "drawing", "enumerations", "files", "macros", "office", "package_properties",
    "properties", "questions", "tests"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `macros.rs`: its 35 public items have different names. -/
theorem macros_public_items : ([
    "MacroApplication", "MacroError", "MacroInfo", "MacroInfo::full_name", "MacroName", "parse_macro_name",
    "Macros", "Macros::new", "Macros::set_project", "Macros::project", "Macros::change_project",
    "Macros::revision", "Macros::change_settings", "Macros::has_code", "Macros::is_enabled",
    "Macros::set_enabled", "Macros::libraries", "Macros::compilation", "Macros::compile_with",
    "Macros::with_machine", "Macros::lend", "Macros::is_running", "Macros::list", "Macros::functions",
    "Macros::call_function", "Macros::start", "Macros::start_statements", "Macros::evaluate", "Macros::abandon",
    "Macros::raise", "Macros::handle", "Macros::step", "Macros::answer", "Macros::stop", "Macros::reset"] : List String).Nodup := by
  decide

/-- `office.rs`: its 3 public items have different names. -/
theorem office_public_items : ([
    "FileDialog", "FileDialog::object", "office_library"] : List String).Nodup := by
  decide

/-- `package_properties.rs`: its 3 public items have different names. -/
theorem package_properties_public_items : ([
    "PackageOwner", "PackageProperties", "PackageProperties::new"] : List String).Nodup := by
  decide

/-- `properties.rs`: its 4 public items have different names. -/
theorem properties_public_items : ([
    "PropertyStore", "DocumentProperties", "DocumentProperties::new", "add"] : List String).Nodup := by
  decide

/-- `questions.rs`: its 8 public items have different names. -/
theorem questions_public_items : ([
    "Question", "Question::new", "Question::ask", "Question::finish", "Prompt", "Prompt::new", "Prompt::ask",
    "Prompt::finish"] : List String).Nodup := by
  decide

/-- `charts/axis.rs`: its 7 public items have different names. -/
theorem charts_axis_public_items : ([
    "Axes", "named", "show_title", "show_grid", "show_axis", "hide_labels", "add"] : List String).Nodup := by
  decide

/-- `charts/chart.rs`: its 7 public items have different names. -/
theorem charts_chart_public_items : ([
    "HasChart", "group_kinds", "numbered", "set_chart_kind", "axis_of", "add_chart_members", "add"] : List String).Nodup := by
  decide

/-- `charts/kinds.rs`: its 5 public items have different names. -/
theorem charts_kinds_public_items : ([
    "NumberedKind", "kind_of_number", "kind_number", "number", "of_number"] : List String).Nodup := by
  decide

/-- `charts/labels.rs`: its 5 public items have different names. -/
theorem charts_labels_public_items : ([
    "Wanted", "wanted", "Wanted::apply", "show_one", "add"] : List String).Nodup := by
  decide

/-- `charts/mod.rs`: its 12 public items have different names. -/
theorem charts_mod_public_items : ([
    "ChartOwner", "failed", "no", "unable", "place_of", "listed", "data_of_value", "reference_of", "values_of",
    "area_of", "add_chart_classes", "is_same"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `charts/part.rs`: its 28 public items have different names. -/
theorem charts_part_public_items : ([
    "PartOf", "ChartPart", "Spot", "ChartPart::new", "ChartPart::of_part", "ChartPart::class_name",
    "ChartPart::object", "ChartPart::space", "ChartPart::index", "ChartPart::spot", "ChartPart::part",
    "ChartPart::edit", "ChartPart::edit_series", "ChartPart::set", "ChartPart::title", "ChartPart::set_text",
    "ChartPart::change_labels", "ChartPart::area", "ChartPart::move_to", "ChartFormat", "add", "this",
    "add_common", "add_delete", "add_place", "add_font", "add_orientation", "add_text"] : List String).Nodup := by
  decide

/-- `charts/series.rs`: its 8 public items have different names. -/
theorem charts_series_public_items : ([
    "ordered", "change_data", "SeriesList", "SeriesList::item", "ChartPart::series", "ChartPart::marker",
    "argument", "add"] : List String).Nodup := by
  decide

/-- `drawing/diagram.rs`: its 7 public items have different names. -/
theorem drawing_diagram_public_items : ([
    "DrawnDiagram", "SmartArt", "smart_art_layouts", "smart_art_styles", "smart_art_colors", "layout_of_object",
    "add"] : List String).Nodup := by
  decide

/-- `drawing/effects.rs`: its 6 public items have different names. -/
theorem drawing_effects_public_items : ([
    "ShadowFormat", "GlowFormat", "SoftEdgeFormat", "ReflectionFormat", "add_shadow", "add"] : List String).Nodup := by
  decide

/-- `drawing/fill.rs`: its 5 public items have different names. -/
theorem drawing_fill_public_items : ([
    "FillFormat", "part_of_one", "add", "read_file", "image_type"] : List String).Nodup := by
  decide

/-- `drawing/line.rs`: its 3 public items have different names. -/
theorem drawing_line_public_items : ([
    "LineFormat", "change_line", "add"] : List String).Nodup := by
  decide

/-- `drawing/mod.rs`: its 11 public items have different names. -/
theorem drawing_mod_public_items : ([
    "DrawnObject", "emu", "points", "state", "seen", "fill_of", "line_of", "common", "this",
    "add_shape_classes", "add"] : List String).Nodup := by
  decide

/-- `drawing/nodes.rs`: its 3 public items have different names. -/
theorem drawing_nodes_public_items : ([
    "ShapeNodes", "ShapeNodes::vertices", "add"] : List String).Nodup := by
  decide

/-- `drawing/shapes.rs`: its 2 public items have different names. -/
theorem drawing_shapes_public_items : ([
    "preset_of_shape", "shape_of_preset"] : List String).Nodup := by
  decide

/-- `drawing/tabs.rs`: its 5 public items have different names. -/
theorem drawing_tabs_public_items : ([
    "RulerNames", "Ruler", "Ruler::of", "Ruler::stops", "add_ruler"] : List String).Nodup := by
  decide

/-- `drawing/text.rs`: its 20 public items have different names. -/
theorem drawing_text_public_items : ([
    "TextFrame2", "Font2::of", "ParagraphFormat2::of", "ParagraphFormat2::bullet_of", "TextRange2", "Font2",
    "ParagraphFormat2", "text_of", "TextRange2::all", "TextRange2::part", "TextRange2::object",
    "TextRange2::range", "TextRange2::text", "TextRange2::set_text", "TextRange2::first_look",
    "TextRange2::paragraphs_in", "TextRange2::common_look", "TextRange2::change_look",
    "TextRange2::change_paragraphs", "add"] : List String).Nodup := by
  decide

end FerroLean.Src.VisualBasic.FerroUIVisualBasicHost.PublicItems
