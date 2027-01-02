/-!
  # FerroUI.Spreadsheet.Xlsx: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.Spreadsheet.FerroUISpreadsheetXlsx.PublicItems

/-- `cells.rs`: its 6 public items have different names. -/
theorem cells_public_items : ([
    "CellContext", "CellExtras", "read_cells", "parse_iso_date", "CellWriter", "CellWriter::write"] : List String).Nodup := by
  decide

/-- `comments.rs`: its 7 public items have different names. -/
theorem comments_public_items : ([
    "CommentSource", "People", "read_people", "read_comments", "CommentParts", "write_comments", "write_people"] : List String).Nodup := by
  decide

/-- `conditional.rs`: its 2 public items have different names. -/
theorem conditional_public_items : ([
    "read_conditional_formats", "write_conditional_formats"] : List String).Nodup := by
  decide

/-- `csv.rs`: its 4 public items have different names. -/
theorem csv_public_items : ([
    "CsvOptions", "detect_separator", "read_csv", "write_csv"] : List String).Nodup := by
  decide

/-- `drawings.rs`: its 17 public items have different names. -/
theorem drawings_public_items : ([
    "RelatedTarget", "RelatedPart", "PartContent", "EmbeddedPart", "EmbeddedPart::markup", "DrawingObject",
    "DrawingObject::new", "DrawingObject::content", "DrawingObject::part", "DrawingObject::chart",
    "read_drawings", "find_local", "transform_of", "DrawingWriter", "free_uri", "DrawingWriter::write",
    "update_properties"] : List String).Nodup := by
  decide

/-- `filters.rs`: its 4 public items have different names. -/
theorem filters_public_items : ([
    "read_sort", "write_sort", "read_auto_filter", "write_auto_filter"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 12 public items have different names. -/
theorem lib_public_items : ([
    "FileFormat", "FileFormat::extension", "FileFormat::from_extension", "FileFormat::has_macros", "Source",
    "Source::format", "Source::package", "Source::package_mut", "Source::theme", "read", "write", "write_as"] : List String).Nodup := by
  decide

/-- `names.rs`: its 3 public items have different names. -/
theorem names_public_items : ([
    "Named", "table_element", "table_element_name"] : List String).Nodup := by
  decide

/-- `objects.rs`: its 12 public items have different names. -/
theorem objects_public_items : ([
    "picture_element", "DrawingObject::of_shape", "DrawingObject::text_box", "DrawingObject::connector",
    "DrawingObject::of_chart", "DrawingObject::of_picture", "DrawingObject::with_chart",
    "DrawingObject::with_changes", "DrawingObject::text", "DrawingObject::with_text", "DrawingObject::group",
    "DrawingObject::ungroup"] : List String).Nodup := by
  decide

/-- `pivots.rs`: its 6 public items have different names. -/
theorem pivots_public_items : ([
    "CacheEntry", "PivotEntry", "read_cache", "read_pivot", "write_cache", "write_pivot"] : List String).Nodup := by
  decide

/-- `sheet.rs`: its 12 public items have different names. -/
theorem sheet_public_items : ([
    "SheetSource", "SheetSource::child", "read_sheet", "read_password", "write_password", "read_protection",
    "read_page_setup", "read_header_footer", "SheetParts", "write_sheet", "unselected", "insert_cells"] : List String).Nodup := by
  decide

/-- `sparklines.rs`: its 2 public items have different names. -/
theorem sparklines_public_items : ([
    "read_sparklines", "write_sparklines"] : List String).Nodup := by
  decide

/-- `strings.rs`: its 9 public items have different names. -/
theorem strings_public_items : ([
    "SharedStrings", "SharedStrings::read", "read_rich_text", "write_rich_text", "StringNumbers",
    "StringNumbers::get", "write_strings", "is_shared", "element_text"] : List String).Nodup := by
  decide

/-- `styles.rs`: its 17 public items have different names. -/
theorem styles_public_items : ([
    "Dxfs", "Dxfs::get", "Dxfs::number", "Dxfs::len", "read_color", "write_color", "read_font", "write_font",
    "read_dxf", "write_dxf", "NumberFormats", "NumberFormats::code", "NumberFormats::number",
    "NumberFormats::len", "StyleSource", "read_styles", "write_styles"] : List String).Nodup := by
  decide

/-- `tables.rs`: its 3 public items have different names. -/
theorem tables_public_items : ([
    "TableSource", "read_table", "write_table"] : List String).Nodup := by
  decide

/-- `text.rs`: its 16 public items have different names. -/
theorem text_public_items : ([
    "parse_flag", "Attributes", "parse_ranges", "ranges_text", "range_text", "Build", "text_element",
    "number_text", "push_number", "push_integer", "decode_text", "encode_text", "read_formula", "formula_of",
    "parse_cell", "hex_color"] : List String).Nodup := by
  decide

/-- `workbook.rs`: its 5 public items have different names. -/
theorem workbook_public_items : ([
    "SheetEntry", "use_theme", "read_package", "write_package", "theme_of"] : List String).Nodup := by
  decide

end FerroLean.Src.Spreadsheet.FerroUISpreadsheetXlsx.PublicItems
