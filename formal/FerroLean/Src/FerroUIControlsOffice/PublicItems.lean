/-!
  # FerroUI.Controls.Office: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.FerroUIControlsOffice.PublicItems

/-- `automation.rs`: its 9 public items have different names. -/
theorem automation_public_items : ([
    "PartState", "PartChoice", "AutomationParts", "PartsAutomationPeer", "PartsAutomationPeer::new",
    "PartsAutomationPeer::refresh", "PartsAutomationPeer::peer_of_part", "PartAutomationPeer",
    "PartAutomationPeer::part"] : List String).Nodup := by
  decide

/-- `automation_text.rs`: its 3 public items have different names. -/
theorem automation_text_public_items : ([
    "AutomationText", "PartsText", "PartsText::new"] : List String).Nodup := by
  decide

/-- `build.rs`: its 1 item has a name. -/
theorem build_items : ([
    "main"] : List String).Nodup := by
  decide

/-- `diagram_outline.rs`: its 8 public items have different names. -/
theorem diagram_outline_public_items : ([
    "DiagramSource", "DiagramOutline", "DiagramOutline::construct", "DiagramOutline::new",
    "DiagramOutline::set_source", "DiagramOutline::inputs", "DiagramOutline::update", "DiagramOutline::go_to"] : List String).Nodup := by
  decide

/-- `diagrams.rs`: its 6 public items have different names. -/
theorem diagrams_public_items : ([
    "diagram_layouts", "diagram_colors", "diagram_nodes", "sample_diagram", "diagram_tile", "change_node_text"] : List String).Nodup := by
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

/-- `icons.rs`: its 10 public items have different names. -/
theorem icons_public_items : ([
    "icon_names", "icon_text", "draw_icon", "OfficeIcon", "OfficeIcon::icon_property", "OfficeIcon::construct",
    "OfficeIcon::new", "OfficeIcon::of", "OfficeIcon::icon", "OfficeIcon::set_icon"] : List String).Nodup := by
  decide

