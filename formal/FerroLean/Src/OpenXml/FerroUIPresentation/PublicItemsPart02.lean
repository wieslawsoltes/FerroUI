/-!
  # FerroUI.Presentation: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIPresentation.PublicItemsPart02

set_option maxRecDepth 20000 in
/-- `edit/text.rs`: its 50 public items have different names. -/
theorem edit_text_public_items : ([
    "Motion", "LetterCase", "TextFormat", "TextLook", "TextView", "TextView::layout", "TextView::to_sheet",
    "TextView::shape", "Editor::text_view", "Editor::text_body", "Editor::edited_text",
    "Editor::edit_shape", "Editor::leave_text", "Editor::position_at", "Editor::move_caret",
    "Editor::is_right_to_left", "Editor::set_text_selection", "Editor::select_all", "Editor::insert_text",
    "Editor::edit_selected", "Editor::insert_break", "Editor::delete_text", "Editor::color_of",
    "Editor::text_color", "Editor::look_at", "Editor::text_format", "Editor::change_characters",
    "Editor::format_characters", "Editor::toggle_bold", "Editor::toggle_italic", "Editor::toggle_underline",
    "Editor::toggle_strike", "Editor::toggle_baseline", "Editor::theme_fonts", "Editor::font",
    "Editor::set_font", "Editor::set_font_size", "Editor::step_size", "Editor::clear_format",
    "Editor::change_case", "Editor::change_paragraphs", "Editor::format_paragraphs", "Editor::align_text",
    "Editor::change_text_box", "Editor::bend_text", "Editor::anchor_text", "Editor::turn_text",
    "Editor::set_columns", "Editor::set_autofit", "Editor::insert_field"] : List String).Nodup := by
  decide

/-- `edit/zoom.rs`: its 7 public items have different names. -/
theorem edit_zoom_public_items : ([
    "Editor::insert_zooms", "Editor::insert_summary", "Editor::zoom", "Editor::change_zooms",
    "Editor::reset_zoom_pictures", "Editor::update_zooms", "Editor::zooms_version"] : List String).Nodup := by
  decide

/-- `model/comments.rs`: its 10 public items have different names. -/
theorem model_comments_public_items : ([
    "CommentAuthor", "Comment", "Comment::new", "Presentation::has_threaded_comments",
    "Presentation::comment_authors", "Presentation::comment_author", "Presentation::new_comment_id",
    "Presentation::comments", "Presentation::set_comments", "Presentation::use_threaded_comments"] : List String).Nodup := by
  decide

