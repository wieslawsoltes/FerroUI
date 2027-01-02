/-!
  # FerroUI.OpenXml.Charts: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXmlCharts.PublicItems

/-- `data.rs`: its 17 public items have different names. -/
theorem data_public_items : ([
    "DataValue", "DataCell", "DataCell::text", "DataRange", "DataRange::rows", "DataSource", "WorkbookData",
    "WorkbookData::cells", "formula_of", "text_cache", "Purpose", "reference", "text_reference", "formula_in",
    "dates_of", "refresh", "formulas"] : List String).Nodup := by
  decide

/-- `figure.rs`: its 17 public items have different names. -/
theorem figure_public_items : ([
    "FigureKind", "Figure", "Figure::read", "Figure::picture", "Figure::of_diagram", "Figure::for_each",
    "FigureText", "DrawGraphic", "FigurePainter", "plain_styles", "FigurePainter::scene",
    "FigurePainter::group", "FigurePainter::lay_out_text", "FigurePainter::text_scene",
    "FigurePainter::unavailable", "FigurePainter::user_shapes", "upright_bounds"] : List String).Nodup := by
  decide

/-- `kind.rs`: its 23 public items have different names. -/
theorem kind_public_items : ([
    "Stacking", "ScatterLines", "ChartKind", "ChartFamily", "Axes", "ChartKind::family", "ChartKind::name",
    "ChartKind::of_group", "ChartKind::of_series", "ChartKind::element", "ChartKind::axes",
    "ChartKind::has_depth", "ChartKind::can_combine", "ChartKind::is_line", "ChartKind::varies_colors",
    "ChartKind::has_x_values", "ChartKind::has_sizes", "ChartKind::series_count", "ChartKind::label_positions",
    "ChartKind::allows", "ChartKind::allows_trendline", "ChartKind::allows_error_bars",
    "ChartKind::allows_data_table"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 11 items have different names. -/
theorem lib_items : ([
    "data", "draw", "edit", "figure", "kind", "looks", "model", "parts", "read", "sample", "workbook"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `looks.rs`: its 27 public items have different names. -/
theorem looks_public_items : ([
    "Place", "Place::text_size", "ChartColors", "ChartColors::color", "fragments", "fragment", "soft",
    "thin_line", "text_properties", "title", "axis_title", "legend", "grid", "data_table", "labels", "group",
    "view", "walls", "NewAxis", "axis", "chart_space", "color_in", "marker", "no_marker", "series_format",
    "slice_format", "recolor"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `model.rs`: its 57 public items have different names. -/
theorem model_public_items : ([
    "ChartSpace", "Chart", "BlankCells", "ManualLayout", "LayoutValue", "ManualLayout::apply", "ChartText",
    "Title", "LegendPosition", "Legend", "LegendEntry", "View3D", "Wall", "PlotArea", "DataTable", "Grouping",
    "Grouping::is_stacked", "BarShape", "RadarStyle", "PieSplit", "GroupKind", "Group", "UpDownBars", "Numbers",
    "Numbers::format_of", "Texts", "Categories", "Categories::len", "Categories::is_empty",
    "Categories::formula", "Series", "Series::name", "Series::point", "MarkerSymbol", "Marker", "DataPoint",
    "LabelPosition", "LabelFormat", "LabelFormat::is_shown", "DataLabels", "PointLabel", "TrendlineKind",
    "Trendline", "ErrorBarKind", "ErrorAmount", "ErrorBars", "AxisKind", "AxisPosition",
    "AxisPosition::is_horizontal", "TickMark", "TickLabels", "TimeUnit", "Crossing", "DisplayUnit", "Axis",
    "ChartSpace::series", "ChartSpace::axis"] : List String).Nodup := by
  decide

/-- `parts.rs`: its 19 public items have different names. -/
theorem parts_public_items : ([
    "Part::series", "Part::whole", "Part::for_click", "Part::has_text", "Part::is_line", "Part::can_move",
    "ChartDrawing::has_part", "ChartDrawing::whole_parts", "ChartDrawing::next_part", "ChartDrawing::places",
    "ChartDrawing::fractions", "ChartSpace::series_at", "ChartSpace::series_number",
    "ChartSpace::part_of_order", "ChartSpace::is_secondary", "ChartSpace::fills_marks",
    "ChartSpace::title_text", "ChartSpace::properties_of", "ChartSpace::characters_of"] : List String).Nodup := by
  decide

/-- `read.rs`: its 6 public items have different names. -/
theorem read_public_items : ([
    "Defaults", "Defaults::of_version", "ChartSpace::parse", "ChartSpace::read", "element", "axis"] : List String).Nodup := by
  decide

/-- `sample.rs`: its 1 public item has a name. -/
theorem sample_public_items : ([
    "sample_workbook"] : List String).Nodup := by
  decide

/-- `workbook.rs`: its 12 public items have different names. -/
theorem workbook_public_items : ([
    "ChartTable", "ChartWorkbook", "ChartTable::series", "ChartWorkbook::sample", "ChartWorkbook::source",
    "ChartWorkbook::with", "ChartWorkbook::make_table", "ChartWorkbook::to_file", "ChartWorkbook::read",
    "ChartWorkbook::chart", "ChartWorkbook::write_to", "ChartWorkbook::switch_rows"] : List String).Nodup := by
  decide

/-- `draw/axis.rs`: its 24 public items have different names. -/
theorem draw_axis_public_items : ([
    "AxisLabel", "LevelLabel", "AxisLabels", "AxisView", "Sides", "Sides::cover", "Sides::within",
    "LabelSource", "AxisLabels::largest", "AxisView::new", "AxisView::sides", "AxisView::along",
    "Canvas::axis_look", "Canvas::value_scale", "Canvas::value_labels", "Canvas::category_labels",
    "Canvas::grid", "Canvas::axis_line", "Canvas::axis_texts", "Canvas::axis_title", "Canvas::unit_title",
    "Canvas::draw_axis_title", "Canvas::draw_unit", "sharp"] : List String).Nodup := by
  decide

/-- `draw/cartesian.rs`: its 8 public items have different names. -/
theorem draw_cartesian_public_items : ([
    "PlotPlane", "PlotPlane::source", "PlotPlane::value_range", "missing_axis", "Canvas::planes",
    "Canvas::cartesian", "Canvas::bar_look", "missing_axes"] : List String).Nodup := by
  decide

/-- `draw/data.rs`: its 9 public items have different names. -/
theorem draw_data_public_items : ([
    "SeriesSpans", "Group::grouping", "Group::stacks", "range_of", "FormatCache", "FormatCache::get",
    "Canvas::series_name", "Canvas::category_text", "Canvas::format_number"] : List String).Nodup := by
  decide

/-- `draw/format.rs`: its 10 public items have different names. -/
theorem draw_format_public_items : ([
    "Object", "Variation", "Formats", "Formats::new", "Formats::text_color", "Formats::series_color",
    "Formats::object", "Formats::filled", "Formats::line", "Formats::marker"] : List String).Nodup := by
  decide

/-- `draw/labels.rs`: its 9 public items have different names. -/
theorem draw_labels_public_items : ([
    "PointValue", "Anchor", "PointText", "PointText::size", "PointText::place", "PointText::place_at",
    "Canvas::labels_of", "Canvas::point_text", "Canvas::draw_label"] : List String).Nodup := by
  decide

/-- `draw/legend.rs`: its 11 public items have different names. -/
theorem draw_legend_public_items : ([
    "Key", "Entry", "LaidLegend", "Canvas::marker", "Canvas::key", "Canvas::draw_key", "Canvas::draw_symbol",
    "Canvas::varies", "Canvas::point_count", "Canvas::legend", "Canvas::draw_legend"] : List String).Nodup := by
  decide

/-- `draw/mod.rs`: its 11 public items have different names. -/
theorem draw_mod_public_items : ([
    "Part", "Region", "Region::contains", "Region::bounds", "DrawnPart", "ChartDrawing", "ChartDrawing::scene",
    "ChartDrawing::scene_of", "ChartDrawing::hit", "ChartDrawing::regions", "draw"] : List String).Nodup := by
  decide

/-- `draw/paths.rs`: its 13 public items have different names. -/
theorem draw_paths_public_items : ([
    "path", "polyline", "segments", "corners", "rectangle", "rounded", "on_ellipse", "arc", "ellipse", "sector",
    "curve", "through", "symbol"] : List String).Nodup := by
  decide

/-- `draw/pie.rs`: its 1 public item has a name. -/
theorem draw_pie_public_items : ([
    "Canvas::pies"] : List String).Nodup := by
  decide

/-- `draw/radar.rs`: its 1 public item has a name. -/
theorem draw_radar_public_items : ([
    "Canvas::radar"] : List String).Nodup := by
  decide

/-- `draw/solid.rs`: its 16 public items have different names. -/
theorem draw_solid_public_items : ([
    "Place", "Place::new", "View", "View::new", "View::at", "View::extent", "View::fitted",
    "View::has_wall_at_end", "View::is_from_behind", "View::is_from_below", "View::points", "View::is_visible",
    "hull", "shade", "box_faces", "polygon"] : List String).Nodup := by
  decide

/-- `draw/space.rs`: its 8 public items have different names. -/
theorem draw_space_public_items : ([
    "Room", "Room::place", "Room::front", "Room::back", "Room::side", "Canvas::room_view", "Canvas::space",
    "Canvas::rows"] : List String).Nodup := by
  decide

/-- `draw/surface.rs`: its 5 public items have different names. -/
theorem draw_surface_public_items : ([
    "Canvas::surface_scale", "Canvas::band_text", "Canvas::band_look", "Canvas::relief", "Canvas::contour"] : List String).Nodup := by
  decide

/-- `draw/table.rs`: its 5 public items have different names. -/
theorem draw_table_public_items : ([
    "Table", "Table::size", "Table::names_width", "Canvas::data_table", "Canvas::draw_table"] : List String).Nodup := by
  decide

/-- `draw/text.rs`: its 14 public items have different names. -/
theorem draw_text_public_items : ([
    "TextLook", "Block", "TextLook::with", "TextLook::with_bold", "base_look", "Block::turned", "Block::draw",
    "Block::draw_in", "Canvas::text_block", "Canvas::plain_block", "Canvas::chart_text", "Canvas::rich_block",
    "Canvas::line_height", "Canvas::text_insets"] : List String).Nodup := by
  decide

/-- `draw/title.rs`: its 4 public items have different names. -/
theorem draw_title_public_items : ([
    "Canvas::title_text", "Canvas::title", "Canvas::turn_of", "Canvas::draw_title"] : List String).Nodup := by
  decide

/-- `draw/trend.rs`: its 6 public items have different names. -/
theorem draw_trend_public_items : ([
    "Fit", "Fit::at", "fit", "Canvas::trendline_name", "Canvas::trendline_text", "error_amounts"] : List String).Nodup := by
  decide

/-- `edit/format.rs`: its 6 public items have different names. -/
theorem edit_format_public_items : ([
    "ChartEditor::set_fill", "ChartEditor::change_line", "ChartEditor::change_effects",
    "ChartEditor::change_characters", "ChartEditor::series_kind", "ChartEditor::set_title_text"] : List String).Nodup := by
  decide

/-- `edit/mod.rs`: its 16 public items have different names. -/
theorem edit_mod_public_items : ([
    "DataReference", "DataReference::new", "DataReference::of_text", "SeriesData", "SeriesIn",
    "SeriesIn::of_range", "series_of_table", "LabelContent", "GroupLines", "AxisScale", "create", "ChartEditor",
    "TrendlineOptions", "GroupSetting", "ChartEditor::new", "ChartEditor::with_colors"] : List String).Nodup := by
  decide

/-- `edit/options.rs`: its 11 public items have different names. -/
theorem edit_options_public_items : ([
    "AxisMarks", "AxisUnit", "ChartEditor::set_marks", "ChartEditor::set_display_unit",
    "ChartEditor::set_crossing", "ChartEditor::set_category_labels", "ChartEditor::set_marker",
    "ChartEditor::set_smooth", "ChartEditor::set_bar_shape", "ChartEditor::set_bubble_depth",
    "ChartEditor::format_labels"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/parts.rs`: its 28 public items have different names. -/
theorem edit_parts_public_items : ([
    "default_properties", "ChartEditor::axis", "ChartEditor::format", "ChartEditor::format_marker",
    "ChartEditor::format_text", "ChartEditor::delete", "ChartEditor::set_title", "ChartEditor::set_title_body",
    "ChartEditor::set_title_reference", "ChartEditor::set_overlay", "ChartEditor::set_legend",
    "ChartEditor::set_layout", "ChartEditor::set_axis_shown", "ChartEditor::set_grid", "ChartEditor::set_scale",
    "ChartEditor::set_number_format", "ChartEditor::set_labels", "ChartEditor::set_data_table",
    "ChartEditor::add_trendline", "ChartEditor::set_trendline", "ChartEditor::set_error_bars",
    "ChartEditor::set_error_cells", "ChartEditor::set_lines", "ChartEditor::set_group_value",
    "ChartEditor::set_explosion", "ChartEditor::set_blanks", "ChartEditor::set_view",
    "ChartEditor::set_rounded_corners"] : List String).Nodup := by
  decide

/-- `edit/series.rs`: its 21 public items have different names. -/
theorem edit_series_public_items : ([
    "ChartEditor::chart", "ChartEditor::plot", "ChartEditor::groups", "ChartEditor::groups_mut",
    "ChartEditor::axes_mut", "ChartEditor::all_series", "ChartEditor::series_mut", "ChartEditor::series_number",
    "ChartEditor::group_kinds", "ChartEditor::kind", "ChartEditor::color", "ChartEditor::new_series",
    "ChartEditor::build", "ChartEditor::add_title_and_legend", "ChartEditor::set_kind",
    "ChartEditor::set_series_kind", "ChartEditor::set_data", "ChartEditor::remove_series",
    "ChartEditor::move_series", "ChartEditor::set_colors", "ChartEditor::set_style"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIOpenXmlCharts.PublicItems
