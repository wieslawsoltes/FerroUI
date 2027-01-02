/-!
  # FerroUI.Word.Model: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.Word.FerroUIWordModel.PublicItemsPart02

/-- `edit/background.rs`: its 9 public items have different names. -/
theorem edit_background_public_items : ([
    "PageFill", "PageGradient", "GradientDirection", "GradientOrder", "PagePattern", "PagePicture",
    "Document::page_fill", "Editor::set_page_fill", "Editor::set_background"] : List String).Nodup := by
  decide

/-- `edit/building.rs`: its 6 public items have different names. -/
theorem edit_building_public_items : ([
    "Editor::insert_box", "Editor::insert_prompt", "Editor::fill_header", "Editor::has_cover",
    "Editor::set_cover", "Editor::selected_line"] : List String).Nodup := by
  decide

/-- `edit/case.rs`: its 3 public items have different names. -/
theorem edit_case_public_items : ([
    "Case", "Editor::change_case", "Editor::next_case"] : List String).Nodup := by
  decide

/-- `edit/chart.rs`: its 7 public items have different names. -/
theorem edit_chart_public_items : ([
    "Drawing::chart", "Drawing::chart_resource", "Document::chart_at", "Document::chart_workbook",
    "Editor::chart_picture", "Editor::insert_chart", "Editor::set_chart"] : List String).Nodup := by
  decide

/-- `edit/comment.rs`: its 12 public items have different names. -/
theorem edit_comment_public_items : ([
    "Document::commented", "Document::thread_of", "Editor::can_comment", "Editor::add_comment",
    "Editor::reply", "Editor::comment_text", "Editor::set_comment_text", "Editor::set_comment_done",
    "Editor::delete_comment", "Editor::delete_all_comments", "Editor::place_of_comment",
    "Editor::go_to_comment"] : List String).Nodup := by
  decide

/-- `edit/compare/diff.rs`: its 2 public items have different names. -/
theorem edit_compare_diff_public_items : ([
    "Changed::between", "Changed::same"] : List String).Nodup := by
  decide

/-- `edit/compare/mod.rs`: its 3 public items have different names. -/
theorem edit_compare_mod_public_items : ([
    "CompareSettings", "Document::compare", "Document::combine"] : List String).Nodup := by
  decide

/-- `edit/compare/pairs.rs`: it has one public item. -/
theorem edit_compare_pairs_public_items : ([
    "Pairs::between"] : List String).Nodup := by
  decide

/-- `edit/compare/tokens.rs`: its 6 public items have different names. -/
theorem edit_compare_tokens_public_items : ([
    "Side::tokens_of", "Keys::new", "Keys::of", "Keys::tokens", "Keys::bag", "Keys::of_bags"] : List String).Nodup := by
  decide

/-- `edit/compare/write.rs`: its 2 public items have different names. -/
theorem edit_compare_write_public_items : ([
    "Writer::new", "Writer::write"] : List String).Nodup := by
  decide

/-- `edit/control.rs`: its 19 public items have different names. -/
theorem edit_control_public_items : ([
    "PlacedControl", "PlacedControl::is_same", "Control::placeholder_text", "Control::takes_text",
    "Document::control_at", "Document::controls_at", "Document::controls", "Rewrap::new", "Rewrap::block",
    "Rewrap::row", "Editor::control", "Editor::insert_control", "Editor::change_control",
    "Editor::remove_control", "Editor::set_control_text", "Editor::choose_item", "Editor::set_control_date",
    "Editor::toggle_check", "Editor::select_placeholder"] : List String).Nodup := by
  decide

/-- `edit/convert.rs`: its 9 public items have different names. -/
theorem edit_convert_public_items : ([
    "Separator", "SortKind", "SortKey", "Editor::sort", "Editor::sort_with", "Editor::text_to_table",
    "Editor::table_to_text", "Editor::set_drop_cap", "DropCapLook"] : List String).Nodup := by
  decide

/-- `edit/data.rs`: its 7 public items have different names. -/
theorem edit_data_public_items : ([
    "Document::placeholder", "Document::is_same_data", "DataPart::binding", "Editor::insert_property",
    "Editor::insert_bound", "Editor::bind_control", "Editor::add_data"] : List String).Nodup := by
  decide

/-- `edit/design.rs`: its 11 public items have different names. -/
theorem edit_design_public_items : ([
    "ParagraphSpacing", "StyleSet", "StyleSet::all", "Editor::set_theme_colors", "Editor::set_theme_fonts",
    "Editor::set_theme", "Editor::set_text_defaults", "Editor::theme_names", "Editor::set_style_set",
    "Editor::set_paragraph_spacing", "Editor::paragraph_spacing"] : List String).Nodup := by
  decide

/-- `edit/diagram.rs`: its 12 public items have different names. -/
theorem edit_diagram_public_items : ([
    "DiagramParts", "Drawing::diagram_ids", "Document::diagram_data_part", "Document::diagram_parts",
    "Document::diagram_at", "Document::diagrams_without_shapes", "Document::complete_diagram",
    "DiagramParts::add_picture", "DiagramParts::add_resource", "Editor::insert_diagram",
    "Editor::set_diagram", "Editor::type_in_diagram"] : List String).Nodup := by
  decide

