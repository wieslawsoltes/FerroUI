import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S5aMarkupAndReload : List LawEntry := [
  { theoremName := "FerroLean.XamlX.Transform.whitespace_normalization_len_nonincreasing_and_idempotent"
    subsystem   := "XamlX"
    sourceFile  := "external/XamlX/src/XamlX/transform/whitespace_normalization.rs"
    sourceLines := "L17-L72"
    summary     := "XamlX whitespace collapsing reduces runs of whitespace to single spaces, never increases length, and is idempotent." },
  { theoremName := "FerroLean.XamlX.Diagnostics.diagnostic_severity_error_trichotomy"
    subsystem   := "XamlX"
    sourceFile  := "external/XamlX/src/XamlX/diagnostics/context_diagnostic_extensions.rs"
    sourceLines := "L98-L109"
    summary     := "XamlX error escalation filters severity >= Error (2) and partitions outcomes into Ok (0), Single (1), or Aggregate (>=2)." },
  { theoremName := "FerroLean.XamlX.Emit.emit_locals_memoizing_allocator_no_dup_growth"
    subsystem   := "XamlX"
    sourceFile  := "external/XamlX/src/XamlX/emit/xaml_emit_context_with_locals.rs"
    sourceLines := "L41-L65"
    summary     := "XamlEmitContextWithLocals caches allocated locals per node without growing on hit or on throw_on_uninit miss." },
  { theoremName := "FerroLean.XamlX.TypeSystem.pooled_local_dispose_idempotent_and_conserves_count"
    subsystem   := "XamlX"
    sourceFile  := "external/XamlX/src/XamlX/type_system/xaml_locals_pool.rs"
    sourceLines := "L24-L65"
    summary     := "PooledLocal::dispose is idempotent (second dispose is no-op) and borrow-then-dispose conserves pool size." },
  { theoremName := "FerroLean.XamlX.Root.xaml_error_hierarchy_disjoint_xml_vs_type_system"
    subsystem   := "XamlX"
    sourceFile  := "external/XamlX/src/XamlX/exceptions.rs"
    sourceLines := "L182-L240"
    summary     := "XamlError variants satisfy Parse -> XmlException and mutual disjointness between XmlException and TypeSystemException." },
  { theoremName := "FerroLean.XamlX.Compiler.xaml_compiler_default_17_passes_ordering"
    subsystem   := "XamlX"
    sourceFile  := "external/XamlX/src/XamlX/compiler/xaml_compiler.rs"
    sourceLines := "L30-L66"
    summary     := "XamlCompiler default pipeline registers 16 main transformers + 1 FlattenAst simplifier (17 total) with required pass ordering." },
  { theoremName := "FerroLean.XamlX.Extensions.query_node_interface_some_iff_supported"
    subsystem   := "XamlX"
    sourceFile  := "external/XamlX/src/XamlX/extensions/query_interface.rs"
    sourceLines := "L23-L48"
    summary     := "query_node_interface returns Some iff the queried interface tag is supported, leaving slot unchanged otherwise." },
  { theoremName := "FerroLean.Markup.ContainerQuery.container_query_fsm_alternates_feature_combinator"
    subsystem   := "Markup"
    sourceFile  := "src/Markup/FerroUI.Markup/markup/parsers/container_query_grammar.rs"
    sourceLines := "L55-L198"
    summary     := "Container query 3-state FSM transitions Start->Middle on feature and Middle->Start on combinator, alternating strictly." },
  { theoremName := "FerroLean.Markup.Data.binding_ptr_identity_equivalence_invariant"
    subsystem   := "Markup"
    sourceFile  := "src/Markup/FerroUI.Markup/data/binding.rs"
    sourceLines := "L26-L54"
    summary     := "Binding pointer identity equality is reflexive, symmetric, transitive, and invariant under field mutations." },
  { theoremName := "FerroLean.MarkupSyntax.SelectorGrammar.selector_subslice_span_range_bounds"
    subsystem   := "Markup Syntax"
    sourceFile  := "src/Markup/FerroUI.Markup.Syntax/selector_grammar/spans.rs"
    sourceLines := "L31-L67"
    summary     := "SelectorGrammar subslice byte range start..start+len satisfies start <= end, end - start = len, and end <= input_len." },
  { theoremName := "FerroLean.MarkupXaml.Root.eager_parent_stack_enumerator_in_bounds_and_exhausts"
    subsystem   := "Markup XAML"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml/eager_parent_stack_enumerator.rs"
    sourceLines := "L17-L42"
    summary     := "EagerParentStackEnumerator decrements current_index only when > 0, ensuring valid index < len and terminal absorption at 0." },
  { theoremName := "FerroLean.MarkupXaml.Converters.points_list_parser_even_length_bijection"
    subsystem   := "Markup XAML"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml/converters/points_list_type_converter.rs"
    sourceLines := "L17-L27"
    summary     := "PointsListTypeConverter succeeds iff token stream has even length and yields exact 2*points.length = tokens.length." },
  { theoremName := "FerroLean.MarkupXaml.Templates.data_template_match_none_and_recycle_short_circuit"
    subsystem   := "Markup XAML"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml/templates/data_template.rs"
    sourceLines := "L25-L101"
    summary     := "DataTemplate::match_ universally accepts when data_type=None, rejects None data when typed, and recycles existing controls." },
  { theoremName := "FerroLean.MarkupXaml.Styling.resource_include_reentrancy_guard_and_once_latch"
    subsystem   := "Markup XAML"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml/styling/resource_include.rs"
    sourceLines := "L73-L168"
    summary     := "ResourceInclude blocks reentrant lookup while loading=true and idempotently returns cached dictionary once loaded." },
  { theoremName := "FerroLean.MarkupXaml.Diagnostics.xaml_source_file_uri_prefix_and_escape_bound"
    subsystem   := "Markup XAML"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml/diagnostics/xaml_source_info.rs"
    sourceLines := "L218-L235"
    summary     := "XamlSourceInfo::file_uri escapes special chars to at most 3 chars each, keeping output bounded by 8 + 3*path.length." },
  { theoremName := "FerroLean.MarkupXaml.Data.dynamic_resource_seq_gate_rejects_stale_and_dup"
    subsystem   := "Markup XAML"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml/data/dynamic_resource_expression.rs"
    sourceLines := "L225-L249"
    summary     := "DynamicResourceExpression replays resource change iff event.seq > looked_up_at, ignoring duplicate or older events." },
  { theoremName := "FerroLean.MarkupXaml.Parsers.property_parser_parenthesized_requires_owner_and_close"
    subsystem   := "Markup XAML"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml/parsers/mod.rs"
    sourceLines := "L1-L5"
    summary     := "PropertyParser parenthesized syntax (Owner.Prop) succeeds iff owner is present, closing paren matched, and input consumed." },
  { theoremName := "FerroLean.MarkupXamlLoader.Runtime.grid_length_unit_discriminant_bijection_0_to_2"
    subsystem   := "XAML Loader"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml.Loader/runtime/value_parser.rs"
    sourceLines := "L33-L64"
    summary     := "RuntimeCompileTimeValueParser maps GridUnitType discriminants bijectively on {0,1,2} and rejects all >= 3." },
  { theoremName := "FerroLean.MarkupXamlLoader.RustEmitter.bytecode_image_append_only_preserves_prior_slices"
    subsystem   := "XAML Loader"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml.Loader/rust_emitter/bytecode_image.rs"
    sourceLines := "L17-L63"
    summary     := "BytecodeImage append-only buffer preserves every previously packed slice offset+len <= bytes.len across appends." },
  { theoremName := "FerroLean.MarkupXamlLoader.BackEnd.assignment_plan_value_type_singleton_nonempty"
    subsystem   := "XAML Loader"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml.Loader/back_end/assignment.rs"
    sourceLines := "L62-L97"
    summary     := "XAML assignment_plan collapses value-type setter list to singleton while preserving non-emptiness for all inputs." },
  { theoremName := "FerroLean.MarkupXamlLoader.Root.binding_capture_register_root_once_and_uri_guard"
    subsystem   := "XAML Loader"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml.Loader/binding_capture.rs"
    sourceLines := "L24-L106"
    summary     := "BindingCaptureScope binds root at most once and only when URI matches active scope." },
  { theoremName := "FerroLean.MarkupXamlLoader.Parsers.property_reference_unique_colon_dot_and_nonempty_name"
    subsystem   := "XAML Loader"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml.Loader/parsers/mod.rs"
    sourceLines := "L1-L5"
    summary     := "PropertyParser rejects duplicate ':' or '.' qualifiers and always requires a non-empty property name." },
  { theoremName := "FerroLean.MarkupXamlWinUI.Root.load_winui_error_scope_iff_fresh_root"
    subsystem   := "WinUI XAML"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml.WinUI/load.rs"
    sourceLines := "L16-L66"
    summary     := "load_winui short-circuits on migration error and wraps execution in with_xaml_errors iff root_instance is None." },
  { theoremName := "FerroLean.MarkupXamlWinUI.Fixtures.winui_fixture_documents_5_pairwise_distinct"
    subsystem   := "WinUI XAML"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml.WinUI/fixtures/winui_bindings.generated.rs"
    sourceLines := "L890-L919"
    summary     := "WinUI generated fixture dispatch table contains 5 pairwise-distinct XAML document keys under ferres:// root URI." }
]

end FerroLean.Registry
