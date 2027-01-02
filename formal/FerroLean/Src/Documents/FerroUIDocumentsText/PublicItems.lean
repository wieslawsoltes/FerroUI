/-!
  # FerroUI.Documents.Text: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.Documents.FerroUIDocumentsText.PublicItems

/-- `break_line.rs`: its 15 public items have different names. -/
theorem break_line_public_items : ([
    "Alignment", "TabAlign", "TabStop", "Hyphenator", "LineOptions", "LineOptions::new", "LineEnd", "PlacedTab",
    "Line", "Line::range", "stretches", "ShapedParagraph::is_hidden", "ShapedParagraph::break_line",
    "ShapedParagraph::break_lines", "ShapedParagraph::line_hyphen"] : List String).Nodup := by
  decide

/-- `fonts.rs`: its 13 public items have different names. -/
theorem fonts_public_items : ([
    "Face", "Face::covers", "TextContext", "TextContext::new", "TextContext::with", "TextContext::current",
    "TextContext::shaper", "TextContext::clear", "TextContext::has_family", "TextContext::face",
    "TextContext::fallback", "TextContext::style", "TextContext::line_metrics"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 8 items have different names. -/
theorem lib_items : ([
    "break_line", "correct", "fonts", "shape", "style", "symbols", "view", "tests"] : List String).Nodup := by
  decide

/-- `shape.rs`: its 21 public items have different names. -/
theorem shape_public_items : ([
    "InlineObject", "RunContent", "TabTo", "Run", "Kinsoku", "ParagraphSource", "ParagraphSource::new",
    "BreakKind", "ItemKind", "Item", "Opportunity", "ShapedParagraph", "TextContext::shape",
    "ShapedParagraph::len", "ShapedParagraph::is_empty", "ShapedParagraph::text", "ShapedParagraph::items",
    "ShapedParagraph::is_right_to_left", "ShapedParagraph::item_at", "ShapedParagraph::advance",
    "ShapedParagraph::min_width"] : List String).Nodup := by
  decide

/-- `style.rs`: its 11 public items have different names. -/
theorem style_public_items : ([
    "FontSlot", "FontSpec", "Caps", "RunStyle", "RunStyle::new", "SlotFont", "TextStyle", "TextStyle::style",
    "TextStyle::face", "TextStyle::size", "TextStyle::base_slot"] : List String).Nodup := by
  decide

/-- `symbols.rs`: its 2 public items have different names. -/
theorem symbols_public_items : ([
    "is_symbol_family", "symbol_to_unicode"] : List String).Nodup := by
  decide

/-- `view.rs`: its 15 public items have different names. -/
theorem view_public_items : ([
    "Hit", "VisualRun", "ShapedParagraph::visual_runs", "ShapedParagraph::hyphen_run",
    "ShapedParagraph::position", "ShapedParagraph::hit", "ShapedParagraph::selection",
    "ShapedParagraph::next_caret", "ShapedParagraph::previous_caret", "VisualRun::object", "VisualRun::unit",
    "VisualRun::place_of", "VisualRun::leader", "VisualRun::scale", "VisualRun::glyph_run"] : List String).Nodup := by
  decide

end FerroLean.Src.Documents.FerroUIDocumentsText.PublicItems
