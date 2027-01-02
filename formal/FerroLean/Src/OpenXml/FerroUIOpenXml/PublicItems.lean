/-!
  # FerroUI.OpenXml: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXml.PublicItems

/-- `compatibility.rs`: its 6 public items have different names. -/
theorem compatibility_public_items : ([
    "select", "fallback", "alternate", "chart_requirement", "is_chart_requirement", "resolve"] : List String).Nodup := by
  decide

/-- `ct.rs`: its 1 public item has a name. -/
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
    "requirement", "InkPoint", "InkPoint::new", "InkPoint::with_force", "InkTip", "InkBrush", "InkBrush::pen",
    "InkBrush::highlighter", "InkShape", "InkStroke", "InkStroke::shape", "InkStroke::is_near", "Ink",
    "Ink::read", "Ink::to_element", "Ink::bounds", "Ink::size", "Ink::erase"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 15 items have different names. -/
theorem lib_items : ([
    "compatibility", "ct", "error", "flat", "ink", "ns", "package", "password", "properties", "rel", "schema",
    "small_str", "units", "xml", "zip"] : List String).Nodup := by
  decide

set_option maxRecDepth 20000 in
/-- `namespaces.rs`: its 177 items have different names. -/
theorem namespaces_items : ([
    "NONE", "XML", "A", "A14", "A15", "A16", "A1611", "A3DANIM", "AANIM", "AC", "ACLSH", "ADEC", "AHYP", "AIF",
    "AINK", "ALF", "AM3D", "AOE", "AP", "ASK", "ASL", "ASVG", "AX", "B", "C", "C14", "C15", "C16", "C16AC",
    "C16R3", "CDIP", "CDR", "CDR14", "CLBL", "COM14", "COMP", "CP", "CPPR", "CR", "CS", "CT", "CX", "DC",
    "DCTERMS", "DGM", "DGM14", "DGM1611", "DGM1612", "DS", "DSP", "EMMA", "INKML", "LC", "LP", "M", "MA", "MC",
    "MD", "MSINK", "MSO", "MSO14", "NTNS", "O", "OAC", "OEL", "OP", "P", "P14", "P15", "P16", "P1710", "P173",
    "P184", "P188", "P1912", "P202", "P216", "P223", "P228", "P232", "PACKAGING", "PAV", "PC", "PC2", "PC226",
    "PIC", "PIC14", "PJ15", "PROAM", "PVML", "R", "SL", "SLE", "T", "THM15", "TSLE", "V", "VT", "W", "W10",
    "W14", "W15", "W16CEX", "W16CID", "W16CUR", "W16DU", "W16SDTDH", "W16SDTFL", "W16SE", "WE", "WETP", "WNE",
    "WOE", "WP", "WP14", "WP15", "WPC", "WPG", "WPS", "X", "X12AC", "X14", "X14AC", "X15", "X15AC", "X16",
    "X16R2", "X16R3", "XCALCF", "XDA", "XDR", "XDR14", "XFPB", "XLECS", "XLECS2", "XLMSFORMS", "XLPAR",
    "XLPCALC", "XLPDA", "XLPDS", "XLPR", "XLRD", "XLRD2", "XLRDWI", "XLRVR", "XLRVREL", "XLTC", "XLTC2",
    "XLWCV", "XNE", "XNSV", "XPDL", "XPRD", "XR", "XR10", "XR16", "XR2", "XR3", "XR5", "XR6", "XR9", "XSD",
    "XVML", "XXDSV", "XXL21", "XXLNP", "XXPIM", "XXPVI", "XSI", "DCMITYPE", "PKG", "TYPES", "RELS", "SVG",
    "XHTML", "KNOWN", "STRICT"] : List String).Nodup := by
  decide

