/-!
  # FerroUI.VisualBasic.Project: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.VisualBasic.FerroUIVisualBasicProject.PublicItems

/-- `app.rs`: its 4 public items have different names. -/
theorem app_public_items : ([
    "App", "App::new", "App::title", "add_app"] : List String).Nodup := by
  decide

/-- `binary.rs`: its 2 public items have different names. -/
theorem binary_public_items : ([
    "VisualBasicProject::from_binary", "VisualBasicProject::to_binary"] : List String).Nodup := by
  decide

/-- `change.rs`: its 10 public items have different names. -/
theorem change_public_items : ([
    "ProjectModule::remove_procedure", "ProjectModule::add_procedure", "ProjectModule::set_macro_options",
    "VisualBasicProject::module_with", "VisualBasicProject::free_macro_name", "VisualBasicProject::add_macro",
    "VisualBasicProject::add_macro_text", "VisualBasicProject::add_document",
    "VisualBasicProject::insert_document", "VisualBasicProject::add_references"] : List String).Nodup := by
  decide

/-- `codepage.rs`: its 7 public items have different names. -/
theorem codepage_public_items : ([
    "CodePage", "CodePage::for_text", "CodePage::fits", "CodePage::decode", "CodePage::encode", "decode",
    "encode"] : List String).Nodup := by
  decide

/-- `designer.rs`: its 14 public items have different names. -/
theorem designer_public_items : ([
    "DesignerNode", "Property", "PropertyValue", "ObjectReference", "ObjectReference::parse", "Property::new",
    "PropertyValue::number", "Head", "read_head", "DesignerNode::parse", "DesignerNode::to_text",
    "DesignerNode::property", "DesignerNode::set", "write_properties"] : List String).Nodup := by
  decide

/-- `documents.rs`: its 2 public items have different names. -/
theorem documents_public_items : ([
    "VisualBasicProject::add_document_modules", "VisualBasicProject::add_usual_references"] : List String).Nodup := by
  decide

/-- `executable.rs`: its 9 public items have different names. -/
theorem executable_public_items : ([
    "Executable", "ExecutableForm", "Executable::new", "Executable::setting", "Executable::to_bytes",
    "Executable::from_bytes", "Executable::join_to", "Executable::in_file", "Executable::length_by_tail"] : List String).Nodup := by
  decide

/-- `files.rs`: its 7 public items have different names. -/
theorem files_public_items : ([
    "ProjectModule::from_file", "ProjectModule::ending", "ProjectModule::to_file", "VisualBasicProject::open",
    "VisualBasicProject::to_files", "VisualBasicProject::caption_of", "VisualBasicProject::shortcuts"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 1 public item has a name. -/
theorem lib_public_items : ([
    "ProjectError"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `model.rs`: its 33 public items have different names. -/
theorem model_public_items : ([
    "ProjectKind", "VisualBasicProject", "Reference", "ReferenceKind", "Reference::library", "Reference::guid",
    "Reference::version", "Reference::path", "Reference::description", "ProjectModule", "Designer",
    "ProjectModule::new", "ProjectModule::standard", "ProjectModule::class", "ProjectModule::document",
    "ProjectModule::source", "ProjectModule::set_source", "ProjectModule::attribute", "ProjectModule::base",
    "ProjectModule::member_attribute", "ProjectModule::set_attribute", "ProjectModule::to_compiler",
    "VisualBasicProject::new", "VisualBasicProject::module", "VisualBasicProject::module_mut",
    "VisualBasicProject::free_name", "VisualBasicProject::setting", "VisualBasicProject::has_code",
    "VisualBasicProject::lock", "VisualBasicProject::unlock", "VisualBasicProject::is_password",
    "VisualBasicProject::parse_options", "VisualBasicProject::to_compiler"] : List String).Nodup := by
  decide

/-- `package.rs`: its 4 public items have different names. -/
theorem package_public_items : ([
    "has_project", "project_of", "set_project", "set_project_bytes"] : List String).Nodup := by
  decide

/-- `protect.rs`: its 7 public items have different names. -/
theorem protect_public_items : ([
    "StoredPassword", "Protection", "StoredPassword::new", "StoredPassword::fits", "Protection::from_texts",
    "Protection::to_texts", "Protection::is_locked"] : List String).Nodup := by
  decide

/-- `resources.rs`: its 6 public items have different names. -/
theorem resources_public_items : ([
    "Resource", "Resources", "Resources::picture", "Resources::text", "Resources::list", "Resource::add_to"] : List String).Nodup := by
  decide

/-- `source.rs`: its 2 public items have different names. -/
theorem source_public_items : ([
    "split", "join"] : List String).Nodup := by
  decide

end FerroLean.Src.VisualBasic.FerroUIVisualBasicProject.PublicItems