/-- `edit/draw_table.rs`: its 4 public items have different names. -/
theorem edit_draw_table_public_items : ([
    "DrawnLine", "Editor::draw_table", "Editor::divide_cells", "Editor::join_cells"] : List String).Nodup := by
  decide

/-- `edit/equation.rs`: its 7 public items have different names. -/
theorem edit_equation_public_items : ([
    "Document::equation_at", "Equation::with_format", "Editor::insert_equation", "Editor::set_equation",
    "Editor::interrupt_typing", "Editor::delete_equation", "Editor::isolate_equation"] : List String).Nodup := by
  decide

/-- `edit/fields.rs`: its 9 public items have different names. -/
theorem edit_fields_public_items : ([
    "Field", "Field::range", "Field::result", "Field::code_end", "Story::fields", "Story::fields_at",
    "Story::field_from", "Story::field_code", "Story::parsed_code"] : List String).Nodup := by
  decide

/-- `edit/find.rs`: its 11 public items have different names. -/
theorem edit_find_public_items : ([
    "Search", "Replacement", "Found", "Search::new", "Search::is_empty", "Document::shown_stories",
    "Document::with_boxes", "Editor::matches", "Editor::find", "Editor::replace", "Editor::replace_all"] : List String).Nodup := by
  decide

/-- `edit/format.rs`: its 22 public items have different names. -/
theorem edit_format_public_items : ([
    "Toggle", "Format", "Toggle::props", "Format::has", "RunProps::usual", "RunProps::set_size",
    "ParagraphProps::usual", "Editor::format_text", "Editor::set_text_effects", "Editor::toggle",
    "Editor::has", "Editor::grow_text", "Editor::clear_text_format", "Editor::clear_format",
    "Editor::format_range", "Editor::format_paragraphs", "Editor::change_indent", "Editor::set_tabs",
    "Editor::set_style", "Editor::format", "Format::of", "next_size"] : List String).Nodup := by
  decide

/-- `edit/fragment.rs`: its 20 public items have different names. -/
theorem edit_fragment_public_items : ([
    "Fragment", "PasteMode", "Fragment::new", "Fragment::from_text", "Fragment::from_html",
    "Fragment::to_html", "Fragment::from_rtf", "Fragment::to_rtf", "Fragment::from_equation",
    "Fragment::equation", "Fragment::document", "Fragment::is_whole", "Fragment::is_empty",
    "Fragment::text", "Fragment::to_document", "Editor::copy", "Editor::copy_range",
    "Editor::cut_selection", "Editor::paste", "Editor::move_text"] : List String).Nodup := by
  decide

/-- `edit/gesture.rs`: its 5 public items have different names. -/
theorem edit_gesture_public_items : ([
    "Editor::begin_gesture", "Editor::in_gesture", "Editor::update_gesture", "Editor::end_gesture",
    "Editor::cancel_gesture"] : List String).Nodup := by
  decide

/-- `edit/group.rs`: its 8 public items have different names. -/
theorem edit_group_public_items : ([
    "Drawing::is_group", "Drawing::can_be_grouped", "Editor::selected_objects", "Editor::select_objects",
    "Editor::toggle_object", "Editor::can_group_objects", "Editor::group_objects", "Editor::ungroup_object"] : List String).Nodup := by
  decide

/-- `edit/guard.rs`: its 4 public items have different names. -/
theorem edit_guard_public_items : ([
    "Editor::can_edit_selection", "Editor::can_edit", "Editor::can_format", "Editor::protection"] : List String).Nodup := by
  decide

/-- `edit/history.rs`: its 24 public items have different names. -/
theorem edit_history_public_items : ([
    "Action", "Action::name", "Splice::swap", "Head::of", "Head::has_data_of", "Head::swap", "Record::new",
    "Record::changed_blocks", "Record::join", "Record::add", "History::add", "History::last_step",
    "History::interrupt", "History::take_undo", "History::put_redo", "History::take_redo",
    "History::take_all_redo", "History::put_all_redo", "History::put_undo", "History::undo_actions",
    "History::redo_actions", "History::mark_saved", "History::mark_changed", "History::is_changed"] : List String).Nodup := by
  decide

/-- `edit/import.rs`: its 18 public items have different names. -/
theorem edit_import_public_items : ([
    "Importer::new", "Importer::go_on", "Importer::end", "Importer::keep_story", "Importer::forget_stories",
    "Importer::restart_lists", "Importer::know_same_names", "Importer::new_point", "Importer::blocks",
    "Importer::table_props", "Importer::point", "Importer::object", "Importer::comment",
    "Importer::section", "Importer::wrap", "Importer::run_props", "Importer::paragraph_props",
    "Importer::style"] : List String).Nodup := by
  decide

/-- `edit/items.rs`: its 4 public items have different names. -/
theorem edit_items_public_items : ([
    "Editor::is_in_item", "Editor::can_remove_item", "Editor::repeat_item", "Editor::remove_item"] : List String).Nodup := by
  decide

