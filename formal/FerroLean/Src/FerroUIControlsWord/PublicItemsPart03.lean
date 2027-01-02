/-!
  # FerroUI.Controls.Word: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.FerroUIControlsWord.PublicItemsPart03

/-- `flyouts/charts.rs`: its 8 items for its own crate have different names. -/
theorem flyouts_charts_public_items : ([
    "insert_gallery", "kind_gallery", "layout_gallery", "style_gallery", "color_gallery", "elements",
    "parts", "series_kinds"] : List String).Nodup := by
  decide

/-- `flyouts/diagrams.rs`: its 7 items for its own crate have different names. -/
theorem flyouts_diagrams_public_items : ([
    "insert_gallery", "layout_gallery", "style_gallery", "color_gallery", "nodes", "branches", "menu"] : List String).Nodup := by
  decide

/-- `flyouts/draw.rs`: its 2 items for its own crate have different names. -/
theorem flyouts_draw_public_items : ([
    "pen_flyout", "erasers"] : List String).Nodup := by
  decide

/-- `flyouts/gallery.rs`: its 22 public items have different names. -/
theorem flyouts_gallery_public_items : ([
    "Choice::new", "Gallery::new", "Gallery::part", "Gallery::labels", "Gallery::selected", "Gallery::rows",
    "Gallery::row", "Gallery::more", "Gallery::without_preview", "Gallery::after", "Gallery::control",
    "FlyoutRow", "FlyoutChoices", "FlyoutChoices::groups", "FlyoutChoices::count",
    "FlyoutChoices::tile_size", "FlyoutChoices::labels", "FlyoutChoices::selected", "FlyoutChoices::rows",
    "FlyoutChoices::pick_row", "FlyoutChoices::preview", "FlyoutChoices::pick"] : List String).Nodup := by
  decide

/-- `flyouts/mailings.rs`: its 5 items for its own crate have different names. -/
theorem flyouts_mailings_public_items : ([
    "kinds", "recipients", "fields", "rules", "endings"] : List String).Nodup := by
  decide

/-- `flyouts/menus.rs`: its 3 public items have different names. -/
theorem flyouts_menus_public_items : ([
    "F::is_menu", "WordEditor::is_flyout_enabled", "WordEditor::is_flyout_enabled_for"] : List String).Nodup := by
  decide

/-- `flyouts/mod.rs`: its 8 public items have different names. -/
theorem flyouts_mod_public_items : ([
    "WordFlyout::from_name", "WordFlyout::is_palette", "WordEditor::flyout_choices",
    "WordEditor::flyout_content", "WordEditor::flyout", "WordEditor::last_color",
    "WordEditor::last_color_shown", "WordEditor::apply_last_color"] : List String).Nodup := by
  decide

/-- `flyouts/objects.rs`: its 12 items for its own crate have different names. -/
theorem flyouts_objects_public_items : ([
    "position_gallery", "style_gallery", "effect_gallery", "set_fill", "set_outline", "fill_palette",
    "outline_flyout", "shape_picker", "picture_style_gallery", "correction_gallery", "recolor_gallery",
    "transparency_gallery"] : List String).Nodup := by
  decide

/-- `flyouts/page.rs`: its 14 items for its own crate have different names. -/
theorem flyouts_page_public_items : ([
    "margin_gallery", "column_gallery", "color_palette", "watermark_gallery", "style_set_gallery",
    "theme_gallery", "theme_color_gallery", "theme_font_gallery", "edge_gallery", "text_box_gallery",
    "cover_gallery", "contents_gallery", "bibliography_gallery", "spacings"] : List String).Nodup := by
  decide

/-- `flyouts/sample.rs`: its 6 public items have different names. -/
theorem flyouts_sample_public_items : ([
    "document_tile", "Frame::of", "Frame::paper", "Frame::margins", "Samples::new", "Samples::tile"] : List String).Nodup := by
  decide

/-- `flyouts/tables.rs`: its 4 items for its own crate have different names. -/
theorem flyouts_tables_public_items : ([
    "style_gallery", "set_shading", "shading_palette", "picker"] : List String).Nodup := by
  decide

