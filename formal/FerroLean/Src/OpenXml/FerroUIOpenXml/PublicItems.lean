/-!
  # FerroUI.OpenXml: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate or
  for itself when none is public. It says nothing about what they do; the laws about that are in the
  other files of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXml.PublicItems

/-- `compatibility.rs`: its 6 public items have different names. -/
theorem compatibility_public_items : ([
    "select", "fallback", "alternate", "chart_requirement", "is_chart_requirement", "resolve"] : List String).Nodup := by
  decide

/-- `ct.rs`: it has one public item. -/
theorem ct_public_items : ([
    "of_image"] : List String).Nodup := by
  decide

/-- `error.rs`: its 2 public items have different names. -/
theorem error_public_items : ([
    "Error", "Result"] : List String).Nodup := by
  decide

/-- `flat.rs`: its 5 public items have different names. -/
theorem flat_public_items : ([
    "is_flat", "read", "write", "to_base64", "from_base64"] : List String).Nodup := by
  decide

/-- `ink.rs`: its 18 public items have different names. -/
theorem ink_public_items : ([
    "requirement", "InkPoint", "InkPoint::new", "InkPoint::with_force", "InkTip", "InkBrush",
    "InkBrush::pen", "InkBrush::highlighter", "InkShape", "InkStroke", "InkStroke::shape",
    "InkStroke::is_near", "Ink", "Ink::read", "Ink::to_element", "Ink::bounds", "Ink::size", "Ink::erase"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 15 items have different names. -/
theorem lib_public_items : ([
    "compatibility", "ct", "error", "flat", "ink", "ns", "package", "password", "properties", "rel",
    "schema", "small_str", "units", "xml", "zip"] : List String).Nodup := by
  decide

/-- `namespaces.rs`: its 2 items have different names. -/
theorem namespaces_public_items : ([
    "KNOWN", "STRICT"] : List String).Nodup := by
  decide

/-- `ns.rs`: its 7 public items have different names. -/
theorem ns_public_items : ([
    "Ns", "Ns::intern", "Ns::known", "Ns::of_prefix", "Ns::uri", "Ns::strict_uri", "Ns::prefix"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `package.rs`: its 41 public items have different names. -/
theorem package_public_items : ([
    "OpenOptions", "Relationship", "Relationships", "Relationships::iter", "Relationships::is_empty",
    "Relationships::get", "Relationships::of_type", "Relationships::add", "Relationships::get_or_add",
    "Relationships::insert", "Relationships::remove", "Relationships::retain", "Part", "Part::uri",
    "Part::content_type", "Part::set_content_type", "Part::data", "Part::size", "Part::set_data",
    "Part::element", "Package", "resolve_target", "relative_target", "Package::new", "Package::open",
    "Package::open_with", "Package::parts", "Package::part", "Package::part_mut", "Package::required",
    "Package::add_part", "Package::remove_part", "Package::free_uri", "Package::rels", "Package::rels_mut",
    "Package::resolve", "Package::related", "Package::main_document", "Package::add_related",
    "Package::save", "Package::save_to"] : List String).Nodup := by
  decide

/-- `password.rs`: its 8 public items have different names. -/
theorem password_public_items : ([
    "HashAlgorithm", "HashAlgorithm::parse", "HashAlgorithm::name", "hash", "word_key", "salt", "to_base64",
    "from_base64"] : List String).Nodup := by
  decide

/-- `properties.rs`: its 17 public items have different names. -/
theorem properties_public_items : ([
    "CoreProperties", "CoreProperties::get", "CoreProperties::set", "CoreProperties::from_element",
    "CoreProperties::to_element", "CoreProperties::read", "CoreProperties::write", "ExtendedProperties",
    "ExtendedProperties::get", "ExtendedProperties::set", "ExtendedProperties::read",
    "ExtendedProperties::write", "CustomValue", "CustomProperties", "CustomProperties::get",
    "CustomProperties::read", "CustomProperties::write"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `rel.rs`: its 130 items have different names. -/
theorem rel_public_items : ([
    "OFFICE_DOCUMENT", "HYPERLINK", "ATTACHED_TEMPLATE", "SUB_DOCUMENT", "VIDEO", "AUDIO", "MEDIA",
    "ALTERNATIVE_FORMAT_IMPORT", "CALCULATION_CHAIN", "CELL_METADATA", "CHART_COLOR_STYLE", "CHART_DRAWING",
    "CHART", "CHART_STYLE", "CHARTSHEET", "COMMENT_AUTHORS", "CONNECTIONS", "CONTROL_PROPERTIES",
    "CORE_FILE_PROPERTIES", "CUSTOM_DATA", "CUSTOM_DATA_PROPERTIES", "CUSTOM_FILE_PROPERTIES",
    "CUSTOM_PROPERTY", "CUSTOM_XML_MAPPINGS", "CUSTOM_XML", "CUSTOM_XML_PROPERTIES", "CUSTOMIZATION",
    "DIAGRAM_COLORS", "DIAGRAM_DATA", "DIAGRAM_LAYOUT_DEFINITION", "DIAGRAM_PERSIST_LAYOUT",
    "DIAGRAM_STYLE", "DIALOGSHEET", "DIGITAL_SIGNATURE_ORIGIN", "DOCUMENT_SETTINGS", "DOCUMENT_TASKS",
    "DRAWINGS", "EMBEDDED_CONTROL_PERSISTENCE_BINARY_DATA", "EMBEDDED_CONTROL_PERSISTENCE",
    "EMBEDDED_OBJECT", "EMBEDDED_PACKAGE", "ENDNOTES", "EXCEL_ATTACHED_TOOLBARS", "EXTENDED_CHART",
    "EXTENDED_FILE_PROPERTIES", "EXTERNAL_WORKBOOK", "FEATURE_PROPERTY_BAGS", "FONT", "FONT_TABLE",
    "FOOTER", "FOOTNOTES", "GLOSSARY_DOCUMENT", "HANDOUT_MASTER", "HEADER", "IMAGE",
    "INTERNATIONAL_MACRO_SHEET", "LABEL_INFO", "LEGACY_DIAGRAM_TEXT_INFO", "LEGACY_DIAGRAM_TEXT",
    "MACRO_SHEET", "MAIL_MERGE_SOURCE", "MAIL_MERGE_RECIPIENT_DATA", "MODEL3_DREFERENCE_RELATIONSHIP",
    "NAMED_SHEET_VIEWS", "NOTES_MASTER", "NOTES_SLIDE", "NUMBERING_DEFINITIONS",
    "PIVOT_TABLE_CACHE_DEFINITION", "PIVOT_TABLE_CACHE_RECORDS", "PIVOT_TABLE", "POWER_POINT_AUTHORS",
    "POWER_POINT_COMMENT", "PRESENTATION_PROPERTIES", "QUERY_TABLE", "QUICK_ACCESS_TOOLBAR_CUSTOMIZATIONS",
    "RD_ARRAY", "RD_RICH_VALUE", "RD_RICH_VALUE_STRUCTURE", "RD_RICH_VALUE_TYPES",
    "RD_RICH_VALUE_WEB_IMAGE", "RD_SUPPORTING_PROPERTY_BAG", "RD_SUPPORTING_PROPERTY_BAG_STRUCTURE",
    "RIBBON_AND_BACKSTAGE_CUSTOMIZATIONS", "RIBBON_EXTENSIBILITY", "RICH_STYLES", "SHARED_STRING_TABLE",
    "SINGLE_CELL_TABLE", "SLICER_CACHE", "SLICERS", "SLIDE_COMMENTS", "SLIDE_LAYOUT", "SLIDE_MASTER",
    "SLIDE", "SLIDE_SYNC_DATA", "SPREADSHEET_PRINTER_SETTINGS", "STYLE_DEFINITIONS", "STYLES_WITH_EFFECTS",
    "TABLE_DEFINITION", "TABLE_STYLES", "THEME_OVERRIDE", "THEME", "THUMBNAIL", "TIME_LINE_CACHE",
    "TIME_LINE", "USER_DEFINED_TAGS", "VBA_DATA", "VBA_PROJECT", "VIEW_PROPERTIES", "VML_DRAWING",
    "VOLATILE_DEPENDENCIES", "WEB_EX_TASKPANES", "WEB_EXTENSION", "WEB_SETTINGS", "WORD_ATTACHED_TOOLBARS",
    "WORD_COMMENTS_EXTENSIBLE", "WORDPROCESSING_COMMENTS_EX", "WORDPROCESSING_COMMENTS_IDS",
    "WORDPROCESSING_COMMENTS", "WORDPROCESSING_PEOPLE", "WORDPROCESSING_PRINTER_SETTINGS",
    "WORKBOOK_PERSON", "WORKBOOK_REVISION_HEADER", "WORKBOOK_REVISION_LOG", "WORKBOOK_STYLES",
    "WORKBOOK_USER_DATA", "WORKSHEET_COMMENTS", "WORKSHEET", "WORKSHEET_SORT_MAP",
    "WORKSHEET_THREADED_COMMENTS", "XML_SIGNATURE"] : List String).Nodup := by
  decide

/-- `schema.rs`: its 9 public items have different names. -/
theorem schema_public_items : ([
    "Schema", "Type", "Issue", "Schema::get", "Schema::root", "Type::child", "Type::values",
    "sort_children", "validate"] : List String).Nodup := by
  decide

/-- `small_str.rs`: its 3 public items have different names. -/
theorem small_str_public_items : ([
    "SmallStr", "SmallStr::new", "SmallStr::as_str"] : List String).Nodup := by
  decide

/-- `strict.rs`: its 2 public items have different names. -/
theorem strict_public_items : ([
    "Package::is_strict", "Package::set_strict"] : List String).Nodup := by
  decide

/-- `units.rs`: its 11 public items have different names. -/
theorem units_public_items : ([
    "emu_to_pixels", "pixels_to_emu", "twips_to_pixels", "pixels_to_twips", "on_off", "twips",
    "half_points", "emu", "percent", "hex_color", "format_hex_color"] : List String).Nodup := by
  decide

/-- `zip.rs`: its 13 public items have different names. -/
theorem zip_public_items : ([
    "Entry", "Archive", "Archive::open", "Archive::entries", "Archive::read", "ZipWriter", "ZipWriter::new",
    "ZipWriter::add", "ZipWriter::add_packed", "ZipWriter::copy", "ZipWriter::finish", "Packed", "pack"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `xml/element.rs`: its 32 public items have different names. -/
theorem xml_element_public_items : ([
    "Attribute", "Node", "Element", "Element::new", "Element::parse", "Element::parse_bytes", "Element::is",
    "Element::to_part", "Element::to_xml", "Element::with_attr", "Element::with_attr_ns",
    "Element::with_child", "Element::with_children", "Element::with_text", "Element::with_declaration",
    "Element::push", "Element::set_attr", "Element::remove_attr", "Element::attr", "Element::attr_ns",
    "Element::elements", "Element::elements_mut", "Element::child", "Element::child_mut",
    "Element::child_local", "Element::children_named", "Element::path", "Element::child_val",
    "Element::descendant", "Element::visit", "Element::visit_mut", "Element::text"] : List String).Nodup := by
  decide

/-- `xml/escape.rs`: its 4 public items have different names. -/
theorem xml_escape_public_items : ([
    "decode", "unescape", "escape_text", "escape_attribute"] : List String).Nodup := by
  decide

/-- `xml/mod.rs`: its 4 items have different names. -/
theorem xml_mod_public_items : ([
    "element", "escape", "reader", "writer"] : List String).Nodup := by
  decide

/-- `xml/reader.rs`: its 20 public items have different names. -/
theorem xml_reader_public_items : ([
    "Event", "Start", "Start::is", "RawAttribute", "RawAttribute::value", "Reader", "Reader::new",
    "Reader::depth", "Reader::position", "Reader::next", "Reader::namespace", "Reader::attributes",
    "Reader::attr", "Reader::raw_attr", "Reader::attr_ns", "Reader::next_child", "Reader::root",
    "Reader::skip_element", "Reader::text_content", "Reader::read_element"] : List String).Nodup := by
  decide

/-- `xml/writer.rs`: its 18 public items have different names. -/
theorem xml_writer_public_items : ([
    "Writer", "Writer::new", "Writer::part", "Writer::set_strict", "Writer::finish", "Writer::len",
    "Writer::is_empty", "Writer::start", "Writer::start_with", "Writer::attr", "Writer::attr_ns",
    "Writer::attr_int", "Writer::text", "Writer::end", "Writer::element", "Writer::open", "Writer::val",
    "Writer::empty"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIOpenXml.PublicItems
