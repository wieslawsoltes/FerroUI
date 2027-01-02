/-!
  # FerroUI.VisualBasic.Compiler: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.VisualBasic.FerroUIVisualBasicCompiler.PublicItems

/-- `lib.rs`: its 4 public items have different names. -/
theorem lib_public_items : ([
    "Compilation", "Compilation::first_error", "compile", "macros_of"] : List String).Nodup := by
  decide

/-- `project.rs`: its 16 public items have different names. -/
theorem project_public_items : ([
    "Project", "Project::new", "Project::with", "Project::with_library", "Source", "Part", "Source::new",
    "Source::with_options", "Source::with_attributes", "Source::standard", "Source::class", "Source::with_host",
    "Source::with_part", "Source::is_class", "Problem", "line_of"] : List String).Nodup := by
  decide

/-- `snippet.rs`: its 3 public items have different names. -/
theorem snippet_public_items : ([
    "Scope", "Compilation::statements", "Compilation::expression"] : List String).Nodup := by
  decide

/-- `types.rs`: its 9 public items have different names. -/
theorem types_public_items : ([
    "literal", "of_basic", "is_object", "is_plain", "is_number", "is_small", "operate", "result_of",
    "result_of_unary"] : List String).Nodup := by
  decide

/-- `walk.rs`: its 3 public items have different names. -/
theorem walk_public_items : ([
    "statements", "expressions_of", "expressions"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `world.rs`: its 40 public items have different names. -/
theorem world_public_items : ([
    "Entity", "Declared", "ProcedureSet", "ProcedureSet::of", "ProcedureSet::any", "ProcedureInfo",
    "ProcedureInfo::is_public", "External", "ConstantInfo", "EnumerationInfo", "EventInfo", "Unit",
    "TypeEntity", "Tables", "World", "Named", "World::new", "World::problem", "World::class",
    "World::class_of_module", "World::class_of_library", "World::class_info", "World::add_field",
    "World::usual_type", "World::member", "World::type_named", "World::find_type", "World::type_of_info",
    "World::name", "World::symbol", "World::symbol_value", "World::constant", "World::fold", "World::qualifier",
    "World::name_in", "World::modules", "World::start", "World::module_kind", "World::tree", "Locals"] : List String).Nodup := by
  decide

/-- `assist/complete.rs`: its 7 public items have different names. -/
theorem assist_complete_public_items : ([
    "SuggestionKind", "Suggestion", "Completion", "Completion::fitting", "type_before", "Compilation::complete",
    "Compilation::procedures_of"] : List String).Nodup := by
  decide

/-- `assist/events.rs`: its 3 public items have different names. -/
theorem assist_events_public_items : ([
    "EventSource", "Handler", "Compilation::event_sources"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `assist/meaning.rs`: its 28 public items have different names. -/
theorem assist_meaning_public_items : ([
    "Kind", "Declaration", "Thing", "Declaration::all_of", "Declaration::name", "Declaration::is_public",
    "Declaration::kind", "View", "View::new", "View::declared_at", "View::declaration", "View::type_thing",
    "View::kind_named", "View::kind_of_type", "View::kind_of_info", "View::kind_of_declaration",
    "View::kind_of", "View::meaning_of", "View::with_object", "View::name", "View::member",
    "View::member_of_kind", "View::name_of", "View::text_of_declaration", "View::text_of", "Kind::of",
    "text_of_value", "text_of_usual"] : List String).Nodup := by
  decide

/-- `assist/mod.rs`: its 6 public items have different names. -/
theorem assist_mod_public_items : ([
    "Definition", "OutlineItem", "Compilation::describe", "Compilation::definition", "Compilation::spelling",
    "Compilation::outline"] : List String).Nodup := by
  decide

/-- `assist/signature.rs`: its 6 public items have different names. -/
theorem assist_signature_public_items : ([
    "SignatureHelp", "Callable", "View::signature_of", "View::parameter_at", "View::arguments_at",
    "Compilation::signature"] : List String).Nodup := by
  decide

/-- `body/bind.rs`: its 24 public items have different names. -/
theorem body_bind_public_items : ([
    "Arguments", "Arguments::is_empty", "What", "Use", "Bound", "Body::wrong", "Body::bind", "Body::me",
    "Body::bind_name", "Body::member", "Body::object_member", "Body::usual_member", "Body::members_of",
    "Body::with_arguments", "Body::spot_of", "Body::ensure", "Body::read", "Body::in_result", "Body::store",
    "Body::fitted", "Body::assign", "Body::holds_object", "Body::assign_object", "Body::refer"] : List String).Nodup := by
  decide

/-- `body/call.rs`: its 4 public items have different names. -/
theorem body_call_public_items : ([
    "Body::invoke", "Body::call_with", "Body::hidden", "Body::call_hidden"] : List String).Nodup := by
  decide

/-- `body/expression.rs`: its 7 public items have different names. -/
theorem body_expression_public_items : ([
    "Body::value", "Body::operand", "Body::quiet_kind", "Body::jump_when", "Body::jump_compared", "Body::long",
    "Body::expect_plain"] : List String).Nodup := by
  decide

/-- `body/statement.rs`: its 2 public items have different names. -/
theorem body_statement_public_items : ([
    "Body::block", "Body::has_result"] : List String).Nodup := by
  decide

end FerroLean.Src.VisualBasic.FerroUIVisualBasicCompiler.PublicItems
