/-!
  # FerroUI.OpenXml.Math: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXmlMath.PublicItems

/-- `lib.rs`: its 10 items have different names. -/
theorem lib_items : ([
    "alphabet", "edit", "font", "latex", "layout", "linear", "model", "operators", "position", "symbols"] : List String).Nodup := by
  decide

/-- `operators.rs`: its 8 public items have different names. -/
theorem operators_public_items : ([
    "Class", "class_of", "is_large", "is_integral", "closing", "space_width", "spacing", "is_sign_behind"] : List String).Nodup := by
  decide

/-- `position.rs`: its 21 public items have different names. -/
theorem position_public_items : ([
    "Step", "Position", "Position::new", "Position::at", "Position::inside", "Position::outside", "Selection",
    "Range", "Selection::is_empty", "Selection::range", "Range::is_empty", "is_mark", "Math::argument",
    "Math::argument_mut", "Math::object", "Math::object_mut", "Math::start", "Math::end", "Math::nearest",
    "Math::next", "Math::previous"] : List String).Nodup := by
  decide

/-- `symbols.rs`: its 5 public items have different names. -/
theorem symbols_public_items : ([
    "latex_character", "latex_name", "linear_character", "function", "is_upright_greek"] : List String).Nodup := by
  decide

/-- `edit/grid.rs`: its 5 public items have different names. -/
theorem edit_grid_public_items : ([
    "Math::grid_around", "Math::insert_row", "Math::insert_column", "Math::delete_row", "Math::delete_column"] : List String).Nodup := by
  decide

/-- `edit/mod.rs`: its 12 public items have different names. -/
theorem edit_mod_public_items : ([
    "Math::insert_items", "Math::insert_text", "Math::copy", "Math::delete", "Math::delete_before",
    "Math::delete_behind", "Math::split_equation", "Math::set_line_break", "Math::change_runs",
    "Math::set_style", "Math::set_normal_text", "Math::change_formats"] : List String).Nodup := by
  decide

/-- `edit/template.rs`: its 2 public items have different names. -/
theorem edit_template_public_items : ([
    "Template", "Math::insert_template"] : List String).Nodup := by
  decide

