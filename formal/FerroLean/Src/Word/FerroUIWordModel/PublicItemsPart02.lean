/-!
  # FerroUI.Word.Model: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.Word.FerroUIWordModel.PublicItemsPart02

/-- `edit/format.rs`: its 24 public items have different names. -/
theorem edit_format_public_items : ([
    "Toggle", "Format", "RunProps::usual", "RunProps::set_size", "RunProps::change_over",
    "ParagraphProps::usual", "ParagraphProps::change_over", "Editor::format_text", "Editor::toggle",
    "Editor::has", "Editor::grow_text", "Editor::clear_text_format", "Editor::clear_format",
    "Editor::format_range", "Editor::change_text", "Editor::selected_paragraphs", "Editor::format_paragraphs",
    "Editor::change_paragraphs", "Editor::change_paragraphs_at", "Editor::change_indent", "Editor::set_tabs",
    "Editor::set_style", "Editor::format", "Format::of"] : List String).Nodup := by
  decide

/-- `edit/fragment.rs`: its 19 public items have different names. -/
theorem edit_fragment_public_items : ([
    "Fragment", "PasteMode", "Fragment::new", "Fragment::from_text", "Fragment::from_equation",
    "Fragment::equation", "Fragment::document", "Fragment::is_whole", "Fragment::text", "Fragment::to_document",
    "Editor::copy", "Editor::copy_range", "Editor::cut_selection", "Editor::paste", "Editor::put_fragment",
    "Editor::move_text", "Editor::put_blocks", "shifted", "change_paragraphs"] : List String).Nodup := by
  decide

/-- `edit/gesture.rs`: its 6 public items have different names. -/
theorem edit_gesture_public_items : ([
    "Gesture", "Editor::begin_gesture", "Editor::in_gesture", "Editor::update_gesture", "Editor::end_gesture",
    "Editor::cancel_gesture"] : List String).Nodup := by
  decide

/-- `edit/guard.rs`: its 4 public items have different names. -/
theorem edit_guard_public_items : ([
    "Editor::can_edit_selection", "Editor::can_edit", "Editor::can_format", "Editor::protection"] : List String).Nodup := by
  decide

/-- `edit/import.rs`: its 5 public items have different names. -/
theorem edit_import_public_items : ([
    "Importer", "Importer::new", "Importer::blocks", "Importer::run_props", "Importer::style"] : List String).Nodup := by
  decide

