/-!
  # FerroUI.Presentation.Automation: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIPresentationAutomation.PublicItems

/-- `application.rs`: its 3 public items have different names. -/
theorem application_public_items : ([
    "Application", "object", "add"] : List String).Nodup := by
  decide

/-- `charts.rs`: its 7 public items have different names. -/
theorem charts_public_items : ([
    "ChartCache", "Chart", "object", "insert", "area_properties", "change_area", "add"] : List String).Nodup := by
  decide

/-- `details.rs`: its 14 public items have different names. -/
theorem details_public_items : ([
    "TagsOf", "tags", "comments", "headers", "sections", "guides", "fonts", "print_options", "PrintChoice",
    "print_choice", "properties", "empty_list", "add_empty_list", "add"] : List String).Nodup := by
  decide

/-- `diagrams.rs`: its 2 public items have different names. -/
theorem diagrams_public_items : ([
    "object", "from_text"] : List String).Nodup := by
  decide

/-- `drawn.rs`: its 1 public item has a name. -/
theorem drawn_public_items : ([
    "Several"] : List String).Nodup := by
  decide

/-- `host.rs`: its 15 public items have different names. -/
theorem host_public_items : ([
    "Host", "Appearance", "OpenRequest", "SaveRequest", "SaveRequest::file_kind", "SaveRequest::extension",
    "PictureRequest", "ShapePictureRequest", "ShowRequest", "PrintRequest", "VideoRequest", "VideoStatus",
    "Deck", "ShowState", "Show"] : List String).Nodup := by
  decide