/-- `languages.rs`: its 1 public item has a name. -/
theorem languages_public_items : ([
    "language_name"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 24 items have different names. -/
theorem lib_items : ([
    "automation", "automation_text", "charts", "diagram_outline", "diagrams", "equations", "fonts", "format",
    "icons", "languages", "palette", "palette_color", "recorder", "recovery", "register_types", "rust_paths",
    "scene_target", "shapes", "sheet_icons", "svg", "table_size", "tests", "tiles", "word_icons"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `palette.rs`: its 28 public items have different names. -/
theorem palette_public_items : ([
    "recent_colors", "remember_color", "ColorPalette", "flyout_row", "ColorPalette::construct",
    "ColorPalette::new", "ColorPalette::set_scheme", "ColorPalette::set_automatic", "ColorPalette::set_none",
    "ColorPalette::set_has_eyedropper", "ColorPalette::eyedropper_requested", "ColorPalette::selected",
    "ColorPalette::set_selected", "ColorPalette::picked", "ColorPalette::previewed", "ColorPalette::resolve",
    "ColorPalette::gallery_for_tests", "ColorPalette::preview", "ColorPalette::pick", "ColorPalette::update",
    "ColorButton", "ColorButton::construct", "ColorButton::new", "ColorButton::palette",
    "ColorButton::set_color", "Swatch", "Swatch::construct", "Swatch::new"] : List String).Nodup := by
  decide

/-- `palette_color.rs`: its 7 public items have different names. -/
theorem palette_color_public_items : ([
    "PaletteColor", "PaletteColor::of_color", "PaletteColor::changes", "PaletteColor::to_drawing",
    "PaletteColor::from_drawing", "PaletteColor::resolve", "PaletteColor::name"] : List String).Nodup := by
  decide

/-- `recorder.rs`: its 1 public item has a name. -/
theorem recorder_public_items : ([
    "record"] : List String).Nodup := by
  decide

/-- `recovery.rs`: its 11 public items have different names. -/
theorem recovery_public_items : ([
    "RecoveryCopy", "RecoveredCopy", "RecoveryCopy::new", "RecoveryCopy::write", "RecoveryCopy::finish",
    "RecoveryCopy::clear", "RecoveryCopy::keep", "RecoveredCopy::read", "RecoveredCopy::delete",
    "RecoveredCopy::take_over", "recovered_copies"] : List String).Nodup := by
  decide

/-- `register_types.rs`: its 1 public item has a name. -/
theorem register_types_public_items : ([
    "register_types"] : List String).Nodup := by
  decide

/-- `rust_paths.rs`: its 11 paths have different names. -/
theorem rust_paths_paths : ([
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
    "ShapeGallery::set_categories", "ShapeGallery::shape_at", "ShapeGallery::gallery", "ShapeGallery::picked"] : List String).Nodup := by
  decide

/-- `sheet_icons.rs`: its 1 item has a name. -/
theorem sheet_icons_items : ([
    "ICONS"] : List String).Nodup := by
  decide

/-- `svg.rs`: its 1 public item has a name. -/
theorem svg_public_items : ([
    "svg_reader"] : List String).Nodup := by
  decide

/-- `word_icons.rs`: its 1 item has a name. -/
theorem word_icons_items : ([
    "ICONS"] : List String).Nodup := by
  decide

/-- `charts/elements.rs`: its 4 public items have different names. -/
theorem charts_elements_public_items : ([
    "ChartElement", "chart_elements", "chart_labels", "label_position_name"] : List String).Nodup := by
  decide

/-- `charts/layouts.rs`: its 1 public item has a name. -/
theorem charts_layouts_public_items : ([
    "chart_layouts"] : List String).Nodup := by
  decide

/-- `charts/mod.rs`: its 2 public items have different names. -/
theorem charts_mod_public_items : ([
    "ChartChoice", "ChartChoice::apply"] : List String).Nodup := by
  decide

/-- `charts/parts.rs`: its 1 public item has a name. -/
theorem charts_parts_public_items : ([
    "chart_part_name"] : List String).Nodup := by
  decide

/-- `charts/samples.rs`: its 6 public items have different names. -/
theorem charts_samples_public_items : ([
    "ChartFamilyKinds", "chart_families", "extended_chart_families", "sample_chart", "chart_tile", "colors_tile"] : List String).Nodup := by
  decide

/-- `charts/styles.rs`: its 2 public items have different names. -/
theorem charts_styles_public_items : ([
    "chart_colors", "chart_styles"] : List String).Nodup := by
  decide

/-- `format/chart.rs`: its 4 public items have different names. -/
theorem format_chart_public_items : ([
    "add_chart", "read", "series_of", "of_series"] : List String).Nodup := by
  decide

/-- `format/chart_form.rs`: its 2 public items have different names. -/
theorem format_chart_form_public_items : ([
    "add_form", "add_bins"] : List String).Nodup := by
  decide

/-- `format/fill.rs`: its 12 public items have different names. -/
theorem format_fill_public_items : ([
    "SeenFill", "AutomaticFill", "FillPlace", "FillPlace::new", "FillPlace::with_pictures",
    "FillPlace::with_automatic", "palette_color", "opacity", "with_opacity", "recolored", "add_fill",
    "add_solid"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `format/form.rs`: its 25 public items have different names. -/
theorem format_form_public_items : ([
    "Form", "Number", "Number::from", "label", "button", "Form::new", "Form::panel", "Form::session",
    "Form::set_session", "Form::update", "Form::on_update", "Form::add", "Form::section", "Form::show_section",
    "Form::group", "Form::heading", "Form::row", "Form::number", "Form::automatic_number", "Form::choice_of",
    "Form::check", "Form::choice", "Form::color", "Form::text", "Form::action"] : List String).Nodup := by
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
