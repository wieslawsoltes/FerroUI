/-!
  # FerroUI.Word.Layout: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.Word.FerroUIWordLayout.PublicItems

/-- `context.rs`: its 13 public items have different names. -/
theorem context_public_items : ([
    "Markup", "Options", "Rgb", "Look", "Context", "Context::new", "Context::compatibility_mode",
    "Context::tick", "Context::keep", "Context::look", "Context::look_of", "Context::is_hyperlink",
    "Context::with_font"] : List String).Nodup := by
  decide

/-- `exclusion.rs`: its 8 public items have different names. -/
theorem exclusion_public_items : ([
    "FloatKey", "Exclusion", "Exclusion::is_near", "Exclusions", "Exclusions::reach_below", "Exclusions::gaps",
    "Exclusions::next_bottom", "Exclusions::last_bottom"] : List String).Nodup := by
  decide

/-- `flow.rs`: its 16 public items have different names. -/
theorem flow_public_items : ([
    "Token", "Inner", "Token::at", "Stop", "ParagraphBox", "ParagraphBox::starts", "ParagraphBox::boxes",
    "FragmentKind", "Fragment", "Content", "Loose", "Again", "Flowed", "Flow", "Flow::new", "Flow::run"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 15 items have different names. -/
theorem lib_items : ([
    "context", "exclusion", "flow", "lines", "locate", "math", "node", "objects", "page", "paint", "shape",
    "table", "tests", "units", "vml"] : List String).Nodup := by
  decide

/-- `lines.rs`: its 12 public items have different names. -/
theorem lines_public_items : ([
    "Spacing", "Metrics", "Metrics::space_before", "Metrics::space_after", "ParagraphNode::metrics", "LineBox",
    "LineBox::bottom", "Lines", "Lines::width", "Room", "lines", "widths"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `locate.rs`: its 45 public items have different names. -/
theorem locate_public_items : ([
    "Patch", "Patch::bounds", "Patch::contains", "Caret", "ObjectPlace", "TextHit", "EquationHit",
    "EquationPlace", "EquationPart", "EquationPlace::caret", "EquationPlace::selection", "EquationPlace::hit",
    "EquationPlace::beside", "EquationPlace::areas", "Reach", "TableEdge", "CellPlace", "Locator",
    "Layout::locator", "Locator::has", "Locator::page_of", "Locator::caret", "Locator::column",
    "Locator::anchor_near", "Locator::hit", "Locator::selection", "Locator::text_lines", "Locator::line",
    "Locator::beside_line", "Locator::equation", "Locator::object", "Locator::story_area", "Locator::header",
    "Locator::cells", "Locator::rows", "Locator::table_edge", "Locator::grid", "Locator::tables",
    "Locator::next", "Locator::previous", "Locator::next_word", "Locator::previous_word", "Locator::word",
    "Locator::sentence", "Locator::line_number"] : List String).Nodup := by
  decide

/-- `math.rs`: its 7 public items have different names. -/
theorem math_public_items : ([
    "math_context", "MathBox", "MathBox::new", "MathBox::size", "MathBox::piece", "stands_alone",
    "has_wide_equation"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `node.rs`: its 26 public items have different names. -/
theorem node_public_items : ([
    "Node", "Node::paragraph", "Label", "OpenField", "ParagraphNode", "Extras", "ParagraphNode::paragraph",
    "ParagraphNode::props", "ParagraphNode::forget", "TableNode", "TableNode::table", "RowNode",
    "RowNode::is_hidden", "CellNode", "Section", "Section::header", "Outline", "Kept", "Outline::is_of",
    "Outline::update", "is_removed", "ParagraphNode::fitted_height", "ParagraphNode::extras",
    "ParagraphNode::equation_width", "ParagraphNode::set_column", "ParagraphNode::shape"] : List String).Nodup := by
  decide

/-- `objects.rs`: its 17 public items have different names. -/
theorem objects_public_items : ([
    "Inline", "Piece", "RubyBox", "Inline::new", "FloatBox", "FloatContent", "Fit", "Context::drawing_height",
    "inline_rect", "rotation", "Area", "Place", "Place::cell", "Place::fixed", "Placed", "place", "exclusion"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `page.rs`: its 40 public items have different names. -/
theorem page_public_items : ([
    "Notes", "NoteBox", "Notes::count", "Notes::truncate", "Notes::height", "Notes::add", "StoryNodes",
    "StoryNodes::content", "stand_alone", "Context::story", "PageEdge", "PageStart", "Part", "Page", "PageAt",
    "Layout", "Layout::new", "Layout::options", "Layout::version", "Layout::update", "Layout::is_complete",
    "Layout::math_fonts", "Layout::page_count", "Layout::line_count", "Layout::advance", "Layout::finish",
    "Layout::find_page", "Layout::made_pages", "Layout::page_blocks", "Layout::page_stamp",
    "Layout::page_number", "Layout::page_margins", "Layout::page_edge", "Layout::ensure_page_within",
    "Layout::ensure_page", "Layout::parts", "Layout::places", "Layout::context", "Layout::page_size", "Stories"] : List String).Nodup := by
  decide

/-- `shape.rs`: its 17 public items have different names. -/
theorem shape_public_items : ([
    "Live", "Uses", "Uses::any", "Uses::join", "Uses::same", "styleref", "ShapeRun", "NoteAt", "FloatAt",
    "LabelShape", "Shape", "Shape::new", "Shape::is_for", "Shape::shown", "Shape::offset", "Shape::look_at",
    "author_color"] : List String).Nodup := by
  decide

/-- `table.rs`: its 11 public items have different names. -/
theorem table_public_items : ([
    "Grid", "Grid::width", "TableNode::grid", "RowsToken", "CellBox", "RowBox", "Edge", "TableBox",
    "TableBox::keeps_with_next", "Build", "Build::run"] : List String).Nodup := by
  decide

/-- `vml.rs`: its 16 public items have different names. -/
theorem vml_public_items : ([
    "Described", "Described::attr", "Described::part", "Described::child", "is_on", "fraction", "angle",
    "numbers", "pair", "length", "preset_name", "type_number", "geometry", "line_ends", "box_of_points",
    "body_of"] : List String).Nodup := by
  decide

/-- `paint/chart.rs`: its 3 public items have different names. -/
theorem paint_chart_public_items : ([
    "DocumentChart", "Sheet::chart", "Sheet::diagram"] : List String).Nodup := by
  decide

/-- `paint/drawing.rs`: its 12 public items have different names. -/
theorem paint_drawing_public_items : ([
    "Drawings", "DrawingScene", "BoxAt", "document_colors", "read_theme", "color_map", "Layout::boxes",
    "PagePainter::chart", "Sheet::drawing", "Sheet::text_box", "Sheet::picture_bullet", "Sheet::image"] : List String).Nodup := by
  decide

/-- `paint/effects.rs`: its 1 public item has a name. -/
theorem paint_effects_public_items : ([
    "Sheet::text_effects"] : List String).Nodup := by
  decide

/-- `paint/ink.rs`: its 17 public items have different names. -/
theorem paint_ink_public_items : ([
    "Ink", "Side", "Ink::new", "Ink::brush", "Ink::plain_brush", "Ink::snap", "Ink::rectangle", "Ink::fill",
    "Ink::horizontal", "Ink::pen", "Ink::line", "Ink::underline", "Ink::border", "Ink::frame", "Ground",
    "Ground::with", "Ground::readable"] : List String).Nodup := by
  decide

/-- `paint/mod.rs`: its 12 public items have different names. -/
theorem paint_mod_public_items : ([
    "PaintOptions", "Pale", "PagePainter", "PagePainter::new", "PagePainter::images",
    "PagePainter::render_interface", "Resources", "Sheet", "Sheet::floats", "Sheet::content", "Sheet::blocks",
    "Sheet::story"] : List String).Nodup := by
  decide

/-- `paint/page.rs`: its 5 public items have different names. -/
theorem paint_page_public_items : ([
    "Layout::paint", "Layout::sheet", "Sheet::bullet", "Sign", "Context::sign"] : List String).Nodup := by
  decide

/-- `paint/text.rs`: its 3 public items have different names. -/
theorem paint_text_public_items : ([
    "LinesScene", "Sheet::paragraph", "clipped"] : List String).Nodup := by
  decide

/-- `paint/vml.rs`: its 1 public item has a name. -/
theorem paint_vml_public_items : ([
    "Sheet::vml"] : List String).Nodup := by
  decide

end FerroLean.Src.Word.FerroUIWordLayout.PublicItems
