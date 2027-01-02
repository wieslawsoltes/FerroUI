/-!
  # FerroUI.DrawingML: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIDrawingML.PublicItemsPart02

/-- `geometry/xml.rs`: its 4 public items have different names. -/
theorem geometry_xml_public_items : ([
    "GeometryDefinition::read", "GeometryDefinition::of_paths", "GeometryDefinition::write", "custom_geometry"] : List String).Nodup := by
  decide

/-- `table/layout.rs`: its 15 public items have different names. -/
theorem table_layout_public_items : ([
    "TableInput", "CellText", "LaidCell", "LaidBorder", "TableLayout", "TableLayout::new", "TableLayout::size",
    "TableLayout::row_count", "TableLayout::range_bounds", "TableLayout::cell", "TableLayout::cell_at",
    "TableLayout::nearest", "TableLayout::column_line_at", "TableLayout::row_line_at", "Painter::table"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `table/mod.rs`: its 25 public items have different names. -/
theorem table_mod_public_items : ([
    "TableProperties", "TableProperties::read", "TableProperties::write", "TableColumn", "CellBorders",
    "CellProperties", "CellProperties::read", "CellProperties::write", "CellProperties::body", "TableCell",
    "TableCell::new", "TableCell::read", "TableCell::write", "TableCell::is_merged",
    "TableCell::properties_mut", "TableCell::text_mut", "TableRow", "Table", "Table::new", "Table::read",
    "Table::write", "Table::cell", "Table::width", "Table::height", "Table::text"] : List String).Nodup := by
  decide

/-- `table/style.rs`: its 20 public items have different names. -/
theorem table_style_public_items : ([
    "Themed", "Themed::resolve", "TableFont", "PartText", "PartText::characters", "PartBorders", "TablePart",
    "TablePart::region", "PartStyle", "TableStyle", "TableStyle::read", "TableStyle::write", "TableStyle::part",
    "TableStyle::part_mut", "TableStyleList", "TableStyleList::read", "TableStyleList::write",
    "TableStyleList::find", "TableStyleList::ensure", "TableStyleList::of"] : List String).Nodup := by
  decide

/-- `table/styles.rs`: its 6 public items have different names. -/
theorem table_styles_public_items : ([
    "StyleFamily", "BuiltInStyle", "BuiltInStyle::all", "BuiltInStyle::find", "BuiltInStyle::name",
    "BuiltInStyle::build"] : List String).Nodup := by
  decide

/-- `text/body.rs`: its 22 public items have different names. -/
theorem text_body_public_items : ([
    "TextAnchor", "TextOverflow", "TextWrap", "VerticalText", "Autofit", "WarpReference", "WarpReference::new",
    "BodyProperties", "BodyProperties::read", "BodyProperties::write", "BodyProperties::inherit",
    "BodyProperties::bent", "BodyProperties::vertical", "BodyProperties::anchor", "BodyProperties::wraps",
    "TextBody", "TextBody::of_field", "TextBody::new", "TextBody::read", "TextBody::write", "TextBody::text",
    "TextBody::is_empty"] : List String).Nodup := by
  decide

/-- `text/bullet.rs`: its 14 public items have different names. -/
theorem text_bullet_public_items : ([
    "AutoNumber", "AutoNumber::format", "BulletColor", "BulletSize", "BulletFont", "Bullet",
    "BulletColor::read", "BulletColor::write", "BulletSize::read", "BulletSize::write", "BulletFont::read",
    "BulletFont::write", "Bullet::read", "Bullet::write"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `text/character.rs`: its 28 public items have different names. -/
theorem text_character_public_items : ([
    "UnderlineKind", "StrikeKind", "TextCaps", "TextFont", "TextFont::new", "TextFont::read", "TextFont::write",
    "UnderlineLine", "UnderlineFill", "Hyperlink", "Hyperlink::new", "Hyperlink::read",
    "Hyperlink::relationship", "Hyperlink::set_relationship", "Hyperlink::action", "Hyperlink::tooltip",
    "Hyperlink::keeps_color", "Hyperlink::sound", "Hyperlink::write", "CharacterProperties",
    "CharacterProperties::read", "CharacterProperties::write", "CharacterProperties::inherit",
    "CharacterProperties::completed", "CharacterProperties::keep_common", "CharacterProperties::apply",
    "CharacterProperties::points", "CharacterProperties::set_fill_in"] : List String).Nodup := by
  decide

/-- `text/draw.rs`: its 3 public items have different names. -/
theorem text_draw_public_items : ([
    "place_image", "Painter::text", "Painter::text_part"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `text/edit.rs`: its 28 public items have different names. -/
theorem text_edit_public_items : ([
    "TextPosition", "TextPosition::new", "TextRange", "TextRange::new", "TextRange::is_empty",
    "Paragraph::properties_at", "Paragraph::slice", "TextBody::start", "TextBody::end", "TextBody::all",
    "TextBody::clamp", "TextBody::paragraphs_in", "TextBody::next_caret", "TextBody::next_word",
    "TextBody::word_at", "TextBody::delete", "TextBody::insert", "TextBody::split", "TextBody::slice",
    "TextBody::text_in", "TextBody::set_text", "TextBody::insert_paragraphs", "TextBody::change_characters",
    "TextBody::format_characters", "TextBody::map_characters", "TextBody::change_paragraphs",
    "TextBody::characters_in", "TextBody::find"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `text/layout.rs`: its 30 public items have different names. -/
theorem text_layout_public_items : ([
    "FitStep", "FitStep::steps", "FitStep::autofit", "TextInput", "LaidParagraph", "LaidBullet", "LaidObject",
    "LaidLine", "TextLayout", "LaidParagraph::object", "TextLayout::new", "TextLayout::with_objects",
    "TextLayout::fit", "TextLayout::fit_with_objects", "TextLayout::at", "TextLayout::needed",
    "TextLayout::is_turned", "TextLayout::needed_size", "TextLayout::line_of", "TextLayout::caret",
    "TextLayout::objects", "TextLayout::object_at", "TextLayout::hit_object", "TextLayout::hit",
    "TextLayout::column", "TextLayout::line_down", "TextLayout::line_edge", "TextLayout::selection",
    "TextLayout::bounds", "TextLayout::characters_at"] : List String).Nodup := by
  decide

/-- `text/mod.rs`: its 10 items have different names. -/
theorem text_mod_items : ([
    "body", "bullet", "character", "draw", "edit", "layout", "object", "paragraph", "tests", "warp"] : List String).Nodup := by
  decide

/-- `text/object.rs`: its 5 public items have different names. -/
theorem text_object_public_items : ([
    "TextObject", "ObjectInput", "TextObjects", "properties_of", "change_properties"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `text/paragraph.rs`: its 37 public items have different names. -/
theorem text_paragraph_public_items : ([
    "TextAlignment", "FontAlignment", "TabAlignment", "TabStop", "TextSpacing", "ParagraphProperties",
    "ParagraphProperties::read", "ParagraphProperties::write", "ParagraphProperties::inherit",
    "ParagraphProperties::keep_common", "ParagraphProperties::apply", "ParagraphProperties::level", "Level",
    "ListStyle", "ListStyle::read", "ListStyle::write", "ListStyle::uniform", "ListStyle::is_empty",
    "ListStyle::inherit", "ListStyle::level", "ListStyle::level_mut", "Field", "RunContent", "Run", "Run::text",
    "Run::line_break", "Run::len", "Run::is_empty", "Run::object", "Run::change", "Paragraph", "Paragraph::new",
    "Paragraph::read", "Paragraph::write", "Paragraph::len", "Paragraph::is_empty", "Paragraph::text"] : List String).Nodup := by
  decide

/-- `text/warp.rs`: its 6 public items have different names. -/
theorem text_warp_public_items : ([
    "Bender", "Bender::new", "Bender::stretches", "Bender::follow", "Bender::bounds", "Bender::geometry"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIDrawingML.PublicItemsPart02
