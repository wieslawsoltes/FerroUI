/-!
  # FerroUI.Controls.Word: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.FerroUIControlsWord.PublicItemsPart02

/-- `canvas/pointer.rs`: its 16 items for its own crate have different names. -/
theorem canvas_pointer_public_items : ([
    "Grain", "Drag", "Keys", "far", "WordCanvas::start_drag", "WordCanvas::cancel_drag",
    "WordCanvas::press", "WordCanvas::press_right", "WordCanvas::is_in_selection",
    "WordCanvas::select_between", "WordCanvas::open_menu_at_caret", "WordCanvas::release",
    "WordCanvas::follow_link", "WordCanvas::open_link_here", "WordCanvas::caret_at",
    "WordCanvas::update_cursor"] : List String).Nodup := by
  decide

/-- `canvas/tables.rs`: it has one public item. -/
theorem canvas_tables_public_items : ([
    "EdgeDrag::is_far"] : List String).Nodup := by
  decide

/-- `canvas/target.rs`: it has one public item. -/
theorem canvas_target_public_items : ([
    "WordCanvas::selected_object"] : List String).Nodup := by
  decide

/-- `canvas/text_client.rs`: it has one public item. -/
theorem canvas_text_client_public_items : ([
    "WordTextClient::new"] : List String).Nodup := by
  decide

/-- `canvas/tips.rs`: its 2 items for its own crate have different names. -/
theorem canvas_tips_public_items : ([
    "Tip", "WordCanvas::update_tip"] : List String).Nodup := by
  decide

/-- `canvas/tools.rs`: its 6 public items have different names. -/
theorem canvas_tools_public_items : ([
    "WordTool", "WordCanvas::tool", "WordCanvas::set_tool", "WordCanvas::tool_changed",
    "WordCanvas::copy_format", "WordCanvas::paste_format"] : List String).Nodup := by
  decide

/-- `canvas/touch.rs`: its 9 items for its own crate have different names. -/
theorem canvas_touch_public_items : ([
    "Grip", "WordCanvas::grips", "WordCanvas::grip_places", "WordCanvas::draw_grips", "WordCanvas::touch",
    "WordCanvas::forget_touch", "WordCanvas::lift", "WordCanvas::hold", "WordCanvas::drag_grip"] : List String).Nodup := by
  decide

/-- `canvas/view.rs`: its 4 public items have different names. -/
theorem canvas_view_public_items : ([
    "WordCanvas::view", "WordCanvas::set_view", "WordCanvas::turn_screen", "WordCanvas::screen"] : List String).Nodup := by
  decide

/-- `dialogs/background.rs`: its 3 public items have different names. -/
theorem dialogs_background_public_items : ([
    "PictureField::new", "PictureField::view", "PictureField::picked"] : List String).Nodup := by
  decide

/-- `dialogs/borders.rs`: its 4 public items have different names. -/
theorem dialogs_borders_public_items : ([
    "Lines::new", "Lines::settle", "Lines::changed", "Lines::view"] : List String).Nodup := by
  decide

/-- `dialogs/compare.rs`: it has one public item. -/
theorem dialogs_compare_public_items : ([
    "WordEditor::show_changes"] : List String).Nodup := by
  decide

/-- `dialogs/contents.rs`: its 3 items for its own crate have different names. -/
theorem dialogs_contents_public_items : ([
    "open", "open_index", "open_entry"] : List String).Nodup := by
  decide

/-- `dialogs/control.rs`: it has one item for its own crate. -/
theorem dialogs_control_public_items : ([
    "open"] : List String).Nodup := by
  decide

/-- `dialogs/document.rs`: its 4 items for its own crate have different names. -/
theorem dialogs_document_public_items : ([
    "open_properties", "open_count", "open_protect", "open_options"] : List String).Nodup := by
  decide

