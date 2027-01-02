/-!
  # FerroUI.Controls.Office: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.FerroUIControlsOffice.PublicItems

/-- `automation.rs`: its 7 public items have different names. -/
theorem automation_public_items : ([
    "PartState", "PartChoice", "AutomationParts", "PartsAutomationPeer", "PartsAutomationPeer::new",
    "PartsAutomationPeer::refresh", "PartAutomationPeer"] : List String).Nodup := by
  decide

/-- `automation_text.rs`: it has one public item. -/
theorem automation_text_public_items : ([
    "AutomationText"] : List String).Nodup := by
  decide

/-- `build.rs`: it has one own item. -/
theorem build_public_items : ([
    "main"] : List String).Nodup := by
  decide

/-- `diagram_outline.rs`: its 8 public items have different names. -/
theorem diagram_outline_public_items : ([
    "DiagramSource", "DiagramOutline", "DiagramOutline::construct", "DiagramOutline::new",
    "DiagramOutline::set_source", "DiagramOutline::inputs", "DiagramOutline::update",
    "DiagramOutline::go_to"] : List String).Nodup := by
  decide

/-- `diagrams.rs`: its 6 public items have different names. -/
theorem diagrams_public_items : ([
    "diagram_layouts", "diagram_colors", "diagram_nodes", "sample_diagram", "diagram_tile",
    "change_node_text"] : List String).Nodup := by
  decide

/-- `equations.rs`: its 8 public items have different names. -/
theorem equations_public_items : ([
    "EquationContent", "EquationItem", "EquationGroup", "equation_structures", "equation_symbols",
    "known_equations", "EquationItem::math", "EquationItem::tile"] : List String).Nodup := by
  decide

/-- `fonts.rs`: its 11 public items have different names. -/
theorem fonts_public_items : ([
    "FontBox", "FontBox::construct", "FontBox::new", "FontBox::set_theme_fonts", "FontBox::picked",
    "FontBox::set_font", "FontSizeBox", "FontSizeBox::construct", "FontSizeBox::new", "FontSizeBox::picked",
    "FontSizeBox::set_size"] : List String).Nodup := by
  decide

/-- `icons.rs`: its 9 public items have different names. -/
theorem icons_public_items : ([
    "icon_names", "icon_text", "draw_icon", "OfficeIcon", "OfficeIcon::construct", "OfficeIcon::new",
    "OfficeIcon::of", "OfficeIcon::icon", "OfficeIcon::set_icon"] : List String).Nodup := by
  decide

