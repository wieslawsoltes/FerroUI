/-!
  # FerroUI.Word.Model: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.Word.FerroUIWordModel.PublicItemsPart04

/-- `html/read/text.rs`: its 12 items for its own crate have different names. -/
theorem html_read_text_public_items : ([
    "Open", "Reader::open_paragraph", "Reader::end_paragraph", "Reader::add_text", "Reader::add_units",
    "Reader::add_object", "Reader::add_break", "Reader::add_mark", "Reader::field_part",
    "Reader::add_control", "Reader::add_ruby", "make_rule"] : List String).Nodup := by
  decide

/-- `html/symbols.rs`: its 2 items for its own crate have different names. -/
theorem html_symbols_public_items : ([
    "is_symbol_font", "to_unicode"] : List String).Nodup := by
  decide

/-- `html/tokens.rs`: its 6 items for its own crate have different names. -/
theorem html_tokens_public_items : ([
    "Token", "Attribute", "Tokens", "Tokens::new", "small", "unescape"] : List String).Nodup := by
  decide

/-- `html/tree.rs`: its 14 items for its own crate have different names. -/
theorem html_tree_public_items : ([
    "NodeId", "Node", "Kind", "Element", "Element::attr", "Tree", "Tree::element", "Tree::children",
    "Tree::ancestors", "Tree::behind", "Tree::all_in", "Tree::text_of", "Tree::add", "parse"] : List String).Nodup := by
  decide

/-- `html/write/css.rs`: its 20 items for its own crate have different names. -/
theorem html_write_css_public_items : ([
    "Css", "Css::add", "Css::name", "Css::points", "Css::color", "Css::direction", "Css::is_empty",
    "Css::extend", "points", "color", "Fonts", "Fonts::of", "paragraph_text", "run", "shade", "dashed",
    "side", "exact_side", "is_common", "borders"] : List String).Nodup := by
  decide

/-- `html/write/list.rs`: its 9 items for its own crate have different names. -/
theorem html_write_list_public_items : ([
    "OpenList", "ListItem", "WordLists", "Writer::list_item", "Writer::close_lists", "Writer::shown_sign",
    "Writer::item", "Writer::word_list", "Writer::list_rules"] : List String).Nodup := by
  decide

/-- `html/write/mod.rs`: its 2 public items have different names. -/
theorem html_write_mod_public_items : ([
    "PictureNames", "Options"] : List String).Nodup := by
  decide

/-- `html/write/paragraph.rs`: its 12 items for its own crate have different names. -/
theorem html_write_paragraph_public_items : ([
    "Indents", "Around", "indents", "Writer::paragraph", "Writer::inline_paragraph", "Writer::write_boxes",
    "Writer::attributes", "Writer::is_heading", "Writer::usual", "Writer::paragraph_css",
    "Writer::frame_css", "space"] : List String).Nodup := by
  decide

/-- `html/write/picture.rs`: it has one item for its own crate. -/
theorem html_write_picture_public_items : ([
    "Writer::drawing"] : List String).Nodup := by
  decide

/-- `html/write/sheet.rs`: its 3 items for its own crate have different names. -/
theorem html_write_sheet_public_items : ([
    "Writer::class_of", "Writer::page_rules", "Writer::sheet"] : List String).Nodup := by
  decide

/-- `html/write/table.rs`: it has one item for its own crate. -/
theorem html_write_table_public_items : ([
    "Writer::table"] : List String).Nodup := by
  decide

/-- `html/write/text.rs`: its 5 items for its own crate have different names. -/
theorem html_write_text_public_items : ([
    "RunLook", "Fields", "link_targets", "Writer::content", "Writer::empty_content"] : List String).Nodup := by
  decide

/-- `props/common.rs`: its 14 public items have different names. -/
theorem props_common_public_items : ([
    "Author", "PropertyChange", "Color", "Border", "Border::single", "Border::is_visible",
    "Border::line_width", "Border::width", "ShadingPattern::density", "Shading", "Shading::fill",
    "TextDirection::turns", "Measure", "Measure::twips"] : List String).Nodup := by
  decide

/-- `props/effect.rs`: its 2 public items have different names. -/
theorem props_effect_public_items : ([
    "RunProps::drawing_effect", "RunProps::set_effects"] : List String).Nodup := by
  decide

