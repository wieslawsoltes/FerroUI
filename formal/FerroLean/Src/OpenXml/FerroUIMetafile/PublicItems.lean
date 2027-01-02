/-!
  # FerroUI.Metafile: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIMetafile.PublicItems

/-- `codepage.rs`: its 3 public items have different names. -/
theorem codepage_public_items : ([
    "Decoded", "split_family", "decode"] : List String).Nodup := by
  decide

/-- `font.rs`: its 4 public items have different names. -/
theorem font_public_items : ([
    "Font", "FontSize", "FontMetrics", "RoughFonts"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 7 public items have different names. -/
theorem lib_public_items : ([
    "VectorReader", "vector_reader", "read", "is_metafile", "Picture::parse", "Picture::to_scene",
    "Picture::read"] : List String).Nodup := by
  decide

/-- `operation.rs`: its 23 public items have different names. -/
theorem operation_public_items : ([
    "Picture", "Operation", "Drawing", "Mix", "Paint", "Repeat", "Gradient", "Tiles", "Cap", "Join", "Stroke",
    "Advance", "Text", "Output", "Output::new", "Output::inner", "Output::finish", "Output::has_points",
    "Output::limit_dashes", "Output::push", "Output::fill", "Output::stroke", "Output::bounds"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `outline.rs`: its 30 public items have different names. -/
theorem outline_public_items : ([
    "Outline", "end_of", "place", "Ellipse", "Ellipse::within", "Ellipse::of", "Ellipse::angle_to",
    "Ellipse::angle_of", "Outline::new", "Outline::is_empty", "Outline::move_to", "Outline::line_to",
    "Outline::curve_to", "Outline::close", "Outline::last_point", "Outline::polygon", "Outline::add_polygon",
    "Outline::add_beziers", "Outline::rectangle", "Outline::of_rect", "Outline::round_rectangle",
    "Outline::ellipse", "Outline::add_arc", "Outline::spline", "Outline::transformed", "Outline::append",
    "Outline::bounds", "Outline::length", "Outline::flattened", "Outline::as_rect"] : List String).Nodup := by
  decide

/-- `pattern.rs`: its 3 public items have different names. -/
theorem pattern_public_items : ([
    "pattern_kind", "pattern_image", "pattern_paint"] : List String).Nodup := by
  decide

/-- `region.rs`: its 13 public items have different names. -/
theorem region_public_items : ([
    "Combine", "Region", "Effort", "Effort::spend", "Region::empty", "Region::is_all", "Region::is_empty",
    "Region::of_rect", "Region::of_outline", "Region::of_rects", "Region::bounds", "Region::combine",
    "Region::moved"] : List String).Nodup := by
  decide

/-- `scene.rs`: its 1 public item has a name. -/
theorem scene_public_items : ([
    "scene"] : List String).Nodup := by
  decide

/-- `text.rs`: its 4 public items have different names. -/
theorem text_public_items : ([
    "Fonts", "Glyphs", "Fonts::current", "Fonts::glyphs"] : List String).Nodup := by
  decide

/-- `gdi/blit.rs`: its 12 public items have different names. -/
theorem gdi_blit_public_items : ([
    "Part", "LastBlit", "Device::color", "Device::brush", "Device::pattern_brush", "Device::color_mono",
    "Device::stretch_bits", "Device::bits_to_device", "Device::target", "Device::pattern_blit",
    "Device::draw_image", "Device::blit"] : List String).Nodup := by
  decide

/-- `gdi/emf.rs`: its 4 public items have different names. -/
theorem gdi_emf_public_items : ([
    "is_emf", "read", "region_data", "palette"] : List String).Nodup := by
  decide

/-- `gdi/mod.rs`: its 3 public items have different names. -/
theorem gdi_mod_public_items : ([
    "ArcKind", "Device", "Device::new"] : List String).Nodup := by
  decide

/-- `gdi/objects.rs`: its 14 public items have different names. -/
theorem gdi_objects_public_items : ([
    "Pen", "Pen::simple", "Pen::kind", "Brush", "LogFont", "FontRecord", "LogFont::new", "Object", "Objects",
    "Objects::add", "Objects::set", "Objects::get", "Objects::remove", "stock"] : List String).Nodup := by
  decide

/-- `gdi/paint.rs`: its 9 public items have different names. -/
theorem gdi_paint_public_items : ([
    "inverse", "Device::mix", "Device::fill_paint", "Device::brush_paint", "Device::fill_with",
    "Device::fill_outline", "Device::stroke_outline", "Device::stroke_with_pen", "Device::stroke"] : List String).Nodup := by
  decide

/-- `gdi/state.rs`: its 9 public items have different names. -/
theorem gdi_state_public_items : ([
    "DeviceSize", "units_per_millimeter", "State", "State::page", "State::matrix", "State::set_map_mode",
    "State::set_window_size", "State::set_view_size", "State::scaled"] : List String).Nodup := by
  decide

/-- `gdi/text.rs`: its 4 public items have different names. -/
theorem gdi_text_public_items : ([
    "TextRecord", "for_units", "Device::text", "Device::draw_text"] : List String).Nodup := by
  decide

/-- `gdi/wmf.rs`: its 2 public items have different names. -/
theorem gdi_wmf_public_items : ([
    "is_wmf", "read"] : List String).Nodup := by
  decide

/-- `plus/brush.rs`: its 3 public items have different names. -/
theorem plus_brush_public_items : ([
    "paint", "stroke", "line_ends"] : List String).Nodup := by
  decide

/-- `plus/mod.rs`: its 3 public items have different names. -/
theorem plus_mod_public_items : ([
    "Player", "Player::new", "Player::play"] : List String).Nodup := by
  decide

/-- `plus/objects.rs`: its 17 public items have different names. -/
theorem plus_objects_public_items : ([
    "Object", "Brush", "Linear", "PathGradient", "Pen", "LineCap", "Node", "PlusFont", "Format", "argb",
    "point", "rect", "rect_of", "matrix", "points", "Object::read", "between"] : List String).Nodup := by
  decide

/-- `plus/text.rs`: its 2 public items have different names. -/
theorem plus_text_public_items : ([
    "Player::draw_string", "Player::draw_driver_string"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIMetafile.PublicItems
