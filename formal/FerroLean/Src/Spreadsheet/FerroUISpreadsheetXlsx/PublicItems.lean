/-!
  # FerroUI.Spreadsheet.Xlsx: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.Spreadsheet.FerroUISpreadsheetXlsx.PublicItems

/-- `cells.rs`: it has one public item. -/
theorem cells_public_items : ([
    "CellWriter::write"] : List String).Nodup := by
  decide

/-- `comments.rs`: its 9 items for its own crate have different names. -/
theorem comments_public_items : ([
    "CommentSource", "People", "read_people", "read_comments", "write_cells", "CommentParts",
    "write_comments", "write_people", "empty_shapes"] : List String).Nodup := by
  decide

/-- `conditional.rs`: its 2 items for its own crate have different names. -/
theorem conditional_public_items : ([
    "read_conditional_formats", "write_conditional_formats"] : List String).Nodup := by
  decide

/-- `controls.rs`: it has one public item. -/
theorem controls_public_items : ([
    "WrittenControl::item"] : List String).Nodup := by
  decide

/-- `csv.rs`: its 4 public items have different names. -/
theorem csv_public_items : ([
    "CsvOptions", "detect_separator", "read_csv", "write_csv"] : List String).Nodup := by
  decide

/-- `diagrams.rs`: its 9 public items have different names. -/
theorem diagrams_public_items : ([
    "DrawingObject::has_diagram", "DrawingObject::diagram", "DrawingObject::diagram_shapes",
    "DrawingObject::diagram_images", "DrawingObject::of_diagram", "DrawingObject::with_diagram",
    "DrawingObject::without_diagram_shapes", "DrawingObject::with_diagram_image",
    "DrawingObject::of_diagram_shapes"] : List String).Nodup := by
  decide

/-- `drawings.rs`: its 12 public items have different names. -/
theorem drawings_public_items : ([
    "RelatedTarget", "RelatedPart", "RelatedPart::image", "PartContent", "EmbeddedPart",
    "EmbeddedPart::markup", "DrawingObject", "DrawingObject::new", "DrawingObject::content",
    "DrawingObject::part", "DrawingObject::chart", "DrawingWriter::write"] : List String).Nodup := by
  decide

/-- `embedded.rs`: it has one public item. -/
theorem embedded_public_items : ([
    "EmbeddedObject"] : List String).Nodup := by
  decide

/-- `filters.rs`: its 4 items for its own crate have different names. -/
theorem filters_public_items : ([
    "read_sort", "write_sort", "read_auto_filter", "write_auto_filter"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 12 public items have different names. -/
theorem lib_public_items : ([
    "FileFormat", "FileFormat::extension", "FileFormat::from_extension", "FileFormat::has_macros", "Source",
    "Source::format", "Source::package", "Source::package_mut", "Source::theme", "read", "write", "write_as"] : List String).Nodup := by
  decide

/-- `names.rs`: its 3 items for its own crate have different names. -/
theorem names_public_items : ([
    "Named", "table_element", "table_element_name"] : List String).Nodup := by
  decide

/-- `objects.rs`: its 13 public items have different names. -/
theorem objects_public_items : ([
    "DrawingObject::of_shape", "DrawingObject::text_box", "DrawingObject::connector",
    "DrawingObject::of_chart", "DrawingObject::of_picture", "DrawingObject::with_svg",
    "DrawingObject::with_chart", "DrawingObject::with_changes", "DrawingObject::with_image",
    "DrawingObject::text", "DrawingObject::with_text", "DrawingObject::group", "DrawingObject::ungroup"] : List String).Nodup := by
  decide

/-- `passwords.rs`: its 2 public items have different names. -/
theorem passwords_public_items : ([
    "password_hash", "is_password"] : List String).Nodup := by
  decide

/-- `pivots.rs`: its 8 items for its own crate have different names. -/
theorem pivots_public_items : ([
    "CacheEntry", "PivotEntry", "read_cache", "extension", "read_pivot", "write_cache", "set_extension",
    "write_pivot"] : List String).Nodup := by
  decide

/-- `sheet.rs`: its 2 public items have different names. -/
theorem sheet_public_items : ([
    "SheetSource::child", "SheetSource::extension"] : List String).Nodup := by
  decide

/-- `slicers.rs`: its 2 public items have different names. -/
theorem slicers_public_items : ([
    "CacheWriter::lost", "CacheWriter::write"] : List String).Nodup := by
  decide

/-- `sparklines.rs`: its 2 items for its own crate have different names. -/
theorem sparklines_public_items : ([
    "read_sparklines", "write_sparklines"] : List String).Nodup := by
  decide

/-- `strings.rs`: its 2 public items have different names. -/
theorem strings_public_items : ([
    "SharedStrings::read", "StringNumbers::get"] : List String).Nodup := by
  decide

/-- `styles.rs`: its 6 public items have different names. -/
theorem styles_public_items : ([
    "Dxfs::get", "Dxfs::number", "Dxfs::len", "NumberFormats::code", "NumberFormats::number",
    "NumberFormats::len"] : List String).Nodup := by
  decide

/-- `tables.rs`: its 3 items for its own crate have different names. -/
theorem tables_public_items : ([
    "TableSource", "read_table", "write_table"] : List String).Nodup := by
  decide

/-- `text.rs`: its 16 items for its own crate have different names. -/
theorem text_public_items : ([
    "parse_flag", "Attributes", "parse_ranges", "ranges_text", "range_text", "Build", "text_element",
    "number_text", "push_number", "push_integer", "decode_text", "encode_text", "read_formula",
    "formula_of", "parse_cell", "hex_color"] : List String).Nodup := by
  decide

/-- `workbook.rs`: its 2 public items have different names. -/
theorem workbook_public_items : ([
    "use_theme", "theme_of"] : List String).Nodup := by
  decide

end FerroLean.Src.Spreadsheet.FerroUISpreadsheetXlsx.PublicItems