/-- `flyouts/text.rs`: its 17 items for its own crate have different names. -/
theorem flyouts_text_public_items : ([
    "style_gallery", "set_color", "color_palette", "highlight_of", "set_highlight", "highlight_gallery",
    "effect_gallery", "underline_gallery", "bullet_gallery", "number_gallery", "outline_gallery",
    "symbol_gallery", "word_art_gallery", "select_story", "equation_gallery", "equation_tiles", "part"] : List String).Nodup := by
  decide

/-- `panes/accessibility.rs`: it has one item for its own crate. -/
theorem panes_accessibility_public_items : ([
    "fill"] : List String).Nodup := by
  decide

/-- `panes/changes.rs`: it has one item for its own crate. -/
theorem panes_changes_public_items : ([
    "fill"] : List String).Nodup := by
  decide

/-- `panes/comments.rs`: its 3 items for its own crate have different names. -/
theorem panes_comments_public_items : ([
    "fill", "author_name", "date_text"] : List String).Nodup := by
  decide

/-- `panes/data.rs`: it has one item for its own crate. -/
theorem panes_data_public_items : ([
    "fill"] : List String).Nodup := by
  decide

/-- `panes/diagram.rs`: it has one item for its own crate. -/
theorem panes_diagram_public_items : ([
    "fill"] : List String).Nodup := by
  decide

/-- `panes/equation.rs`: it has one item for its own crate. -/
theorem panes_equation_public_items : ([
    "fill"] : List String).Nodup := by
  decide

/-- `panes/format.rs`: it has one item for its own crate. -/
theorem panes_format_public_items : ([
    "fill"] : List String).Nodup := by
  decide

/-- `panes/mapping.rs`: it has one item for its own crate. -/
theorem panes_mapping_public_items : ([
    "fill"] : List String).Nodup := by
  decide

/-- `panes/mod.rs`: its 16 public items have different names. -/
theorem panes_mod_public_items : ([
    "PaneSide", "WordPane", "WordPane::side", "WordPane::title", "Pane::open", "Pane::add", "Pane::fill",
    "Pane::set_is_needed", "Pane::editor", "Pane::set_focus", "Pane::cells", "Pane::focus",
    "Pane::on_update", "Pane::on_command", "Pane::run", "Pane::close"] : List String).Nodup := by
  decide

/-- `panes/navigation.rs`: it has one item for its own crate. -/
theorem panes_navigation_public_items : ([
    "fill"] : List String).Nodup := by
  decide

/-- `panes/replace.rs`: its 3 items for its own crate have different names. -/
theorem panes_replace_public_items : ([
    "fill", "scrolling", "fill_go_to"] : List String).Nodup := by
  decide

/-- `panes/reveal.rs`: its 4 items for its own crate have different names. -/
theorem panes_reveal_public_items : ([
    "Group", "Part", "groups", "fill"] : List String).Nodup := by
  decide

/-- `panes/rows.rs`: its 6 public items have different names. -/
theorem panes_rows_public_items : ([
    "Rows::new", "Rows::on_pick", "Rows::on_enter", "Rows::fill", "Rows::choose", "Rows::chosen"] : List String).Nodup := by
  decide

/-- `panes/selection.rs`: it has one item for its own crate. -/
theorem panes_selection_public_items : ([
    "fill"] : List String).Nodup := by
  decide

/-- `panes/spelling.rs`: it has one item for its own crate. -/
theorem panes_spelling_public_items : ([
    "fill"] : List String).Nodup := by
  decide

/-- `panes/styles.rs`: its 2 items for its own crate have different names. -/
theorem panes_styles_public_items : ([
    "fill", "shown_name"] : List String).Nodup := by
  decide

/-- `rich_text/mod.rs`: its 6 items have different names. -/
theorem rich_text_mod_public_items : ([
    "read", "write", "PIXELS_PER_TWIP", "PIXELS_PER_HALF_POINT", "NUMBERS", "STYLES"] : List String).Nodup := by
  decide

/-- `rich_text/read.rs`: it has one public item. -/
theorem rich_text_read_public_items : ([
    "to_document"] : List String).Nodup := by
  decide

/-- `rich_text/write.rs`: it has one public item. -/
theorem rich_text_write_public_items : ([
    "from_document"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsWord.PublicItemsPart03