/-- `model/compare.rs`: its 5 public items have different names. -/
theorem model_compare_public_items : ([
    "DifferenceKind", "Difference", "Difference::label", "Presentation::differences",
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

/-- `model/diagram.rs`: its 2 public items have different names. -/
theorem model_diagram_public_items : ([
    "DiagramFrame", "Shape::diagram"] : List String).Nodup := by
  decide

/-- `model/equation.rs`: its 3 public items have different names. -/
theorem model_equation_public_items : ([
    "Equations::choice", "Equations::of", "Shape::has_equation"] : List String).Nodup := by
  decide

/-- `model/file_kind.rs`: its 9 public items have different names. -/
theorem model_file_kind_public_items : ([
    "FileKind", "FileKind::of_extension", "FileKind::extension", "Presentation::file_kind",
    "Presentation::has_macros", "Presentation::save_as", "Presentation::save_theme", "ThemeFile",
    "ThemeFile::open"] : List String).Nodup := by
  decide

/-- `model/import.rs`: its 8 public items have different names. -/
theorem model_import_public_items : ([
    "PasteLook", "Presentation::is_same_document", "Presentation::import_shapes",
    "Presentation::import_text", "Presentation::import_slides", "Presentation::add_design",
    "Presentation::apply_design", "Presentation::remove_unused_masters"] : List String).Nodup := by
  decide

/-- `model/legacy.rs`: it has one item for its own crate. -/
theorem model_legacy_public_items : ([
    "load"] : List String).Nodup := by
  decide

/-- `model/lists.rs`: its 3 public items have different names. -/
theorem model_lists_public_items : ([
    "Section", "CustomShow", "Guide"] : List String).Nodup := by
  decide

/-- `model/mod.rs`: its 22 items have different names. -/
theorem model_mod_public_items : ([
    "comments", "compare", "context", "design", "diagram", "equation", "file_kind", "import", "legacy",
    "lists", "object", "outline", "paper", "placeholder", "presentation", "protection", "scale", "shape",
    "sheet", "template", "tests", "zoom"] : List String).Nodup := by
  decide

/-- `model/object.rs`: its 6 public items have different names. -/
theorem model_object_public_items : ([
    "ObjectFile", "ObjectInfo", "ObjectFile::new", "ObjectFile::extension", "Shape::object",
    "Presentation::object_file"] : List String).Nodup := by
  decide

/-- `model/outline.rs`: its 6 public items have different names. -/
theorem model_outline_public_items : ([
    "OutlineSlide", "Outline", "Outline::read", "Outline::of", "Outline::to_text", "Outline::to_rtf"] : List String).Nodup := by
  decide

/-- `model/paper.rs`: its 3 public items have different names. -/
theorem model_paper_public_items : ([
    "Sheet::shows_in_corner", "Presentation::handout_master", "Presentation::ensure_handout_master"] : List String).Nodup := by
  decide

/-- `model/placeholder.rs`: its 10 public items have different names. -/
theorem model_placeholder_public_items : ([
    "PlaceholderKind::is_title", "PlaceholderKind::is_footer", "PlaceholderKind::is_body",
    "PlaceholderKind::is_same", "Placeholder", "Placeholder::new", "Placeholder::read",
    "Placeholder::write", "Placeholder::in_layout", "Placeholder::in_master"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `model/presentation.rs`: its 73 public items have different names. -/
theorem model_presentation_public_items : ([
    "SheetEntry::changed", "SheetEntry::get", "Master::new", "Master::theme", "SheetRef", "Presentation",
    "Presentation::open", "Presentation::from_package", "Presentation::uri", "Presentation::package",
    "Presentation::slide_size", "Presentation::notes_size", "Presentation::set_slide_size",
    "Presentation::first_number", "Presentation::set_first_number", "Presentation::default_text",
    "Presentation::table_styles", "Presentation::ensure_table_style", "Presentation::set_properties",
    "Presentation::slide_count", "Presentation::slide", "Presentation::slides", "Presentation::slide_id",
    "Presentation::index_of", "Presentation::index_of_part", "Presentation::is_same_slide",
    "Presentation::set_slide", "Presentation::change_slide", "Presentation::insert_slide",
    "Presentation::duplicate_slide", "Presentation::delete_slides", "Presentation::slides_of_zoom",
    "Presentation::move_slides", "Presentation::master_count", "Presentation::master",
    "Presentation::layout_count", "Presentation::master_views", "Presentation::layout",
    "Presentation::theme", "Presentation::change_master", "Presentation::change_layout",
    "Presentation::change_theme", "Presentation::duplicate_layout", "Presentation::delete_master",
    "Presentation::is_used", "Presentation::delete_layout", "Presentation::layout_of",
    "Presentation::set_layout", "Presentation::context", "Presentation::sheet",
    "Presentation::change_sheet", "Presentation::sheet_size", "Presentation::notes_sheet",
    "Presentation::notes_master", "Presentation::notes", "Presentation::set_notes",
    "Presentation::ensure_notes_master", "Presentation::add_media", "Presentation::uses_of_part",
    "Presentation::add_part", "Presentation::sections", "Presentation::set_sections",
    "Presentation::guides", "Presentation::set_guides", "Presentation::section_of",
    "Presentation::custom_shows", "Presentation::set_custom_shows", "Presentation::show_properties",
    "Presentation::set_show_properties", "Presentation::to_package", "Presentation::save",
    "Presentation::custom_properties", "Presentation::change_all"] : List String).Nodup := by
  decide

/-- `model/protection.rs`: its 8 public items have different names. -/
theorem model_protection_public_items : ([
    "Presentation::open_with_password", "Presentation::password", "Presentation::set_password",
    "Presentation::has_write_password", "Presentation::accepts_write_password",
    "Presentation::set_write_password", "Presentation::is_final", "Presentation::set_final"] : List String).Nodup := by
  decide

/-- `model/scale.rs`: its 2 public items have different names. -/
theorem model_scale_public_items : ([
    "SizeMode", "Presentation::resize_slides"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `model/shape.rs`: its 43 public items have different names. -/
theorem model_shape_public_items : ([
    "ShapeContent", "ShapeLock", "Connection", "MediaCut", "Media", "Shape", "Shape::new",
    "Shape::text_box", "Shape::placeholder", "Shape::picture", "Shape::connector", "Shape::group",
    "Shape::table", "Shape::chart", "Shape::read", "Shape::diagram_point", "Shape::read_all",
    "Shape::write", "Shape::transform", "Shape::set_transform", "Shape::properties_mut", "Shape::text_mut",
    "Shape::children", "Shape::children_mut", "Shape::parts", "Shape::parts_mut", "Shape::is_group",
    "Shape::is_text_box", "Shape::can_have_text", "Shape::is_decorative", "Shape::set_decorative",
    "Shape::is_locked", "Shape::set_lock", "Shape::connections", "Shape::set_connections", "Shape::media",
    "Shape::set_media_cut", "Shape::set_media", "Shape::application_properties", "Shape::picture_fill",
    "Shape::visit", "Shape::map_relationships", "Shape::has_relationships"] : List String).Nodup := by
  decide

/-- `model/sheet.rs`: its 29 public items have different names. -/
theorem model_sheet_public_items : ([
    "SheetKind", "Background", "Background::solid", "TextStyles", "Sheet", "Sheet::write", "Sheet::related",
    "Sheet::resolve", "Sheet::relate", "Sheet::relate_external", "Sheet::attribute", "Sheet::set_attribute",
    "Sheet::creation_id", "Sheet::is_hidden", "Sheet::is_animated", "Sheet::set_hidden",
    "Sheet::shows_master_shapes", "Sheet::set_shows_master_shapes", "Sheet::child", "Sheet::set_child",
    "Sheet::visit", "Sheet::shape", "Sheet::path", "Sheet::change_shape", "Sheet::free_id",
    "Sheet::add_shape", "Sheet::has_placeholder", "Sheet::title_shape", "Sheet::title"] : List String).Nodup := by
  decide

/-- `model/template.rs`: its 6 public items have different names. -/
theorem model_template_public_items : ([
    "Presentation::insert_layout", "Presentation::insert_master", "Presentation::set_placeholder",
    "Presentation::new_placeholder", "Presentation::new", "Presentation::with_size"] : List String).Nodup := by
  decide

/-- `model/zoom.rs`: its 5 public items have different names. -/
theorem model_zoom_public_items : ([
    "ZoomTarget", "Zoom", "Zoom::new", "Shape::is_summary", "Shape::has_zooms"] : List String).Nodup := by
  decide

/-- `render/animated.rs`: its 6 public items have different names. -/
theorem render_animated_public_items : ([
    "States", "ShapeLook", "SlideRenderer::base", "SlideRenderer::animated_frame", "SlideRenderer::look_of",
    "SlideRenderer::drawn_look"] : List String).Nodup := by
  decide

/-- `render/charts.rs`: its 5 public items have different names. -/
theorem render_charts_public_items : ([
    "SlideChart", "SlideChart::counts", "SlideChart::area_of", "SlideRenderer::chart",
    "SlideRenderer::draw_chart_sample"] : List String).Nodup := by
  decide

/-- `render/equation.rs`: it has one public item. -/
theorem render_equation_public_items : ([
    "LaidEquation"] : List String).Nodup := by
  decide

/-- `render/fields.rs`: its 4 public items have different names. -/
theorem render_fields_public_items : ([
    "SlideTime", "SlideTime::format", "FieldValues", "FieldValues::text"] : List String).Nodup := by
  decide

/-- `render/hit.rs`: its 6 public items have different names. -/
theorem render_hit_public_items : ([
    "HitPart", "Hit", "Hit::shape", "SlideRenderer::hit", "SlideRenderer::hit_part", "SlideRenderer::inside"] : List String).Nodup := by
  decide

/-- `render/lay_out.rs`: its 19 public items have different names. -/
theorem render_lay_out_public_items : ([
    "PartImages::of_sheet", "PartImages::of_part", "LaidText", "LaidText::paragraph_bounds",
    "LaidText::character_bounds", "LaidShape", "LaidShape::size", "LaidShape::around", "LaidShape::context",
    "LaidShape::to_sheet", "LaidShape::corners", "LaidShape::bounds", "LaidSheet", "LaidSheet::shape",
    "LaidSheet::is_of", "LaidSheet::has_same_slide_image", "LaidSheet::has_same_behind",
    "SlideRenderer::lay_out", "SlideRenderer::draw_diagram_sample"] : List String).Nodup := by
  decide

/-- `render/mod.rs`: its 8 public items have different names. -/
theorem render_mod_public_items : ([
    "RenderOptions", "SlideRenderer", "SlideRenderer::new", "SlideRenderer::add_graphics",
    "SlideRenderer::text_context", "SlideRenderer::math_context", "SlideRenderer::images",
    "SlideRenderer::render_interface"] : List String).Nodup := by
  decide

/-- `render/morph.rs`: it has one public item. -/
theorem render_morph_public_items : ([
    "SlideRenderer::morph"] : List String).Nodup := by
  decide

/-- `render/paint.rs`: its 16 public items have different names. -/
theorem render_paint_public_items : ([
    "GraphicInput", "GraphicRenderer", "SlideRenderer::scene", "SlideRenderer::parts",
    "SlideRenderer::text_scene", "SlideRenderer::draw", "SlideRenderer::draw_behind",
    "SlideRenderer::draw_shapes", "SlideRenderer::draw_final", "SlideRenderer::draw_laid",
    "SlideRenderer::draw_to", "SlideRenderer::plain_painter", "SlideRenderer::frame",
    "SlideRenderer::with_slide_image", "SlideRenderer::flatten", "SlideRenderer::flatten_frame"] : List String).Nodup := by
  decide

/-- `render/tones.rs`: it has one public item. -/
theorem render_tones_public_items : ([
    "SheetColors"] : List String).Nodup := by
  decide

/-- `show/action.rs`: its 3 public items have different names. -/
theorem show_action_public_items : ([
    "LinkAction", "LinkAction::of", "LinkAction::action"] : List String).Nodup := by
  decide

/-- `show/film.rs`: its 7 public items have different names. -/
theorem show_film_public_items : ([
    "FilmOptions", "FilmFrame", "Film", "Film::new", "Film::show", "Film::progress", "Film::next_frame"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIPresentation.PublicItemsPart02
