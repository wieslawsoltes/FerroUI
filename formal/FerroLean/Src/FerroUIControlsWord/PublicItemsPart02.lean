/-!
  # FerroUI.Controls.Word: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.FerroUIControlsWord.PublicItemsPart02

/-- `canvas/mod.rs`: its 23 public items have different names. -/
theorem canvas_mod_public_items : ([
    "WordCanvas", "WordCanvas::construct", "WordCanvas::new", "WordCanvas::session",
    "WordCanvas::set_session", "WordCanvas::moved", "WordCanvas::viewport", "WordCanvas::zoom",
    "WordCanvas::page_rect", "WordCanvas::to_canvas", "WordCanvas::to_canvas_rect", "WordCanvas::to_page",
    "WordCanvas::page_at", "WordCanvas::page_views", "WordCanvas::focus_page", "WordCanvas::current_page",
    "WordCanvas::show_page", "WordCanvas::go_to_page", "WordCanvas::show_range", "WordCanvas::is_read_only",
    "WordCanvas::set_is_read_only", "WordCanvas::set_link_handler", "WordCanvas::set_open_handler"] : List String).Nodup := by
  decide

/-- `canvas/motion.rs`: its 4 public items have different names. -/
theorem canvas_motion_public_items : ([
    "Motion", "WordCanvas::move_caret", "WordCanvas::select_all", "WordCanvas::leave_edge"] : List String).Nodup := by
  decide

/-- `canvas/objects.rs`: its 4 public items have different names. -/
theorem canvas_objects_public_items : ([
    "ObjectDrag::is_far", "ObjectDrag::moves", "WordCanvas::is_cropping", "WordCanvas::toggle_crop"] : List String).Nodup := by
  decide

/-- `canvas/outline.rs`: its 4 public items have different names. -/
theorem canvas_outline_public_items : ([
    "WordCanvas::fold", "WordCanvas::fold_all", "WordCanvas::show_level", "WordCanvas::set_outlining"] : List String).Nodup := by
  decide

/-- `canvas/overlay.rs`: its 4 public items have different names. -/
theorem canvas_overlay_public_items : ([
    "WordOverlay", "WordOverlay::construct", "WordOverlay::new", "WordOverlay::drawn"] : List String).Nodup := by
  decide

/-- `canvas/page.rs`: its 13 public items have different names. -/
theorem canvas_page_public_items : ([
    "PageLayer", "PageLayer::construct", "PageLayer::new", "MarkLayer", "MarkLayer::construct",
    "MarkLayer::new", "PageView", "PageView::construct", "PageView::new", "PageView::page",
    "PageView::recorded", "PageView::set_scale", "PageView::show"] : List String).Nodup := by
  decide

/-- `canvas/pointer.rs`: its 16 items for its own crate have different names. -/
theorem canvas_pointer_public_items : ([
    "Grain", "Drag", "Keys", "far", "WordCanvas::start_drag", "WordCanvas::cancel_drag",
    "WordCanvas::press", "WordCanvas::press_right", "WordCanvas::is_in_selection",
    "WordCanvas::select_between", "WordCanvas::open_menu_at_caret", "WordCanvas::release",
    "WordCanvas::follow_link", "WordCanvas::open_link_here", "WordCanvas::caret_at",
    "WordCanvas::update_cursor"] : List String).Nodup := by
  decide

/-- `canvas/table_marks.rs`: it has one public item. -/
theorem canvas_table_marks_public_items : ([
    "TableDrag::is_far"] : List String).Nodup := by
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
/-- `dialogs/form.rs`: its 80 public items have different names. -/
theorem dialogs_form_public_items : ([
    "Form::new", "Form::on_change", "Form::quietly", "Form::clear", "Form::twips", "Form::emus",
    "Form::show", "Form::start_with", "Form::on_other", "Form::allow", "Form::close", "Form::go_on_with",
    "Form::change_to", "Form::button", "Form::check", "Form::choice", "Form::language",
    "Form::picture_choice", "Form::radio", "Form::number", "Form::editable", "Form::line", "Form::list",
    "Form::color", "Form::font", "Form::font_size", "Check::view", "Check::get", "Check::is_on",
    "Check::set", "Check::changed", "Check::enable", "Choice::view", "Choice::get", "Choice::set",
    "Choice::changed", "Choice::enable", "Radio::view", "Radio::views", "Radio::get", "Radio::is",
    "Radio::set", "Radio::changed", "Radio::enable", "Number::text_box", "Number::with_word",
    "Number::view", "Number::get", "Number::is_word", "Number::whole", "Number::set", "Number::changed",
    "Number::is_changed", "Number::enable", "Line::view", "Line::text_box", "Line::tall", "Line::hint",
    "Line::secret", "Line::get", "Line::set", "Line::changed", "Line::enable", "Editable::view",
    "Editable::fill", "Editable::set", "Editable::get", "ListField::view", "ListField::fill",
    "ListField::choose", "ListField::get", "Swatch::view", "Swatch::get", "Swatch::color", "Swatch::enable",
    "Swatch::changed", "Font::view", "Font::changed", "FontSize::view", "FontSize::changed"] : List String).Nodup := by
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

end FerroLean.Src.FerroUIControlsWord.PublicItemsPart02