/-- `ns.rs`: its 7 public items have different names. -/
theorem ns_public_items : ([
    "Ns", "Ns::intern", "Ns::known", "Ns::of_prefix", "Ns::uri", "Ns::strict_uri", "Ns::prefix"] : List String).Nodup := by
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
theorem rel_items : ([
    "OFFICE_DOCUMENT", "HYPERLINK", "ATTACHED_TEMPLATE", "SUB_DOCUMENT", "VIDEO", "AUDIO", "MEDIA",
    "ALTERNATIVE_FORMAT_IMPORT", "CALCULATION_CHAIN", "CELL_METADATA", "CHART_COLOR_STYLE", "CHART_DRAWING",
    "CHART", "CHART_STYLE", "CHARTSHEET", "COMMENT_AUTHORS", "CONNECTIONS", "CONTROL_PROPERTIES",
    "CORE_FILE_PROPERTIES", "CUSTOM_DATA", "CUSTOM_DATA_PROPERTIES", "CUSTOM_FILE_PROPERTIES",
    "CUSTOM_PROPERTY", "CUSTOM_XML_MAPPINGS", "CUSTOM_XML", "CUSTOM_XML_PROPERTIES", "CUSTOMIZATION",
    "DIAGRAM_COLORS", "DIAGRAM_DATA", "DIAGRAM_LAYOUT_DEFINITION", "DIAGRAM_PERSIST_LAYOUT", "DIAGRAM_STYLE",
    "DIALOGSHEET", "DIGITAL_SIGNATURE_ORIGIN", "DOCUMENT_SETTINGS", "DOCUMENT_TASKS", "DRAWINGS",
    "EMBEDDED_CONTROL_PERSISTENCE_BINARY_DATA", "EMBEDDED_CONTROL_PERSISTENCE", "EMBEDDED_OBJECT",
    "EMBEDDED_PACKAGE", "ENDNOTES", "EXCEL_ATTACHED_TOOLBARS", "EXTENDED_CHART", "EXTENDED_FILE_PROPERTIES",
    "EXTERNAL_WORKBOOK", "FEATURE_PROPERTY_BAGS", "FONT", "FONT_TABLE", "FOOTER", "FOOTNOTES",
    "GLOSSARY_DOCUMENT", "HANDOUT_MASTER", "HEADER", "IMAGE", "INTERNATIONAL_MACRO_SHEET", "LABEL_INFO",
    "LEGACY_DIAGRAM_TEXT_INFO", "LEGACY_DIAGRAM_TEXT", "MACRO_SHEET", "MAIL_MERGE_SOURCE",
    "MAIL_MERGE_RECIPIENT_DATA", "MODEL3_DREFERENCE_RELATIONSHIP", "NAMED_SHEET_VIEWS", "NOTES_MASTER",
    "NOTES_SLIDE", "NUMBERING_DEFINITIONS", "PIVOT_TABLE_CACHE_DEFINITION", "PIVOT_TABLE_CACHE_RECORDS",
    "PIVOT_TABLE", "POWER_POINT_AUTHORS", "POWER_POINT_COMMENT", "PRESENTATION_PROPERTIES", "QUERY_TABLE",
    "QUICK_ACCESS_TOOLBAR_CUSTOMIZATIONS", "RD_ARRAY", "RD_RICH_VALUE", "RD_RICH_VALUE_STRUCTURE",
    "RD_RICH_VALUE_TYPES", "RD_RICH_VALUE_WEB_IMAGE", "RD_SUPPORTING_PROPERTY_BAG",
    "RD_SUPPORTING_PROPERTY_BAG_STRUCTURE", "RIBBON_AND_BACKSTAGE_CUSTOMIZATIONS", "RIBBON_EXTENSIBILITY",
    "RICH_STYLES", "SHARED_STRING_TABLE", "SINGLE_CELL_TABLE", "SLICER_CACHE", "SLICERS", "SLIDE_COMMENTS",
    "SLIDE_LAYOUT", "SLIDE_MASTER", "SLIDE", "SLIDE_SYNC_DATA", "SPREADSHEET_PRINTER_SETTINGS",
    "STYLE_DEFINITIONS", "STYLES_WITH_EFFECTS", "TABLE_DEFINITION", "TABLE_STYLES", "THEME_OVERRIDE", "THEME",
    "THUMBNAIL", "TIME_LINE_CACHE", "TIME_LINE", "USER_DEFINED_TAGS", "VBA_DATA", "VBA_PROJECT",
    "VIEW_PROPERTIES", "VML_DRAWING", "VOLATILE_DEPENDENCIES", "WEB_EX_TASKPANES", "WEB_EXTENSION",
    "WEB_SETTINGS", "WORD_ATTACHED_TOOLBARS", "WORD_COMMENTS_EXTENSIBLE", "WORDPROCESSING_COMMENTS_EX",
    "WORDPROCESSING_COMMENTS_IDS", "WORDPROCESSING_COMMENTS", "WORDPROCESSING_PEOPLE",
    "WORDPROCESSING_PRINTER_SETTINGS", "WORKBOOK_PERSON", "WORKBOOK_REVISION_HEADER", "WORKBOOK_REVISION_LOG",
    "WORKBOOK_STYLES", "WORKBOOK_USER_DATA", "WORKSHEET_COMMENTS", "WORKSHEET", "WORKSHEET_SORT_MAP",
    "WORKSHEET_THREADED_COMMENTS", "XML_SIGNATURE"] : List String).Nodup := by
  decide

/-- `schema.rs`: its 9 public items have different names. -/
theorem schema_public_items : ([
    "Schema", "Type", "Issue", "Schema::get", "Schema::root", "Type::child", "Type::values", "sort_children",
    "validate"] : List String).Nodup := by
  decide

/-- `small_str.rs`: its 3 public items have different names. -/
theorem small_str_public_items : ([
    "SmallStr", "SmallStr::new", "SmallStr::as_str"] : List String).Nodup := by
  decide

/-- `strict.rs`: its 4 public items have different names. -/
theorem strict_public_items : ([
    "transitional_type", "strict_type", "Package::is_strict", "Package::set_strict"] : List String).Nodup := by
  decide

/-- `zip.rs`: its 13 public items have different names. -/
theorem zip_public_items : ([
    "Entry", "Archive", "Archive::open", "Archive::entries", "Archive::read", "ZipWriter", "ZipWriter::new",
    "ZipWriter::add", "ZipWriter::add_packed", "ZipWriter::copy", "ZipWriter::finish", "Packed", "pack"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `xml/element.rs`: its 32 public items have different names. -/
theorem xml_element_public_items : ([
    "Attribute", "Node", "Element", "Element::new", "Element::parse", "Element::parse_bytes", "Element::is",
    "Element::to_part", "Element::to_xml", "Element::with_attr", "Element::with_attr_ns", "Element::with_child",
    "Element::with_children", "Element::with_text", "Element::with_declaration", "Element::push",
    "Element::set_attr", "Element::remove_attr", "Element::attr", "Element::attr_ns", "Element::elements",
    "Element::elements_mut", "Element::child", "Element::child_mut", "Element::child_local",
    "Element::children_named", "Element::path", "Element::child_val", "Element::descendant", "Element::visit",
    "Element::visit_mut", "Element::text"] : List String).Nodup := by
  decide

/-- `xml/escape.rs`: its 4 public items have different names. -/
theorem xml_escape_public_items : ([
    "decode", "unescape", "escape_text", "escape_attribute"] : List String).Nodup := by
  decide

/-- `xml/mod.rs`: its 4 items have different names. -/
theorem xml_mod_items : ([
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
