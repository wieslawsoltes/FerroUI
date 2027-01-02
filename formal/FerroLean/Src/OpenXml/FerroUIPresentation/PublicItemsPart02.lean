/-!
  # FerroUI.Presentation: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIPresentation.PublicItemsPart02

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

/-- `model/comments.rs`: its 12 public items have different names. -/
theorem model_comments_public_items : ([
    "CommentStatus", "CommentAuthor", "Comment", "Comment::new", "new_guid",
    "Presentation::has_threaded_comments", "Presentation::comment_authors", "Presentation::comment_author",
    "Presentation::new_comment_id", "Presentation::comments", "Presentation::set_comments",
    "Presentation::use_threaded_comments"] : List String).Nodup := by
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

/-- `model/file_kind.rs`: its 8 public items have different names. -/
theorem model_file_kind_public_items : ([
    "FileKind", "FileKind::of_extension", "FileKind::extension", "Presentation::file_kind",
    "Presentation::has_macros", "Presentation::save_as", "ThemeFile", "ThemeFile::open"] : List String).Nodup := by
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

/-- `model/mod.rs`: its 20 items have different names. -/
theorem model_mod_items : ([
    "comments", "compare", "context", "design", "diagram", "equation", "file_kind", "import", "legacy", "lists",
    "paper", "placeholder", "presentation", "protection", "scale", "shape", "sheet", "template", "tests", "zoom"] : List String).Nodup := by
  decide

/-- `model/paper.rs`: its 8 public items have different names. -/
theorem model_paper_public_items : ([
    "corner_place", "Sheet::shows_in_corner", "Sheet::show_in_corners", "Sheet::add_corner",
    "Sheet::take_corners", "Presentation::add_theme", "Presentation::handout_master",
    "Presentation::ensure_handout_master"] : List String).Nodup := by
  decide

/-- `model/placeholder.rs`: its 13 public items have different names. -/
theorem model_placeholder_public_items : ([
    "PlaceholderKind", "PlaceholderSize", "PlaceholderKind::is_title", "PlaceholderKind::is_footer",
    "PlaceholderKind::is_body", "PlaceholderKind::is_same", "Placeholder", "Placeholder::new",
    "Placeholder::read", "Placeholder::write", "Placeholder::in_layout", "Placeholder::in_master",
    "change_layout"] : List String).Nodup := by
  decide