/-- `dialogs/font.rs`: its 3 public items have different names. -/
theorem dialogs_font_public_items : ([
    "FontFields::new", "FontFields::settle", "FontFields::props"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `dialogs/form.rs`: its 77 public items have different names. -/
theorem dialogs_form_public_items : ([
    "Form::new", "Form::on_change", "Form::quietly", "Form::clear", "Form::twips", "Form::emus",
    "Form::show", "Form::start_with", "Form::on_other", "Form::allow", "Form::close", "Form::go_on_with",
    "Form::change_to", "Form::button", "Form::check", "Form::choice", "Form::picture_choice", "Form::radio",
    "Form::number", "Form::editable", "Form::line", "Form::list", "Form::color", "Form::font",
    "Form::font_size", "Check::view", "Check::get", "Check::is_on", "Check::set", "Check::changed",
    "Check::enable", "Choice::view", "Choice::get", "Choice::set", "Choice::changed", "Choice::enable",
    "Radio::view", "Radio::views", "Radio::get", "Radio::is", "Radio::set", "Radio::changed",
    "Radio::enable", "Number::text_box", "Number::with_word", "Number::view", "Number::get",
    "Number::is_word", "Number::whole", "Number::set", "Number::changed", "Number::is_changed",
    "Number::enable", "Line::view", "Line::text_box", "Line::tall", "Line::hint", "Line::secret",
    "Line::get", "Line::set", "Line::changed", "Line::enable", "Editable::view", "Editable::get",
    "ListField::view", "ListField::fill", "ListField::choose", "ListField::get", "Swatch::view",
    "Swatch::get", "Swatch::color", "Swatch::enable", "Swatch::changed", "Font::view", "Font::changed",
    "FontSize::view", "FontSize::changed"] : List String).Nodup := by
  decide

/-- `dialogs/insert.rs`: its 9 items for its own crate have different names. -/
theorem dialogs_insert_public_items : ([
    "open_link", "open_bookmark", "open_reference", "open_caption", "open_symbol", "symbol_tile",
    "open_field", "open_date", "open_drop_cap"] : List String).Nodup := by
  decide

/-- `dialogs/list.rs`: its 3 items for its own crate have different names. -/
theorem dialogs_list_public_items : ([
    "open_bullet", "open_levels", "open_start"] : List String).Nodup := by
  decide

/-- `dialogs/mailings.rs`: its 2 items for its own crate have different names. -/
theorem dialogs_mailings_public_items : ([
    "open_envelope", "open_labels"] : List String).Nodup := by
  decide

/-- `dialogs/measure.rs`: its 8 public items have different names. -/
theorem dialogs_measure_public_items : ([
    "Unit::count", "Unit::percent", "Unit::length", "Unit::points", "Unit::clamp", "Unit::parse",
    "Unit::format", "Unit::next"] : List String).Nodup := by
  decide

/-- `dialogs/merge.rs`: its 5 items for its own crate have different names. -/
theorem dialogs_merge_public_items : ([
    "open_address", "open_greeting", "open_rule", "open_question", "open_finish"] : List String).Nodup := by
  decide

/-- `dialogs/mod.rs`: its 9 public items have different names. -/
theorem dialogs_mod_public_items : ([
    "WordDialog", "WordDialog::construct", "WordDialog::new", "Drawn", "Drawn::construct", "Drawn::new",
    "WordEditor::open_dialog", "WordEditor::leave", "WordEditor::open_style_dialog"] : List String).Nodup := by
  decide

/-- `dialogs/notes.rs`: it has one item for its own crate. -/
theorem dialogs_notes_public_items : ([
    "open"] : List String).Nodup := by
  decide

/-- `dialogs/object.rs`: its 2 public items have different names. -/
theorem dialogs_object_public_items : ([
    "WrapStyle::of", "WrapStyle::to_model"] : List String).Nodup := by
  decide

/-- `dialogs/page.rs`: its 7 items for its own crate have different names. -/
theorem dialogs_page_public_items : ([
    "paper_of", "open", "open_columns", "open_line_numbers", "open_page_numbers", "page_borders",
    "with_page_borders"] : List String).Nodup := by
  decide

/-- `dialogs/paragraph.rs`: its 3 public items have different names. -/
theorem dialogs_paragraph_public_items : ([
    "ParagraphFields::new", "ParagraphFields::settle", "ParagraphFields::props"] : List String).Nodup := by
  decide

/-- `dialogs/password.rs`: its 3 items for its own crate have different names. -/
theorem dialogs_password_public_items : ([
    "open", "Unlocked", "WordEditor::ask_password"] : List String).Nodup := by
  decide

/-- `dialogs/preview.rs`: its 7 public items have different names. -/
theorem dialogs_preview_public_items : ([
    "Preview", "Preview::construct", "Preview::new", "Preview::sized", "Preview::show",
    "Preview::show_page", "Preview::editor"] : List String).Nodup := by
  decide

/-- `dialogs/recipients.rs`: its 4 items for its own crate have different names. -/
theorem dialogs_recipients_public_items : ([
    "open", "open_match", "open_find", "WordEditor::choose_list"] : List String).Nodup := by
  decide

/-- `dialogs/search.rs`: its 2 items for its own crate have different names. -/
theorem dialogs_search_public_items : ([
    "ask_font", "ask_paragraph"] : List String).Nodup := by
  decide

/-- `dialogs/sources.rs`: its 6 items for its own crate have different names. -/
theorem dialogs_sources_public_items : ([
    "open_new", "open_all", "open_placeholder", "open_citation", "open_authority", "open_authorities"] : List String).Nodup := by
  decide

/-- `dialogs/style.rs`: it has one item for its own crate. -/
theorem dialogs_style_public_items : ([
    "open"] : List String).Nodup := by
  decide

/-- `dialogs/table.rs`: its 6 items for its own crate have different names. -/
theorem dialogs_table_public_items : ([
    "open_insert", "open_split", "open_cells", "open_properties", "open_sort", "open_convert"] : List String).Nodup := by
  decide

/-- `dialogs/table_style.rs`: its 2 items for its own crate have different names. -/
theorem dialogs_table_style_public_items : ([
    "open_current", "open"] : List String).Nodup := by
  decide

/-- `dialogs/watermark.rs`: it has one item for its own crate. -/
theorem dialogs_watermark_public_items : ([
    "open"] : List String).Nodup := by
  decide

/-- `flyouts/charts.rs`: its 8 items for its own crate have different names. -/
theorem flyouts_charts_public_items : ([
    "insert_gallery", "kind_gallery", "layout_gallery", "style_gallery", "color_gallery", "elements",
    "parts", "series_kinds"] : List String).Nodup := by
  decide

/-- `flyouts/diagrams.rs`: its 7 items for its own crate have different names. -/
theorem flyouts_diagrams_public_items : ([
    "insert_gallery", "layout_gallery", "style_gallery", "color_gallery", "nodes", "branches", "menu"] : List String).Nodup := by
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

end FerroLean.Src.FerroUIControlsWord.PublicItemsPart02