/-- `edit/list.rs`: its 20 public items have different names. -/
theorem edit_list_public_items : ([
    "Outline", "AbstractList::bullets", "AbstractList::usual_bullets", "AbstractList::numbers",
    "AbstractList::outline", "AbstractList::looks_like", "Editor::list_of", "Editor::in_list",
    "Editor::toggle_list", "Editor::set_list", "Editor::remove_list", "Editor::change_level",
    "Editor::set_level", "Editor::restart_list", "Editor::continue_list", "Editor::change_list",
    "Editor::link_list_styles", "Editor::number_headings", "Editor::leave_list", "Editor::loosen"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/mod.rs`: its 27 public items have different names. -/
theorem edit_mod_public_items : ([
    "Clock", "Editor", "Editor::new", "Editor::document", "Editor::version", "Editor::resolver",
    "Editor::selection", "Editor::select", "Editor::select_range", "Editor::set_caret", "Editor::story",
    "Editor::tracks_changes", "Editor::now", "Editor::change", "Editor::end_typing", "Editor::undo",
    "Editor::redo", "Editor::undo_actions", "Editor::redo_actions", "Editor::clear_history",
    "Editor::mark_saved", "Editor::is_changed", "Editor::replace_blocks", "Editor::update_block",
    "Editor::update_paragraph", "Editor::update_table", "Editor::paragraph_at"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/object.rs`: its 50 public items have different names. -/
theorem edit_object_public_items : ([
    "Picture", "ObjectOrder", "Corner", "Corner::alignment", "Drawing::graphic", "Drawing::picture",
    "Drawing::shape", "Drawing::place", "Drawing::graphic_content", "Drawing::part", "Drawing::edit_part",
    "Drawing::set_look", "Drawing::keeps_ratio", "Drawing::set_keeps_ratio", "Drawing::is_line",
    "Drawing::brightness", "Drawing::set_brightness", "Drawing::is_decorative", "Drawing::set_decorative",
    "Drawing::picture_resource", "Drawing::rotation", "Drawing::edit", "Drawing::set_size",
    "Drawing::set_rotation", "Drawing::flip", "Drawing::set_anchor", "Drawing::set_crop", "Drawing::crop",
    "ShapeLook", "ShapeLook::accent", "ShapeLook::line", "ShapeLook::text_box", "ShapeLook::plain_text",
    "lies_across", "Document::drawing_at", "Document::drawing_of", "Document::drawings",
    "Editor::selected_object", "Editor::insert_drawing", "Editor::insert_picture", "Editor::add_picture",
    "Editor::add_part", "Editor::insert_shape", "Editor::open_shape_text", "Editor::change_drawing",
    "Editor::set_object_wrap", "Editor::move_object", "Editor::order_object", "Editor::replace_picture",
    "Editor::describe_object"] : List String).Nodup := by
  decide

/-- `edit/outline.rs`: its 7 public items have different names. -/
theorem edit_outline_public_items : ([
    "Heading", "Heading::block", "Editor::headings", "Editor::select_heading", "Editor::move_heading",
    "Editor::change_heading", "Editor::move_blocks"] : List String).Nodup := by
  decide

/-- `edit/paragraph.rs`: its 14 public items have different names. -/
theorem edit_paragraph_public_items : ([
    "Paragraph::divide_run", "Paragraph::split_off", "Paragraph::append", "Paragraph::slice",
    "Paragraph::take_points", "Paragraph::remove", "Paragraph::insert", "Paragraph::add_point",
    "Paragraph::change_runs", "Paragraph::run_of", "Paragraph::after", "Paragraph::before", "is_pair", "units"] : List String).Nodup := by
  decide

/-- `edit/places.rs`: its 4 public items have different names. -/
theorem edit_places_public_items : ([
    "PlaceKind", "Editor::places", "Editor::go_to_place", "Editor::go_to_numbered"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/refs.rs`: its 36 public items have different names. -/
theorem edit_refs_public_items : ([
    "Bookmark", "Bookmark::is_hidden", "TargetKind", "Target", "Shown", "Document::bookmarks_in",
    "Document::bookmarks", "Document::bookmark", "Document::link_at", "Hyperlink::of_code", "Hyperlink::to",
    "is_bookmark_name", "Editor::add_bookmark", "Editor::delete_bookmark", "Editor::go_to_bookmark",
    "Editor::free_mark", "Editor::mark_bookmark", "Editor::mark_bookmark_as", "Editor::hidden_bookmark",
    "Editor::set_link", "Editor::link_to", "Editor::remove_link", "Editor::insert_note",
    "Editor::note_references", "Editor::go_to_note", "Editor::follow_note", "Editor::convert_notes",
    "Editor::insert_field", "Editor::put_field", "Editor::insert_symbol", "Editor::insert_object",
    "Editor::insert_caption", "Editor::targets", "Editor::insert_reference", "heading_level", "number_of"] : List String).Nodup := by
  decide

/-- `edit/review.rs`: its 12 public items have different names. -/
theorem edit_review_public_items : ([
    "ChangeKind", "Change", "ChangeFilter", "Document::changes", "Document::reviewers", "Editor::set_tracking",
    "Editor::has_change_here", "Editor::settle_selected", "Editor::settle_all", "Editor::settle",
    "Editor::replace_changed", "Editor::go_to_change"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/section.rs`: its 25 public items have different names. -/
theorem edit_section_public_items : ([
    "SectionScope", "PageNumberPlace", "Document::section_index", "Document::header_of",
    "Document::header_place", "SectionProps::turned", "Editor::selected_sections", "Editor::section_format",
    "Editor::change_sections", "Editor::format_sections", "Editor::change_page", "Editor::insert_section_break",
    "Editor::keep_headers", "Editor::open_header", "Editor::link_header", "Editor::remove_header",
    "Editor::set_title_page", "Editor::set_even_headers", "Editor::change_settings", "Editor::change_document",
    "Editor::insert_page_number", "Editor::set_background", "Editor::set_watermark", "Editor::watermark",
    "Watermark"] : List String).Nodup := by
  decide

/-- `edit/selection.rs`: its 16 public items have different names. -/
theorem edit_selection_public_items : ([
    "Selection", "CellRange", "CellRange::cells", "CellRange::is_whole_rows", "CellRange::is_whole_table",
    "Selection::new", "Selection::at", "Selection::of_cells", "Selection::of_table", "Selection::is_caret",
    "Selection::range", "Selection::valid", "Selection::cell_range", "Selection::ranges", "CellRange::ranges",
    "whole_rows"] : List String).Nodup := by
  decide

/-- `edit/stats.rs`: its 3 public items have different names. -/
theorem edit_stats_public_items : ([
    "Statistics", "Document::statistics", "Document::statistics_of"] : List String).Nodup := by
  decide

/-- `edit/styles.rs`: its 6 public items have different names. -/
theorem edit_styles_public_items : ([
    "Editor::need_style", "Editor::set_style_by_name", "Editor::put_style", "Editor::new_style",
    "Editor::update_style", "Editor::delete_style"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/table.rs`: its 34 public items have different names. -/
theorem edit_table_public_items : ([
    "Side", "Shift", "Table::grid_edges", "Cell::is_empty", "Editor::selected_cells", "Editor::text_width",
    "Editor::insert_table", "Editor::put_block", "Editor::insert_rows", "Editor::add_rows",
    "Editor::delete_rows", "Editor::remove_block", "Editor::delete_table", "Editor::insert_columns",
    "Editor::delete_columns", "Editor::delete_cells", "Editor::insert_cells", "Editor::merge_cells",
    "Editor::split_cells", "Editor::split_table", "Editor::set_grid", "Editor::move_edge",
    "Editor::set_column_width", "Editor::distribute_columns", "Editor::change_table", "Editor::change_rows",
    "Editor::change_cells", "Editor::set_table_style", "Editor::set_borders", "Editor::next_cell",
    "CellRange::whole_rows", "CellRange::whole_columns", "Table::remove_row", "cell_text"] : List String).Nodup := by
  decide

/-- `edit/text.rs`: its 22 public items have different names. -/
theorem edit_text_public_items : ([
    "Gap", "Editor::typing_props", "Editor::props_at", "Editor::wrap_at", "Editor::inserted",
    "Editor::insert_text", "Editor::put_text", "Editor::put_object", "Editor::put_piece",
    "Editor::split_paragraph", "Editor::new_paragraph", "Editor::insert_break", "Editor::delete_backward",
    "Editor::delete_forward", "Editor::delete_to", "Editor::delete_selected", "Editor::erase", "Editor::whole",
    "Editor::cut", "wrap_between", "wrap_without", "without_revisions"] : List String).Nodup := by
  decide

/-- `edit/toc.rs`: its 6 public items have different names. -/
theorem edit_toc_public_items : ([
    "ContentsOptions", "Editor::contents", "Editor::insert_contents", "Editor::mark_index_entry",
    "Editor::mark_index_entry_as", "Editor::index"] : List String).Nodup := by
  decide

/-- `edit/update.rs`: its 7 public items have different names. -/
theorem edit_update_public_items : ([
    "FieldSource", "NoSource", "FieldUpdate", "Editor::update_fields", "Editor::refresh_fields", "shown_text",
    "Editor::level_style"] : List String).Nodup := by
  decide

/-- `props/common.rs`: its 20 public items have different names. -/
theorem props_common_public_items : ([
    "Author", "PropertyChange", "ThemeColor", "Color", "BorderKind", "Border", "Border::single",
    "Border::is_visible", "Border::line_width", "Border::width", "ShadingPattern", "ShadingPattern::density",
    "Shading", "Shading::fill", "Justification", "TextDirection", "TextDirection::turns", "VerticalAlign",
    "Measure", "Measure::twips"] : List String).Nodup := by
  decide

/-- `props/mod.rs`: its 5 items have different names. -/
theorem props_mod_items : ([
    "common", "paragraph", "run", "section", "table"] : List String).Nodup := by
  decide

/-- `props/paragraph.rs`: its 15 public items have different names. -/
theorem props_paragraph_public_items : ([
    "TabKind", "TabLeader", "Tab", "LineRule", "ListRef", "ParagraphBorders", "HorizontalAnchor",
    "VerticalAnchor", "AnchorAlign", "FrameWrap", "DropCap", "Frame", "TextAlignment", "ParagraphProps",
    "ParagraphProps::apply_over"] : List String).Nodup := by
  decide

/-- `props/run.rs`: its 16 public items have different names. -/
theorem props_run_public_items : ([
    "ThemeFont", "FontRef", "FontHint", "UnderlineKind", "Underline", "Highlight", "Highlight::rgb",
    "VerticalPosition", "Emphasis", "FitText", "EastAsianLayout", "Ligatures", "NumberForm", "NumberSpacing",
    "RunProps", "RunProps::set_font"] : List String).Nodup := by
  decide

/-- `props/section.rs`: its 23 public items have different names. -/
theorem props_section_public_items : ([
    "SectionStart", "PageKind", "PageSize", "PageMargins", "Columns", "NumberFormat", "PageNumbers",
    "LineNumberRestart", "LineNumbers", "GridKind", "DocGrid", "BorderOffset", "BorderDisplay", "PageBorders",
    "NotePosition", "NoteRestart", "NoteProps", "HeaderRef", "SectionProps", "SectionProps::letter",
    "SectionProps::size", "SectionProps::page_margins", "SectionProps::header"] : List String).Nodup := by
  decide

/-- `props/table.rs`: its 17 public items have different names. -/
theorem props_table_public_items : ([
    "TableBorders", "TableBorders::all", "TableBorders::apply", "CellMargins", "CellMargins::apply",
    "TablePosition", "TableLayout", "TableLook", "TableProps", "TableProps::apply_over", "RowProps",
    "CellMerge", "CellProps", "CellProps::apply_over", "CellProps::continues_merge", "CellProps::span",
    "TablePart"] : List String).Nodup := by
  decide

end FerroLean.Src.Word.FerroUIWordModel.PublicItemsPart02
