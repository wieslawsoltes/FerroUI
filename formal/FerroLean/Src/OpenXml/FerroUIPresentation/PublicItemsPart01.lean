/-!
  # FerroUI.Presentation: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIPresentation.PublicItemsPart01

/-- `lib.rs`: its 7 items have different names. -/
theorem lib_public_items : ([
    "edit", "model", "render", "reveal", "show", "timing", "transition"] : List String).Nodup := by
  decide

/-- `reveal.rs`: its 8 public items have different names. -/
theorem reveal_public_items : ([
    "Axis", "Side", "Side::opposite", "Reveal", "Visible", "Reveal::from_filter", "Reveal::filter",
    "Reveal::at"] : List String).Nodup := by
  decide

/-- `edit/accessible.rs`: its 9 public items have different names. -/
theorem edit_accessible_public_items : ([
    "IssueLevel", "IssueKind", "IssueKind::level", "AccessibilityIssue", "contrast",
    "Editor::accessibility_issues", "Editor::show_issue", "Editor::set_decorative",
    "Editor::add_slide_title"] : List String).Nodup := by
  decide

/-- `edit/album.rs`: its 6 public items have different names. -/
theorem edit_album_public_items : ([
    "AlbumLayout", "AlbumLayout::name", "AlbumFrame", "AlbumFrame::name", "Album", "Editor::insert_album"] : List String).Nodup := by
  decide

/-- `edit/animate.rs`: its 14 public items have different names. -/
theorem edit_animate_public_items : ([
    "EffectBuild", "EffectBuild::name", "CopiedEffects", "Editor::copy_effects", "Editor::paste_effects",
    "Editor::animate", "Editor::selected_effects", "Editor::change_effects_of_selected",
    "Editor::set_effect_option", "Editor::effect_builds", "Editor::effect_build",
    "Editor::set_effect_build", "Editor::set_effect_trigger", "Editor::effect_trigger"] : List String).Nodup := by
  decide

/-- `edit/arrange.rs`: its 11 public items have different names. -/
theorem edit_arrange_public_items : ([
    "Order", "Alignment", "Editor::order_shapes", "Editor::move_in_order", "Editor::can_group",
    "Editor::group", "Editor::can_regroup", "Editor::regroup", "Editor::ungroup", "Editor::align_shapes",
    "Editor::distribute_shapes"] : List String).Nodup := by
  decide

/-- `edit/chart.rs`: its 9 public items have different names. -/
theorem edit_chart_public_items : ([
    "Editor::selected_chart", "Editor::chart_files", "Editor::chart_markup", "Editor::chart_kind",
    "Editor::chart_workbook", "Editor::insert_chart", "Editor::insert_chart_of", "Editor::change_chart",
    "Editor::set_chart_data"] : List String).Nodup := by
  decide

/-- `edit/chart_part.rs`: its 22 public items have different names. -/
theorem edit_chart_part_public_items : ([
    "Selection::chart_part", "Editor::laid_chart", "Editor::chart_part", "Editor::select_chart_part",
    "Editor::chart_parts", "Editor::step_chart_part", "Editor::chart_part_for_click", "Editor::chart_hit",
    "Editor::chart_regions", "Editor::chart_part_properties", "Editor::look", "Editor::is_chart_line",
    "Editor::change_selected_chart", "Editor::chart_series_kind", "Editor::set_chart_series_kind",
    "Editor::switch_chart_rows", "Editor::clear_chart_fill", "Editor::clear_chart_line",
    "Editor::can_move_chart_part", "Editor::place_chart_part", "Editor::chart_title_text",
    "Editor::set_chart_title_text"] : List String).Nodup := by
  decide

/-- `edit/clipboard.rs`: its 22 public items have different names. -/
theorem edit_clipboard_public_items : ([
    "ClipKind", "ClipKind::format", "Clip", "Clip::of_text", "Clip::kind", "Clip::text", "Clip::document",
    "Clip::shapes", "Clip::save", "Clip::open", "Editor::copy", "Editor::copy_slides", "Editor::cut",
    "Editor::cut_slides", "Editor::paste", "Editor::paste_slides", "Editor::duplicate",
    "Editor::paste_text", "Editor::copy_format", "Editor::paste_format", "Editor::text_place",
    "CopiedFormat"] : List String).Nodup := by
  decide

/-- `edit/compare.rs`: its 3 public items have different names. -/
theorem edit_compare_public_items : ([
    "Editor::differences", "Editor::take_differences", "Editor::show_difference"] : List String).Nodup := by
  decide

/-- `edit/compress.rs`: its 2 public items have different names. -/
theorem edit_compress_public_items : ([
    "CompressOptions", "Editor::compress_pictures"] : List String).Nodup := by
  decide