/-- `edit/typing.rs`: its 3 public items have different names. -/
theorem edit_typing_public_items : ([
    "Math::type_character", "Math::build_up", "Math::build_down"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `font/mod.rs`: its 26 public items have different names. -/
theorem font_mod_public_items : ([
    "MathContext", "TextKey", "TextGlyphs", "Extent", "Stretched", "MathFont", "MathContext::new",
    "MathContext::current", "MathContext::clear", "MathContext::font_name", "MathContext::font",
    "MathContext::text", "MathFont::constant", "MathFont::typeface", "MathFont::glyph", "MathFont::form",
    "MathFont::advance", "MathFont::extent", "MathFont::italics_correction", "MathFont::accent_attachment",
    "MathFont::is_extended_shape", "MathFont::kern", "MathFont::variants", "MathFont::has_no_pieces",
    "MathFont::stretch", "glyph_run"] : List String).Nodup := by
  decide

/-- `font/table.rs`: its 20 public items have different names. -/
theorem font_table_public_items : ([
    "Constant", "Corner", "Part", "MathTable", "MathTable::new", "MathTable::script_percents",
    "MathTable::display_operator_height", "MathTable::constant", "MathTable::degree_raise_percent",
    "MathTable::italics_correction", "MathTable::accent_attachment", "MathTable::is_extended_shape",
    "MathTable::kern", "MathTable::least_overlap", "MathTable::variants", "MathTable::assembly", "Substitutes",
    "Substitutes::new", "Substitutes::get", "small_table"] : List String).Nodup := by
  decide

/-- `latex/mod.rs`: its 4 public items have different names. -/
theorem latex_mod_public_items : ([
    "Argument::from_latex", "Argument::to_latex", "Math::from_latex", "Math::to_latex"] : List String).Nodup := by
  decide

/-- `latex/parse.rs`: its 1 public item has a name. -/
theorem latex_parse_public_items : ([
    "read"] : List String).Nodup := by
  decide

/-- `latex/pieces.rs`: its 8 public items have different names. -/
theorem latex_pieces_public_items : ([
    "Role", "Piece", "Piece::new", "Piece::object", "Piece::run", "fold", "scripted", "take_bracket"] : List String).Nodup := by
  decide

/-- `latex/write.rs`: its 1 public item has a name. -/
theorem latex_write_public_items : ([
    "write"] : List String).Nodup := by
  decide

/-- `layout/arrays.rs`: its 2 public items have different names. -/
theorem layout_arrays_public_items : ([
    "Engine::matrix", "Engine::equation_array"] : List String).Nodup := by
  decide

/-- `layout/caret.rs`: its 11 public items have different names. -/
theorem layout_caret_public_items : ([
    "Caret", "CaretRow", "Mark", "CaretRow::new", "CaretRow::add", "MathLayout::caret", "MathLayout::hit",
    "MathLayout::selection", "MathLayout::range", "MathLayout::above", "MathLayout::below"] : List String).Nodup := by
  decide

/-- `layout/draw.rs`: its 4 public items have different names. -/
theorem layout_draw_public_items : ([
    "Ink", "MathLayout::flatten", "MathLayout::scene", "MathLayout::draw"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `layout/engine.rs`: its 29 public items have different names. -/
theorem layout_engine_public_items : ([
    "Level", "Style", "Style::cramped", "Style::is_script", "Style::is_display", "Style::with", "Style::script",
    "Style::fraction", "Style::resized", "Engine", "Node", "Engine::new", "Engine::scaled", "Engine::constant",
    "Engine::axis", "Engine::format", "Engine::node", "Engine::argument", "Engine::in_argument",
    "Engine::enter", "Engine::glyph", "Engine::text", "Engine::character", "Engine::stretched",
    "Engine::centered", "Engine::upright", "Engine::level", "Engine::accent_glyph", "Engine::placeholder"] : List String).Nodup := by
  decide

/-- `layout/format.rs`: its 7 public items have different names. -/
theorem layout_format_public_items : ([
    "RunFormat", "RunFormat::new", "Formats", "DirectFormats", "LayoutOptions", "LayoutOptions::new", "is_top"] : List String).Nodup := by
  decide

/-- `layout/lines.rs`: its 3 public items have different names. -/
theorem layout_lines_public_items : ([
    "PlacedLine", "Engine::paragraph", "Engine::pieces"] : List String).Nodup := by
  decide

/-- `layout/marks.rs`: its 7 public items have different names. -/
theorem layout_marks_public_items : ([
    "combining", "Engine::accent", "Engine::bar", "Engine::group_character", "Engine::box_",
    "Engine::border_box", "Engine::phantom"] : List String).Nodup := by
  decide

/-- `layout/mod.rs`: its 6 public items have different names. -/
theorem layout_mod_public_items : ([
    "MathLayout", "MathLine", "MathContext::lay_out", "MathContext::lay_out_pieces", "MathLayout::height",
    "MathLayout::bounds"] : List String).Nodup := by
  decide

/-- `layout/objects.rs`: its 5 public items have different names. -/
theorem layout_objects_public_items : ([
    "Engine::object", "Engine::large_operator", "Engine::attach_limits", "fitted", "beside"] : List String).Nodup := by
  decide

/-- `layout/parts.rs`: its 14 public items have different names. -/
theorem layout_parts_public_items : ([
    "Letter", "Laid", "Placed", "Part", "RowMark", "Laid::space", "Laid::height", "Laid::full_width",
    "Laid::with_class", "Laid::add", "Laid::cover", "Laid::push", "Laid::bar", "Laid::raised"] : List String).Nodup := by
  decide

/-- `layout/row.rs`: its 11 public items have different names. -/
theorem layout_row_public_items : ([
    "AtomKind", "Atom", "Decoration", "Engine::row", "Engine::atoms", "Engine::assemble", "Neighbour",
    "Neighbour::of", "room_between", "resolve_classes", "class_of_argument"] : List String).Nodup := by
  decide

/-- `linear/mod.rs`: its 6 public items have different names. -/
theorem linear_mod_public_items : ([
    "Argument::from_linear", "Argument::to_linear", "Argument::depth", "Math::from_linear", "Math::to_linear",
    "build_up"] : List String).Nodup := by
  decide

/-- `linear/parse.rs`: its 8 public items have different names. -/
theorem linear_parse_public_items : ([
    "Parser", "is_sign", "is_prefix", "script_form", "Parser::new", "Parser::has_number", "Parser::all",
    "sign_is_special"] : List String).Nodup := by
  decide

/-- `linear/tokens.rs`: its 7 public items have different names. -/
theorem linear_tokens_public_items : ([
    "Sign", "Bracket", "Bracket::sign", "Token", "Tokens", "Tokens::read", "Tokens::of_items"] : List String).Nodup := by
  decide

/-- `linear/write.rs`: its 1 public item has a name. -/
theorem linear_write_public_items : ([
    "write"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `model/mod.rs`: its 56 public items have different names. -/
theorem model_mod_public_items : ([
    "Math", "Kept", "Argument", "Item", "Run", "RunProperties", "MathObject", "Kind", "Matrix", "ColumnGroup",
    "Role", "Names", "Kind::names", "Kind::role", "Kind::is_list", "Kind::is_hidden", "AccentProperties::sign",
    "DelimiterProperties::new", "DelimiterProperties::open_sign", "DelimiterProperties::close_sign",
    "DelimiterProperties::separator_sign", "GroupCharacterProperties::sign", "NaryProperties::sign",
    "MatrixSpacing::rows", "MatrixSpacing::columns", "EquationArrayProperties::rows", "Matrix::new",
    "Matrix::width", "Matrix::alignments", "Matrix::cell", "Matrix::argument", "MathObject::new",
    "MathObject::complete", "Run::new", "Run::upright", "Run::normal", "Run::length", "Run::joins",
    "Run::byte_at", "Run::split", "Item::length", "Item::object", "Item::is_line_break", "Argument::length",
    "Argument::is_empty", "Argument::item_at", "Argument::object_at", "Argument::object_at_mut",
    "Argument::character_at", "Argument::join", "Argument::split_at", "Argument::slice", "Argument::visit",
    "Argument::visit_mut", "Math::new", "Math::text"] : List String).Nodup := by
  decide

/-- `model/read.rs`: its 1 public item has a name. -/
theorem model_read_public_items : ([
    "Math::read"] : List String).Nodup := by
  decide

/-- `model/values.rs`: its 10 public items have different names. -/
theorem model_values_public_items : ([
    "Value", "element", "Sign", "Break", "Spacing", "Spacing::of", "name::take", "name::write",
    "MathDefaults::read", "MathDefaults::to_element"] : List String).Nodup := by
  decide

/-- `model/write.rs`: its 4 public items have different names. -/
theorem model_write_public_items : ([
    "Math::to_element", "Argument::write", "RunProperties::write", "MathObject::to_element"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIOpenXmlMath.PublicItems
