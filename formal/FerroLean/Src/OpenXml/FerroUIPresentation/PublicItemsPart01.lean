/-!
  # FerroUI.Presentation: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIPresentation.PublicItemsPart01

/-- `lib.rs`: its 8 items have different names. -/
theorem lib_items : ([
    "binary", "edit", "model", "render", "reveal", "show", "timing", "transition"] : List String).Nodup := by
  decide

/-- `reveal.rs`: its 10 public items have different names. -/
theorem reveal_public_items : ([
    "Axis", "Side", "Side::vector", "Side::opposite", "Reveal", "Visible", "scatter", "Reveal::from_filter",
    "Reveal::filter", "Reveal::at"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `binary/art.rs`: its 25 public items have different names. -/
theorem binary_art_public_items : ([
    "Properties", "Properties::read", "Properties::get", "Properties::data", "Properties::text",
    "Properties::array", "Properties::flag", "Properties::has_any", "ArtArray", "ArtArray::items", "Chain",
    "Chain::get", "Chain::signed", "Chain::array", "Chain::fixed", "Chain::flag", "Anchor", "ArtShape",
    "ArtShape::is_group", "ArtShape::flips", "ArtShape::is_connector", "ConnectorRule", "Drawing",
    "Drawing::read", "Drawing::find"] : List String).Nodup := by
  decide

/-- `binary/comments.rs`: its 3 public items have different names. -/
theorem binary_comments_public_items : ([
    "OldComment", "read", "add"] : List String).Nodup := by
  decide

/-- `binary/effects.rs`: its 1 public item has a name. -/
theorem binary_effects_public_items : ([
    "timing"] : List String).Nodup := by
  decide

/-- `binary/file.rs`: its 15 public items have different names. -/
theorem binary_file_public_items : ([
    "is_binary", "needs_password", "BinaryFile", "BinaryFile::open", "BinaryFile::is_old", "BinaryFile::part",
    "BinaryFile::document", "BinaryFile::picture", "BinaryFile::properties", "PropertyValue", "PropertySet",
    "PropertySet::text", "PropertySet::time", "western", "part_record"] : List String).Nodup := by
  decide

/-- `binary/geometry.rs`: its 2 public items have different names. -/
theorem binary_geometry_public_items : ([
    "geometry", "warp"] : List String).Nodup := by
  decide

/-- `binary/key.rs`: its 4 public items have different names. -/
theorem binary_key_public_items : ([
    "LegacyKey", "LegacyKey::open", "LegacyKey::protect", "LegacyKey::decrypt"] : List String).Nodup := by
  decide

/-- `binary/layouts.rs`: its 8 public items have different names. -/
theorem binary_layouts_public_items : ([
    "Arrangement", "OldLayout", "place_index", "MasterPlaces", "footer_of", "SheetWriter::usual_layouts",
    "SheetWriter::arranged_layout", "Arrangement::is_of"] : List String).Nodup := by
  decide

/-- `binary/look.rs`: its 11 public items have different names. -/
theorem binary_look_public_items : ([
    "rgb", "text_color", "color", "Pictures", "uses_background", "fill", "line", "effects", "has_fill",
    "has_line", "has_shadow"] : List String).Nodup := by
  decide

/-- `binary/mod.rs`: its 2 public items have different names. -/
theorem binary_mod_public_items : ([
    "OpenError", "OpenError::into_encryption"] : List String).Nodup := by
  decide

/-- `binary/pictures.rs`: its 7 public items have different names. -/
theorem binary_pictures_public_items : ([
    "field_lengths", "PictureFile", "PictureList", "PictureList::new", "PictureList::file",
    "PictureList::pattern", "picture_file"] : List String).Nodup := by
  decide

/-- `binary/properties.rs`: its 2 public items have different names. -/
theorem binary_properties_public_items : ([
    "write", "show"] : List String).Nodup := by
  decide

/-- `binary/record.rs`: its 21 public items have different names. -/
theorem binary_record_public_items : ([
    "u16_at", "u8_at", "i16_at", "u32_at", "i32_at", "wide_string", "Reader", "Reader::new", "Reader::take",
    "Reader::u16", "Reader::i16", "Reader::u32", "Record", "Record::read", "Record::children", "Record::all",
    "Record::child", "Record::child_with", "Record::string", "Record::extension", "Records"] : List String).Nodup := by
  decide

/-- `binary/shapes.rs`: its 11 public items have different names. -/
theorem binary_shapes_public_items : ([
    "LayoutPlace", "Base", "placeholder_kind", "footer_index", "placeholder", "Space", "Space::of_group",
    "Space::rectangle", "SheetWriter::add_shapes", "SheetWriter::text", "body_properties"] : List String).Nodup := by
  decide

/-- `binary/sheets.rs`: its 1 public item has a name. -/
theorem binary_sheets_public_items : ([
    "open"] : List String).Nodup := by
  decide

/-- `binary/source.rs`: its 16 public items have different names. -/
theorem binary_source_public_items : ([
    "SlidePlace", "Source", "Source::new", "Source::macros", "Source::slide", "Source::font", "OldColors",
    "OldColors::of_sheet", "Parts", "Parts::next_layout", "Parts::add", "SheetWriter", "SheetWriter::sound",
    "SheetWriter::action", "SheetWriter::object", "plain_background"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `binary/styles.rs`: its 30 public items have different names. -/
theorem binary_styles_public_items : ([
    "emu", "ParagraphLook", "read_tabs", "ParagraphLook::read", "ParagraphLook::read_later",
    "ParagraphLook::over", "ParagraphLook::difference", "ParagraphLook::properties", "CharacterLook",
    "CharacterLook::read", "CharacterLook::skip_later", "CharacterLook::over", "CharacterLook::difference",
    "CharacterLook::font", "CharacterLook::properties", "StyleSource", "LevelLook", "LevelLook::style",
    "Levels", "TextLooks", "TextLooks::of_document", "TextLooks::of_master", "TextLooks::style", "list_style",
    "base_of", "fonts", "ruler", "read_language", "language", "later_runs"] : List String).Nodup := by
  decide

/-- `binary/table.rs`: its 1 public item has a name. -/
theorem binary_table_public_items : ([
    "SheetWriter::table"] : List String).Nodup := by
  decide

/-- `binary/text.rs`: its 16 public items have different names. -/
theorem binary_text_public_items : ([
    "OldField", "TextHost", "OldText", "OldText::read_all", "OldText::with", "OldText::is_empty",
    "OldText::replace_field", "OldText::body", "OldHeaders", "OldHeaders::read", "OldHeaders::has_date",
    "OldHeaders::has_number", "OldHeaders::has_header", "OldHeaders::has_footer", "OldHeaders::fill_date",
    "plain_text"] : List String).Nodup := by
  decide

/-- `binary/timing.rs`: its 2 public items have different names. -/
theorem binary_timing_public_items : ([
    "has_timing", "timing"] : List String).Nodup := by
  decide

/-- `binary/transition.rs`: its 2 public items have different names. -/
theorem binary_transition_public_items : ([
    "is_hidden", "transition"] : List String).Nodup := by
  decide

/-- `edit/accessible.rs`: its 9 public items have different names. -/
theorem edit_accessible_public_items : ([
    "IssueLevel", "IssueKind", "IssueKind::level", "AccessibilityIssue", "contrast",
    "Editor::accessibility_issues", "Editor::show_issue", "Editor::set_decorative", "Editor::add_slide_title"] : List String).Nodup := by
  decide

/-- `edit/album.rs`: its 6 public items have different names. -/
theorem edit_album_public_items : ([
    "AlbumLayout", "AlbumLayout::name", "AlbumFrame", "AlbumFrame::name", "Album", "Editor::insert_album"] : List String).Nodup := by
  decide

/-- `edit/animate.rs`: its 15 public items have different names. -/
theorem edit_animate_public_items : ([
    "EffectBuild", "EffectBuild::name", "CopiedEffects", "EffectTrigger", "Editor::copy_effects",
    "Editor::paste_effects", "Editor::animate", "Editor::selected_effects",
    "Editor::change_effects_of_selected", "Editor::set_effect_option", "Editor::effect_builds",
    "Editor::effect_build", "Editor::set_effect_build", "Editor::set_effect_trigger", "Editor::effect_trigger"] : List String).Nodup := by
  decide

/-- `edit/automate.rs`: its 7 public items have different names. -/
theorem edit_automate_public_items : ([
    "Editor::begin_step", "Editor::end_step", "Editor::is_in_step", "Editor::on_sheet", "Editor::on_slides",
    "Editor::change_text_of", "Editor::delete_shapes"] : List String).Nodup := by
  decide

/-- `edit/chart.rs`: its 11 public items have different names. -/
theorem edit_chart_public_items : ([
    "Editor::selected_chart", "Editor::chart_files", "Editor::chart_markup", "Editor::chart_kind",
    "Editor::chart_workbook", "Editor::insert_chart", "Editor::insert_chart_of", "Editor::put_chart",
    "Editor::change_chart", "Editor::set_chart_data", "Editor::set_chart_data_in"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/chart_part.rs`: its 28 public items have different names. -/
theorem edit_chart_part_public_items : ([
    "Selection::chart_part", "Editor::laid_chart", "Editor::chart_part", "Editor::select_chart_part",
    "Editor::chart_parts", "Editor::step_chart_part", "Editor::chart_part_for_click", "Editor::chart_hit",
    "Editor::chart_regions", "Editor::chart_part_properties", "Editor::look", "Editor::is_chart_line",
    "Editor::change_selected_chart", "Editor::chart_series_kind", "Editor::set_chart_series_kind",
    "Editor::switch_chart_rows", "Editor::fill_chart", "Editor::clear_chart_fill", "Editor::clear_chart_line",
    "Editor::change_chart_line", "Editor::change_chart_effects", "Editor::chart_characters",
    "Editor::change_chart_characters", "Editor::delete_chart_part", "Editor::can_move_chart_part",
    "Editor::place_chart_part", "Editor::chart_title_text", "Editor::set_chart_title_text"] : List String).Nodup := by
  decide

/-- `edit/clipboard.rs`: its 24 public items have different names. -/
theorem edit_clipboard_public_items : ([
    "ClipKind", "ClipKind::format", "Clip", "Clip::of_text", "Clip::of_slides", "Clip::kind", "Clip::slides",
    "Clip::text", "Clip::document", "Clip::shapes", "Clip::save", "Clip::open", "Editor::copy",
    "Editor::copy_slides", "Editor::cut", "Editor::cut_slides", "Editor::paste", "Editor::paste_slides",
    "Editor::duplicate", "Editor::paste_text", "Editor::copy_format", "Editor::paste_format",
    "Editor::text_place", "CopiedFormat"] : List String).Nodup := by
  decide

/-- `edit/compare.rs`: its 3 public items have different names. -/
theorem edit_compare_public_items : ([
    "Editor::differences", "Editor::take_differences", "Editor::show_difference"] : List String).Nodup := by
  decide

/-- `edit/compress.rs`: its 2 public items have different names. -/
theorem edit_compress_public_items : ([
    "CompressOptions", "Editor::compress_pictures"] : List String).Nodup := by
  decide

/-- `edit/connector.rs`: its 12 public items have different names. -/
theorem edit_connector_public_items : ([
    "ConnectorKind", "ConnectorEnd", "straight", "ends", "Editor::route_connectors", "Editor::insert_connector",
    "Editor::move_connector_end", "Editor::can_reroute_connectors", "Editor::reroute_connectors",
    "Editor::set_connector_kind", "Editor::connection_near", "Editor::sites_at"] : List String).Nodup := by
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

set_option maxRecDepth 4000 in
/-- `edit/diagram.rs`: its 30 public items have different names. -/
theorem edit_diagram_public_items : ([
    "DiagramFormat", "SlideRenderer::lay_out_diagram", "take_pictures", "Editor::diagram_id", "Editor::diagram",
    "Editor::diagram_format", "Editor::diagram_node", "Editor::diagram_steps", "Editor::select_diagram_node",
    "Editor::diagram_outline", "Editor::change_diagram", "Editor::type_in_diagram", "Editor::insert_diagram",
    "Editor::insert_diagram_at", "Editor::fold_diagrams", "Editor::can_have_diagram_picture",
    "Editor::set_diagram_picture", "Editor::add_diagram_node", "Editor::duplicate_diagram_node",
    "Editor::promote_diagram_node", "Editor::demote_diagram_node", "Editor::move_diagram_node",
    "Editor::set_diagram_branch", "Editor::reset_diagram", "Editor::diagram_to_text",
    "Editor::diagram_to_shapes", "Editor::text_to_diagram", "Editor::complete_diagrams",
    "Editor::refit_diagrams", "data_of"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/equation.rs`: its 42 public items have different names. -/
theorem edit_equation_public_items : ([
    "EquationSelection", "Selection::equation", "EquationForm", "EquationMarks", "Editor::is_in_equation",
    "Editor::equation", "Editor::equation_at", "Editor::with_laid", "Editor::caret_line",
    "Editor::equation_marks", "Editor::enter_equation", "Editor::equation_hit", "Editor::equation_position",
    "Editor::select_in_equation", "Editor::leave_equation", "Editor::insert_equation",
    "Editor::insert_equation_template", "Editor::insert_equation_sign", "Editor::type_in_equation",
    "Editor::delete_in_equation", "Editor::break_in_equation", "Editor::move_in_equation",
    "Editor::select_beside", "Editor::enter_beside", "Editor::next_in_equation", "Editor::select_equation",
    "Editor::select_argument", "Editor::copy_in_equation", "Editor::paste_in_equation",
    "Editor::equation_format", "Editor::format_equation", "Editor::is_equation_text",
    "Editor::toggle_equation_text", "Editor::equation_alphabet", "Editor::set_equation_alphabet",
    "Editor::set_equation_form", "Editor::is_equation_display", "Editor::set_equation_display",
    "Editor::is_in_equation_grid", "Editor::insert_equation_cells", "Editor::delete_equation_cells",
    "Editor::align_equation"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIPresentation.PublicItemsPart01
