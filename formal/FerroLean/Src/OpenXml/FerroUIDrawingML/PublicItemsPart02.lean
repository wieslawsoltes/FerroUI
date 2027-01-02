/-!
  # FerroUI.DrawingML: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIDrawingML.PublicItemsPart02

/-- `table/style.rs`: its 19 public items have different names. -/
theorem table_style_public_items : ([
    "Themed", "Themed::resolve", "TableFont", "PartText", "PartText::characters", "PartBorders",
    "TablePart::region", "PartStyle", "TableStyle", "TableStyle::read", "TableStyle::write",
    "TableStyle::part", "TableStyle::part_mut", "TableStyleList", "TableStyleList::read",
    "TableStyleList::write", "TableStyleList::find", "TableStyleList::ensure", "TableStyleList::of"] : List String).Nodup := by
  decide

/-- `table/styles.rs`: its 6 public items have different names. -/
theorem table_styles_public_items : ([
    "StyleFamily", "BuiltInStyle", "BuiltInStyle::all", "BuiltInStyle::find", "BuiltInStyle::name",
    "BuiltInStyle::build"] : List String).Nodup := by
  decide

/-- `text/body.rs`: its 18 public items have different names. -/
theorem text_body_public_items : ([
    "Autofit", "WarpReference", "WarpReference::new", "BodyProperties", "BodyProperties::read",
    "BodyProperties::write", "BodyProperties::inherit", "BodyProperties::bent", "BodyProperties::vertical",
    "BodyProperties::anchor", "BodyProperties::wraps", "TextBody", "TextBody::of_field", "TextBody::new",
    "TextBody::read", "TextBody::write", "TextBody::text", "TextBody::is_empty"] : List String).Nodup := by
  decide

/-- `text/bullet.rs`: its 5 public items have different names. -/
theorem text_bullet_public_items : ([
    "AutoNumber::format", "BulletColor", "BulletSize", "BulletFont", "Bullet"] : List String).Nodup := by
  decide

/-- `text/character.rs`: its 24 public items have different names. -/
theorem text_character_public_items : ([
    "TextFont", "TextFont::new", "TextFont::read", "TextFont::write", "UnderlineLine", "UnderlineFill",
    "Hyperlink", "Hyperlink::new", "Hyperlink::read", "Hyperlink::relationship",
    "Hyperlink::set_relationship", "Hyperlink::action", "Hyperlink::tooltip", "Hyperlink::sound",
    "Hyperlink::write", "CharacterProperties", "CharacterProperties::read", "CharacterProperties::write",
    "CharacterProperties::inherit", "CharacterProperties::completed", "CharacterProperties::keep_common",
    "CharacterProperties::apply", "CharacterProperties::points", "CharacterProperties::set_fill_in"] : List String).Nodup := by
  decide

/-- `text/draw.rs`: its 2 public items have different names. -/
theorem text_draw_public_items : ([
    "Painter::text", "Painter::text_part"] : List String).Nodup := by
  decide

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

/-- `text/layout.rs`: its 29 public items have different names. -/
theorem text_layout_public_items : ([
    "FitStep", "FitStep::steps", "FitStep::autofit", "TextInput", "LaidParagraph", "LaidBullet",
    "LaidObject", "LaidLine", "TextLayout", "TextLayout::new", "TextLayout::with_objects",
    "TextLayout::fit", "TextLayout::fit_with_objects", "TextLayout::at", "TextLayout::needed",
    "TextLayout::is_turned", "TextLayout::needed_size", "TextLayout::line_of", "TextLayout::caret",
    "TextLayout::objects", "TextLayout::object_at", "TextLayout::hit_object", "TextLayout::hit",
    "TextLayout::column", "TextLayout::line_down", "TextLayout::line_edge", "TextLayout::selection",
    "TextLayout::bounds", "TextLayout::characters_at"] : List String).Nodup := by
  decide

/-- `text/mod.rs`: its 12 items have different names. -/
theorem text_mod_public_items : ([
    "body", "bullet", "character", "draw", "edit", "layout", "object", "paragraph", "tests", "warp",
    "inherit_fields", "common_fields"] : List String).Nodup := by
  decide

/-- `text/object.rs`: its 3 public items have different names. -/
theorem text_object_public_items : ([
    "TextObject", "ObjectInput", "TextObjects"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `text/paragraph.rs`: its 33 public items have different names. -/
theorem text_paragraph_public_items : ([
    "TabStop", "TextSpacing", "ParagraphProperties", "ParagraphProperties::read",
    "ParagraphProperties::write", "ParagraphProperties::inherit", "ParagraphProperties::keep_common",
    "ParagraphProperties::apply", "ParagraphProperties::level", "Level", "ListStyle", "ListStyle::read",
    "ListStyle::write", "ListStyle::uniform", "ListStyle::is_empty", "ListStyle::inherit",
    "ListStyle::level", "ListStyle::level_mut", "Field", "RunContent", "Run", "Run::text",
    "Run::line_break", "Run::len", "Run::is_empty", "Run::object", "Paragraph", "Paragraph::new",
    "Paragraph::read", "Paragraph::write", "Paragraph::len", "Paragraph::is_empty", "Paragraph::text"] : List String).Nodup := by
  decide

/-- `text/warp.rs`: its 5 items for its own crate have different names. -/
theorem text_warp_public_items : ([
    "Bender", "Bender::new", "Bender::stretches", "Bender::follow", "Bender::geometry"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIDrawingML.PublicItemsPart02
