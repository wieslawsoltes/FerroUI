/-!
  # FerroUI.Word.Model: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.Word.FerroUIWordModel.PublicItemsPart03

/-- `edit/member.rs`: its 13 public items have different names. -/
theorem edit_member_public_items : ([
    "MemberPath", "Member", "Drawing::members", "Drawing::member", "Drawing::change_member",
    "Drawing::place_members", "Editor::selected_members", "Editor::select_members", "Editor::toggle_member",
    "Editor::selected_drawing", "Editor::change_chosen", "Editor::change_selected", "Editor::order_members"] : List String).Nodup := by
  decide

/-- `edit/merge.rs`: its 11 public items have different names. -/
theorem edit_merge_public_items : ([
    "merge_field_code", "Document::merge_columns", "Document::merge_ranges", "Document::has_merge_fields",
    "Document::merge_questions", "Document::merged", "Editor::show_letter", "Editor::insert_merge_field",
    "Editor::insert_named_field", "Editor::insert_merge_rule", "Editor::spread_labels"] : List String).Nodup := by
  decide

/-- `edit/mod.rs`: its 25 public items have different names. -/
theorem edit_mod_public_items : ([
    "Clock", "Editor", "Editor::new", "Editor::document", "Editor::into_document", "Editor::version",
    "Editor::resolver", "Editor::selection", "Editor::select", "Editor::select_range", "Editor::set_caret",
    "Editor::story", "Editor::tracks_changes", "Editor::now", "Editor::change", "Editor::end_typing",
    "Editor::undo", "Editor::redo", "Editor::undo_actions", "Editor::redo_actions", "Editor::clear_history",
    "Editor::mark_saved", "Editor::mark_changed", "Editor::set_strict", "Editor::is_changed"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `edit/object.rs`: its 54 public items have different names. -/
theorem edit_object_public_items : ([
    "Picture", "ObjectOrder", "Corner", "Corner::alignment", "Drawing::graphic", "Drawing::picture",
    "Drawing::shape", "Drawing::place", "Drawing::can_have_text", "Drawing::graphic_content",
    "Drawing::part", "Drawing::edit_part", "Drawing::set_look", "Drawing::set_style",
    "Drawing::keeps_ratio", "Drawing::set_keeps_ratio", "Drawing::is_line", "Drawing::brightness",
    "Drawing::set_brightness", "Drawing::set_hidden", "Drawing::rename", "Drawing::is_decorative",
    "Drawing::set_decorative", "Drawing::picture_resource", "Drawing::rotation", "Drawing::edit",
    "Drawing::set_size", "Drawing::set_rotation", "Drawing::flip", "Drawing::set_anchor",
    "Drawing::set_crop", "Drawing::crop", "ShapeLook", "ShapeLook::accent", "ShapeLook::line",
    "ShapeLook::text_box", "ShapeLook::plain_text", "lies_across", "Document::drawing_at",
    "Document::drawing_of", "Document::drawings", "Editor::selected_object", "Editor::insert_drawing",
    "Editor::insert_picture", "Editor::add_picture", "Editor::add_part", "Editor::insert_shape",
    "Editor::open_shape_text", "Editor::change_drawing", "Editor::set_object_wrap", "Editor::move_object",
    "Editor::order_object", "Editor::replace_picture", "Editor::describe_object"] : List String).Nodup := by
  decide

/-- `edit/outline.rs`: its 15 public items have different names. -/
theorem edit_outline_public_items : ([
    "Heading", "Heading::block", "Editor::headings", "Editor::select_heading", "Editor::move_heading",
    "Editor::change_heading", "Editor::section_at", "Editor::select_blocks", "Editor::move_section",
    "Editor::fold", "Editor::forget_folds", "Editor::fold_all", "Editor::heading_above",
    "Editor::is_folded_away", "Editor::unfold_around"] : List String).Nodup := by
  decide

/-- `edit/paragraph.rs`: its 12 public items have different names. -/
theorem edit_paragraph_public_items : ([
    "Paragraph::is_folded", "Paragraph::divide_run", "Paragraph::split_off", "Paragraph::append",
    "Paragraph::slice", "Paragraph::remove", "Paragraph::insert", "Paragraph::add_point",
    "Paragraph::change_runs", "Paragraph::run_of", "Paragraph::after", "Paragraph::before"] : List String).Nodup := by
  decide

/-- `edit/places.rs`: its 4 public items have different names. -/
theorem edit_places_public_items : ([
    "PlaceKind", "Editor::places", "Editor::go_to_place", "Editor::go_to_numbered"] : List String).Nodup := by
  decide

/-- `edit/proof.rs`: its 4 public items have different names. -/
theorem edit_proof_public_items : ([
    "ProofText", "ProofText::place", "ProofText::repeated_words", "Paragraph::proof_texts"] : List String).Nodup := by
  decide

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

/-- `html/archive.rs`: its 2 public items have different names. -/
theorem html_archive_public_items : ([
    "read_archive", "write_archive"] : List String).Nodup := by
  decide

/-- `html/charset.rs`: its 2 items for its own crate have different names. -/
theorem html_charset_public_items : ([
    "text", "text_in"] : List String).Nodup := by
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

end FerroLean.Src.Word.FerroUIWordModel.PublicItemsPart03