/-- `props/mod.rs`: its 6 items have different names. -/
theorem props_mod_public_items : ([
    "common", "effect", "paragraph", "run", "section", "table"] : List String).Nodup := by
  decide

/-- `props/paragraph.rs`: its 5 public items have different names. -/
theorem props_paragraph_public_items : ([
    "Tab", "ListRef", "ParagraphBorders", "Frame", "ParagraphProps::apply_over"] : List String).Nodup := by
  decide

/-- `props/run.rs`: its 6 public items have different names. -/
theorem props_run_public_items : ([
    "FontRef", "Underline", "Highlight::rgb", "FitText", "EastAsianLayout", "RunProps::set_font"] : List String).Nodup := by
  decide

/-- `props/section.rs`: its 13 public items have different names. -/
theorem props_section_public_items : ([
    "PageSize", "PageMargins", "Columns", "PageNumbers", "LineNumbers", "DocGrid", "PageBorders",
    "NoteProps", "HeaderRef", "SectionProps::letter", "SectionProps::size", "SectionProps::page_margins",
    "SectionProps::header"] : List String).Nodup := by
  decide

/-- `props/table.rs`: its 11 public items have different names. -/
theorem props_table_public_items : ([
    "TableBorders", "TableBorders::all", "TableBorders::apply", "CellMargins", "CellMargins::apply",
    "TablePosition", "TableLook", "TableProps::apply_over", "CellProps::apply_over",
    "CellProps::continues_merge", "CellProps::span"] : List String).Nodup := by
  decide

/-- `rtf/codepage.rs`: its 7 items for its own crate have different names. -/
theorem rtf_codepage_public_items : ([
    "CodePage", "CodePage::of_page", "CodePage::of_charset", "CodePage::is_first", "CodePage::decode",
    "western_unit", "western_byte"] : List String).Nodup := by
  decide

/-- `rtf/math.rs`: its 8 items for its own crate have different names. -/
theorem rtf_math_public_items : ([
    "element_of", "MathReader", "MathReader::depth", "MathReader::start", "MathReader::word",
    "MathReader::text", "MathReader::end", "write"] : List String).Nodup := by
  decide

/-- `rtf/mod.rs`: its 2 public items have different names. -/
theorem rtf_mod_public_items : ([
    "read", "write"] : List String).Nodup := by
  decide

/-- `rtf/options.rs`: it has one item for its own crate. -/
theorem rtf_options_public_items : ([
    "DocumentOption"] : List String).Nodup := by
  decide

/-- `rtf/read/build.rs`: its 12 items for its own crate have different names. -/
theorem rtf_read_build_public_items : ([
    "CellDef", "RowDef", "Builder", "Builder::new", "Builder::has_text", "Builder::is_empty",
    "Builder::last_block", "Builder::end_paragraph", "Builder::end_cell", "Builder::end_row",
    "Builder::finish", "Revisions"] : List String).Nodup := by
  decide

/-- `rtf/read/chars.rs`: its 15 items for its own crate have different names. -/
theorem rtf_read_chars_public_items : ([
    "Script", "Chars", "Change", "WrapKey", "Reader::plain", "Reader::chars_word", "Reader::current_font",
    "Reader::is_east_asian", "Reader::run_props", "Reader::set_old_chars", "Reader::run", "Reader::wrap",
    "Reader::revisions_of", "Reader::author", "Chars::shading"] : List String).Nodup := by
  decide

/-- `rtf/read/header.rs`: its 29 items for its own crate have different names. -/
theorem rtf_read_header_public_items : ([
    "Font", "FontEntry", "ColorEntry", "StyleEntry", "ListEntry", "LevelEntry", "OverrideEntry", "OldLists",
    "Reader::font_word", "Reader::end_font", "Reader::color_word", "Reader::end_color", "Reader::color",
    "Reader::start_style", "Reader::style_word", "Reader::end_style", "Reader::style_id",
    "Reader::finish_styles", "Reader::list_word", "Reader::end_list", "Reader::start_override_level",
    "Reader::end_override_level", "Reader::end_override", "Reader::start_level", "Reader::level_word",
    "Reader::end_level", "Reader::old_list", "Reader::old_list_ends", "Reader::old_number_word"] : List String).Nodup := by
  decide

