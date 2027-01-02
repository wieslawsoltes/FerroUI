/-!
  # FerroUI.Presentation: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIPresentation.PublicItemsPart03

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

/-- `timing/formula.rs`: its 2 public items have different names. -/
theorem timing_formula_public_items : ([
    "Variables", "evaluate"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `timing/mod.rs`: its 31 public items have different names. -/
theorem timing_mod_public_items : ([
    "EffectClass", "Trigger", "ChartStep", "ChartStep::build_kind", "Target", "Target::shape", "Target::read",
    "Target::write", "p", "time", "delay", "conditions", "Repeat", "Iterate", "Effect", "Effect::duration",
    "Effect::set_duration", "Effect::whole_duration", "Effect::with_target", "Interaction", "MediaNode",
    "MediaNode::new", "Timing", "Timing::read", "Timing::is_empty", "Timing::all", "Timing::write",
    "Timing::free_group", "Timing::retain_shapes", "Timing::append", "Timing::map_shapes"] : List String).Nodup := by
  decide

/-- `timing/presets.rs`: its 22 public items have different names. -/
theorem timing_presets_public_items : ([
    "EffectOption", "EffectOption::subtype", "EffectOption::name", "Preset", "Preset::all", "Preset::of",
    "Preset::find", "Preset::build", "Effect::along_path", "Effect::media", "Effect::media_command",
    "Effect::name", "Effect::set_path", "Effect::path", "Effect::color", "Effect::set_color",
    "Effect::by_paragraph", "ChartBuild", "Effect::by_chart_part", "Effect::by_diagram_shape", "MediaCommand",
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