/-- `languages.rs`: it has one public item. -/
theorem languages_public_items : ([
    "language_name"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 23 items have different names. -/
theorem lib_public_items : ([
    "automation", "automation_text", "charts", "diagram_outline", "diagrams", "equations", "fonts",
    "format", "icons", "languages", "palette", "palette_color", "recorder", "register_types", "rust_paths",
    "scene_target", "shapes", "sheet_icons", "svg", "table_size", "tests", "tiles", "word_icons"] : List String).Nodup := by
  decide

/-- `palette.rs`: its 27 public items have different names. -/
theorem palette_public_items : ([
    "recent_colors", "remember_color", "ColorPalette", "flyout_row", "ColorPalette::construct",
    "ColorPalette::new", "ColorPalette::set_scheme", "ColorPalette::set_automatic",
    "ColorPalette::set_none", "ColorPalette::set_has_eyedropper", "ColorPalette::eyedropper_requested",
    "ColorPalette::selected", "ColorPalette::set_selected", "ColorPalette::picked",
    "ColorPalette::previewed", "ColorPalette::resolve", "ColorPalette::preview", "ColorPalette::pick",
    "ColorPalette::update", "ColorButton", "ColorButton::construct", "ColorButton::new",
    "ColorButton::palette", "ColorButton::set_color", "Swatch", "Swatch::construct", "Swatch::new"] : List String).Nodup := by
  decide

/-- `palette_color.rs`: its 7 public items have different names. -/
theorem palette_color_public_items : ([
    "PaletteColor", "PaletteColor::of_color", "PaletteColor::changes", "PaletteColor::to_drawing",
    "PaletteColor::from_drawing", "PaletteColor::resolve", "PaletteColor::name"] : List String).Nodup := by
  decide

/-- `recorder.rs`: it has one item for its own crate. -/
theorem recorder_public_items : ([
    "record"] : List String).Nodup := by
  decide

/-- `register_types.rs`: it has one public item. -/
theorem register_types_public_items : ([
    "register_types"] : List String).Nodup := by
  decide

/-- `rust_paths.rs`: its 11 items have different names. -/
theorem rust_paths_public_items : ([
    "crate::ColorButton", "crate::ColorPalette", "crate::DiagramOutline", "crate::FontBox",
    "crate::FontSizeBox", "crate::GradientBar", "crate::OfficeIcon", "crate::ShapeGallery",
    "crate::TableSizePicker", "crate::TileGallery", "crate::TileView"] : List String).Nodup := by
  decide

/-- `scene_target.rs`: its 2 public items have different names. -/
theorem scene_target_public_items : ([
    "SceneTarget", "SceneTarget::new"] : List String).Nodup := by
  decide

/-- `shapes.rs`: its 8 public items have different names. -/
theorem shapes_public_items : ([
    "shape_icon", "ShapeGallery", "ShapeGallery::construct", "ShapeGallery::new",
    "ShapeGallery::set_categories", "ShapeGallery::shape_at", "ShapeGallery::gallery",
    "ShapeGallery::picked"] : List String).Nodup := by
  decide

/-- `sheet_icons.rs`: its 2 items have different names. -/
theorem sheet_icons_public_items : ([
    "dots", "ICONS"] : List String).Nodup := by
  decide

/-- `svg.rs`: it has one public item. -/
theorem svg_public_items : ([
    "svg_reader"] : List String).Nodup := by
  decide

/-- `table_size.rs`: its 6 public items have different names. -/
theorem table_size_public_items : ([
    "TableSizePicker", "TableSizePicker::construct", "TableSizePicker::new", "TableSizePicker::picked",
    "TableSizePicker::previewed", "TableSizePicker::pick"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `tiles.rs`: its 40 public items have different names. -/
theorem tiles_public_items : ([
    "DrawTile", "TileLabels", "Tile", "Tile::new", "TileGroup", "TileGroup::new", "TileGallery",
    "TileGallery::construct", "TileGallery::new", "TileGallery::tile_width", "TileGallery::set_tile_width",
    "TileGallery::tile_height", "TileGallery::set_tile_height", "TileGallery::set_tile_size",
    "TileGallery::columns", "TileGallery::set_columns", "TileGallery::tile_spacing",
    "TileGallery::set_tile_spacing", "TileGallery::selected_index", "TileGallery::set_selected_index",
    "TileGallery::selected", "TileGallery::set_selected", "TileGallery::labels", "TileGallery::set_labels",
    "TileGallery::set_groups", "TileGallery::set_tiles", "TileGallery::count", "TileGallery::picked",
    "TileGallery::previewed", "TileGallery::place_of", "TileGallery::preview", "TileGallery::pick",
    "TileMark", "TileMark::construct", "TileMark::new", "TileView", "TileView::construct", "TileView::new",
    "TileView::of", "TileView::set_draw"] : List String).Nodup := by
  decide

/-- `word_icons.rs`: it has one item. -/
theorem word_icons_public_items : ([
    "ICONS"] : List String).Nodup := by
  decide

/-- `charts/elements.rs`: its 4 public items have different names. -/
theorem charts_elements_public_items : ([
    "ChartElement", "chart_elements", "chart_labels", "label_position_name"] : List String).Nodup := by
  decide

/-- `charts/layouts.rs`: it has one public item. -/
theorem charts_layouts_public_items : ([
    "chart_layouts"] : List String).Nodup := by
  decide

/-- `charts/mod.rs`: its 2 public items have different names. -/
theorem charts_mod_public_items : ([
    "ChartChoice", "ChartChoice::apply"] : List String).Nodup := by
  decide

/-- `charts/parts.rs`: it has one public item. -/
theorem charts_parts_public_items : ([
    "chart_part_name"] : List String).Nodup := by
  decide

/-- `charts/samples.rs`: its 6 public items have different names. -/
theorem charts_samples_public_items : ([
    "ChartFamilyKinds", "chart_families", "extended_chart_families", "sample_chart", "chart_tile",
    "colors_tile"] : List String).Nodup := by
  decide

/-- `charts/styles.rs`: its 2 public items have different names. -/
theorem charts_styles_public_items : ([
    "chart_colors", "chart_styles"] : List String).Nodup := by
  decide

/-- `format/chart.rs`: it has one public item. -/
theorem format_chart_public_items : ([
    "add_chart"] : List String).Nodup := by
  decide

/-- `format/chart_form.rs`: its 2 items for its own crate have different names. -/
theorem format_chart_form_public_items : ([
    "add_form", "add_bins"] : List String).Nodup := by
  decide

/-- `format/fill.rs`: its 12 public items have different names. -/
theorem format_fill_public_items : ([
    "SeenFill", "AutomaticFill", "FillPlace", "FillPlace::new", "FillPlace::with_pictures",
    "FillPlace::with_automatic", "palette_color", "opacity", "with_opacity", "recolored", "add_fill",
    "add_solid"] : List String).Nodup := by
  decide

/-- `format/form.rs`: its 25 public items have different names. -/
theorem format_form_public_items : ([
    "Form", "Number", "Number::from", "label", "button", "Form::new", "Form::panel", "Form::session",
    "Form::set_session", "Form::update", "Form::on_update", "Form::add", "Form::section",
    "Form::show_section", "Form::group", "Form::heading", "Form::row", "Form::number",
    "Form::automatic_number", "Form::choice_of", "Form::check", "Form::choice", "Form::color", "Form::text",
    "Form::action"] : List String).Nodup := by
  decide

/-- `format/gradient_bar.rs`: its 7 public items have different names. -/
theorem format_gradient_bar_public_items : ([
    "StopChange", "GradientBar", "GradientBar::construct", "GradientBar::new", "GradientBar::set_stops",
    "GradientBar::selected", "GradientBar::changed"] : List String).Nodup := by
  decide

/-- `format/look.rs`: its 7 public items have different names. -/
theorem format_look_public_items : ([
    "choose", "add_shape_fill", "add_line", "add_shadow", "add_glow", "add_bevel", "add_rotation"] : List String).Nodup := by
  decide

/-- `format/mod.rs`: its 4 public items have different names. -/
theorem format_mod_public_items : ([
    "Change", "FormatSession", "FormatLook", "FormatChart"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsOffice.PublicItems
