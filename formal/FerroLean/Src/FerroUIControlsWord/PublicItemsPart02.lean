/-!
  # FerroUI.Controls.Word: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.FerroUIControlsWord.PublicItemsPart02

set_option maxRecDepth 20000 in
/-- `dialogs/form.rs`: its 100 public items have different names. -/
theorem dialogs_form_public_items : ([
    "View", "Form", "Form::new", "Form::on_change", "Form::quietly", "Form::clear", "Form::twips", "Form::emus",
    "Form::show", "Form::on_other", "Form::close", "Form::go_on_with", "Form::button", "Form::check",
    "Form::choice", "Form::picture_choice", "Form::radio", "Form::number", "Form::editable", "Form::line",
    "Form::list", "Form::color", "Form::font", "Form::font_size", "later", "boxed", "Check", "Check::view",
    "Check::get", "Check::is_on", "Check::set", "Check::changed", "Check::enable", "Choice", "Choice::view",
    "Choice::get", "Choice::set", "Choice::changed", "Choice::enable", "Radio", "Radio::view", "Radio::views",
    "Radio::get", "Radio::is", "Radio::set", "Radio::changed", "Radio::enable", "Number", "Number::with_word",
    "Number::view", "Number::get", "Number::is_word", "Number::whole", "Number::set", "Number::changed",
    "Number::is_changed", "Number::enable", "Line", "Line::view", "Line::text_box", "Line::tall", "Line::hint",
    "Line::secret", "Line::get", "Line::set", "Line::changed", "Line::enable", "Editable", "Editable::view",
    "Editable::get", "ListField", "ListField::view", "ListField::fill", "ListField::choose", "ListField::get",
    "Picked", "Swatch", "Swatch::view", "Swatch::get", "Swatch::color", "Swatch::changed", "Swatch::enable",
    "Font", "Font::view", "Font::changed", "FontSize", "FontSize::view", "FontSize::changed", "text", "heading",
    "column", "row", "grid", "pile", "above", "named", "nothing", "tabs", "scrolled", "wide"] : List String).Nodup := by
  decide

/-- `dialogs/insert.rs`: its 8 public items have different names. -/
theorem dialogs_insert_public_items : ([
    "open_link", "open_bookmark", "open_reference", "open_caption", "open_symbol", "open_field", "open_date",
    "open_drop_cap"] : List String).Nodup := by
  decide

/-- `dialogs/list.rs`: its 3 public items have different names. -/
theorem dialogs_list_public_items : ([
    "open_bullet", "open_levels", "open_start"] : List String).Nodup := by
  decide

/-- `dialogs/measure.rs`: its 9 public items have different names. -/
theorem dialogs_measure_public_items : ([
    "Unit", "Unit::count", "Unit::percent", "Unit::length", "Unit::points", "Unit::clamp", "Unit::parse",
    "Unit::format", "Unit::next"] : List String).Nodup := by
  decide

/-- `dialogs/mod.rs`: its 14 public items have different names. -/
theorem dialogs_mod_public_items : ([
    "DialogButtons", "WordDialog", "WordDialog::construct", "WordDialog::new", "WordDialog::set_up",
    "WordDialog::open", "Drawn", "Drawn::construct", "Drawn::new", "Drawn::set_draw", "WordEditor::open_dialog",
    "WordEditor::tell", "WordEditor::ask_to_save", "WordEditor::open_style_dialog"] : List String).Nodup := by
  decide

/-- `dialogs/notes.rs`: its 1 public item has a name. -/
theorem dialogs_notes_public_items : ([
    "open"] : List String).Nodup := by
  decide

/-- `dialogs/object.rs`: its 7 public items have different names. -/
theorem dialogs_object_public_items : ([
    "WrapStyle", "WrapStyle::of", "WrapStyle::to_model", "open_layout", "open_text", "to_drawing", "open_format"] : List String).Nodup := by
  decide

/-- `dialogs/page.rs`: its 8 public items have different names. -/
theorem dialogs_page_public_items : ([
    "paper_of", "open", "open_columns", "open_line_numbers", "open_page_numbers", "open_watermark",
    "page_borders", "with_page_borders"] : List String).Nodup := by
  decide

/-- `dialogs/paragraph.rs`: its 7 public items have different names. -/
theorem dialogs_paragraph_public_items : ([
    "ParagraphFields", "ParagraphFields::new", "ParagraphFields::settle", "ParagraphFields::props", "sample",
    "open", "open_tabs"] : List String).Nodup := by
  decide

/-- `dialogs/preview.rs`: its 9 public items have different names. -/
theorem dialogs_preview_public_items : ([
    "Preview", "Preview::construct", "Preview::new", "Preview::sized", "Preview::show", "Preview::show_page",
    "Preview::editor", "select_paragraph", "filled_page"] : List String).Nodup := by
  decide

/-- `dialogs/search.rs`: its 2 public items have different names. -/
theorem dialogs_search_public_items : ([
    "ask_font", "ask_paragraph"] : List String).Nodup := by
  decide

/-- `dialogs/style.rs`: its 1 public item has a name. -/
theorem dialogs_style_public_items : ([
    "open"] : List String).Nodup := by
  decide

/-- `dialogs/table.rs`: its 6 public items have different names. -/
theorem dialogs_table_public_items : ([
    "open_insert", "open_split", "open_cells", "open_properties", "open_sort", "open_convert"] : List String).Nodup := by
  decide

/-- `panes/changes.rs`: its 1 public item has a name. -/
theorem panes_changes_public_items : ([
    "fill"] : List String).Nodup := by
  decide

/-- `panes/comments.rs`: its 3 public items have different names. -/
theorem panes_comments_public_items : ([
    "fill", "author_name", "date_text"] : List String).Nodup := by
  decide

/-- `panes/equation.rs`: its 1 public item has a name. -/
theorem panes_equation_public_items : ([
    "fill"] : List String).Nodup := by
  decide

/-- `panes/mod.rs`: its 19 public items have different names. -/
theorem panes_mod_public_items : ([
    "WordPane", "WordPane::is_left", "WordPane::title", "WordPane::of", "Pane", "Pane::open", "Pane::add",
    "Pane::fill", "Pane::editor", "Pane::set_focus", "Pane::focus", "Pane::on_update", "Pane::on_command",
    "Pane::run", "Pane::close", "flat_button", "tools", "solid", "author_color"] : List String).Nodup := by
  decide

/-- `panes/navigation.rs`: its 1 public item has a name. -/
theorem panes_navigation_public_items : ([
    "fill"] : List String).Nodup := by
  decide

/-- `panes/replace.rs`: its 3 public items have different names. -/
theorem panes_replace_public_items : ([
    "fill", "scrolling", "fill_go_to"] : List String).Nodup := by
  decide

/-- `panes/rows.rs`: its 7 public items have different names. -/
theorem panes_rows_public_items : ([
    "Rows", "Rows::new", "Rows::on_pick", "Rows::on_enter", "Rows::fill", "Rows::choose", "Rows::chosen"] : List String).Nodup := by
  decide

/-- `panes/styles.rs`: its 2 public items have different names. -/
theorem panes_styles_public_items : ([
    "fill", "shown_name"] : List String).Nodup := by
  decide

end FerroLean.Src.FerroUIControlsWord.PublicItemsPart02
