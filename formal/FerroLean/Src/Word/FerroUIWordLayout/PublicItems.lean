/-!
  # FerroUI.Word.Layout: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.Word.FerroUIWordLayout.PublicItems

/-- `context.rs`: its 14 public items have different names. -/
theorem context_public_items : ([
    "Markup", "Arrangement", "Arrangement::has_edges", "Arrangement::is_seamless", "Outlining", "Options",
    "Context::new", "Context::compatibility_mode", "Context::tick", "Context::keep", "Context::look",
    "Context::look_of", "Context::is_hyperlink", "Context::with_font"] : List String).Nodup := by
  decide

/-- `diagrams.rs`: its 8 public items have different names. -/
theorem diagrams_public_items : ([
    "DocumentDiagram", "EmptyPlace", "DocumentDiagram::text_size", "DocumentDiagram::hit",
    "DocumentDiagram::outlines", "DocumentDiagram::empty_places", "PagePainter::diagram",
    "PagePainter::complete_diagrams"] : List String).Nodup := by
  decide

/-- `exclusion.rs`: its 5 public items have different names. -/
theorem exclusion_public_items : ([
    "Exclusion::is_near", "Exclusions::reach_below", "Exclusions::gaps", "Exclusions::next_bottom",
    "Exclusions::last_bottom"] : List String).Nodup := by
  decide

/-- `figure.rs`: its 3 items for its own crate have different names. -/
theorem figure_public_items : ([
    "Stroke", "lay_out", "check_box"] : List String).Nodup := by
  decide

/-- `flow.rs`: its 5 public items have different names. -/
theorem flow_public_items : ([
    "Token::at", "ParagraphBox::starts", "ParagraphBox::boxes", "Flow::new", "Flow::run"] : List String).Nodup := by
  decide

/-- `headings.rs`: its 4 public items have different names. -/
theorem headings_public_items : ([
    "HeadingPlace", "HeadingPlace::mark", "Locator::headings", "Layout::is_shown"] : List String).Nodup := by
  decide

