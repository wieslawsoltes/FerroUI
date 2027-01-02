/-!
  # FerroUI.Presentation: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIPresentation.PublicItemsPart03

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

/-- `model/protection.rs`: its 12 public items have different names. -/
theorem model_protection_public_items : ([
    "Password", "is_final", "Presentation::open_with_password", "Presentation::needs_password",
    "Presentation::password", "Presentation::set_password", "Presentation::file_of",
    "Presentation::has_write_password", "Presentation::accepts_write_password",
    "Presentation::set_write_password", "Presentation::is_final", "Presentation::set_final"] : List String).Nodup := by
  decide

/-- `model/tags.rs`: its 5 public items have different names. -/
theorem model_tags_public_items : ([
    "TagOwner", "tags_in", "set_tags_in", "Presentation::tags", "Presentation::set_tags"] : List String).Nodup := by
  decide

/-- `model/template.rs`: its 12 public items have different names. -/
theorem model_template_public_items : ([
    "prompt", "prompt_name", "caption_layout", "notes_page", "notes_place", "notes_master",
    "Presentation::insert_layout", "Presentation::insert_master", "Presentation::set_placeholder",
    "Presentation::new_placeholder", "Presentation::new", "Presentation::with_size"] : List String).Nodup := by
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

/-- `render/paint.rs`: its 21 public items have different names. -/
theorem render_paint_public_items : ([
    "GraphicInput", "GraphicRenderer", "SlideRenderer::painter", "SlideRenderer::background",
    "SlideRenderer::scene", "SlideRenderer::parts", "SlideRenderer::text_scene", "SlideRenderer::frame_of",
    "SlideRenderer::draw_shape", "SlideRenderer::draw", "SlideRenderer::draw_behind",
    "SlideRenderer::draw_shapes", "SlideRenderer::draw_final", "SlideRenderer::draw_laid",
    "SlideRenderer::draw_to", "SlideRenderer::plain_painter", "SlideRenderer::frame",
    "SlideRenderer::with_slide_image", "SlideRenderer::bitmap_of", "SlideRenderer::flatten",
    "SlideRenderer::flatten_frame"] : List String).Nodup := by
  decide

/-- `render/tones.rs`: its 4 public items have different names. -/
theorem render_tones_public_items : ([
    "SheetColors", "LaidShape::is_toned", "SlideRenderer::toned_body", "SlideRenderer::toned_text"] : List String).Nodup := by
  decide

/-- `show/action.rs`: its 3 public items have different names. -/
theorem show_action_public_items : ([
    "LinkAction", "LinkAction::of", "LinkAction::action"] : List String).Nodup := by
  decide