/-- `edit/links.rs`: its 3 public items have different names. -/
theorem edit_links_public_items : ([
    "Document::drawing_link", "Document::links", "Document::link_drawing"] : List String).Nodup := by
  decide

/-- `edit/list.rs`: its 17 public items have different names. -/
theorem edit_list_public_items : ([
    "Outline", "AbstractList::bullets", "AbstractList::usual_bullets", "AbstractList::numbers",
    "AbstractList::outline", "AbstractList::looks_like", "Editor::in_list", "Editor::toggle_list",
    "Editor::set_list", "Editor::remove_list", "Editor::change_level", "Editor::set_level",
    "Editor::restart_list", "Editor::continue_list", "Editor::change_list", "Editor::link_list_styles",
    "Editor::number_headings"] : List String).Nodup := by
  decide

/-- `edit/mailings.rs`: its 6 public items have different names. -/
theorem edit_mailings_public_items : ([
    "LabelSheet", "EnvelopeSize", "Envelope", "LabelSheet::document", "Envelope::document",
    "Editor::add_envelope"] : List String).Nodup := by
  decide

/-- `edit/merge.rs`: its 11 public items have different names. -/
theorem edit_merge_public_items : ([
    "merge_field_code", "Document::merge_columns", "Document::merge_ranges", "Document::has_merge_fields",
    "Document::merge_questions", "Document::merged", "Editor::show_letter", "Editor::insert_merge_field",
    "Editor::insert_named_field", "Editor::insert_merge_rule", "Editor::spread_labels"] : List String).Nodup := by
  decide

/-- `edit/mod.rs`: its 24 public items have different names. -/
theorem edit_mod_public_items : ([
    "Clock", "Editor", "Editor::new", "Editor::document", "Editor::into_document", "Editor::version",
    "Editor::resolver", "Editor::selection", "Editor::select", "Editor::select_range", "Editor::set_caret",
    "Editor::story", "Editor::tracks_changes", "Editor::now", "Editor::change", "Editor::end_typing",
    "Editor::undo", "Editor::redo", "Editor::undo_actions", "Editor::redo_actions", "Editor::clear_history",
    "Editor::mark_saved", "Editor::mark_changed", "Editor::is_changed"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `edit/object.rs`: its 53 public items have different names. -/
theorem edit_object_public_items : ([
    "Picture", "ObjectOrder", "Corner", "Corner::alignment", "Drawing::graphic", "Drawing::picture",
    "Drawing::shape", "Drawing::place", "Drawing::graphic_content", "Drawing::part", "Drawing::edit_part",
    "Drawing::set_look", "Drawing::set_style", "Drawing::keeps_ratio", "Drawing::set_keeps_ratio",
    "Drawing::is_line", "Drawing::brightness", "Drawing::set_brightness", "Drawing::set_hidden",
    "Drawing::rename", "Drawing::is_decorative", "Drawing::set_decorative", "Drawing::picture_resource",
    "Drawing::rotation", "Drawing::edit", "Drawing::set_size", "Drawing::set_rotation", "Drawing::flip",
    "Drawing::set_anchor", "Drawing::set_crop", "Drawing::crop", "ShapeLook", "ShapeLook::accent",
    "ShapeLook::line", "ShapeLook::text_box", "ShapeLook::plain_text", "lies_across",
    "Document::drawing_at", "Document::drawing_of", "Document::drawings", "Editor::selected_object",
    "Editor::insert_drawing", "Editor::insert_picture", "Editor::add_picture", "Editor::add_part",
    "Editor::insert_shape", "Editor::open_shape_text", "Editor::change_drawing", "Editor::set_object_wrap",
    "Editor::move_object", "Editor::order_object", "Editor::replace_picture", "Editor::describe_object"] : List String).Nodup := by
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

/-- `edit/refs.rs`: its 30 public items have different names. -/
theorem edit_refs_public_items : ([
    "Bookmark", "Bookmark::is_hidden", "TargetKind", "Target", "Shown", "Document::bookmarks_in",
    "Document::bookmarks", "Document::bookmark", "Document::link_at", "Hyperlink::of_code", "Hyperlink::to",
    "is_bookmark_name", "Caption", "Editor::add_bookmark", "Editor::delete_bookmark",
    "Editor::go_to_bookmark", "Editor::set_link", "Editor::link_to", "Editor::remove_link",
    "Editor::insert_note", "Editor::note_references", "Editor::go_to_note", "Editor::follow_note",
    "Editor::convert_notes", "Editor::insert_field", "Editor::insert_symbol", "Editor::insert_object",
    "Editor::insert_caption", "Editor::targets", "Editor::insert_reference"] : List String).Nodup := by
  decide

/-- `edit/review.rs`: its 11 public items have different names. -/
theorem edit_review_public_items : ([
    "ChangeKind", "Change", "ChangeFilter", "Document::changes", "Document::reviewers",
    "Editor::set_tracking", "Editor::has_change_here", "Editor::settle_selected", "Editor::settle_all",
    "Editor::settle", "Editor::go_to_change"] : List String).Nodup := by
  decide

end FerroLean.Src.Word.FerroUIWordModel.PublicItemsPart02