/-- `rtf/read/mod.rs`: its 2 items for its own crate have different names. -/
theorem rtf_read_mod_public_items : ([
    "read", "pack_date"] : List String).Nodup := by
  decide

/-- `rtf/read/paragraph.rs`: its 14 items for its own crate have different names. -/
theorem rtf_read_paragraph_public_items : ([
    "Par", "OldNumber", "BorderPlace", "Side", "Par::depth", "Reader::usual_paragraph",
    "Reader::paragraph_word", "Reader::edit_border", "Reader::set_old_paragraph", "Reader::set_number",
    "Reader::paragraph_props", "Reader::current_paragraph", "table_side", "frame_align"] : List String).Nodup := by
  decide

/-- `rtf/read/picture.rs`: its 12 items for its own crate have different names. -/
theorem rtf_read_picture_public_items : ([
    "PictureEntry", "Loaded", "ShapeEntry", "add_hex", "Reader::picture_word", "Reader::picture_text",
    "Reader::load_picture", "Reader::add_picture", "Reader::shape_word", "Reader::end_shape", "shape_name",
    "shape_number"] : List String).Nodup := by
  decide

/-- `rtf/read/section.rs`: its 12 items for its own crate have different names. -/
theorem rtf_read_section_public_items : ([
    "Sections", "Time", "Sections::page", "Sections::take", "Reader::page_borders", "Reader::section_word",
    "Reader::time_word", "Reader::set_time", "Reader::set_info", "Reader::add_header",
    "Reader::finish_settings", "date_text"] : List String).Nodup := by
  decide

/-- `rtf/read/table.rs`: its 3 items for its own crate have different names. -/
theorem rtf_read_table_public_items : ([
    "Width", "Reader::table_word", "RowDef::table_props"] : List String).Nodup := by
  decide

/-- `rtf/tokens.rs`: its 3 items for its own crate have different names. -/
theorem rtf_tokens_public_items : ([
    "Token", "Tokens", "Tokens::new"] : List String).Nodup := by
  decide

/-- `rtf/words.rs`: its 10 items for its own crate have different names. -/
theorem rtf_words_public_items : ([
    "value_of", "word_of", "pattern_of", "number_format", "number_code", "character", "border_art",
    "border_art_number", "language", "language_number"] : List String).Nodup := by
  decide

/-- `rtf/write/chars.rs`: its 15 items for its own crate have different names. -/
theorem rtf_write_chars_public_items : ([
    "word", "flag", "CharWords", "Writer::char_words", "Writer::all_chars", "Writer::make_chars",
    "Writer::font", "Writer::color", "Writer::shading", "Writer::border", "Writer::revisions",
    "Writer::author", "Shaded", "text", "plain_text"] : List String).Nodup := by
  decide

/-- `rtf/write/header.rs`: its 9 items for its own crate have different names. -/
theorem rtf_write_header_public_items : ([
    "Writer::font_table", "Writer::color_table", "Writer::defaults", "Writer::style_sheet",
    "Writer::list_tables", "Writer::author_table", "Writer::info", "Writer::theme", "is_symbol_font"] : List String).Nodup := by
  decide

/-- `rtf/write/mod.rs`: its 2 items for its own crate have different names. -/
theorem rtf_write_mod_public_items : ([
    "Options", "write"] : List String).Nodup := by
  decide

/-- `rtf/write/paragraph.rs`: its 8 items for its own crate have different names. -/
theorem rtf_write_paragraph_public_items : ([
    "End", "PendingNote", "Writer::paragraph", "Writer::add_paragraph", "Writer::end_note_mark",
    "Writer::close_open", "link_code", "add_place"] : List String).Nodup := by
  decide

/-- `rtf/write/picture.rs`: it has one item for its own crate. -/
theorem rtf_write_picture_public_items : ([
    "Writer::drawing"] : List String).Nodup := by
  decide

/-- `rtf/write/table.rs`: its 2 items for its own crate have different names. -/
theorem rtf_write_table_public_items : ([
    "Writer::table", "Writer::table_look"] : List String).Nodup := by
  decide

end FerroLean.Src.Word.FerroUIWordModel.PublicItemsPart04