/-- `edit/connector.rs`: its 9 public items have different names. -/
theorem edit_connector_public_items : ([
    "ConnectorKind", "ConnectorEnd", "Editor::insert_connector", "Editor::move_connector_end",
    "Editor::can_reroute_connectors", "Editor::reroute_connectors", "Editor::set_connector_kind",
    "Editor::connection_near", "Editor::sites_at"] : List String).Nodup := by
  decide

/-- `edit/correct.rs`: its 2 public items have different names. -/
theorem edit_correct_public_items : ([
    "Editor::type_text", "Editor::type_paragraph"] : List String).Nodup := by
  decide

/-- `edit/defaults.rs`: its 5 public items have different names. -/
theorem edit_defaults_public_items : ([
    "DefaultKind", "DefaultKind::of", "Editor::default_kind", "Editor::set_as_default",
    "Editor::start_from_default"] : List String).Nodup := by
  decide

/-- `edit/diagram.rs`: its 22 public items have different names. -/
theorem edit_diagram_public_items : ([
    "DiagramFormat", "SlideRenderer::lay_out_diagram", "Editor::diagram_id", "Editor::diagram",
    "Editor::diagram_format", "Editor::diagram_node", "Editor::select_diagram_node",
    "Editor::diagram_outline", "Editor::change_diagram", "Editor::type_in_diagram",
    "Editor::insert_diagram", "Editor::can_have_diagram_picture", "Editor::set_diagram_picture",
    "Editor::add_diagram_node", "Editor::promote_diagram_node", "Editor::demote_diagram_node",
    "Editor::move_diagram_node", "Editor::set_diagram_branch", "Editor::reset_diagram",
    "Editor::diagram_to_text", "Editor::diagram_to_shapes", "Editor::text_to_diagram"] : List String).Nodup := by
  decide

/-- `edit/equation.rs`: its 29 public items have different names. -/
theorem edit_equation_public_items : ([
    "EquationSelection", "Selection::equation", "EquationForm", "EquationMarks", "Editor::is_in_equation",
    "Editor::equation", "Editor::equation_at", "Editor::caret_line", "Editor::equation_marks",
    "Editor::enter_equation", "Editor::equation_hit", "Editor::equation_position",
    "Editor::select_in_equation", "Editor::leave_equation", "Editor::insert_equation",
    "Editor::insert_equation_template", "Editor::insert_equation_sign", "Editor::select_argument",
    "Editor::is_equation_text", "Editor::toggle_equation_text", "Editor::equation_alphabet",
    "Editor::set_equation_alphabet", "Editor::set_equation_form", "Editor::is_equation_display",
    "Editor::set_equation_display", "Editor::is_in_equation_grid", "Editor::insert_equation_cells",
    "Editor::delete_equation_cells", "Editor::align_equation"] : List String).Nodup := by
  decide

/-- `edit/find.rs`: its 9 public items have different names. -/
theorem edit_find_public_items : ([
    "FindOptions", "Statistics", "Presentation::statistics", "Editor::find_all", "Editor::find_next",
    "Editor::replace_next", "Editor::replace_all", "Editor::used_fonts", "Editor::replace_font"] : List String).Nodup := by
  decide

/-- `edit/fit.rs`: its 2 items for its own crate have different names. -/
theorem edit_fit_public_items : ([
    "resized", "Editor::fit"] : List String).Nodup := by
  decide

/-- `edit/insert.rs`: its 17 public items have different names. -/
theorem edit_insert_public_items : ([
    "image_type", "MediaFile", "Editor::image_size", "Editor::picture_size", "Editor::insert_picture",
    "Editor::paste_picture", "Editor::replace_picture", "Editor::change_pictures",
    "Editor::correct_pictures", "Editor::crop_picture", "Editor::fill_with_picture",
    "Editor::set_background_picture", "Editor::insert_media", "Editor::insert_action_button",
    "Editor::link", "Editor::hover_link", "Editor::set_link"] : List String).Nodup := by
  decide

/-- `edit/inspect.rs`: its 3 public items have different names. -/
theorem edit_inspect_public_items : ([
    "Personal", "Editor::count_personal", "Editor::remove_personal"] : List String).Nodup := by
  decide

/-- `edit/lists.rs`: its 12 public items have different names. -/
theorem edit_lists_public_items : ([
    "ListKind", "ListKind::bullet", "Editor::set_list", "Editor::toggle_bullets", "Editor::toggle_numbers",
    "Editor::set_bullet_size", "Editor::set_bullet_color", "Editor::start_numbers_at", "Editor::change_tab",
    "Editor::indent", "Editor::tab", "Editor::move_paragraphs"] : List String).Nodup := by
  decide

/-- `edit/media.rs`: its 9 public items have different names. -/
theorem edit_media_public_items : ([
    "MediaStart", "MediaStart::name", "MediaPlayback", "Editor::selected_media", "Editor::media_playback",
    "Editor::change_media_playback", "Editor::animate_media", "Editor::play_in_background",
    "Editor::plays_in_background"] : List String).Nodup := by
  decide

