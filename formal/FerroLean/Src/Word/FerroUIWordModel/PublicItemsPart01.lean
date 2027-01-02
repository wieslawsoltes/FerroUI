/-!
  # FerroUI.Word.Model: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.Word.FerroUIWordModel.PublicItemsPart01

/-- `builtin.rs`: its 7 public items have different names. -/
theorem builtin_public_items : ([
    "table_style_names", "text_style_names", "builtin_style", "Styles::usual", "Styles::need",
    "Document::blank", "Document::empty_like"] : List String).Nodup := by
  decide

/-- `chars.rs`: its 2 public items have different names. -/
theorem chars_public_items : ([
    "is_break", "plain"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `content.rs`: its 78 public items have different names. -/
theorem content_public_items : ([
    "StoryId", "StoryKind", "Story", "Story::empty", "Story::visit_paragraphs", "Story::plain_text",
    "visit_paragraphs", "Block", "Block::paragraph", "Block::table", "Block::wrap", "Block::set_wrap", "Other",
    "Wrap", "WrapKind", "Wrap::new", "Wrap::chain", "Wrap::outside_in", "Wrap::hyperlink", "Wrap::control",
    "Wrap::revisions", "Hyperlink", "RevisionKind", "RevisionKind::removes", "Revision", "ControlLock",
    "ControlAppearance", "Control", "ControlKind", "ControlList", "ControlDate", "ControlCheck", "Paragraph",
    "Run", "Content", "Content::object", "Point", "PointKind", "PointKind::is_start", "TabAlignment", "TabBase",
    "BreakClear", "Object", "ValueKind", "Object::unit", "FieldMark", "Equation", "Equation::is_display",
    "Ruby", "Drawing", "HorizontalBase", "VerticalBase", "Place", "WrapSide", "TextWrap", "Anchor",
    "story_element", "element_story", "Paragraph::new", "Paragraph::len", "Paragraph::is_empty",
    "Paragraph::push_text", "Paragraph::push_units", "Paragraph::push_run", "Paragraph::push_object",
    "Paragraph::spans", "Paragraph::run_at", "Paragraph::object_at", "Paragraph::plain_text",
    "Paragraph::normalize", "same_wrap", "Table", "Row", "Cell", "Cell::empty", "Table::new",
    "Table::column_of", "Table::column_count"] : List String).Nodup := by
  decide

/-- `dates.rs`: its 8 public items have different names. -/
theorem dates_public_items : ([
    "DateTime", "DateNames", "English", "DateTime::from_seconds", "DateTime::seconds", "DateTime::parse",
    "DateTime::weekday", "DateTime::format"] : List String).Nodup := by
  decide

/-- `document.rs`: its 18 public items have different names. -/
theorem document_public_items : ([
    "Note", "Comment", "Document", "Document::body", "Document::story", "Document::stories",
    "Document::set_story", "Document::add_story", "Document::notes", "Document::comment", "Document::add_part",
    "Document::add_resource", "Document::add_picture", "Document::resource_data", "Document::package",
    "Document::package_mut", "Document::sections", "Document::section_at"] : List String).Nodup := by
  decide

/-- `fields.rs`: its 9 public items have different names. -/
theorem fields_public_items : ([
    "FieldCode", "FieldCode::parse", "FieldCode::argument", "FieldCode::has", "FieldCode::switch",
    "FieldCode::number_format", "FieldCode::number", "FieldCode::cased", "number_picture"] : List String).Nodup := by
  decide

/-- `formula.rs`: its 4 public items have different names. -/
theorem formula_public_items : ([
    "Names", "evaluate", "number_in", "cell_names"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 1 public item has a name. -/
theorem lib_public_items : ([
    "Str"] : List String).Nodup := by
  decide

/-- `macros.rs`: its 7 public items have different names. -/
theorem macros_public_items : ([
    "name::is_empty", "name::apply", "name::without", "name::clear", "name::common", "name::parse", "name::name"] : List String).Nodup := by
  decide

/-- `numbering.rs`: its 19 public items have different names. -/
theorem numbering_public_items : ([
    "ListKind", "LevelSuffix", "Level", "Level::new", "AbstractList", "LevelOverride", "List", "Numbering",
    "Numbering::is_empty", "Numbering::definitions", "Numbering::lists", "Numbering::definition",
    "Numbering::list", "Numbering::set_definition", "Numbering::set_list", "Numbering::add",
    "Numbering::add_list", "Numbering::definition_of", "Numbering::level"] : List String).Nodup := by
  decide

/-- `pattern.rs`: its 15 public items have different names. -/
theorem pattern_public_items : ([
    "PatternError", "Pattern", "Match", "is_space", "is_word", "fold", "quote", "Pattern::new",
    "Pattern::names", "Pattern::search", "NewPart", "new_parts", "escape_search", "sound", "stem"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `position.rs`: its 36 public items have different names. -/
theorem position_public_items : ([
    "Step", "Path", "Path::top", "Path::index", "Path::with_index", "Path::inside", "Path::table",
    "Path::at_depth", "Path::is_in", "Path::is_beside", "Path::common_table", "Position", "Position::new",
    "Position::with_offset", "TextRange", "TextRange::new", "TextRange::at", "TextRange::is_empty",
    "TextRange::in_paragraph", "Story::blocks_beside", "Story::block", "Story::paragraph", "Story::table",
    "Story::first", "Story::last", "Story::first_in", "Story::last_in", "Story::next", "Story::previous",
    "Story::paragraphs", "Story::nearest", "Story::valid", "Document::paragraph", "Document::start_of",
    "Document::end_of", "Document::text_of"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `resolve.rs`: its 28 public items have different names. -/
theorem resolve_public_items : ([
    "Resolver", "ParagraphFormat", "ParagraphFormat::cell", "CellFormat", "CellPlace", "Resolver::new",
    "Resolver::is_for", "Resolver::styles", "Resolver::numbering", "Resolver::settings", "Resolver::theme",
    "Resolver::paragraph_style", "Resolver::paragraph", "Resolver::run", "Resolver::number", "Resolver::table",
    "Resolver::cell", "Resolver::cell_of", "Resolver::paragraph_in", "Resolver::rgb", "Resolver::shade",
    "Resolver::font", "tint_and_shade", "borders_at", "ListCounters", "ListCounters::count",
    "ListCounters::label", "label"] : List String).Nodup := by
  decide

/-- `resources.rs`: its 6 public items have different names. -/
theorem resources_public_items : ([
    "Resource", "Resources", "Resources::add", "Resources::get", "Resources::of_attribute", "Resources::iter"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `settings.rs`: its 25 public items have different names. -/
theorem settings_public_items : ([
    "Settings", "ProtectionKind", "Protection", "Protection::with_password", "Protection::accepts",
    "Settings::value", "Settings::element", "Settings::math", "Settings::flag", "Settings::set",
    "Settings::set_value", "Settings::set_flag", "Settings::default_tab", "Settings::even_and_odd_headers",
    "Settings::mirror_margins", "Settings::track_revisions", "Settings::compatibility_mode",
    "Settings::compatibility", "Settings::compatibility_flag", "Settings::notes", "Settings::protection",
    "Settings::set_protection", "Settings::theme_font_languages", "Settings::color_mapping",
    "Settings::line_break_rules"] : List String).Nodup := by
  decide

/-- `styles.rs`: its 16 public items have different names. -/
theorem styles_public_items : ([
    "StyleKind", "StylePart", "Style", "Style::new", "Style::part", "Style::heading_level", "Styles",
    "Styles::iter", "Styles::is_empty", "Styles::get", "Styles::by_name", "Styles::set", "Styles::remove",
    "Styles::default_style", "Styles::chain", "Styles::free_id"] : List String).Nodup := by
  decide

/-- `theme.rs`: its 5 public items have different names. -/
theorem theme_public_items : ([
    "ThemeFonts", "Theme", "Theme::read", "Theme::color", "Theme::font"] : List String).Nodup := by
  decide

/-- `docx/drawing.rs`: its 8 public items have different names. -/
theorem docx_drawing_public_items : ([
    "drawing_attribute", "Document::diagram_shapes", "Drawing::from_element", "drawing_content", "VmlStyle",
    "VmlStyle::new", "VmlStyle::get", "VmlStyle::length"] : List String).Nodup := by
  decide

/-- `docx/fragment.rs`: its 2 public items have different names. -/
theorem docx_fragment_public_items : ([
    "RunProps::read", "RunProps::to_element"] : List String).Nodup := by
  decide

/-- `docx/mod.rs`: its 9 items have different names. -/
theorem docx_mod_items : ([
    "drawing", "fragment", "package", "parts", "props_read", "props_write", "read", "write", "W"] : List String).Nodup := by
  decide

/-- `docx/package.rs`: its 6 public items have different names. -/
theorem docx_package_public_items : ([
    "Source", "SaveOptions", "read_bytes", "read", "write_bytes", "write"] : List String).Nodup := by
  decide

/-- `docx/parts.rs`: its 8 public items have different names. -/
theorem docx_parts_public_items : ([
    "Context::styles", "Context::numbering", "Context::notes", "Context::comments", "PartWriter::styles",
    "PartWriter::numbering", "PartWriter::notes", "PartWriter::comments"] : List String).Nodup := by
  decide

/-- `docx/props_read.rs`: its 13 public items have different names. -/
theorem docx_props_read_public_items : ([
    "color_value", "border", "author", "revision_kind", "Context::run_props", "Context::mark_props",
    "Context::paragraph_props", "Context::section_props", "Context::table_props", "Context::row_props",
    "Context::cell_props", "Ends", "note_props"] : List String).Nodup := by
  decide

/-- `docx/props_write.rs`: its 15 public items have different names. -/
theorem docx_props_write_public_items : ([
    "revision_name", "PartWriter::color_element", "PartWriter::border", "PartWriter::start_author",
    "PartWriter::run_props", "PartWriter::run_props_element", "PartWriter::paragraph_props_content",
    "PartWriter::plain_paragraph_props", "PartWriter::paragraph_props", "PartWriter::note_props",
    "PartWriter::section_props", "PartWriter::table_props", "PartWriter::row_props",
    "PartWriter::row_props_element", "PartWriter::cell_props"] : List String).Nodup := by
  decide

/-- `docx/read.rs`: its 9 public items have different names. -/
theorem docx_read_public_items : ([
    "understands", "Interner", "Interner::get", "Context", "Context::new", "Context::add_story",
    "Context::story", "Context::header_story", "Context::read_element"] : List String).Nodup := by
  decide

/-- `docx/write.rs`: its 8 public items have different names. -/
theorem docx_write_public_items : ([
    "Names", "PartWriter", "PartWriter::new", "PartWriter::root", "PartWriter::next_annotation",
    "PartWriter::header_relationship", "PartWriter::element", "PartWriter::blocks"] : List String).Nodup := by
  decide

/-- `edit/arrange.rs`: its 9 public items have different names. -/
theorem edit_arrange_public_items : ([
    "Editor::reset_paragraphs", "Editor::change_outline", "Editor::move_paragraphs", "Editor::comment_here",
    "Editor::repeats_header", "Editor::unlink_fields", "Editor::select_similar", "Editor::select_style",
    "Editor::toggle_code"] : List String).Nodup := by
  decide

/-- `edit/case.rs`: its 3 public items have different names. -/
theorem edit_case_public_items : ([
    "Case", "Editor::change_case", "Editor::next_case"] : List String).Nodup := by
  decide

/-- `edit/chart.rs`: its 6 public items have different names. -/
theorem edit_chart_public_items : ([
    "Drawing::chart", "Drawing::chart_resource", "Document::chart_at", "Document::chart_workbook",
    "Editor::insert_chart", "Editor::set_chart"] : List String).Nodup := by
  decide

/-- `edit/comment.rs`: its 13 public items have different names. -/
theorem edit_comment_public_items : ([
    "Document::commented", "Document::thread_of", "Editor::can_comment", "Editor::add_comment", "Editor::reply",
    "Editor::comment_text", "Editor::set_comment_text", "Editor::set_comment_done", "Editor::delete_comment",
    "Editor::delete_all_comments", "Editor::place_of_comment", "Editor::go_to_comment", "Editor::word_at"] : List String).Nodup := by
  decide

/-- `edit/control.rs`: its 21 public items have different names. -/
theorem edit_control_public_items : ([
    "PlacedControl", "PlacedControl::is_same", "Control::placeholder_text", "Control::takes_text",
    "Document::control_at", "Document::controls_at", "Document::controls", "Editor::control",
    "Editor::insert_control", "Editor::change_control", "Editor::remove_control", "Editor::set_control_text",
    "Editor::choose_item", "Editor::set_control_date", "Editor::toggle_check", "Editor::select_placeholder",
    "Editor::leave_placeholder", "Editor::end_placeholder", "Editor::empty_control", "Editor::is_in_item",
    "Editor::repeat_item"] : List String).Nodup := by
  decide

/-- `edit/convert.rs`: its 9 public items have different names. -/
theorem edit_convert_public_items : ([
    "Separator", "SortKind", "SortKey", "Editor::sort", "Editor::sort_with", "Editor::text_to_table",
    "Editor::table_to_text", "Editor::set_drop_cap", "DropCapLook"] : List String).Nodup := by
  decide

/-- `edit/equation.rs`: its 7 public items have different names. -/
theorem edit_equation_public_items : ([
    "Document::equation_at", "Equation::with_format", "Editor::insert_equation", "Editor::set_equation",
    "Editor::interrupt_typing", "Editor::delete_equation", "Editor::isolate_equation"] : List String).Nodup := by
  decide

/-- `edit/fields.rs`: its 11 public items have different names. -/
theorem edit_fields_public_items : ([
    "Field", "Field::range", "Field::result", "Field::code_end", "Story::fields", "Story::fields_at",
    "Story::field_from", "Story::with_whole_fields", "Story::field_code", "Story::parsed_code", "field_piece"] : List String).Nodup := by
  decide

/-- `edit/find.rs`: its 11 public items have different names. -/
theorem edit_find_public_items : ([
    "Search", "Replacement", "Found", "Matches", "Search::new", "Search::is_empty", "Document::shown_stories",
    "Editor::matches", "Editor::find", "Editor::replace", "Editor::replace_all"] : List String).Nodup := by
  decide

end FerroLean.Src.Word.FerroUIWordModel.PublicItemsPart01