/-- `hyphens.rs`: its 3 public items have different names. -/
theorem hyphens_public_items : ([
    "Hyphens::new", "Hyphens::apply", "Ladder::add"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 22 items have different names. -/
theorem lib_public_items : ([
    "context", "diagrams", "exclusion", "figure", "flow", "headings", "hyphens", "lines", "locate", "math",
    "node", "objects", "page", "paint", "reading", "shape", "table", "tests", "texts", "turn", "units",
    "vml"] : List String).Nodup := by
  decide

/-- `lines.rs`: its 5 public items have different names. -/
theorem lines_public_items : ([
    "Metrics::space_before", "Metrics::space_after", "ParagraphNode::metrics", "LineBox::bottom",
    "Lines::width"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `locate.rs`: its 53 public items have different names. -/
theorem locate_public_items : ([
    "Patch", "Patch::bounds", "Patch::contains", "Patch::turns", "Caret", "Caret::along", "ObjectPlace",
    "TextHit", "EquationHit", "EquationPlace", "EquationPart", "EquationPlace::caret",
    "EquationPlace::selection", "EquationPlace::hit", "EquationPlace::beside", "EquationPlace::areas",
    "Reach", "TableEdge", "CellPlace", "Base::path", "Spot::cell", "Spot::float", "Spot::beside",
    "InkTouch", "Locator", "Layout::locator", "Locator::page_of", "Locator::caret", "Locator::column",
    "Locator::anchor_near", "Locator::hit", "Locator::selection", "Locator::text_lines", "Locator::line",
    "Locator::beside_line", "Locator::equation", "Locator::object", "Locator::inks_at",
    "Locator::story_area", "Locator::header", "Locator::cells", "Locator::rows", "Locator::table_edge",
    "Locator::grid", "Locator::page_start", "Locator::tables", "Locator::next", "Locator::previous",
    "Locator::next_word", "Locator::previous_word", "Locator::word", "Locator::sentence",
    "Locator::line_number"] : List String).Nodup := by
  decide

/-- `math.rs`: its 3 public items have different names. -/
theorem math_public_items : ([
    "MathBox::new", "MathBox::size", "MathBox::piece"] : List String).Nodup := by
  decide

/-- `node.rs`: its 17 public items have different names. -/
theorem node_public_items : ([
    "Node::paragraph", "ParagraphNode::paragraph", "ParagraphNode::props", "ParagraphNode::has_one_line",
    "ParagraphNode::forget", "TableNode::table", "RowNode::is_hidden", "Section::header", "Outline::is_of",
    "Outline::update", "Section::numbers_by_page", "Section::note_number", "ParagraphNode::fitted_height",
    "ParagraphNode::extras", "ParagraphNode::equation_width", "ParagraphNode::set_column",
    "ParagraphNode::shape"] : List String).Nodup := by
  decide

/-- `objects.rs`: its 7 public items have different names. -/
theorem objects_public_items : ([
    "SmallText::two_lines", "SmallText::level", "Inline::new", "FloatBox::matrix",
    "Context::drawing_height", "Place::cell", "Place::fixed"] : List String).Nodup := by
  decide

/-- `page.rs`: its 30 public items have different names. -/
theorem page_public_items : ([
    "Notes::count", "Notes::truncate", "Notes::height", "Notes::add", "StoryNodes::content",
    "Context::story", "PageEdge", "Part::matrix", "Layout", "Layout::new", "Layout::options",
    "Layout::version", "Layout::update", "Layout::is_complete", "Layout::math_fonts", "Layout::page_count",
    "Layout::line_count", "Layout::advance", "Layout::finish", "Layout::find_page", "Layout::made_pages",
    "Layout::page_blocks", "Layout::page_stamp", "Layout::page_number", "Layout::page_margins",
    "Layout::page_edge", "Layout::ensure_page_within", "Layout::ensure_page", "Layout::page_size",
    "Layout::text_width"] : List String).Nodup := by
  decide

/-- `reading.rs`: its 13 public items have different names. -/
theorem reading_public_items : ([
    "StoryReading", "StoryReading::story", "StoryReading::text", "StoryReading::offset",
    "StoryReading::position", "StoryReading::range", "StoryReading::objects", "StoryReading::tables",
    "TextLook", "Locator::version", "Locator::made_pages", "Locator::reading", "Locator::look"] : List String).Nodup := by
  decide

/-- `shape.rs`: its 10 public items have different names. -/
theorem shape_public_items : ([
    "Uses::any", "Uses::join", "Uses::same", "Shape::new", "Shape::is_for", "Shape::shown", "Shape::offset",
    "Shape::character", "Shape::look_at", "author_color"] : List String).Nodup := by
  decide

/-- `table.rs`: its 4 public items have different names. -/
theorem table_public_items : ([
    "Grid::width", "TableNode::grid", "TableBox::keeps_with_next", "Build::run"] : List String).Nodup := by
  decide

/-- `texts.rs`: its 2 public items have different names. -/
theorem texts_public_items : ([
    "ParagraphPlace", "Locator::paragraphs"] : List String).Nodup := by
  decide

/-- `turn.rs`: its 7 public items have different names. -/
theorem turn_public_items : ([
    "Turn::new", "Turn::matrix", "Turn::inward", "Turn::outward", "Turn::area_inward", "Turn::upright",
    "Turn::stands"] : List String).Nodup := by
  decide

/-- `units.rs`: its 5 items for its own crate have different names. -/
theorem units_public_items : ([
    "twips", "emu", "half_points", "points", "eighths"] : List String).Nodup := by
  decide

/-- `vml.rs`: its 3 public items have different names. -/
theorem vml_public_items : ([
    "Described::attr", "Described::part", "Described::child"] : List String).Nodup := by
  decide

/-- `paint/art.rs`: it has one item for its own crate. -/
theorem paint_art_public_items : ([
    "row"] : List String).Nodup := by
  decide

/-- `paint/chart.rs`: its 2 public items have different names. -/
theorem paint_chart_public_items : ([
    "DocumentChart", "PagePainter::draw_chart"] : List String).Nodup := by
  decide

/-- `paint/depict.rs`: its 7 public items have different names. -/
theorem paint_depict_public_items : ([
    "scene_bitmap", "bitmap_png", "PagePainter::drawing_scenes", "PagePainter::text_scene",
    "PagePainter::vector_png", "PagePainter::complete_vectors", "PagePainter::depict"] : List String).Nodup := by
  decide

/-- `paint/diagram.rs`: its 4 public items have different names. -/
theorem paint_diagram_public_items : ([
    "read_diagram", "write_diagram", "PagePainter::lay_out_diagram", "PagePainter::draw_diagram"] : List String).Nodup := by
  decide

/-- `paint/drawing.rs`: its 5 public items have different names. -/
theorem paint_drawing_public_items : ([
    "document_theme", "PagePainter::chart", "Sheet::drawing", "Sheet::picture_bullet", "Sheet::image"] : List String).Nodup := by
  decide

/-- `paint/effects.rs`: it has one public item. -/
theorem paint_effects_public_items : ([
    "Sheet::text_effects"] : List String).Nodup := by
  decide

/-- `paint/ink.rs`: its 18 public items have different names. -/
theorem paint_ink_public_items : ([
    "Ink::new", "Ink::render", "Ink::brush", "Ink::plain_brush", "Ink::letters", "Ink::snap",
    "Ink::rectangle", "Ink::ring", "Ink::fill", "Ink::horizontal", "Ink::pen", "Ink::line", "Ink::path",
    "Ink::underline", "Ink::border", "Ink::frame", "Ground::with", "Ground::readable"] : List String).Nodup := by
  decide

/-- `paint/mod.rs`: its 11 public items have different names. -/
theorem paint_mod_public_items : ([
    "PaintOptions", "Pale", "PagePainter", "PagePainter::border_row", "PagePainter::new",
    "PagePainter::images", "PagePainter::render_interface", "Sheet::floats", "Sheet::content",
    "Sheet::blocks", "Sheet::story"] : List String).Nodup := by
  decide

/-- `paint/page.rs`: its 4 public items have different names. -/
theorem paint_page_public_items : ([
    "Layout::paint", "Layout::ground", "Sheet::bullet", "Context::sign"] : List String).Nodup := by
  decide

/-- `paint/strokes.rs`: its 2 public items have different names. -/
theorem paint_strokes_public_items : ([
    "PagePainter::ink", "draw_stroke"] : List String).Nodup := by
  decide

/-- `paint/text.rs`: it has one public item. -/
theorem paint_text_public_items : ([
    "Sheet::paragraph"] : List String).Nodup := by
  decide

/-- `paint/upright.rs`: its 2 items for its own crate have different names. -/
theorem paint_upright_public_items : ([
    "glyphs", "Sheet::emphasis"] : List String).Nodup := by
  decide

/-- `paint/vml.rs`: its 2 items for its own crate have different names. -/
theorem paint_vml_public_items : ([
    "Sheet::vml", "Sheet::page_fill"] : List String).Nodup := by
  decide

end FerroLean.Src.Word.FerroUIWordLayout.PublicItems