/-- `edit/merge.rs`: its 2 public items have different names. -/
theorem edit_merge_public_items : ([
    "Editor::can_merge_shapes", "Editor::merge_shapes"] : List String).Nodup := by
  decide

/-- `edit/mod.rs`: its 30 public items have different names. -/
theorem edit_mod_public_items : ([
    "Editor", "Editor::new", "Editor::document", "Editor::renderer", "Editor::version",
    "Editor::is_modified", "Editor::mark_changed", "Editor::mark_saved", "Editor::set_now", "Editor::view",
    "Editor::set_view", "Editor::slide", "Editor::sheet", "Editor::laid", "Editor::laid_at",
    "Editor::laid_in", "Editor::handout_page", "Editor::selection", "Editor::select",
    "Editor::selected_slides", "Editor::select_slides", "Editor::begin_gesture", "Editor::is_in_gesture",
    "Editor::update_gesture", "Editor::end_gesture", "Editor::cancel_gesture", "Editor::undo_name",
    "Editor::redo_name", "Editor::undo", "Editor::redo"] : List String).Nodup := by
  decide

/-- `edit/object.rs`: its 4 public items have different names. -/
theorem edit_object_public_items : ([
    "Editor::object", "Editor::object_file", "Editor::insert_object", "Editor::replace_object"] : List String).Nodup := by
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
    "Selection::text", "Selection::cells", "Selection::is_empty", "Selection::single",
    "Selection::text_place"] : List String).Nodup := by
  decide

/-- `edit/shapes.rs`: its 30 public items have different names. -/
theorem edit_shapes_public_items : ([
    "ResizeHandle", "ResizeOptions", "Shape::drawn", "Shape::drawn_line", "Shape::drawn_path",
    "Shape::drawn_text_box", "Editor::selected", "Editor::change_shapes", "Editor::selected_tones",
    "Editor::set_tones", "Editor::move_shapes", "Editor::nudge_shapes", "Editor::resize_shapes",
    "Editor::set_size", "Editor::set_transform", "Editor::rotate_shapes", "Editor::set_rotation",
    "Editor::flip_shapes", "Editor::delete", "Editor::insert_shape", "Editor::set_fill",
    "Editor::change_line", "Editor::change_effects", "Editor::set_style", "Editor::change_geometry",
    "Editor::set_adjusts", "Editor::drag_adjust", "Editor::rename_shape", "Editor::set_alt_text",
    "Editor::set_shape_hidden"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `edit/slides.rs`: its 53 public items have different names. -/
theorem edit_slides_public_items : ([
    "Footers", "FooterDate", "PaperFooters", "BackgroundTone", "BackgroundTone::background",
    "Editor::chosen_slides", "Editor::new_slide", "Editor::duplicate_slides", "Editor::copy_slides_to",
    "Editor::delete_slides", "Editor::move_slides", "Editor::toggle_slides_hidden", "Editor::set_layout",
    "Editor::reset_slides", "Editor::set_background", "Editor::set_background_style",
    "Editor::set_shows_master_shapes", "Editor::transition", "Editor::change_transition", "Editor::timing",
    "Editor::change_timing", "Editor::set_slide_size", "Editor::set_first_number", "Editor::master",
    "Editor::set_theme_colors", "Editor::set_theme_fonts", "Editor::apply_design",
    "Editor::apply_theme_file", "Editor::insert_slides", "Editor::change_document", "Editor::set_guides",
    "Editor::set_custom_shows", "Editor::add_section", "Editor::rename_section", "Editor::remove_section",
    "Editor::move_section", "Editor::footers", "Editor::set_footers", "Editor::paper_footers",
    "Editor::set_paper_footers", "Editor::show_masters", "Editor::duplicate_layout",
    "Editor::insert_layout", "Editor::insert_master", "Editor::can_delete_layout", "Editor::delete_layout",
    "Editor::rename_layout", "Editor::layout_name", "Editor::has_placeholders", "Editor::set_placeholders",
    "Editor::insert_placeholder", "Editor::preserves_master", "Editor::set_preserves_master"] : List String).Nodup := by
  decide

/-- `edit/snap.rs`: it has one public item. -/
theorem edit_snap_public_items : ([
    "Editor::snapper"] : List String).Nodup := by
  decide

/-- `edit/table.rs`: its 19 public items have different names. -/
theorem edit_table_public_items : ([
    "Editor::selected_table", "Editor::insert_table", "Editor::insert_rows", "Editor::insert_columns",
    "Editor::delete_rows", "Editor::delete_columns", "Editor::merge_cells", "Editor::split_cells",
    "Editor::set_borders", "Editor::shade_cells", "Editor::set_table_style",
    "Editor::change_table_properties", "Editor::move_column_line", "Editor::set_row_height",
    "Editor::set_column_widths", "Editor::set_row_heights", "Editor::distribute_columns",
    "Editor::distribute_rows", "Editor::select_cells"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIPresentation.PublicItemsPart01
