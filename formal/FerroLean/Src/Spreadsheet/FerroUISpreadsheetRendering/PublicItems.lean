/-!
  # FerroUI.Spreadsheet.Rendering: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.Spreadsheet.FerroUISpreadsheetRendering.PublicItems

/-- `cache.rs`: its 24 public items have different names. -/
theorem cache_public_items : ([
    "CellFont", "Paint", "Line", "Line::is_none", "Appearance", "Appearance::has_borders", "Cache",
    "Cache::new", "Cache::images", "Cache::in_black_and_white", "Cache::normal_font", "Cache::colors",
    "Cache::scale", "Cache::digit_width", "Cache::unit", "Cache::prepare", "Cache::brush", "Cache::pen",
    "Cache::font", "Cache::color", "Cache::outside", "Cache::look", "Cache::changed_look", "run_style"] : List String).Nodup := by
  decide

/-- `canvas.rs`: its 8 public items have different names. -/
theorem canvas_public_items : ([
    "Canvas", "ImmediateCanvas", "ImmediateCanvas::new", "RecordingCanvas", "RecordingCanvas::new",
    "SceneCanvas", "SceneCanvas::new", "SceneCanvas::finish"] : List String).Nodup := by
  decide

/-- `changes.rs`: its 4 public items have different names. -/
theorem changes_public_items : ([
    "Changes", "Changes::new", "Changes::is_none", "Changes::touch"] : List String).Nodup := by
  decide

/-- `controls.rs`: its 9 public items have different names. -/
theorem controls_public_items : ([
    "ControlPart", "ControlView", "PaintedControl", "PaintedControl::hit", "PaintedControl::place_of",
    "PaintedControl::last_first_item", "PaintedControl::first_item_showing", "PaintedControl::moved_by", "paint"] : List String).Nodup := by
  decide

