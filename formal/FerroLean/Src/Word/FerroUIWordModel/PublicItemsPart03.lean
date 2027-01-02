/-!
  # FerroUI.Word.Model: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.Word.FerroUIWordModel.PublicItemsPart03

set_option maxRecDepth 20000 in
/-- `edit/refs.rs`: its 31 public items have different names. -/
theorem edit_refs_public_items : ([
    "Bookmark", "Bookmark::is_hidden", "TargetKind", "Target", "Shown", "Document::bookmarks_in",
    "Document::bookmarks", "Document::bookmark", "Document::link_at", "Hyperlink::of_code", "Hyperlink::to",
    "is_bookmark_name", "Caption", "Editor::add_bookmark", "Editor::delete_bookmark",
    "Editor::go_to_bookmark", "Editor::set_link", "Editor::link_to", "Editor::link_here",
    "Editor::remove_link", "Editor::insert_note", "Editor::note_references", "Editor::go_to_note",
    "Editor::follow_note", "Editor::convert_notes", "Editor::insert_field", "Editor::insert_symbol",
    "Editor::insert_object", "Editor::insert_caption", "Editor::targets", "Editor::insert_reference"] : List String).Nodup := by
  decide

/-- `edit/review.rs`: its 11 public items have different names. -/
theorem edit_review_public_items : ([
    "ChangeKind", "Change", "ChangeFilter", "Document::changes", "Document::reviewers",
    "Editor::set_tracking", "Editor::has_change_here", "Editor::settle_selected", "Editor::settle_all",
    "Editor::settle", "Editor::go_to_change"] : List String).Nodup := by
  decide

/-- `edit/section.rs`: its 27 public items have different names. -/
theorem edit_section_public_items : ([
    "SectionScope", "PageNumberPlace", "Document::section_index", "Document::header_of",
    "Document::header_place", "SectionProps::turned", "Editor::selected_sections", "Editor::section_format",
    "Editor::format_sections", "Editor::change_page", "Editor::insert_section_break", "Editor::open_header",
    "Editor::header_style", "Editor::link_header", "Editor::remove_header", "Editor::set_title_page",
    "Editor::set_even_headers", "Editor::change_settings", "Editor::change_document",
    "Editor::insert_page_number", "Editor::remove_page_numbers", "Editor::set_watermark",
    "Editor::set_picture_watermark", "Editor::watermark", "Editor::picture_watermark", "PictureWatermark",
    "Watermark"] : List String).Nodup := by
  decide

/-- `edit/selection.rs`: its 15 public items have different names. -/
theorem edit_selection_public_items : ([
    "Selection", "CellRange", "CellRange::cells", "CellRange::is_whole_rows", "CellRange::is_whole_table",
    "Selection::new", "Selection::at", "Selection::of_cells", "Selection::of_table", "Selection::is_caret",
    "Selection::range", "Selection::valid", "Selection::cell_range", "Selection::ranges",
    "CellRange::ranges"] : List String).Nodup := by
  decide

/-- `edit/shape_text.rs`: its 4 items for its own crate have different names. -/
theorem edit_shape_text_public_items : ([
    "Looks", "Editor::shape_stories", "Editor::selected_shape", "Editor::in_shapes"] : List String).Nodup := by
  decide

/-- `edit/sources.rs`: its 6 public items have different names. -/
theorem edit_sources_public_items : ([
    "Document::cited_tags", "Document::citation_at", "Editor::set_sources", "Editor::insert_citation",
    "Editor::set_citation", "Editor::insert_bibliography"] : List String).Nodup := by
  decide

/-- `edit/stats.rs`: its 5 public items have different names. -/
theorem edit_stats_public_items : ([
    "Statistics", "Counter", "Counter::count", "Document::statistics", "Document::statistics_of"] : List String).Nodup := by
  decide

