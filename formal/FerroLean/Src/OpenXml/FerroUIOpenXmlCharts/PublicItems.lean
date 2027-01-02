/-!
  # FerroUI.OpenXml.Charts: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXmlCharts.PublicItems

/-- `data.rs`: its 11 public items have different names. -/
theorem data_public_items : ([
    "DataValue", "DataCell", "DataCell::text", "DataRange", "DataRange::rows", "DataSource", "WorkbookData",
    "WorkbookData::cells", "formula_of", "refresh", "formulas"] : List String).Nodup := by
  decide

/-- `figure.rs`: its 19 public items have different names. -/
theorem figure_public_items : ([
    "FigureKind", "Figure", "Figure::read", "Figure::picture", "Figure::of_diagram", "Figure::of_shapes",
    "Figure::for_each", "FigureText", "DrawGraphic", "FigurePainter", "plain_styles",
    "FigurePainter::scene", "FigurePainter::scene_with_text", "FigurePainter::group",
    "FigurePainter::lay_out_text", "FigurePainter::text_scene", "FigurePainter::unavailable",
    "FigurePainter::user_shapes", "upright_bounds"] : List String).Nodup := by
  decide

/-- `kind.rs`: its 16 public items have different names. -/
theorem kind_public_items : ([
    "Stacking", "ScatterLines", "ChartKind", "ChartFamily", "ChartKind::is_extended", "ChartKind::family",
    "ChartKind::name", "ChartKind::has_depth", "ChartKind::can_combine", "ChartKind::has_x_values",
    "ChartKind::has_sizes", "ChartKind::series_count", "ChartKind::label_positions",
    "ChartKind::allows_trendline", "ChartKind::allows_error_bars", "ChartKind::allows_data_table"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 13 items have different names. -/
theorem lib_public_items : ([
    "data", "draw", "edit", "extended", "figure", "kind", "looks", "model", "parts", "pivot", "read",
    "sample", "workbook"] : List String).Nodup := by
  decide

/-- `looks.rs`: its 3 public items have different names. -/
theorem looks_public_items : ([
    "Place", "ChartColors", "ChartColors::color"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `model.rs`: its 51 public items have different names. -/
theorem model_public_items : ([
    "ChartSpace", "ButtonPlace", "FieldButton", "Chart", "ManualLayout", "LayoutValue",
    "ManualLayout::apply", "ChartText", "Title", "Legend", "LegendEntry", "View3D", "Wall", "PlotArea",
    "DataTable", "Grouping::is_stacked", "GroupKind", "GroupKind::is_extended", "BinsBy", "BinLimit",
    "Bins", "SeriesLayout", "SeriesLayout::set_total", "Group", "UpDownBars", "Numbers",
    "Numbers::format_of", "Texts", "Categories", "Categories::len", "Categories::is_empty",
    "Categories::formula", "Series", "Series::layout", "Series::name", "Series::point", "Marker",
    "DataPoint", "LabelFormat", "LabelFormat::is_shown", "DataLabels", "PointLabel", "Trendline",
    "ErrorBars", "AxisKind", "AxisPosition::is_horizontal", "Crossing", "DisplayUnit", "Axis",
    "ChartSpace::series", "ChartSpace::axis"] : List String).Nodup := by
  decide

/-- `parts.rs`: its 19 public items have different names. -/
theorem parts_public_items : ([
    "Part::series", "Part::whole", "Part::for_click", "Part::has_text", "Part::is_line", "Part::can_move",
    "ChartDrawing::has_part", "ChartDrawing::whole_parts", "ChartDrawing::next_part",
    "ChartDrawing::places", "ChartDrawing::fractions", "ChartSpace::series_at", "ChartSpace::series_number",
    "ChartSpace::part_of_order", "ChartSpace::is_secondary", "ChartSpace::fills_marks",
    "ChartSpace::title_text", "ChartSpace::properties_of", "ChartSpace::characters_of"] : List String).Nodup := by
  decide

/-- `pivot.rs`: its 10 public items have different names. -/
theorem pivot_public_items : ([
    "names_of", "table_of", "set_table", "shows_buttons", "set_shows_buttons", "field_buttons",
    "can_show_table", "series_of_table", "follow_table", "leave_table"] : List String).Nodup := by
  decide

/-- `read.rs`: its 5 public items have different names. -/
theorem read_public_items : ([
    "Defaults", "Defaults::of_version", "ChartSpace::parse", "ChartSpace::read", "ChartSpace::read_styled"] : List String).Nodup := by
  decide

/-- `sample.rs`: it has one public item. -/
theorem sample_public_items : ([
    "sample_workbook"] : List String).Nodup := by
  decide

/-- `workbook.rs`: its 12 public items have different names. -/
theorem workbook_public_items : ([
    "ChartTable", "ChartWorkbook", "ChartTable::series", "ChartWorkbook::sample", "ChartWorkbook::source",
    "ChartWorkbook::with", "ChartWorkbook::make_table", "ChartWorkbook::to_file", "ChartWorkbook::read",
    "ChartWorkbook::chart", "ChartWorkbook::write_to", "ChartWorkbook::switch_rows"] : List String).Nodup := by
  decide

/-- `draw/axis.rs`: its 17 public items have different names. -/
theorem draw_axis_public_items : ([
    "Sides::cover", "Sides::within", "AxisLabels::largest", "AxisView::new", "AxisView::sides",
    "AxisView::along", "Canvas::axis_look", "Canvas::value_scale", "Canvas::value_labels",
    "Canvas::category_labels", "Canvas::grid", "Canvas::axis_line", "Canvas::axis_texts",
    "Canvas::axis_title", "Canvas::unit_title", "Canvas::draw_axis_title", "Canvas::draw_unit"] : List String).Nodup := by
  decide

/-- `draw/cartesian.rs`: its 5 public items have different names. -/
theorem draw_cartesian_public_items : ([
    "PlotPlane::source", "PlotPlane::value_range", "Canvas::planes", "Canvas::cartesian", "Canvas::bar_look"] : List String).Nodup := by
  decide

/-- `draw/data.rs`: its 4 public items have different names. -/
theorem draw_data_public_items : ([
    "FormatCache::get", "Canvas::series_name", "Canvas::category_text", "Canvas::format_number"] : List String).Nodup := by
  decide

/-- `draw/fields.rs`: its 5 public items have different names. -/
theorem draw_fields_public_items : ([
    "Canvas::buttons_above", "Canvas::filter_buttons", "Canvas::buttons_under",
    "Canvas::legend_buttons_width", "Canvas::buttons_over_legend"] : List String).Nodup := by
  decide

/-- `draw/format.rs`: its 8 public items have different names. -/
theorem draw_format_public_items : ([
    "Formats::new", "Formats::text_color", "Formats::series_color", "Formats::object", "Formats::filled",
    "Formats::styled", "Formats::line", "Formats::marker"] : List String).Nodup := by
  decide

/-- `draw/hierarchy.rs`: its 3 public items have different names. -/
theorem draw_hierarchy_public_items : ([
    "Canvas::branches_of", "Canvas::branch_look", "Canvas::hierarchy"] : List String).Nodup := by
  decide

/-- `draw/labels.rs`: its 6 public items have different names. -/
theorem draw_labels_public_items : ([
    "PointText::size", "PointText::place", "PointText::place_at", "Canvas::labels_of", "Canvas::point_text",
    "Canvas::draw_label"] : List String).Nodup := by
  decide

/-- `draw/legend.rs`: its 9 public items have different names. -/
theorem draw_legend_public_items : ([
    "LaidLegend::area", "Canvas::marker", "Canvas::key", "Canvas::draw_key", "Canvas::draw_symbol",
    "Canvas::varies", "Canvas::point_count", "Canvas::legend", "Canvas::draw_legend"] : List String).Nodup := by
  decide

/-- `draw/mod.rs`: its 12 public items have different names. -/
theorem draw_mod_public_items : ([
    "Part", "Region", "Region::contains", "Region::bounds", "DrawnPart", "ChartDrawing",
    "ChartDrawing::scene", "ChartDrawing::scene_of", "ChartDrawing::button_at", "ChartDrawing::hit",
    "ChartDrawing::regions", "draw"] : List String).Nodup := by
  decide

/-- `draw/paths.rs`: its 13 items for its own crate have different names. -/
theorem draw_paths_public_items : ([
    "path", "polyline", "segments", "corners", "rectangle", "rounded", "on_ellipse", "arc", "ellipse",
    "sector", "curve", "through", "symbol"] : List String).Nodup := by
  decide

/-- `draw/pie.rs`: it has one public item. -/
theorem draw_pie_public_items : ([
    "Canvas::pies"] : List String).Nodup := by
  decide

/-- `draw/radar.rs`: it has one public item. -/
theorem draw_radar_public_items : ([
    "Canvas::radar"] : List String).Nodup := by
  decide

/-- `draw/scale.rs`: its 10 public items have different names. -/
theorem draw_scale_public_items : ([
    "Scale::of_values", "Scale::of_categories", "Scale::of_dates", "Scale::number", "Scale::part",
    "Scale::slot", "Scale::clamp", "Scale::base", "Scale::ticks", "Scale::date"] : List String).Nodup := by
  decide

/-- `draw/solid.rs`: its 10 public items have different names. -/
theorem draw_solid_public_items : ([
    "Place::new", "View::new", "View::at", "View::extent", "View::fitted", "View::has_wall_at_end",
    "View::is_from_behind", "View::is_from_below", "View::points", "View::is_visible"] : List String).Nodup := by
  decide

/-- `draw/space.rs`: its 7 public items have different names. -/
theorem draw_space_public_items : ([
    "Room::place", "Room::front", "Room::back", "Room::side", "Canvas::room_view", "Canvas::space",
    "Canvas::rows"] : List String).Nodup := by
  decide

/-- `draw/statistics.rs`: it has one public item. -/
theorem draw_statistics_public_items : ([
    "Spread::range"] : List String).Nodup := by
  decide

/-- `draw/surface.rs`: its 5 public items have different names. -/
theorem draw_surface_public_items : ([
    "Canvas::surface_scale", "Canvas::band_text", "Canvas::band_look", "Canvas::relief", "Canvas::contour"] : List String).Nodup := by
  decide

/-- `draw/table.rs`: its 4 public items have different names. -/
theorem draw_table_public_items : ([
    "Table::size", "Table::names_width", "Canvas::data_table", "Canvas::draw_table"] : List String).Nodup := by
  decide

/-- `draw/text.rs`: its 11 public items have different names. -/
theorem draw_text_public_items : ([
    "TextLook::with", "TextLook::with_bold", "Block::turned", "Block::draw", "Block::draw_in",
    "Canvas::text_block", "Canvas::plain_block", "Canvas::chart_text", "Canvas::rich_block",
    "Canvas::line_height", "Canvas::text_insets"] : List String).Nodup := by
  decide

/-- `draw/title.rs`: its 4 public items have different names. -/
theorem draw_title_public_items : ([
    "Canvas::title_text", "Canvas::title", "Canvas::turn_of", "Canvas::draw_title"] : List String).Nodup := by
  decide

/-- `draw/trend.rs`: its 3 public items have different names. -/
theorem draw_trend_public_items : ([
    "Fit::at", "Canvas::trendline_name", "Canvas::trendline_text"] : List String).Nodup := by
  decide

/-- `edit/format.rs`: its 8 public items have different names. -/
theorem edit_format_public_items : ([
    "ChartEditor::set_fill", "ChartEditor::clear_fill", "ChartEditor::clear_line",
    "ChartEditor::change_line", "ChartEditor::change_effects", "ChartEditor::change_characters",
    "ChartEditor::series_kind", "ChartEditor::set_title_text"] : List String).Nodup := by
  decide

/-- `edit/mod.rs`: its 17 public items have different names. -/
theorem edit_mod_public_items : ([
    "DataReference", "DataReference::new", "DataReference::of_text", "SeriesData", "SeriesIn",
    "SeriesIn::of_range", "series_of_table", "LabelContent", "GroupLines", "AxisScale", "create",
    "ChartEditor", "TrendlineOptions", "GroupSetting", "ChartEditor::new",
    "ChartEditor::show_field_buttons", "ChartEditor::with_colors"] : List String).Nodup := by
  decide

/-- `edit/options.rs`: its 11 public items have different names. -/
theorem edit_options_public_items : ([
    "AxisMarks", "AxisUnit", "ChartEditor::set_marks", "ChartEditor::set_display_unit",
    "ChartEditor::set_crossing", "ChartEditor::set_category_labels", "ChartEditor::set_marker",
    "ChartEditor::set_smooth", "ChartEditor::set_bar_shape", "ChartEditor::set_bubble_depth",
    "ChartEditor::format_labels"] : List String).Nodup := by
  decide

/-- `edit/parts.rs`: its 26 public items have different names. -/
theorem edit_parts_public_items : ([
    "ChartEditor::format", "ChartEditor::format_marker", "ChartEditor::format_text", "ChartEditor::delete",
    "ChartEditor::set_title", "ChartEditor::set_title_body", "ChartEditor::set_title_reference",
    "ChartEditor::set_overlay", "ChartEditor::set_legend", "ChartEditor::set_layout",
    "ChartEditor::set_axis_shown", "ChartEditor::set_grid", "ChartEditor::set_scale",
    "ChartEditor::set_number_format", "ChartEditor::set_labels", "ChartEditor::set_data_table",
    "ChartEditor::add_trendline", "ChartEditor::set_trendline", "ChartEditor::set_error_bars",
    "ChartEditor::set_error_cells", "ChartEditor::set_lines", "ChartEditor::set_group_value",
    "ChartEditor::set_explosion", "ChartEditor::set_blanks", "ChartEditor::set_view",
    "ChartEditor::set_rounded_corners"] : List String).Nodup := by
  decide

/-- `edit/series.rs`: its 11 public items have different names. -/
theorem edit_series_public_items : ([
    "ChartEditor::series_number", "ChartEditor::group_kinds", "ChartEditor::kind", "ChartEditor::set_kind",
    "ChartEditor::set_series_kind", "ChartEditor::set_data", "ChartEditor::remove_series",
    "ChartEditor::move_series", "ChartEditor::set_colors", "ChartEditor::change_layout",
    "ChartEditor::set_style"] : List String).Nodup := by
  decide

/-- `extended/lower.rs`: its 2 items for its own crate have different names. -/
theorem extended_lower_public_items : ([
    "lower", "open"] : List String).Nodup := by
  decide

/-- `extended/mod.rs`: its 3 public items have different names. -/
theorem extended_mod_public_items : ([
    "Opened::new", "Opened::finish", "Opened::complete"] : List String).Nodup := by
  decide

/-- `extended/raise.rs`: it has one item for its own crate. -/
theorem extended_raise_public_items : ([
    "raise"] : List String).Nodup := by
  decide

/-- `extended/style.rs`: its 2 public items have different names. -/
theorem extended_style_public_items : ([
    "Style::shape", "Style::text"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIOpenXmlCharts.PublicItems