/-- `model/protection.rs`: its 11 public items have different names. -/
theorem model_protection_public_items : ([
    "Password", "is_final", "Presentation::open_with_password", "Presentation::password",
    "Presentation::set_password", "Presentation::file_of", "Presentation::has_write_password",
    "Presentation::accepts_write_password", "Presentation::set_write_password", "Presentation::is_final",
    "Presentation::set_final"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `model/shape.rs`: its 54 public items have different names. -/
theorem model_shape_public_items : ([
    "ShapeContent", "Alternate", "ShapeLock", "Connection", "MediaCut", "Media", "Shape", "Shape::new",
    "Shape::text_box", "Shape::placeholder", "Shape::picture", "Shape::connector", "Shape::group",
    "Shape::table", "Shape::chart", "Shape::become_content", "Shape::set_chart", "Shape::read",
    "Shape::diagram_frame", "Shape::of_diagram", "Shape::out_of_diagram", "Shape::has_relationship",
    "Shape::diagram_point", "Shape::read_all", "Shape::write", "Shape::write_alternate",
    "Shape::move_other_form", "Shape::write_plain", "Shape::transform", "Shape::set_transform",
    "Shape::properties_mut", "Shape::text_mut", "Shape::children", "Shape::children_mut", "Shape::parts",
    "Shape::parts_mut", "Shape::is_group", "Shape::identity_extensions", "Shape::is_text_box",
    "Shape::can_have_text", "Shape::is_decorative", "Shape::set_decorative", "Shape::is_locked",
    "Shape::set_lock", "Shape::connections", "Shape::set_connections", "Shape::media", "Shape::set_media_cut",
    "Shape::set_media", "Shape::application_properties", "Shape::picture_fill", "Shape::visit",
    "Shape::map_relationships", "Shape::has_relationships"] : List String).Nodup := by
  decide

/-- `model/template.rs`: its 9 public items have different names. -/
theorem model_template_public_items : ([
    "notes_page", "notes_place", "notes_master", "Presentation::insert_layout", "Presentation::insert_master",
    "Presentation::set_placeholder", "Presentation::new_placeholder", "Presentation::new",
    "Presentation::with_size"] : List String).Nodup := by
  decide

/-- `model/zoom.rs`: its 12 public items have different names. -/
theorem model_zoom_public_items : ([
    "ZoomTarget", "Zoom", "Zoom::is_as_in_file", "Summary", "Zoom::new", "Shape::read_zooms",
    "Shape::keep_as_summary", "Shape::is_summary", "Shape::forget_zooms", "Shape::renew_zooms",
    "Shape::has_zooms", "Shape::write_zooms"] : List String).Nodup := by
  decide

/-- `render/animated.rs`: its 8 public items have different names. -/
theorem render_animated_public_items : ([
    "States", "ShapeLook", "drawing_color", "outline", "SlideRenderer::base", "SlideRenderer::animated_frame",
    "SlideRenderer::look_of", "SlideRenderer::drawn_look"] : List String).Nodup := by
  decide

/-- `render/charts.rs`: its 6 public items have different names. -/
theorem render_charts_public_items : ([
    "SlideChart", "SlideChart::counts", "SlideChart::area_of", "SlideRenderer::chart",
    "SlideRenderer::draw_chart_sample", "SlideRenderer::chart_steps"] : List String).Nodup := by
  decide

/-- `render/equation.rs`: its 3 public items have different names. -/
theorem render_equation_public_items : ([
    "LaidEquation", "equation_in", "Equations"] : List String).Nodup := by
  decide

/-- `render/fields.rs`: its 4 public items have different names. -/
theorem render_fields_public_items : ([
    "SlideTime", "SlideTime::format", "FieldValues", "FieldValues::text"] : List String).Nodup := by
  decide

/-- `render/hit.rs`: its 6 public items have different names. -/
theorem render_hit_public_items : ([
    "HitPart", "Hit", "Hit::shape", "SlideRenderer::hit", "SlideRenderer::hit_part", "SlideRenderer::inside"] : List String).Nodup := by
  decide

/-- `render/lay_out.rs`: its 21 public items have different names. -/
theorem render_lay_out_public_items : ([
    "PartImages", "PartImages::of_sheet", "PartImages::of_part", "LaidText", "LaidText::paragraph_bounds",
    "LaidText::character_bounds", "LaidShape", "LaidShape::size", "LaidShape::around", "LaidShape::context",
    "LaidShape::to_sheet", "LaidShape::corners", "LaidShape::bounds", "LaidSheet", "LaidSheet::shape",
    "LaidSheet::is_of", "LaidSheet::has_same_slide_image", "LaidSheet::has_same_behind",
    "SlideRenderer::lay_out", "SlideRenderer::draw_diagram_sample", "SlideRenderer::lay_out_changed"] : List String).Nodup := by
  decide

/-- `render/mod.rs`: its 8 public items have different names. -/
theorem render_mod_public_items : ([
    "RenderOptions", "SlideRenderer", "SlideRenderer::new", "SlideRenderer::add_graphics",
    "SlideRenderer::text_context", "SlideRenderer::math_context", "SlideRenderer::images",
    "SlideRenderer::render_interface"] : List String).Nodup := by
  decide

/-- `render/morph.rs`: its 1 public item has a name. -/
theorem render_morph_public_items : ([
    "SlideRenderer::morph"] : List String).Nodup := by
  decide

/-- `render/paint.rs`: its 19 public items have different names. -/
theorem render_paint_public_items : ([
    "GraphicInput", "GraphicRenderer", "SlideRenderer::painter", "SlideRenderer::background",
    "SlideRenderer::scene", "SlideRenderer::parts", "SlideRenderer::text_scene", "SlideRenderer::draw",
    "SlideRenderer::draw_behind", "SlideRenderer::draw_shapes", "SlideRenderer::draw_final",
    "SlideRenderer::draw_laid", "SlideRenderer::draw_to", "SlideRenderer::plain_painter",
    "SlideRenderer::frame", "SlideRenderer::with_slide_image", "SlideRenderer::bitmap_of",
    "SlideRenderer::flatten", "SlideRenderer::flatten_frame"] : List String).Nodup := by
  decide

/-- `show/action.rs`: its 3 public items have different names. -/
theorem show_action_public_items : ([
    "LinkAction", "LinkAction::of", "LinkAction::action"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `show/mod.rs`: its 52 public items have different names. -/
theorem show_mod_public_items : ([
    "ShowEvent", "MediaRequest", "Curtain", "ShowLook", "SlideShow", "SlideShow::new",
    "SlideShow::presentation", "SlideShow::settings", "SlideShow::order", "SlideShow::slide",
    "SlideShow::next_slide", "SlideShow::is_over", "SlideShow::steps_left", "SlideShow::sheet",
    "SlideShow::transition", "SlideShow::set_scale", "SlideShow::set_fields", "SlideShow::curtain",
    "SlideShow::set_curtain", "SlideShow::is_paused", "SlideShow::set_paused", "SlideShow::take_events",
    "SlideShow::start", "SlideShow::start_without_transition", "SlideShow::advance", "SlideShow::is_moving",
    "SlideShow::is_passing", "SlideShow::is_busy", "SlideShow::time_to_next", "SlideShow::next",
    "SlideShow::go_on", "SlideShow::previous", "SlideShow::go_to", "SlideShow::end", "SlideShow::link_at",
    "SlideShow::is_hover_new", "SlideShow::hover", "SlideShow::shapes_with_links", "SlideShow::activate",
    "SlideShow::play", "SlideShow::viewed", "SlideShow::go_to_last_viewed", "SlideShow::go_to_custom_show",
    "SlideShow::click", "SlideShow::media", "SlideShow::set_playing", "SlideShow::size",
    "SlideShow::animated_shapes", "SlideShow::look_after_next", "SlideShow::scene", "SlideShow::look", "preview"] : List String).Nodup := by
  decide

/-- `show/settings.rs`: its 5 public items have different names. -/
theorem show_settings_public_items : ([
    "ShowKind", "ShowSlides", "ShowSettings", "ShowSettings::read", "ShowSettings::write"] : List String).Nodup := by
  decide

/-- `timing/animate.rs`: its 15 public items have different names. -/
theorem timing_animate_public_items : ([
    "Scheduled", "Step", "ShapeTexts", "Timeline", "Timeline::new", "Timeline::is_running", "Timeline::at",
    "Moment", "Base", "Change", "Change::apply", "State", "State::is_plain", "State::is_gone",
    "State::is_recolored"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `timing/behavior.rs`: its 25 public items have different names. -/
theorem timing_behavior_public_items : ([
    "Value", "KeyFrame", "ColorTarget", "BehaviorKind", "ColorChange", "Behavior", "Behavior::read",
    "Behavior::write", "Behavior::with_target", "Behavior::length", "Behavior::scaled", "Behavior::progress",
    "Behavior::changed", "ease", "Build", "Build::new", "Build::attr", "Build::time", "Build::hold",
    "Build::after", "Build::names", "Build::additive", "Build::child", "Build::frames", "Build::finish"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIPresentation.PublicItemsPart02