/-- `show/film.rs`: its 9 public items have different names. -/
theorem show_film_public_items : ([
    "FilmOptions", "FilmFrame", "Film", "Film::new", "Film::show", "Film::set_decoder", "Film::has_sound",
    "Film::progress", "Film::next_frame"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `show/mod.rs`: its 59 public items have different names. -/
theorem show_mod_public_items : ([
    "ShowEvent", "MediaRequest", "Curtain", "ShowLook", "SlideShow", "SlideShow::new",
    "SlideShow::presentation", "SlideShow::settings", "SlideShow::order", "SlideShow::position",
    "SlideShow::slide", "SlideShow::next_slide", "SlideShow::is_over", "SlideShow::steps_left",
    "SlideShow::sheet", "SlideShow::transition", "SlideShow::set_scale", "SlideShow::set_fields",
    "SlideShow::curtain", "SlideShow::set_curtain", "SlideShow::is_paused", "SlideShow::set_paused",
    "SlideShow::take_events", "SlideShow::start", "SlideShow::start_without_transition", "SlideShow::advance",
    "SlideShow::is_moving", "SlideShow::is_passing", "SlideShow::is_busy", "SlideShow::time_to_next",
    "SlideShow::next", "SlideShow::clicks", "SlideShow::go_to_click", "SlideShow::go_on", "SlideShow::previous",
    "SlideShow::go_to", "SlideShow::go_back_to", "SlideShow::end", "SlideShow::link_at",
    "SlideShow::is_hover_new", "SlideShow::hover", "SlideShow::shapes_with_links", "SlideShow::activate",
    "SlideShow::play", "SlideShow::viewed", "SlideShow::go_to_last_viewed", "SlideShow::go_to_custom_show",
    "SlideShow::click", "SlideShow::media_starts", "SlideShow::media_is_at", "SlideShow::time_to_bookmark",
    "SlideShow::media", "SlideShow::set_playing", "SlideShow::size", "SlideShow::animated_shapes",
    "SlideShow::look_after_next", "SlideShow::scene", "SlideShow::look", "preview"] : List String).Nodup := by
  decide

/-- `show/settings.rs`: its 5 public items have different names. -/
theorem show_settings_public_items : ([
    "ShowKind", "ShowSlides", "ShowSettings", "ShowSettings::read", "ShowSettings::write"] : List String).Nodup := by
  decide

/-- `show/sounds.rs`: its 5 public items have different names. -/
theorem show_sounds_public_items : ([
    "BuiltInSound", "BuiltInSound::find", "BuiltInSound::file_name", "BuiltInSound::wave", "write_wave"] : List String).Nodup := by
  decide

/-- `show/soundtrack.rs`: its 12 public items have different names. -/
theorem show_soundtrack_public_items : ([
    "Sound", "Sound::read_wave", "Sound::duration", "SoundDecoder", "Soundtrack", "Soundtrack::new",
    "Soundtrack::set_decoder", "Soundtrack::sound", "Soundtrack::follow", "Soundtrack::time_to_bookmark",
    "Soundtrack::time_left", "Soundtrack::play"] : List String).Nodup := by
  decide

/-- `timing/animate.rs`: its 15 public items have different names. -/
theorem timing_animate_public_items : ([
    "Scheduled", "Step", "ShapeTexts", "Timeline", "Timeline::new", "Timeline::is_running", "Timeline::at",
    "Moment", "Base", "Change", "Change::apply", "State", "State::is_plain", "State::is_gone",
    "State::is_recolored"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `timing/behavior.rs`: its 32 public items have different names. -/
theorem timing_behavior_public_items : ([
    "Value", "KeyFrame", "ColorTarget", "BehaviorKind", "ColorChange", "Behavior", "Behavior::read",
    "Behavior::write", "Behavior::with_target", "Behavior::with_bounce", "Behavior::length", "Behavior::scaled",
    "Behavior::can_bounce", "Behavior::progress", "Behavior::element", "Behavior::changed", "read_bounce",
    "write_bounce", "ease", "Build", "Build::new", "Build::attr", "Build::time", "Build::hold", "Build::after",
    "Build::names", "Build::additive", "Build::overrides", "Build::condition", "Build::child", "Build::frames",
    "Build::finish"] : List String).Nodup := by
  decide

/-- `timing/formula.rs`: its 2 public items have different names. -/
theorem timing_formula_public_items : ([
    "Variables", "evaluate"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `timing/mod.rs`: its 36 public items have different names. -/
theorem timing_mod_public_items : ([
    "EffectClass", "Trigger", "ChartStep", "ChartStep::build_kind", "Target", "Target::shape", "Target::read",
    "Target::write", "p", "time", "delay", "conditions", "Repeat", "Iterate", "Effect", "Effect::can_bounce",
    "Effect::bounce", "Effect::set_bounce", "Effect::duration", "Effect::set_duration",
    "Effect::whole_duration", "Effect::with_target", "Interaction", "Interaction::click", "MediaNode",
    "MediaNode::new", "Timing", "Timing::read", "Timing::is_empty", "Timing::all", "Timing::write",
    "Timing::free_group", "Timing::retain_shapes", "Timing::append", "Timing::map_sounds", "Timing::map_shapes"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `timing/presets.rs`: its 27 public items have different names. -/
theorem timing_presets_public_items : ([
    "EffectOption", "EffectOption::subtype", "EffectOption::name", "Preset", "Preset::all", "Preset::of",
    "Preset::find", "Preset::build", "Effect::along_path", "Effect::media", "Effect::custom", "Effect::is_bare",
    "Effect::after_animation", "Effect::set_after_animation", "Effect::media_command", "Effect::name",
    "Effect::set_path", "Effect::path", "Effect::color", "Effect::set_color", "Effect::by_paragraph",
    "ChartBuild", "Effect::by_chart_part", "Effect::by_diagram_shape", "AfterAnimation", "MediaCommand",
    "MediaCommand::name"] : List String).Nodup := by
  decide

/-- `transition/draw.rs`: its 7 public items have different names. -/
theorem transition_draw_public_items : ([
    "Frame", "Frame::new", "smooth", "TransitionKind::is_of_pictures", "TransitionKind::moves_content",
    "TransitionKind::chosen", "TransitionKind::draw"] : List String).Nodup := by
  decide

/-- `transition/mod.rs`: its 14 public items have different names. -/
theorem transition_mod_public_items : ([
    "Direction", "MorphBy", "TransitionKind", "TransitionKind::usual_duration", "TransitionKind::name",
    "TransitionKind::option_name", "TransitionKind::all", "TransitionSound", "Transition", "Transition::new",
    "Transition::read", "Transition::write", "Transition::of_sheet", "Transition::set_on"] : List String).Nodup := by
  decide

/-- `transition/stage.rs`: its 23 public items have different names. -/
theorem transition_stage_public_items : ([
    "Place", "Place::turn_y", "Place::turn_x", "Place::turn", "Place::moved", "Stage", "solid", "Stage::new",
    "Stage::area", "Stage::polygon", "Stage::outline", "Stage::rectangle", "Stage::fill", "Stage::black",
    "Stage::add", "Stage::whole", "Stage::moved", "Stage::visible", "Stage::place", "Stage::height",
    "Stage::project", "Stage::plane", "mapping"] : List String).Nodup := by
  decide

/-- `transition/zoom.rs`: its 3 public items have different names. -/
theorem transition_zoom_public_items : ([
    "ZoomWay", "ZoomWay::camera", "ZoomWay::draw"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIPresentation.PublicItemsPart03
