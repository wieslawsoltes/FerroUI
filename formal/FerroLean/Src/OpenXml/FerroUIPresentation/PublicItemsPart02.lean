/-!
  # FerroUI.Presentation: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIPresentation.PublicItemsPart02

/-- `edit/find.rs`: its 11 public items have different names. -/
theorem edit_find_public_items : ([
    "FindOptions", "texts", "Statistics", "Presentation::statistics", "Editor::searched", "Editor::find_all",
    "Editor::find_next", "Editor::replace_next", "Editor::replace_all", "Editor::used_fonts",
    "Editor::replace_font"] : List String).Nodup := by
  decide

/-- `edit/fit.rs`: its 2 public items have different names. -/
theorem edit_fit_public_items : ([
    "resized", "Editor::fit"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/insert.rs`: its 25 public items have different names. -/
theorem edit_insert_public_items : ([
    "image_type", "MediaFile", "Photo", "Photo::seen", "Photo::place", "Editor::image_size", "Editor::photo",
    "Editor::picture_size", "Editor::picture_blip", "Editor::insert_picture", "Editor::paste_picture",
    "Editor::free_place", "Editor::free_placeholder", "Editor::replace_picture", "Editor::change_pictures",
    "Editor::correct_pictures", "Editor::crop_picture", "Editor::fill_with_picture",
    "Editor::set_background_picture", "Editor::insert_media", "Editor::insert_action_button", "Editor::link",
    "Editor::hover_link", "Editor::set_link", "Editor::hyperlink"] : List String).Nodup := by
  decide

/-- `edit/inspect.rs`: its 3 public items have different names. -/
theorem edit_inspect_public_items : ([
    "Personal", "Editor::count_personal", "Editor::remove_personal"] : List String).Nodup := by
  decide

/-- `edit/lists.rs`: its 14 public items have different names. -/
theorem edit_lists_public_items : ([
    "ListKind", "ListKind::bullet", "remove_bullet", "give_bullets", "Editor::set_list",
    "Editor::toggle_bullets", "Editor::toggle_numbers", "Editor::set_bullet_size", "Editor::set_bullet_color",
    "Editor::start_numbers_at", "Editor::change_tab", "Editor::indent", "Editor::tab", "Editor::move_paragraphs"] : List String).Nodup := by
  decide

/-- `edit/media.rs`: its 12 public items have different names. -/
theorem edit_media_public_items : ([
    "MediaStart", "MediaStart::name", "MediaPlayback", "Editor::selected_media", "Editor::media_playback",
    "Editor::change_media_playback", "Editor::media_bookmarks", "Editor::add_bookmark",
    "Editor::remove_bookmark", "Editor::animate_media", "Editor::play_in_background",
    "Editor::plays_in_background"] : List String).Nodup := by
  decide

/-- `edit/merge.rs`: its 3 public items have different names. -/
theorem edit_merge_public_items : ([
    "reshape", "Editor::can_merge_shapes", "Editor::merge_shapes"] : List String).Nodup := by
  decide

/-- `edit/object.rs`: its 9 public items have different names. -/
theorem edit_object_public_items : ([
    "slide_picture", "ObjectPicture", "ObjectParts", "Editor::object", "Editor::object_file",
    "Editor::object_part", "Editor::insert_object", "Editor::replace_object", "Editor::change_object"] : List String).Nodup := by
  decide

/-- `edit/outline.rs`: its 6 public items have different names. -/
theorem edit_outline_public_items : ([
    "OutlineText", "Editor::notes_text", "Editor::set_notes_text", "Editor::outline",
    "Editor::set_outline_text", "Editor::insert_outline"] : List String).Nodup := by
  decide

/-- `edit/points.rs`: its 3 public items have different names. -/
theorem edit_points_public_items : ([
    "Editor::shape_for_points", "Editor::shape_outline", "Editor::set_shape_outline"] : List String).Nodup := by
  decide

/-- `edit/proof.rs`: its 10 public items have different names. -/
theorem edit_proof_public_items : ([
    "ProofText", "ProofText::range", "ProofText::text", "ProofText::repeated_words", "Editor::proof_texts",
    "Editor::proof_sheets", "Editor::set_language", "Editor::toggle_proof", "Editor::languages",
    "Editor::select_text_at"] : List String).Nodup := by
  decide

/-- `edit/review.rs`: its 7 public items have different names. -/
theorem edit_review_public_items : ([
    "Editor::comments", "Editor::add_comment", "Editor::reply_to_comment", "Editor::edit_comment",
    "Editor::delete_comment", "Editor::resolve_comment", "Editor::next_comment"] : List String).Nodup := by
  decide

/-- `edit/selection.rs`: its 14 public items have different names. -/
theorem edit_selection_public_items : ([
    "TextSelection", "TextSelection::caret", "TextSelection::range", "TextSelection::is_caret",
    "TextSelection::to_range", "TextPlace", "Selection", "Selection::shape", "Selection::shapes",
    "Selection::text", "Selection::cells", "Selection::is_empty", "Selection::single", "Selection::text_place"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/shapes.rs`: its 43 public items have different names. -/
theorem edit_shapes_public_items : ([
    "ResizeHandle", "ResizeOptions", "direction", "into_group", "union", "fit_group", "Shape::drawn",
    "Shape::drawn_line", "Shape::drawn_path", "Shape::drawn_text_box", "Editor::selected", "Editor::leaves",
    "Editor::change_shapes", "Editor::selected_tones", "Editor::set_tones", "Editor::change_these",
    "Editor::set_transforms", "Editor::place_only", "Editor::move_shapes", "Editor::nudge_shapes",
    "Editor::resize_shapes", "Editor::set_size", "Editor::set_transform", "Editor::rotate_shapes",
    "Editor::set_rotation", "Editor::flip_shapes", "Editor::delete", "Editor::delete_shapes_named",
    "Editor::insert_shape", "Editor::middle", "Editor::set_fill", "Editor::change_line",
    "Editor::change_effects", "Editor::set_style", "Editor::change_geometry", "Editor::set_adjusts",
    "Editor::drag_adjust", "Editor::rename_shape", "Editor::set_alt_text", "Editor::set_shape_hidden",
    "delete_shape", "ungrouped", "clean_up"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/slides.rs`: its 56 public items have different names. -/
theorem edit_slides_public_items : ([
    "Footers", "FooterDate", "PaperFooters", "BackgroundTone", "BackgroundTone::colors",
    "BackgroundTone::background", "Editor::run_slides", "Editor::keep_selection", "Editor::chosen_slides",
    "Editor::new_slide", "Editor::duplicate_slides", "Editor::copy_slides_to", "Editor::delete_slides",
    "Editor::move_slides", "Editor::toggle_slides_hidden", "Editor::set_layout", "Editor::reset_slides",
    "Editor::set_background", "Editor::set_background_style", "Editor::set_shows_master_shapes",
    "Editor::transition", "Editor::change_transition", "Editor::timing", "Editor::change_timing",
    "Editor::set_slide_size", "Editor::set_first_number", "Editor::master", "Editor::set_theme_colors",
    "Editor::set_theme_fonts", "Editor::apply_design", "Editor::apply_theme_file", "Editor::insert_slides",
    "Editor::change_document", "Editor::set_guides", "Editor::set_custom_shows", "Editor::add_section",
    "Editor::rename_section", "Editor::remove_section", "Editor::move_section", "Editor::footers",
    "Editor::set_footers", "Editor::paper_footers", "Editor::set_paper_footers", "Editor::show_masters",
    "Editor::duplicate_layout", "Editor::insert_layout", "Editor::insert_master", "Editor::can_delete_layout",
    "Editor::delete_layout", "Editor::rename_layout", "Editor::layout_name", "Editor::has_placeholders",
    "Editor::set_placeholders", "Editor::insert_placeholder", "Editor::preserves_master",
    "Editor::set_preserves_master"] : List String).Nodup := by
  decide

/-- `edit/snap.rs`: its 1 public item has a name. -/
theorem edit_snap_public_items : ([
    "Editor::snapper"] : List String).Nodup := by
  decide

/-- `edit/sound.rs`: its 7 public items have different names. -/
theorem edit_sound_public_items : ([
    "SoundChoice", "SoundFile", "sound_title", "Editor::set_transition_sound",
    "Editor::apply_transition_to_all", "Editor::set_effect_sound", "Timing::effect_mut"] : List String).Nodup := by
  decide

/-- `edit/table.rs`: its 21 public items have different names. -/
theorem edit_table_public_items : ([
    "Editor::selected_table", "Editor::insert_table", "Editor::insert_rows", "Editor::insert_columns",
    "Editor::delete_rows", "Editor::delete_columns", "Editor::merge_cells", "Editor::split_cells",
    "Editor::set_borders", "Editor::shade_cells", "Editor::set_table_style", "Editor::change_table_properties",
    "Editor::move_column_line", "Editor::set_row_height", "Editor::set_column_widths",
    "Editor::set_row_heights", "Editor::distribute_columns", "Editor::distribute_rows", "Editor::select_cells",
    "Editor::next_cell", "Editor::move_to_cell_beside"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/text.rs`: its 52 public items have different names. -/
theorem edit_text_public_items : ([
    "Motion", "LetterCase", "TextFormat", "TextLook", "TextView", "TextView::layout", "TextView::to_sheet",
    "TextView::shape", "Editor::text_view", "Editor::text_body", "Editor::edited_text", "Editor::change_body",
    "Editor::edit_shape", "Editor::leave_text", "Editor::position_at", "Editor::move_caret",
    "Editor::is_right_to_left", "Editor::set_text_selection", "Editor::select_all", "Editor::insert_text",
    "Editor::edit_selected", "Editor::insert_break", "Editor::delete_text", "Editor::text_targets",
    "Editor::color_of", "Editor::text_color", "Editor::look_at", "Editor::text_format",
    "Editor::change_characters", "Editor::format_characters", "Editor::toggle_bold", "Editor::toggle_italic",
    "Editor::toggle_underline", "Editor::toggle_strike", "Editor::toggle_baseline", "Editor::theme_fonts",
    "Editor::font", "Editor::set_font", "Editor::set_font_size", "Editor::step_size", "Editor::clear_format",
    "Editor::change_case", "Editor::change_paragraphs", "Editor::format_paragraphs", "Editor::align_text",
    "Editor::change_text_box", "Editor::bend_text", "Editor::anchor_text", "Editor::turn_text",
    "Editor::set_columns", "Editor::set_autofit", "Editor::insert_field"] : List String).Nodup := by
  decide

/-- `edit/zoom.rs`: its 9 public items have different names. -/
theorem edit_zoom_public_items : ([
    "Drawn", "Editor::insert_zooms", "Editor::insert_summary", "Editor::zoom", "Editor::change_zooms",
    "Editor::reset_zoom_pictures", "Editor::update_zooms", "Editor::zooms_version", "Editor::update_zooms_on"] : List String).Nodup := by
  decide

/-- `model/comments.rs`: its 15 public items have different names. -/
theorem model_comments_public_items : ([
    "CommentStatus", "CommentAuthor", "Comment", "Comment::new", "Said", "new_guid",
    "Presentation::has_threaded_comments", "Presentation::comment_authors", "Presentation::comment_author",
    "Presentation::new_comment_id", "Presentation::comments", "Presentation::set_comments",
    "Presentation::said_on", "Presentation::take_comments", "Presentation::use_threaded_comments"] : List String).Nodup := by
  decide

/-- `model/compare.rs`: its 6 public items have different names. -/
theorem model_compare_public_items : ([
    "DifferenceKind", "Difference", "Difference::label", "comparable", "Presentation::differences",
    "Presentation::take_difference"] : List String).Nodup := by
  decide

/-- `model/context.rs`: its 12 public items have different names. -/
theorem model_context_public_items : ([
    "SheetContext", "SheetContext::theme_context", "SheetContext::behind", "SheetContext::is_same",
    "SheetContext::bases", "SheetContext::transform", "SheetContext::geometry", "SheetContext::appearance",
    "SheetContext::body_properties", "SheetContext::text_styles", "SheetContext::plain_styles",
    "SheetContext::background"] : List String).Nodup := by
  decide

/-- `model/design.rs`: its 4 public items have different names. -/
theorem model_design_public_items : ([
    "Design", "Design::all", "Design::build", "Design::build_with_size"] : List String).Nodup := by
  decide

/-- `model/diagram.rs`: its 18 public items have different names. -/
theorem model_diagram_public_items : ([
    "DiagramFrame", "is_part", "shown_points", "shapes_of", "ground", "DiagramFrame::new", "DiagramFrame::part",
    "DiagramFrame::drawing", "DiagramFrame::saved_drawing", "DiagramFrame::read", "relate_like", "map_links",
    "links_to_sheet", "load", "reload", "Shape::diagram", "Shape::diagrams", "point_attribute"] : List String).Nodup := by
  decide

/-- `model/equation.rs`: its 5 public items have different names. -/
theorem model_equation_public_items : ([
    "Equations", "Equations::choice", "Equations::of", "Shape::has_equation", "Shape::write_equations"] : List String).Nodup := by
  decide

/-- `model/file_kind.rs`: its 11 public items have different names. -/
theorem model_file_kind_public_items : ([
    "FileKind", "FileKind::of_extension", "FileKind::extension", "Presentation::file_kind",
    "Presentation::has_macros", "Presentation::macros", "Presentation::set_macros", "Presentation::save_as",
    "Presentation::save_theme", "ThemeFile", "ThemeFile::open"] : List String).Nodup := by
  decide

/-- `model/import.rs`: its 19 public items have different names. -/
theorem model_import_public_items : ([
    "PasteLook", "PartCopier", "PartCopier::new", "PartCopier::of_version", "PartCopier::relate",
    "forget_links", "baked", "released", "Presentation::is_same_document", "Presentation::import_shapes",
    "Presentation::copy_shapes", "Presentation::import_text", "Presentation::import_slides",
    "Presentation::alike_layout", "Presentation::master_like", "Presentation::add_design",
    "Presentation::apply_design", "Presentation::remove_unused_masters", "Presentation::copy_of_slide"] : List String).Nodup := by
  decide

/-- `model/legacy.rs`: its 1 public item has a name. -/
theorem model_legacy_public_items : ([
    "load"] : List String).Nodup := by
  decide

/-- `model/lists.rs`: its 9 public items have different names. -/
theorem model_lists_public_items : ([
    "Section", "Section::read", "Section::write", "CustomShow", "CustomShow::read", "CustomShow::write",
    "Guide", "Guide::read", "Guide::write"] : List String).Nodup := by
  decide

/-- `model/mod.rs`: its 23 items have different names. -/
theorem model_mod_items : ([
    "comments", "compare", "context", "design", "diagram", "equation", "file_kind", "import", "legacy", "lists",
    "object", "outline", "paper", "placeholder", "presentation", "protection", "scale", "shape", "sheet",
    "tags", "template", "tests", "zoom"] : List String).Nodup := by
  decide

/-- `model/object.rs`: its 12 public items have different names. -/
theorem model_object_public_items : ([
    "ObjectFile", "ObjectInfo", "ObjectFile::new", "ObjectFile::extension", "Shape::object",
    "Shape::set_object", "Shape::set_object_of", "storage_part", "Presentation::object_part",
    "Presentation::object_file", "Presentation::add_object", "Presentation::replace_object"] : List String).Nodup := by
  decide

/-- `model/outline.rs`: its 7 public items have different names. -/
theorem model_outline_public_items : ([
    "OutlineSlide", "Outline", "outline_of", "Outline::read", "Outline::of", "Outline::to_text",
    "Outline::to_rtf"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIPresentation.PublicItemsPart02