/-- `languages.rs`: its 2 public items have different names. -/
theorem languages_public_items : ([
    "number", "tag"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 15 public items have different names. -/
theorem lib_public_items : ([
    "Member", "this", "common", "keep", "listed", "state", "mixed", "flag", "emu", "points", "count",
    "place_of", "place_of_value", "values_of", "PowerPoint::library"] : List String).Nodup := by
  decide

/-- `links.rs`: its 5 public items have different names. -/
theorem links_public_items : ([
    "LinkOf", "actions", "all", "shape_argument", "add"] : List String).Nodup := by
  decide

/-- `looks.rs`: its 5 public items have different names. -/
theorem looks_public_items : ([
    "background", "tones", "set_tones", "three_d", "add"] : List String).Nodup := by
  decide

/-- `masters.rs`: its 12 public items have different names. -/
theorem masters_public_items : ([
    "Design", "CustomLayout", "design", "designs", "master", "of_key", "layout", "Design::apply", "colors",
    "old_colors", "old_color", "add"] : List String).Nodup := by
  decide

/-- `memory.rs`: its 16 public items have different names. -/
theorem memory_public_items : ([
    "MemoryHost", "MemoryDeck", "MemoryHost::new", "MemoryHost::set_environment", "MemoryHost::add_deck",
    "MemoryHost::appearance", "MemoryHost::open_decks", "MemoryDeck::macros", "MemoryDeck::editor",
    "MemoryDeck::document", "MemoryDeck::set_answers", "MemoryDeck::take_questions",
    "MemoryDeck::take_requests", "MemoryDeck::run", "MemoryDeck::drive", "MemoryDeck::failure"] : List String).Nodup := by
  decide

/-- `parts.rs`: its 11 public items have different names. -/
theorem parts_public_items : ([
    "adjustments", "picture", "media", "connector", "placeholder", "object_format", "media_file", "sites",
    "placeholder_kind", "export", "add"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `place.rs`: its 25 public items have different names. -/
theorem place_public_items : ([
    "DeckPlace", "SheetKey", "SheetPlace", "SheetKey::find", "SheetKey::of", "DeckPlace::is",
    "DeckPlace::sheet", "DeckPlace::editor", "DeckPlace::read", "DeckPlace::edit", "DeckPlace::change",
    "DeckPlace::slide_count", "DeckPlace::theme", "DeckPlace::slide_key", "SheetPlace::app", "SheetPlace::is",
    "SheetPlace::find", "SheetPlace::view", "SheetPlace::slide", "SheetPlace::get", "SheetPlace::context",
    "SheetPlace::change", "SheetPlace::with_selection", "SheetPlace::with_selected", "SheetPlace::look"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `powerpoint.rs`: its 29 public items have different names. -/
theorem powerpoint_public_items : ([
    "PowerPoint", "State", "failed", "out_of_range", "not_found", "only_for", "Asked", "PowerPoint::new",
    "PowerPoint::host", "PowerPoint::command_bars", "PowerPoint::appearance", "PowerPoint::change_appearance",
    "PowerPoint::finish", "PowerPoint::end_steps", "PowerPoint::deck", "PowerPoint::active_deck",
    "PowerPoint::open_step", "PowerPoint::forget", "PowerPoint::raise", "PowerPoint::ask", "PowerPoint::notify",
    "PowerPoint::ask_listeners", "PowerPoint::has_listeners", "PowerPoint::presentation_object",
    "PowerPoint::slide_object", "PowerPoint::window_object", "PowerPoint::selection_object",
    "PowerPoint::show_object", "PowerPoint::shape_object"] : List String).Nodup := by
  decide

/-- `presentations.rs`: its 7 public items have different names. -/
theorem presentations_public_items : ([
    "PresentationObject", "all", "object", "read_file", "read_presentation", "apply_look", "add"] : List String).Nodup := by
  decide

/-- `project.rs`: its 3 public items have different names. -/
theorem project_public_items : ([
    "PowerPoint::application_of", "PowerPoint::macros_of", "home_of"] : List String).Nodup := by
  decide

/-- `range.rs`: its 8 public items have different names. -/
theorem range_public_items : ([
    "Shapes", "ShapeRange", "all", "of_shapes", "group_items", "paste", "connector_kind", "add"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `shapes.rs`: its 27 public items have different names. -/
theorem shapes_public_items : ([
    "ShapeOf", "Shape", "Area", "Area::to_emu", "Shape::new", "Shape::id", "Shape::get", "Shape::change_shape",
    "Shape::edit", "Shape::text_place", "Shape::frame", "Shape::laid", "Shape::set_frame", "Shape::area",
    "Shape::set_area", "Shape::has_text", "Shape::is_connector", "Shape::form", "Shape::kind", "ShapeLike",
    "drawn", "form_of", "copy", "names", "add_members", "to_points", "add"] : List String).Nodup := by
  decide

/-- `show.rs`: its 4 public items have different names. -/
theorem show_public_items : ([
    "settings", "window", "all", "add"] : List String).Nodup := by
  decide

/-- `slides.rs`: its 14 public items have different names. -/
theorem slides_public_items : ([
    "Slide", "SlideRange", "SlideLike", "all", "object", "range", "name_of", "export_all", "sheet_object",
    "add_sheet_members", "master_of", "follow_background", "background_style", "add"] : List String).Nodup := by
  decide

/-- `tables.rs`: its 5 public items have different names. -/
theorem tables_public_items : ([
    "object", "cell_frame", "set_area", "fill_of_style", "add"] : List String).Nodup := by
  decide

/-- `text.rs`: its 16 public items have different names. -/
theorem text_public_items : ([
    "TextRange", "frame", "effect", "TextRange::all", "TextRange::span", "TextRange::paragraphs_text",
    "TextRange::paragraphs_extent", "TextRange::links", "TextRange::of_selection", "TextRange::text",
    "TextRange::set_text", "TextRange::extent", "TextRange::with_selected", "date_field", "styles", "add"] : List String).Nodup := by
  decide

/-- `transition.rs`: its 8 public items have different names. -/
theorem transition_public_items : ([
    "object", "number_of", "kind_of", "time", "SoundOwner", "SoundEffect", "sound_of_file", "add"] : List String).Nodup := by
  decide

/-- `windows.rs`: its 4 public items have different names. -/
theorem windows_public_items : ([
    "window", "all", "selection", "add"] : List String).Nodup := by
  decide

/-- `animation/behaviors.rs`: its 2 public items have different names. -/
theorem animation_behaviors_public_items : ([
    "all", "add"] : List String).Nodup := by
  decide

/-- `animation/effect.rs`: its 14 public items have different names. -/
theorem animation_effect_public_items : ([
    "EffectPlace", "EffectPlace::new", "EffectPlace::get", "EffectPlace::change_list", "EffectPlace::change",
    "EffectPlace::shape", "EffectObject", "EffectObject::object", "timing", "set_reverse", "set_background",
    "level", "after_number", "add"] : List String).Nodup := by
  decide

/-- `animation/mod.rs`: its 3 public items have different names. -/
theorem animation_mod_public_items : ([
    "time_line", "clicks", "add"] : List String).Nodup := by
  decide

/-- `animation/settings.rs`: its 3 public items have different names. -/
theorem animation_settings_public_items : ([
    "settings", "play_settings", "add"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIPresentationAutomation.PublicItems
