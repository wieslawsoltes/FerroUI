/-!
  # FerroUI.Word.Model: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.Word.FerroUIWordModel.PublicItemsPart01

/-- `binding.rs`: its 9 public items have different names. -/
theorem binding_public_items : ([
    "DataBinding", "Document::bound_value", "Control::binding", "Control::set_binding", "Control::property",
    "DocumentProperty", "DocumentProperty::title", "DocumentProperty::binding", "DocumentProperty::kind"] : List String).Nodup := by
  decide

/-- `builtin.rs`: its 7 public items have different names. -/
theorem builtin_public_items : ([
    "table_style_names", "text_style_names", "builtin_style", "Styles::usual", "Styles::need",
    "Document::blank", "Document::empty_like"] : List String).Nodup := by
  decide

/-- `chars.rs`: its 2 public items have different names. -/
theorem chars_public_items : ([
    "is_break", "plain"] : List String).Nodup := by
  decide

/-- `cite.rs`: its 14 public items have different names. -/
theorem cite_public_items : ([
    "CitationStyle", "CitationStyle::name", "CitationStyle::is_numbered", "CitedItem", "Citation",
    "Citation::new", "Citation::parse", "Citation::to_code", "Piece", "Line", "Line::text",
    "Sources::entry", "Sources::entries", "Sources::citation"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `content.rs`: its 71 public items have different names. -/
theorem content_public_items : ([
    "StoryId", "StoryKind", "Story", "Story::empty", "Story::visit_paragraphs", "Story::plain_text",
    "visit_paragraphs", "Block", "Block::paragraph", "Block::table", "Block::wrap", "Block::set_wrap",
    "Other", "Wrap", "WrapKind", "Wrap::new", "Wrap::chain", "Wrap::outside_in", "Wrap::hyperlink",
    "Wrap::control", "Wrap::revisions", "Hyperlink", "RevisionKind", "RevisionKind::removes", "Revision",
    "Control", "ControlKind", "ControlList", "ControlDate", "ControlCheck", "Paragraph", "Run", "Content",
    "Content::object", "Point", "PointKind", "PointKind::is_start", "Object", "Object::unit", "FieldMark",
    "Equation", "Equation::is_display", "Ruby", "Drawing", "Place", "TextWrap", "Anchor", "story_element",
    "element_story", "Paragraph::new", "Paragraph::len", "Paragraph::is_empty", "Paragraph::push_text",
    "Paragraph::push_units", "Paragraph::push_run", "Paragraph::push_object", "Paragraph::spans",
    "Paragraph::run_at", "Paragraph::object_at", "Paragraph::plain_text", "Paragraph::normalize",
    "same_wrap", "Table", "Row", "Cell", "Cell::empty", "CellSpan", "Table::new", "Table::column_of",
    "Table::column_count", "Table::spans"] : List String).Nodup := by
  decide

/-- `data_parts.rs`: its 2 public items have different names. -/
theorem data_parts_public_items : ([
    "DataPart", "Document::data_parts"] : List String).Nodup := by
  decide

/-- `dates.rs`: its 8 public items have different names. -/
theorem dates_public_items : ([
    "DateTime", "DateNames", "English", "DateTime::from_seconds", "DateTime::seconds", "DateTime::parse",
    "DateTime::weekday", "DateTime::format"] : List String).Nodup := by
  decide

/-- `depict.rs`: its 5 public items have different names. -/
theorem depict_public_items : ([
    "Depiction", "Document::drawings_without_words", "Document::vectors_without_pixels",
    "Document::set_pixels", "Document::depict"] : List String).Nodup := by
  decide

/-- `document.rs`: its 18 public items have different names. -/
theorem document_public_items : ([
    "Note", "Comment", "Document", "Document::body", "Document::story", "Document::stories",
    "Document::set_story", "Document::add_story", "Document::notes", "Document::comment",
    "Document::add_part", "Document::add_resource", "Document::add_picture", "Document::resource_data",
    "Document::package", "Document::package_mut", "Document::sections", "Document::section_at"] : List String).Nodup := by
  decide

/-- `exchange.rs`: its 13 items for its own crate have different names. -/
theorem exchange_public_items : ([
    "leave_out_styles", "need_separators", "Beside", "Beside::new", "beside_style", "cell_look",
    "column_edges", "ruby", "PictureInfo", "picture_info", "bitmap_file", "placeable_metafile", "gif_to_png"] : List String).Nodup := by
  decide

/-- `fields.rs`: its 9 public items have different names. -/
theorem fields_public_items : ([
    "FieldCode", "FieldCode::parse", "FieldCode::argument", "FieldCode::has", "FieldCode::switch",
    "FieldCode::number_format", "FieldCode::number", "FieldCode::cased", "number_picture"] : List String).Nodup := by
  decide

/-- `figures.rs`: its 7 items for its own crate have different names. -/
theorem figures_public_items : ([
    "Figure", "FigureKind", "Shape", "set_direction", "TextLine", "Line", "figures"] : List String).Nodup := by
  decide

/-- `files.rs`: its 9 public items have different names. -/
theorem files_public_items : ([
    "FileFormat", "FileFormat::name", "FileFormat::extensions", "FileFormat::media_type",
    "FileFormat::of_path", "FileFormat::keeps_all", "FileFormat::write", "read", "text"] : List String).Nodup := by
  decide

/-- `formula.rs`: its 4 items for its own crate have different names. -/
theorem formula_public_items : ([
    "Names", "evaluate", "number_in", "cell_names"] : List String).Nodup := by
  decide

/-- `lib.rs`: it has one public item. -/
theorem lib_public_items : ([
    "Str"] : List String).Nodup := by
  decide

/-- `macros.rs`: its 2 items have different names. -/
theorem macros_public_items : ([
    "properties", "named"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `merge.rs`: its 33 public items have different names. -/
theorem merge_public_items : ([
    "MergeKind", "MergeKind::title", "MergeData", "MergeData::from_rows", "MergeData::from_text",
    "MergeData::from_bytes", "MergeData::from_document", "MergeData::to_csv", "MergeData::column",
    "MergeData::cell", "AddressParts", "AddressParts::of", "AddressParts::column",
    "AddressParts::set_column", "MergeQuestion", "Merge", "Merge::new", "Merge::len", "Merge::is_empty",
    "Merge::value", "Merge::part", "Merge::address", "Merge::greeting", "CountryLine", "NameForm",
    "NameForm::example", "AddressFormat", "AddressFormat::to_code", "GreetingFormat",
    "GreetingFormat::to_code", "MergeSettings", "Settings::merge", "Settings::set_merge"] : List String).Nodup := by
  decide

/-- `numbering.rs`: its 17 public items have different names. -/
theorem numbering_public_items : ([
    "Level", "Level::new", "AbstractList", "LevelOverride", "List", "Numbering", "Numbering::is_empty",
    "Numbering::definitions", "Numbering::lists", "Numbering::definition", "Numbering::list",
    "Numbering::set_definition", "Numbering::set_list", "Numbering::add", "Numbering::add_list",
    "Numbering::definition_of", "Numbering::level"] : List String).Nodup := by
  decide

/-- `numbers.rs`: its 3 public items have different names. -/
theorem numbers_public_items : ([
    "format", "roman", "words"] : List String).Nodup := by
  decide

/-- `outline.rs`: its 5 public items have different names. -/
theorem outline_public_items : ([
    "Outline::of_geometry", "Outline::of_path", "Outline::of_numbers", "Outline::numbers",
    "Outline::to_geometry"] : List String).Nodup := by
  decide

/-- `pattern.rs`: its 5 public items have different names. -/
theorem pattern_public_items : ([
    "PatternError", "Pattern::new", "Pattern::names", "Pattern::search", "escape_search"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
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

/-- `resolve.rs`: its 29 public items have different names. -/
theorem resolve_public_items : ([
    "Resolver", "ParagraphFormat", "ParagraphFormat::cell", "CellFormat", "CellPlace", "Resolver::new",
    "Resolver::is_for", "Resolver::styles", "Resolver::numbering", "Resolver::settings", "Resolver::theme",
    "Resolver::paragraph_style", "Resolver::paragraph", "Resolver::outlined", "Resolver::run",
    "Resolver::number", "Resolver::table", "Resolver::cell", "Resolver::cell_of", "Resolver::paragraph_in",
    "Resolver::rgb", "Resolver::shade", "Resolver::font", "tint_and_shade", "borders_at", "ListCounters",
    "ListCounters::count", "ListCounters::label", "label"] : List String).Nodup := by
  decide

/-- `resources.rs`: its 6 public items have different names. -/
theorem resources_public_items : ([
    "Resource", "Resources", "Resources::add", "Resources::get", "Resources::of_attribute",
    "Resources::iter"] : List String).Nodup := by
  decide

/-- `settings.rs`: its 24 public items have different names. -/
theorem settings_public_items : ([
    "Settings", "Protection", "Protection::with_password", "Protection::accepts", "Settings::value",
    "Settings::element", "Settings::math", "Settings::flag", "Settings::set", "Settings::set_value",
    "Settings::set_flag", "Settings::default_tab", "Settings::even_and_odd_headers",
    "Settings::mirror_margins", "Settings::track_revisions", "Settings::compatibility_mode",
    "Settings::compatibility", "Settings::compatibility_flag", "Settings::notes", "Settings::protection",
    "Settings::set_protection", "Settings::theme_font_languages", "Settings::color_mapping",
    "Settings::line_break_rules"] : List String).Nodup := by
  decide

/-- `sources.rs`: its 29 public items have different names. -/
theorem sources_public_items : ([
    "SourceKind::title", "SourceKind::author_role", "SourceKind::other_roles", "SourceKind::fields",
    "SourceKind::more_fields", "source_field_title", "Person", "Contributors", "Contributors::is_empty",
    "Contributors::parse", "Contributors::to_text", "CitedSource", "CitedSource::new", "CitedSource::tag",
    "CitedSource::kind", "CitedSource::set_kind", "CitedSource::get", "CitedSource::set",
    "CitedSource::contributors", "CitedSource::set_contributors", "CitedSource::creators",
    "CitedSource::title", "CitedSource::summary", "Sources", "Sources::get", "Sources::free_tag",
    "Sources::put", "Document::sources", "Document::set_sources"] : List String).Nodup := by
  decide

/-- `styles.rs`: its 18 public items have different names. -/
theorem styles_public_items : ([
    "StylePart", "StylePart::apply_over", "Style", "Style::new", "Style::part", "Style::part_mut",
    "Style::heading_level", "Styles", "Styles::iter", "Styles::is_empty", "Styles::get", "Styles::by_name",
    "Styles::table_part", "Styles::set", "Styles::remove", "Styles::default_style", "Styles::chain",
    "Styles::free_id"] : List String).Nodup := by
  decide

/-- `theme.rs`: its 5 public items have different names. -/
theorem theme_public_items : ([
    "ThemeFonts", "Theme", "Theme::read", "Theme::color", "Theme::font"] : List String).Nodup := by
  decide

/-- `docx/drawing.rs`: its 7 public items have different names. -/
theorem docx_drawing_public_items : ([
    "Document::diagram_shapes", "Drawing::from_element", "drawing_content", "VmlStyle", "VmlStyle::new",
    "VmlStyle::get", "VmlStyle::length"] : List String).Nodup := by
  decide

/-- `docx/fragment.rs`: its 2 public items have different names. -/
theorem docx_fragment_public_items : ([
    "RunProps::read", "RunProps::to_element"] : List String).Nodup := by
  decide

/-- `docx/mod.rs`: its 9 items have different names. -/
theorem docx_mod_public_items : ([
    "drawing", "fragment", "package", "parts", "props_read", "props_write", "read", "write", "W"] : List String).Nodup := by
  decide

/-- `docx/package.rs`: its 9 public items have different names. -/
theorem docx_package_public_items : ([
    "Source", "DocumentKind", "DocumentKind::has_macros", "SaveOptions", "read_bytes", "read",
    "write_bytes", "write", "Document::is_signed"] : List String).Nodup := by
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

/-- `edit/arrange.rs`: its 12 public items have different names. -/
theorem edit_arrange_public_items : ([
    "Editor::reset_paragraphs", "Editor::set_outline", "Editor::change_outline",
    "Editor::change_shown_outline", "Editor::move_paragraphs", "Editor::move_shown_paragraphs",
    "Editor::comment_here", "Editor::repeats_header", "Editor::unlink_fields", "Editor::select_similar",
    "Editor::select_style", "Editor::toggle_code"] : List String).Nodup := by
  decide

end FerroLean.Src.Word.FerroUIWordModel.PublicItemsPart01
