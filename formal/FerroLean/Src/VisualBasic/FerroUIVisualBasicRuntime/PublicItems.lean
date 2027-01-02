/-!
  # FerroUI.VisualBasic.Runtime: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.VisualBasic.FerroUIVisualBasicRuntime.PublicItems

/-- `bytes.rs`: its 2 public items have different names. -/
theorem bytes_public_items : ([
    "Program::to_bytes", "Program::from_bytes"] : List String).Nodup := by
  decide

/-- `convert.rs`: its 20 public items have different names. -/
theorem convert_public_items : ([
    "parse_number", "general", "date_parts", "date_text", "shown", "Value::to_f64", "Value::to_f32",
    "Value::to_i64", "Value::to_i32", "Value::to_i16", "Value::to_u8", "Value::to_bool", "Value::to_currency",
    "Value::to_decimal", "Value::to_date", "Value::to_text", "Value::to_str", "Value::to_object",
    "Value::to_kind", "fixed"] : List String).Nodup := by
  decide

/-- `decimal.rs`: its 19 public items have different names. -/
theorem decimal_public_items : ([
    "Decimal", "Decimal::from_parts", "Decimal::parts", "Decimal::from_i64", "Decimal::from_currency",
    "Decimal::from_f64", "Decimal::to_f64", "Decimal::parse", "Decimal::trimmed", "Decimal::is_zero",
    "Decimal::negated", "Decimal::absolute", "Decimal::is_negative", "Decimal::plus", "Decimal::subtract",
    "Decimal::multiply", "Decimal::divide", "Decimal::truncated", "Decimal::rounded"] : List String).Nodup := by
  decide

/-- `environment.rs`: its 4 public items have different names. -/
theorem environment_public_items : ([
    "Environment", "NoEnvironment", "FileInfo", "FileSystem"] : List String).Nodup := by
  decide

/-- `fault.rs`: its 18 public items have different names. -/
theorem fault_public_items : ([
    "ErrorInfo", "Fault", "FaultKind", "Fault::error", "Fault::described", "Fault::application", "Fault::info",
    "Fault::ask", "Fault::end", "Fault::run", "Fault::into_kind", "Fault::as_error", "Fault::number",
    "Fault::mismatch", "Fault::overflow", "Fault::argument", "Outcome", "message_of"] : List String).Nodup := by
  decide