/-- `edit/styles.rs`: its 6 public items have different names. -/
theorem edit_styles_public_items : ([
    "Editor::set_style_by_name", "Editor::put_style", "Editor::link_style", "Editor::new_style",
    "Editor::update_style", "Editor::delete_style"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `edit/table.rs`: its 35 public items have different names. -/
theorem edit_table_public_items : ([
    "Side", "Shift", "RowShape::left", "RowShape::cell_over", "Table::grid_edges", "Cell::is_empty",
    "Editor::selected_cells", "Editor::text_width", "Editor::insert_table", "Editor::insert_rows",
    "Editor::delete_rows", "Editor::delete_table", "Editor::insert_columns", "Editor::delete_columns",
    "Editor::delete_cells", "Editor::insert_cells", "Editor::merge_cells", "Editor::split_cells",
    "Editor::split_table", "Editor::set_grid", "Editor::move_edge", "Editor::set_column_width",
    "Editor::distribute_columns", "Editor::change_table", "Editor::change_rows", "Editor::change_cells",
    "Editor::set_table_style_by_name", "Editor::set_table_style", "Editor::clear_table_style",
    "Editor::table_props", "Editor::select_table", "Editor::set_borders", "Editor::next_cell",
    "CellRange::whole_rows", "CellRange::whole_columns"] : List String).Nodup := by
  decide

/-- `edit/table_place.rs`: its 3 public items have different names. -/
theorem edit_table_place_public_items : ([
    "Editor::place_table", "Editor::scale_table", "Editor::duplicate_object"] : List String).Nodup := by
  decide

/-- `edit/text.rs`: its 7 public items have different names. -/
theorem edit_text_public_items : ([
    "Editor::typing_props", "Editor::insert_text", "Editor::new_paragraph", "Editor::insert_break",
    "Editor::delete_backward", "Editor::delete_forward", "Editor::delete_to"] : List String).Nodup := by
  decide

/-- `edit/toc.rs`: its 7 public items have different names. -/
theorem edit_toc_public_items : ([
    "ContentsOptions", "IndexOptions", "Editor::remove_contents", "Editor::insert_contents",
    "Editor::mark_index_entry", "Editor::mark_index_entry_as", "Editor::insert_index"] : List String).Nodup := by
  decide

/-- `edit/update.rs`: its 4 public items have different names. -/
theorem edit_update_public_items : ([
    "FieldSource", "NoSource", "FieldUpdate", "Editor::update_fields"] : List String).Nodup := by
  decide

/-- `html/charset.rs`: it has one item for its own crate. -/
theorem html_charset_public_items : ([
    "text"] : List String).Nodup := by
  decide

/-- `html/clipboard.rs`: its 2 public items have different names. -/
theorem html_clipboard_public_items : ([
    "to_clipboard", "from_clipboard"] : List String).Nodup := by
  decide

/-- `html/css/color.rs`: its 4 items for its own crate have different names. -/
theorem html_css_color_public_items : ([
    "Rgba", "parse", "parse_old", "named"] : List String).Nodup := by
  decide

/-- `html/css/mod.rs`: it has one item for its own crate. -/
theorem html_css_mod_public_items : ([
    "named_color"] : List String).Nodup := by
  decide

/-- `html/css/select.rs`: its 9 items for its own crate have different names. -/
theorem html_css_select_public_items : ([
    "Selector", "Selector::parse", "Selector::specificity", "Selector::is_page", "Selector::tag_and_class",
    "Places", "Index", "Index::new", "Index::rules_for"] : List String).Nodup := by
  decide

/-- `html/css/sheet.rs`: its 11 items for its own crate have different names. -/
theorem html_css_sheet_public_items : ([
    "Declaration", "Rule", "ListRule", "Sheet", "StyleClass", "clean", "Sheet::new", "Sheet::list",
    "Sheet::resolved", "end_of", "declarations"] : List String).Nodup := by
  decide

/-- `html/css/value.rs`: its 9 items for its own crate have different names. -/
theorem html_css_value_public_items : ([
    "Units", "length", "number", "plain_number", "words", "items", "split", "unquoted", "unescaped"] : List String).Nodup := by
  decide

/-- `html/data.rs`: its 5 items for its own crate have different names. -/
theorem html_data_public_items : ([
    "to_base64", "from_base64", "join", "from_address", "decoded"] : List String).Nodup := by
  decide

/-- `html/math.rs`: its 4 items for its own crate have different names. -/
theorem html_math_public_items : ([
    "from_office", "from_mathml", "to_office", "to_mathml"] : List String).Nodup := by
  decide

/-- `html/mod.rs`: its 3 public items have different names. -/
theorem html_mod_public_items : ([
    "read", "write", "text_of_file"] : List String).Nodup := by
  decide

/-- `html/read/list.rs`: its 7 items for its own crate have different names. -/
theorem html_read_list_public_items : ([
    "Item", "OpenList", "OpenList::new", "Lists", "Lists::item", "Lists::finish", "Reader::word_list"] : List String).Nodup := by
  decide

/-- `html/read/look.rs`: its 23 items for its own crate have different names. -/
theorem html_read_look_public_items : ([
    "White", "Case", "Align", "Marker", "Look", "Display", "BreakKind", "Size", "WordList", "Own", "Kind",
    "Styler", "Styler::new", "Styler::tag", "Styler::attributes", "Styler::declarations", "Styler::finish",
    "Own::outer_padding", "Own::border", "over", "camel", "highlight_of", "marker"] : List String).Nodup := by
  decide

/-- `html/read/math.rs`: its 2 items for its own crate have different names. -/
theorem html_read_math_public_items : ([
    "Reader::add_math", "Reader::add_office_math"] : List String).Nodup := by
  decide

/-- `html/read/mod.rs`: it has one public item. -/
theorem html_read_mod_public_items : ([
    "Pictures"] : List String).Nodup := by
  decide

/-- `html/read/picture.rs`: its 4 items for its own crate have different names. -/
theorem html_read_picture_public_items : ([
    "Known", "Reader::add_picture", "Cut", "text_box"] : List String).Nodup := by
  decide

/-- `html/read/side.rs`: its 8 items for its own crate have different names. -/
theorem html_read_side_public_items : ([
    "twips", "half_points", "Side", "Side::parse", "Side::set", "Side::is_none", "Side::border",
    "border_kind"] : List String).Nodup := by
  decide

/-- `html/read/styles.rs`: its 5 items for its own crate have different names. -/
theorem html_read_styles_public_items : ([
    "Example", "add_examples", "Reader::need_style", "Reader::class_style", "Reader::define_styles"] : List String).Nodup := by
  decide

/-- `html/read/table.rs`: its 9 items for its own crate have different names. -/
theorem html_read_table_public_items : ([
    "OpenTable", "Reader::start_table", "Reader::start_rows", "Reader::add_column", "Reader::start_row",
    "Reader::start_cell", "Reader::end_cell", "Reader::end_row", "Reader::end_table"] : List String).Nodup := by
  decide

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

end FerroLean.Src.Word.FerroUIWordModel.PublicItemsPart03