/-- `diagrams.rs`: its 10 public items have different names. -/
theorem diagrams_public_items : ([
    "lay_out_diagram", "PaintedDiagram", "PaintedDiagram::new", "PaintedDiagram::hit",
    "PaintedDiagram::shape_of", "PaintedDiagram::corners", "PaintedDiagram::with_node_moved", "ground_of",
    "Fitter::release_diagrams", "Fitter::complete_diagrams"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `drawings.rs`: its 26 public items have different names. -/
theorem drawings_public_items : ([
    "anchor_area", "anchor_at", "anchor_after", "DrawingPlace", "DrawingPlace::new", "DrawingPlace::local",
    "PaintedChart", "Painted", "DrawingInput", "DrawingLayer", "DrawingLayer::new", "DrawingLayer::follow",
    "DrawingLayer::paint", "DrawingLayer::set_edited", "DrawingLayer::slicer_view",
    "DrawingLayer::set_slicer_view", "DrawingLayer::control_view", "DrawingLayer::set_control_view",
    "DrawingLayer::text_color", "DrawingLayer::paint_chart", "DrawingLayer::lay_out_diagram",
    "DrawingLayer::paint_diagram", "DrawingLayer::draw", "margin", "places", "cells_under"] : List String).Nodup := by
  decide

/-- `fit.rs`: its 10 public items have different names. -/
theorem fit_public_items : ([
    "Fitter", "Fitter::new", "Fitter::text_context", "Fitter::scale", "Fitter::fit_new_rows",
    "Fitter::fit_rows", "Fitter::auto_fit_rows", "Fitter::auto_fit_columns", "Fitter::fit_pivot",
    "Fitter::keep_drawings"] : List String).Nodup := by
  decide

/-- `headings.rs`: its 3 public items have different names. -/
theorem headings_public_items : ([
    "HeadingState", "states", "draw_headings"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `layout.rs`: its 29 public items have different names. -/
theorem layout_public_items : ([
    "Track", "Track::new", "Track::with_gaps", "Track::without_gap", "Track::has_gaps", "Track::length",
    "Track::after", "Track::start", "Track::end_of", "Track::size", "Track::at", "Track::end", "Track::count",
    "Track::next_visible", "Track::previous_visible", "Track::span", "Scale", "Scale::pixels", "Scale::unit",
    "Scale::column_pixels", "Scale::column_width", "Scale::shown_width", "Scale::width_of_shown", "SheetLayout",
    "SheetLayout::new", "SheetLayout::of_chart", "SheetLayout::with_gaps", "SheetLayout::pixels",
    "SheetLayout::cell_at"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 21 items have different names. -/
theorem lib_items : ([
    "cache", "canvas", "changes", "controls", "diagrams", "drawings", "fit", "headings", "layout", "outline",
    "overlay", "pages", "paint", "pivot_charts", "scene", "shapes", "slicers", "testing", "text", "theme",
    "view"] : List String).Nodup := by
  decide

/-- `outline.rs`: its 2 public items have different names. -/
theorem outline_public_items : ([
    "ViewLayout::group_at", "draw"] : List String).Nodup := by
  decide

/-- `overlay.rs`: its 4 public items have different names. -/
theorem overlay_public_items : ([
    "Frame", "Overlay", "fill_handle", "Overlay::draw"] : List String).Nodup := by
  decide

/-- `pivot_charts.rs`: its 2 public items have different names. -/
theorem pivot_charts_public_items : ([
    "follow_pivot_tables", "refresh_charts"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `scene.rs`: its 33 public items have different names. -/
theorem scene_public_items : ([
    "block", "Work", "SceneView", "SheetScene", "SheetScene::new", "SheetScene::root", "SheetScene::cache",
    "SheetScene::set_cache", "SheetScene::set_drawings", "SheetScene::set_problem_rules", "SheetScene::view",
    "SheetScene::settings", "SheetScene::set_workbook", "SheetScene::page_breaks", "SheetScene::page_edge_at",
    "SheetScene::move_page_edge", "SheetScene::page_header_at", "SheetScene::set_view",
    "SheetScene::set_overlay", "SheetScene::overlay", "SheetScene::is_chart", "SheetScene::update",
    "SheetScene::drawing_at", "SheetScene::drawing_places", "SheetScene::painted", "SheetScene::slicer_view",
    "SheetScene::set_slicer_view", "SheetScene::control_view", "SheetScene::set_control_view",
    "SheetScene::set_edited_drawing", "SheetScene::text_color", "SheetScene::prefetch", "SheetScene::to_sheet"] : List String).Nodup := by
  decide

/-- `shapes.rs`: its 8 public items have different names. -/
theorem shapes_public_items : ([
    "Outline", "Outline::new", "Outline::polygon", "Outline::line", "Outline::circle", "Outline::slice",
    "Outline::rounded", "Outline::finish"] : List String).Nodup := by
  decide

/-- `slicers.rs`: its 21 public items have different names. -/
theorem slicers_public_items : ([
    "SlicerPart", "SlicerView", "PaintedSlicer", "PaintedSlicer::hit", "PaintedSlicer::button",
    "PaintedSlicer::header_button", "PaintedSlicer::button_size", "PaintedSlicer::width_for",
    "PaintedSlicer::is_filtered", "PaintedSlicer::last_row", "PaintedSlicer::row_after",
    "PaintedSlicer::row_showing", "SlicerButtonColors", "SlicerColors", "slicer_styles", "SlicerColors::of",
    "draw_text", "pen", "draw_box", "paint", "is_same_slicer"] : List String).Nodup := by
  decide

/-- `text.rs`: its 16 public items have different names. -/
theorem text_public_items : ([
    "Glyphs", "Glyphs::is_empty", "Glyphs::draw", "Glyphs::add_plain", "Part", "TextBlock", "CellText",
    "TextOptions", "reads_from_right", "Cache::plain_width", "Cache::text", "Side", "CellText::width",
    "CellText::height", "CellText::line_count", "CellText::place"] : List String).Nodup := by
  decide

/-- `theme.rs`: its 1 public item has a name. -/
theorem theme_public_items : ([
    "Colors"] : List String).Nodup := by
  decide

/-- `view.rs`: its 22 public items have different names. -/
theorem view_public_items : ([
    "ViewOptions", "Band", "Band::visible", "Band::place", "Hit", "ViewLayout", "ViewLayout::new",
    "ViewLayout::unit", "ViewLayout::to_view", "ViewLayout::to_pixels", "ViewLayout::panes",
    "ViewLayout::visible", "ViewLayout::pane_at", "ViewLayout::split_line_at", "ViewLayout::scrolled",
    "ViewLayout::single", "ViewLayout::place", "ViewLayout::piece", "ViewLayout::cells_at", "ViewLayout::hit",
    "ViewLayout::scroll_to", "ViewLayout::page"] : List String).Nodup := by
  decide

/-- `pages/breaks.rs`: its 4 public items have different names. -/
theorem pages_breaks_public_items : ([
    "PageBreaks::draw", "PageBreaks::edge_at", "PageBreaks::ranges", "draw_words"] : List String).Nodup := by
  decide

/-- `pages/extent.rs`: its 1 public item has a name. -/
theorem pages_extent_public_items : ([
    "printed_range"] : List String).Nodup := by
  decide

/-- `pages/grid.rs`: its 5 public items have different names. -/
theorem pages_grid_public_items : ([
    "PageInput", "PageGrid::place", "PageGrid::draw_paper", "PageGrid::draw_over", "PageGrid::header_at"] : List String).Nodup := by
  decide

/-- `pages/header.rs`: its 5 public items have different names. -/
theorem pages_header_public_items : ([
    "Facts", "Texts", "parse", "Band", "draw"] : List String).Nodup := by
  decide

/-- `pages/mod.rs`: its 12 public items have different names. -/
theorem pages_mod_public_items : ([
    "PrintedSheet", "PrintedSheet::new", "PageOptions", "PageContent", "SheetPage", "Pages", "Pages::new",
    "Pages::count", "Pages::page", "Pages::scale_of", "Pages::with_vector_reader", "Pages::draw"] : List String).Nodup := by
  decide

/-- `pages/notes.rs`: its 3 public items have different names. -/
theorem pages_notes_public_items : ([
    "split", "draw_list", "draw_notes"] : List String).Nodup := by
  decide

/-- `pages/plan.rs`: its 24 public items have different names. -/
theorem pages_plan_public_items : ([
    "Part", "paper", "inner", "Part::new", "Part::headings", "Part::strips", "Part::split", "Part::percent",
    "Headers", "Known", "Known::ranges", "Known::draw_headers", "PageBand", "PageArea", "PageBreaks",
    "PageEdge", "PageEdge::is_rows", "PageGrid", "PagePlanner", "PagePlanner::new", "PagePlanner::breaks",
    "PagePlanner::grid", "PagePlanner::move_edge", "PagePlanner::draw_headers"] : List String).Nodup := by
  decide

/-- `paint/borders.rs`: its 1 public item has a name. -/
theorem paint_borders_public_items : ([
    "Tile::draw_borders"] : List String).Nodup := by
  decide

/-- `paint/conditional.rs`: its 2 public items have different names. -/
theorem paint_conditional_public_items : ([
    "Tile::draw_bars", "Tile::draw_icons"] : List String).Nodup := by
  decide

/-- `paint/fills.rs`: its 2 public items have different names. -/
theorem paint_fills_public_items : ([
    "Tile::draw_grid", "Tile::draw_fills"] : List String).Nodup := by
  decide

/-- `paint/icons.rs`: its 2 public items have different names. -/
theorem paint_icons_public_items : ([
    "IconPart", "draw_icon"] : List String).Nodup := by
  decide

/-- `paint/marks.rs`: its 3 public items have different names. -/
theorem paint_marks_public_items : ([
    "filter_button", "expand_button", "Tile::draw_marks"] : List String).Nodup := by
  decide

/-- `paint/mod.rs`: its 8 public items have different names. -/
theorem paint_mod_public_items : ([
    "PaintOptions", "SheetPainter", "SheetPainter::new", "SheetPainter::with_problems",
    "SheetPainter::with_options", "SheetPainter::options", "SheetPainter::paint", "SheetPainter::line"] : List String).Nodup := by
  decide

/-- `paint/sparklines.rs`: its 1 public item has a name. -/
theorem paint_sparklines_public_items : ([
    "Tile::draw_sparklines"] : List String).Nodup := by
  decide

/-- `paint/texts.rs`: its 8 public items have different names. -/
theorem paint_texts_public_items : ([
    "Texts", "Texts::draw_paper", "Texts::draw", "SheetPainter::wraps", "SheetPainter::icon_room",
    "SheetPainter::fitted_height", "SheetPainter::fitted_width", "Tile::texts"] : List String).Nodup := by
  decide

end FerroLean.Src.Spreadsheet.FerroUISpreadsheetRendering.PublicItems