/-- `format.rs`: its 7 public items have different names. -/
theorem format_public_items : ([
    "weekday", "week_of_year", "format_value", "format_with", "digits_of", "format_choice", "type_of_number"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 16 items have different names. -/
theorem lib_items : ([
    "array", "bytes", "convert", "decimal", "environment", "fault", "format", "library", "machine", "native",
    "object", "operators", "program", "standard", "text", "value"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `library.rs`: its 47 public items have different names. -/
theorem library_public_items : ([
    "Library", "Symbol", "Enumeration", "CallKind", "Class", "MemberInfo", "Signature", "ParameterInfo",
    "ResultType", "TypeInfo", "TypeInfo::to_type", "TypeInfo::name", "Signature::parse", "Signature::text",
    "MemberInfo::signature", "Class::named", "Class::member", "Class::default_name", "Class::has_items",
    "Class::event", "Library::new", "Library::module", "Library::class", "Library::enumeration",
    "Library::constant", "Library::complete", "Library::named", "Library::class_named", "ModuleBuilder",
    "ModuleBuilder::function", "ModuleBuilder::get", "ModuleBuilder::set", "ClassBuilder",
    "ClassBuilder::function", "ClassBuilder::method", "ClassBuilder::member", "ClassBuilder::has",
    "ClassBuilder::get", "ClassBuilder::set", "ClassBuilder::set_object", "ClassBuilder::set_either",
    "ClassBuilder::is_default", "ClassBuilder::is_hidden", "ClassBuilder::event", "ClassBuilder::create",
    "ClassBuilder::items", "ClassBuilder::is_global"] : List String).Nodup := by
  decide

/-- `object.rs`: its 24 public items have different names. -/
theorem object_public_items : ([
    "Object", "HostObject", "Object::new", "Object::of_instance", "Object::downcast", "Object::instance",
    "Object::host", "Object::is", "Object::class_name", "Object::connections", "Object::address", "Instance",
    "Graveyard", "Connections", "Connections::connect", "Connections::disconnect",
    "Connections::connect_module", "Connections::is_empty", "Connections::receivers", "Items", "Enumerator",
    "Enumerator::object", "Enumerator::of_values", "Enumerator::next"] : List String).Nodup := by
  decide

/-- `operators.rs`: its 21 public items have different names. -/
theorem operators_public_items : ([
    "Value::add", "Value::subtract", "Value::multiply", "Value::divide", "Value::divide_whole", "Value::modulo",
    "Value::power", "Value::negate", "Value::join", "Value::and", "Value::or", "Value::xor",
    "Value::equivalent", "Value::implies", "Value::not", "Value::order", "Value::like", "power",
    "compare_texts", "is_same_unit", "is_like"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `program.rs`: its 26 public items have different names. -/
theorem program_public_items : ([
    "Op", "Op::parts", "Op::count", "Op::from_parts", "PlaceInfo", "Base", "Step", "Resize", "Link", "LateCall",
    "Parameter", "Local", "Statement", "Procedure", "ModuleKind", "Target", "ClassMember", "Handlers", "Module",
    "ClassInfo", "Declared", "Program", "Program::procedure_named", "Program::module_named",
    "Procedure::statement_at", "Procedure::line_at"] : List String).Nodup := by
  decide

/-- `text.rs`: its 14 public items have different names. -/
theorem text_public_items : ([
    "Text", "Text::new", "Text::units", "Text::len", "Text::is_empty", "Text::push", "Text::part",
    "Text::to_str", "Text::to_ansi", "Text::from_ansi", "unit_of_ansi", "ansi_of", "lower", "upper"] : List String).Nodup := by
  decide

/-- `value.rs`: its 20 public items have different names. -/
theorem value_public_items : ([
    "Value", "Value::text", "Value::list", "Value::is_empty", "Value::is_null", "Value::is_missing",
    "Value::is_object", "Value::is_array", "Value::is_number", "Value::is_place", "Value::type_name",
    "Value::kind", "Value::var_type", "Type", "Type::name", "Type::first_value", "Member",
    "Member::first_value", "RecordType", "Record"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `machine/calls.rs`: its 57 public items have different names. -/
theorem machine_calls_public_items : ([
    "Arguments", "Call", "Call::count", "Call::argument", "Call::has", "Call::plain", "Call::text",
    "Call::string", "Call::long", "Call::number", "Call::flag", "Call::date", "Call::long_or",
    "Call::number_or", "Call::flag_or", "Call::optional_text", "Call::object", "Call::list", "Call::set",
    "Planned", "Called", "Planned::new", "Finished", "Then", "Continuation", "Fault::after", "Pending", "To",
    "After", "Frame", "Handler", "Activation", "Machine::enter", "Machine::leave", "Machine::postpone",
    "Machine::begin", "Machine::give", "Machine::call_linked", "Machine::plain", "Machine::offered",
    "Machine::invoke", "Machine::call_by_name", "Machine::type_name", "Machine::index", "Machine::call_late",
    "Machine::call_member", "Machine::make", "Machine::make_instance", "Machine::create",
    "Machine::predeclared", "Machine::connect", "Machine::handlers", "Machine::raise", "Machine::plan",
    "Machine::plan_named", "Machine::call", "Machine::unwind_to"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `machine/debug.rs`: its 29 public items have different names. -/
theorem machine_debug_public_items : ([
    "Step", "Stand", "Aside", "FrameInfo", "Variable", "Machine::set_breakpoints", "Machine::set_step",
    "Machine::depth", "Machine::is_watched", "Machine::pauses_at", "Machine::pause", "Machine::is_at_stop",
    "Machine::stand_at_error", "Machine::look", "Machine::put_aside", "Machine::take_back",
    "Machine::end_activation", "Machine::calls", "Machine::variables", "Machine::object_of_call",
    "Machine::places", "Machine::members", "Machine::globals_of", "Machine::plan_code",
    "Machine::set_next_statement", "Machine::stop", "Machine::abandon", "Machine::start", "Machine::start_call"] : List String).Nodup := by
  decide

/-- `machine/errors.rs`: its 3 public items have different names. -/
theorem machine_errors_public_items : ([
    "Machine::handle", "Machine::forget_error", "Machine::resume"] : List String).Nodup := by
  decide

/-- `machine/inspect.rs`: its 5 public items have different names. -/
theorem machine_inspect_public_items : ([
    "Part", "Machine::text_of", "Machine::type_text", "Machine::has_parts", "Machine::parts"] : List String).Nodup := by
  decide

/-- `machine/mod.rs`: its 16 public items have different names. -/
theorem machine_mod_public_items : ([
    "Request", "Progress", "Linked", "Code", "Machine", "Machine::new", "Machine::program",
    "Machine::libraries", "Machine::environment", "Machine::reset", "Machine::object_of_module",
    "Machine::state", "Machine::year", "Machine::convert", "Machine::class_of", "Machine::is_of_class"] : List String).Nodup := by
  decide

/-- `machine/places.rs`: its 8 public items have different names. -/
theorem machine_places_public_items : ([
    "Place", "Machine::follow", "Machine::store_at", "Machine::get_place", "Machine::put_place",
    "Machine::refer", "Machine::resize", "Machine::erase"] : List String).Nodup := by
  decide

/-- `machine/run.rs`: its 5 public items have different names. -/
theorem machine_run_public_items : ([
    "Machine::run", "Machine::run_nested", "Machine::answer", "Machine::answer_form", "Machine::is_running"] : List String).Nodup := by
  decide

/-- `machine/simple.rs`: its 1 public item has a name. -/
theorem machine_simple_public_items : ([
    "run"] : List String).Nodup := by
  decide

/-- `native/declared.rs`: its 1 public item has a name. -/
theorem native_declared_public_items : ([
    "call"] : List String).Nodup := by
  decide

/-- `native/files.rs`: its 4 public items have different names. -/
theorem native_files_public_items : ([
    "NativeFiles", "fault", "NativeFiles::new", "NativeFiles::folder"] : List String).Nodup := by
  decide

/-- `native/mod.rs`: its 7 public items have different names. -/
theorem native_mod_public_items : ([
    "date_of", "NativeEnvironment", "NativeEnvironment::new", "NativeEnvironment::with_offset",
    "NativeEnvironment::with_command_line", "NativeEnvironment::with_settings", "settings_folder"] : List String).Nodup := by
  decide

/-- `standard/collection.rs`: its 4 public items have different names. -/
theorem standard_collection_public_items : ([
    "Collection", "Collection::of_values", "Collection::values", "add"] : List String).Nodup := by
  decide

/-- `standard/constants.rs`: its 1 public item has a name. -/
theorem standard_constants_public_items : ([
    "add"] : List String).Nodup := by
  decide

/-- `standard/conversion.rs`: its 1 public item has a name. -/
theorem standard_conversion_public_items : ([
    "add"] : List String).Nodup := by
  decide

/-- `standard/dates.rs`: its 1 public item has a name. -/
theorem standard_dates_public_items : ([
    "add"] : List String).Nodup := by
  decide

/-- `standard/files.rs`: its 3 public items have different names. -/
theorem standard_files_public_items : ([
    "size_of", "fits", "add"] : List String).Nodup := by
  decide

/-- `standard/financial.rs`: its 1 public item has a name. -/
theorem standard_financial_public_items : ([
    "add"] : List String).Nodup := by
  decide

/-- `standard/information.rs`: its 2 public items have different names. -/
theorem standard_information_public_items : ([
    "ErrObject", "add"] : List String).Nodup := by
  decide

/-- `standard/interaction.rs`: its 1 public item has a name. -/
theorem standard_interaction_public_items : ([
    "add"] : List String).Nodup := by
  decide

/-- `standard/math.rs`: its 1 public item has a name. -/
theorem standard_math_public_items : ([
    "add"] : List String).Nodup := by
  decide

/-- `standard/mod.rs`: its 1 public item has a name. -/
theorem standard_mod_public_items : ([
    "standard_library"] : List String).Nodup := by
  decide

/-- `standard/regular.rs`: its 1 public item has a name. -/
theorem standard_regular_public_items : ([
    "library"] : List String).Nodup := by
  decide

/-- `standard/scripting.rs`: its 1 public item has a name. -/
theorem standard_scripting_public_items : ([
    "library"] : List String).Nodup := by
  decide

/-- `standard/strings.rs`: its 1 public item has a name. -/
theorem standard_strings_public_items : ([
    "add"] : List String).Nodup := by
  decide

end FerroLean.Src.VisualBasic.FerroUIVisualBasicRuntime.PublicItems
