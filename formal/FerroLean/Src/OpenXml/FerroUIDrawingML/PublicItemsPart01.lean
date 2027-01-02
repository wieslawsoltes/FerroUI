/-!
  # FerroUI.DrawingML: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIDrawingML.PublicItemsPart01

/-- `designs.rs`: its 11 public items have different names. -/
theorem designs_public_items : ([
    "DesignTheme", "DesignColors", "DesignFonts", "DesignTheme::all", "DesignTheme::color_scheme",
    "DesignTheme::font_scheme", "DesignTheme::apply_to", "DesignColors::all", "DesignColors::scheme",
    "DesignFonts::all", "DesignFonts::scheme"] : List String).Nodup := by
  decide

/-- `diagram.rs`: its 3 public items have different names. -/
theorem diagram_public_items : ([
    "DiagramShape", "read_drawing", "drawing_part"] : List String).Nodup := by
  decide

/-- `effect.rs`: its 10 public items have different names. -/
theorem effect_public_items : ([
    "OuterShadow", "OuterShadow::new", "InnerShadow", "Reflection", "Effects", "Effects::find",
    "Effects::read", "Effects::write", "Effects::is_empty", "Effects::shadow"] : List String).Nodup := by
  decide

/-- `fill.rs`: its 18 public items have different names. -/
theorem fill_public_items : ([
    "Fill", "Fill::read", "Fill::find", "Fill::write", "GradientStop", "GradientKind", "RelativeInsets",
    "RelativeInsets::read", "RelativeInsets::write", "RelativeInsets::within", "GradientFill",
    "GradientFill::linear", "GradientFill::read", "GradientFill::write", "PatternKind::rows", "PatternFill",
    "PatternFill::read", "PatternFill::write"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 18 items have different names. -/
theorem lib_public_items : ([
    "color", "designs", "diagram", "drawing", "effect", "fill", "geometry", "line", "looks", "picture",
    "properties", "snap", "table", "text", "theme", "three_d", "transform", "xml"] : List String).Nodup := by
  decide

/-- `line.rs`: its 15 public items have different names. -/
theorem line_public_items : ([
    "CompoundLine::strokes", "DashKind::pattern", "LineDash", "LineDash::pattern", "LineJoin",
    "ArrowSize::factor", "LineEnd", "LineEnd::new", "Line", "Line::solid", "Line::none", "Line::read",
    "Line::write", "Line::inherit", "Line::is_visible"] : List String).Nodup := by
  decide

/-- `looks.rs`: its 12 public items have different names. -/
theorem looks_public_items : ([
    "TextLook", "TextLook::all", "TextLook::properties", "PictureLook", "PictureLook::all",
    "PictureLook::apply", "EffectGroup", "EffectPreset", "EffectPreset::all", "EffectPreset::is_of",
    "EffectPreset::apply", "bevel_presets"] : List String).Nodup := by
  decide

/-- `picture.rs`: its 15 public items have different names. -/
theorem picture_public_items : ([
    "Alignment::fraction", "PictureEffect", "Blip", "Blip::embedded", "Blip::read", "Blip::write",
    "Blip::svg", "Blip::set_svg", "Blip::set_opacity", "Blip::opacity", "PictureMode", "PictureFill",
    "PictureFill::stretched", "PictureFill::read", "PictureFill::write"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `properties.rs`: its 32 public items have different names. -/
theorem properties_public_items : ([
    "Geometry", "PresetGeometry", "Geometry::preset", "Geometry::of_name", "Geometry::rectangle",
    "Geometry::read", "Geometry::write", "Geometry::write_preset", "Geometry::drag_handle",
    "Geometry::evaluate", "ShapeProperties", "ShapeProperties::read", "ShapeProperties::write",
    "StyleReference", "StyleReference::new", "StyleReference::read", "StyleReference::write", "ShapeStyle",
    "ShapeStyle::of_gallery", "ShapeStyle::of_line", "ShapeStyle::new_shape", "ShapeStyle::new_line",
    "ShapeStyle::read", "ShapeStyle::write", "ThemeContext", "ThemeContext::colors",
    "ThemeContext::resolve", "Styled", "Appearance", "Level", "Appearance::resolve", "Appearance::inherited"] : List String).Nodup := by
  decide

/-- `snap.rs`: its 8 public items have different names. -/
theorem snap_public_items : ([
    "SnapOptions", "SnapLine", "Snap", "Snapper", "Snapper::new", "Snapper::options", "Snapper::moved",
    "Snapper::resized"] : List String).Nodup := by
  decide

/-- `theme.rs`: its 25 public items have different names. -/
theorem theme_public_items : ([
    "FontCollection", "FontCollection::script", "FontScheme", "FontScheme::read", "FontScheme::write",
    "FontScheme::resolve", "EffectStyle", "FormatScheme", "FormatScheme::read", "FormatScheme::fill",
    "FormatScheme::line", "FormatScheme::effect", "Theme", "Theme::read", "Theme::parse", "Theme::office",
    "Theme::name", "Theme::set_name", "Theme::element", "Theme::with_override", "Theme::set_colors",
    "Theme::set_fonts", "Theme::object_default", "Theme::set_object_default", "Theme::custom_colors"] : List String).Nodup := by
  decide

/-- `three_d.rs`: its 13 public items have different names. -/
theorem three_d_public_items : ([
    "Rotation3D", "Rotation3D::is_zero", "Scene3D", "Scene3D::read", "Scene3D::write",
    "Scene3D::seen_rotation", "Scene3D::projection", "Scene3D::light_vector", "Bevel", "Shape3D",
    "Shape3D::read", "Shape3D::write", "Shape3D::is_flat"] : List String).Nodup := by
  decide

/-- `transform.rs`: its 16 public items have different names. -/
theorem transform_public_items : ([
    "EmuRect", "EmuRect::new", "EmuRect::from_pixels", "EmuRect::to_pixels", "Transform2D",
    "Transform2D::new", "Transform2D::read", "Transform2D::write", "Transform2D::rotation_degrees",
    "Transform2D::set_rotation_degrees", "Transform2D::size", "Transform2D::matrix",
    "Transform2D::child_matrix", "Transform2D::is_sideways", "Transform2D::outer_bounds",
    "Transform2D::out_of_group"] : List String).Nodup := by
  decide

/-- `xml.rs`: its 4 public items have different names. -/
theorem xml_public_items : ([
    "Named", "ElementExt", "set_child", "extension"] : List String).Nodup := by
  decide

/-- `color/mod.rs`: its 14 public items have different names. -/
theorem color_mod_public_items : ([
    "Rgba", "Rgba::from_rgb", "Rgba::to_color", "ColorBase", "DrawingColor", "ColorContext",
    "DrawingColor::rgb", "DrawingColor::scheme", "DrawingColor::with", "DrawingColor::is_scheme_color",
    "DrawingColor::resolve", "preset_color", "spreadsheet_tint", "readable_on"] : List String).Nodup := by
  decide

/-- `color/scheme.rs`: its 12 public items have different names. -/
theorem color_scheme_public_items : ([
    "SchemeSlot", "SchemeSlot::name", "SchemeSlot::from_name", "ColorScheme", "ColorScheme::new",
    "ColorScheme::color", "ColorScheme::set_color", "SchemeColor", "SchemeColor::from_name",
    "SchemeColor::name", "ColorMap", "ColorMap::slot"] : List String).Nodup := by
  decide

/-- `color/transform.rs`: its 7 public items have different names. -/
theorem color_transform_public_items : ([
    "TransformKind", "TransformKind::from_name", "TransformKind::name", "TransformKind::has_value",
    "ColorTransform", "ColorTransform::apply", "Rgba::with_alpha"] : List String).Nodup := by
  decide

/-- `color/xml.rs`: its 8 public items have different names. -/
theorem color_xml_public_items : ([
    "DrawingColor::read", "DrawingColor::find", "DrawingColor::write", "DrawingColor::write_in",
    "ColorScheme::read", "ColorScheme::write", "ColorMap::read", "ColorMap::write"] : List String).Nodup := by
  decide

/-- `drawing/effects.rs`: its 3 items for its own crate have different names. -/
theorem drawing_effects_public_items : ([
    "EffectInput", "Painter::apply_effects", "Painter::inside_shadow"] : List String).Nodup := by
  decide

/-- `drawing/images.rs`: its 13 public items have different names. -/
theorem drawing_images_public_items : ([
    "Image", "ImageSource", "NoImages", "ImageContent", "ImageContent::size", "VectorReader", "ImageCache",
    "ImageCache::new", "ImageCache::add_vector_reader", "ImageCache::bytes", "ImageCache::clear",
    "ImageCache::decode", "ImageCache::with_effects"] : List String).Nodup := by
  decide

/-- `drawing/mod.rs`: its 11 items have different names. -/
theorem drawing_mod_public_items : ([
    "effects", "images", "paint", "print", "scene", "shape", "stroke", "svg", "tests", "tiff", "tones"] : List String).Nodup := by
  decide

/-- `drawing/paint.rs`: its 4 public items have different names. -/
theorem drawing_paint_public_items : ([
    "PaintArea", "PaintArea::new", "solid_brush", "fill_brush"] : List String).Nodup := by
  decide

/-- `drawing/print.rs`: its 4 public items have different names. -/
theorem drawing_print_public_items : ([
    "SceneRecorder", "SceneRecorder::new", "SceneRecorder::finish", "Scene::for_print"] : List String).Nodup := by
  decide

/-- `drawing/scene.rs`: its 25 public items have different names. -/
theorem drawing_scene_public_items : ([
    "DrawCommand", "Layer", "Group", "Scene", "Scene::new", "Scene::is_empty", "Scene::commands",
    "Scene::bounds", "Scene::count", "Scene::push", "Scene::geometry", "Scene::image", "Scene::glyphs",
    "Scene::glyph_run", "Scene::group", "Scene::transformed", "Scene::append", "Scene::silhouette",
    "Scene::draw", "Scene::draw_to", "Group::bounds", "DrawTarget", "with_smooth_pictures",
    "ImmediateTarget", "ImmediateTarget::new"] : List String).Nodup := by
  decide

/-- `drawing/shape.rs`: its 5 public items have different names. -/
theorem drawing_shape_public_items : ([
    "Painter", "ShapeInput", "Painter::picture", "Painter::picture_in", "Painter::shape"] : List String).Nodup := by
  decide

/-- `drawing/stroke.rs`: its 2 public items have different names. -/
theorem drawing_stroke_public_items : ([
    "line_pen", "stroke_path"] : List String).Nodup := by
  decide

/-- `drawing/svg.rs`: it has one public item. -/
theorem drawing_svg_public_items : ([
    "Scene::to_svg"] : List String).Nodup := by
  decide

/-- `drawing/tiff.rs`: its 2 items for its own crate have different names. -/
theorem drawing_tiff_public_items : ([
    "Picture", "read"] : List String).Nodup := by
  decide

/-- `drawing/tones.rs`: its 4 public items have different names. -/
theorem drawing_tones_public_items : ([
    "Tone", "Tones", "Tones::all", "Scene::toned"] : List String).Nodup := by
  decide

/-- `geometry/combine.rs`: its 2 public items have different names. -/
theorem geometry_combine_public_items : ([
    "Merge", "merge"] : List String).Nodup := by
  decide

/-- `geometry/definition.rs`: its 17 public items have different names. -/
theorem geometry_definition_public_items : ([
    "FormulaOp", "FormulaOp::name", "FormulaOp::argument_count", "Operand", "Guide", "HandleRange",
    "HandleDefinition", "PointDefinition", "CommandDefinition", "PathDefinition", "GeometryDefinition",
    "GeometryError", "GeometryDefinition::adjusts", "GeometryDefinition::add_guide",
    "GeometryDefinition::operand", "GeometryDefinition::adjust_index", "GeometryDefinition::evaluate"] : List String).Nodup := by
  decide

/-- `geometry/gallery.rs`: its 5 public items have different names. -/
theorem geometry_gallery_public_items : ([
    "ShapeCategory", "ShapeCategory::all", "ShapeCategory::label", "ShapeCategory::shapes",
    "PresetShape::label"] : List String).Nodup := by
  decide

/-- `geometry/mod.rs`: its 4 public items have different names. -/
theorem geometry_mod_public_items : ([
    "ShapeGeometry", "ConnectionSite", "AdjustHandle", "HandleAxis"] : List String).Nodup := by
  decide

/-- `geometry/nodes.rs`: its 25 public items have different names. -/
theorem geometry_nodes_public_items : ([
    "PathNode", "NodeKind", "Figure", "Outline", "OutlinePath", "NodeIndex", "PathNode::kind",
    "Figure::segments", "Outline::new", "Outline::to_paths", "Outline::nodes", "Outline::figure",
    "Outline::node", "Outline::next", "Outline::is_curve", "Outline::move_node", "Outline::move_handle",
    "Outline::set_kind", "Outline::insert", "Outline::remove", "Outline::remove_segment",
    "Outline::set_curved", "Outline::open", "Outline::close", "Outline::nearest"] : List String).Nodup := by
  decide

/-- `geometry/path.rs`: its 10 public items have different names. -/
theorem geometry_path_public_items : ([
    "PathFill", "PathCommand", "ShapePath", "PathCommand::map", "ShapePath::map", "ShapePath::transformed",
    "ShapePath::bounds", "ShapePath::is_closed", "ShapePath::to_geometry", "build_geometry"] : List String).Nodup := by
  decide

/-- `geometry/preset.rs`: it has one public item. -/
theorem geometry_preset_public_items : ([
    "PresetShape::is_connector"] : List String).Nodup := by
  decide

/-- `geometry/preset_names.rs`: its 2 items have different names. -/
theorem geometry_preset_names_public_items : ([
    "PRESET_SHAPES", "TEXT_WARPS"] : List String).Nodup := by
  decide

/-- `geometry/xml.rs`: its 4 public items have different names. -/
theorem geometry_xml_public_items : ([
    "GeometryDefinition::read", "GeometryDefinition::of_paths", "GeometryDefinition::write",
    "custom_geometry"] : List String).Nodup := by
  decide

/-- `table/edit.rs`: its 27 public items have different names. -/
theorem table_edit_public_items : ([
    "CellRange", "CellRange::cell", "CellRange::between", "CellRange::row_range", "CellRange::column_range",
    "CellRange::contains", "CellRange::is_single", "BorderSides", "Table::region", "Table::anchor",
    "Table::expand", "Table::cell_mut", "Table::change_cells", "Table::insert_rows",
    "Table::insert_columns", "Table::delete_rows", "Table::delete_columns", "Table::merge", "Table::split",
    "Table::set_borders", "Table::set_column_width", "Table::set_row_height", "Table::distribute_columns",
    "Table::distribute_rows", "Table::resize", "Table::slice", "Table::paste"] : List String).Nodup := by
  decide

/-- `table/layout.rs`: its 15 public items have different names. -/
theorem table_layout_public_items : ([
    "TableInput", "CellText", "LaidCell", "LaidBorder", "TableLayout", "TableLayout::new",
    "TableLayout::size", "TableLayout::row_count", "TableLayout::range_bounds", "TableLayout::cell",
    "TableLayout::cell_at", "TableLayout::nearest", "TableLayout::column_line_at",
    "TableLayout::row_line_at", "Painter::table"] : List String).Nodup := by
  decide

/-- `table/mod.rs`: its 25 public items have different names. -/
theorem table_mod_public_items : ([
    "TableProperties", "TableProperties::read", "TableProperties::write", "TableColumn", "CellBorders",
    "CellProperties", "CellProperties::read", "CellProperties::write", "CellProperties::body", "TableCell",
    "TableCell::new", "TableCell::read", "TableCell::write", "TableCell::is_merged",
    "TableCell::properties_mut", "TableCell::text_mut", "TableRow", "Table", "Table::new", "Table::read",
    "Table::write", "Table::cell", "Table::width", "Table::height", "Table::text"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIDrawingML.PublicItemsPart01
