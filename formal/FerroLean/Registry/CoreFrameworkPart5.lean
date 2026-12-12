import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsCoreFrameworkPart5 : List LawEntry := [
  { theoremName := "FerroLean.ferroui_codebase_catalog_unique_paths"
    subsystem   := "Codebase/Catalog"
    sourceFile  := "formal/FerroLean/CodebaseCatalog.lean"
    sourceLines := "L1-L460"
    summary     := "All 184 FerroUI codebase catalog entries have strictly unique paths (O(N) chunked sorted proof)." },
  { theoremName := "FerroLean.ferroui_codebase_catalog_all_valid"
    subsystem   := "Codebase/Catalog"
    sourceFile  := "formal/FerroLean/CodebaseCatalog.lean"
    sourceLines := "L1-L450"
    summary     := "Every FerroUI crate has non-empty path, positive live file count, and kernel-audited primary law." },
  { theoremName := "FerroLean.ferroui_codebase_catalog_covers_all_domains"
    subsystem   := "Codebase/Catalog"
    sourceFile  := "formal/FerroLean/CodebaseCatalog.lean"
    sourceLines := "L1-L450"
    summary     := "Every one of FerroUI's 10 architectural domains is covered by the machine-checked codebase catalog." },
  { theoremName := "FerroLean.Tooling.motion_loop_total_iterations_pos_and_saturating"
    subsystem   := "Animation/Motion"
    sourceFile  := "src/FerroUI.Motion/src/timer.rs"
    sourceLines := "L83-L95"
    summary     := "LoopSpec::total_iterations is none iff infinite and stays in [1, u32::MAX] via saturating_add." },
  { theoremName := "FerroLean.Tooling.motion_random_bounds_and_mantissa_safe"
    subsystem   := "Animation/Motion"
    sourceFile  := "src/FerroUI.Motion/src/random.rs"
    sourceLines := "L44-L72"
    summary     := "RandomSpec normalizes swapped (min,max), caps decimals <= 6, and bounds 53-bit mantissa < 2^53." },
  { theoremName := "FerroLean.Tooling.motion_stagger_grid_positive"
    subsystem   := "Animation/Motion"
    sourceFile  := "src/FerroUI.Motion/src/stagger.rs"
    sourceLines := "L95-L98"
    summary     := "StaggerSpec::with_grid clamps cols and rows >= 1 preventing zero-division in grid projection." },
  { theoremName := "FerroLean.DirectControlsThemes.ferroui_facade_always_exports_core_triad"
    subsystem   := "Core/Facade"
    sourceFile  := "src/FerroUI/lib.rs"
    sourceLines := "L139-L143"
    summary     := "FerroUI forbid(unsafe_code) facade unconditionally exports base, controls, and markup." },
  { theoremName := "FerroLean.DirectControlsThemes.build_scan_names_collide_refl_symm"
    subsystem   := "Build/Scan"
    sourceFile  := "src/FerroUI.Build.Scan/compiled_names.rs"
    sourceLines := "L137-L160"
    summary     := "Compiled XAML symbol collision relation is reflexive and symmetric." },
  { theoremName := "FerroLean.DirectControlsThemes.build_tasks_deterministic_ids_distinct_mod_u32"
    subsystem   := "Build/Tasks"
    sourceFile  := "src/FerroUI.Build.Tasks/deterministic_id_generator.rs"
    sourceLines := "L14-L30"
    summary     := "DeterministicIdGenerator produces strictly distinct IDs for up to 2^32 invocations." },
  { theoremName := "FerroLean.DirectControlsThemes.ident_macros_rejects_empty_and_leading_digit"
    subsystem   := "Macros/Ident"
    sourceFile  := "src/FerroUI.Ident.Macros/lib.rs"
    sourceLines := "L252-L256"
    summary     := "is_identifier rejects empty strings and leading digits before Ident::new." },
  { theoremName := "FerroLean.DirectControlsThemes.view_macros_route_rejects_segment_after_rest"
    subsystem   := "Macros/View"
    sourceFile  := "src/FerroUI.View.Macros/route.rs"
    sourceLines := "L16-L37"
    summary     := "Route parse_pattern forbids any segment following a terminal Rest (*) wildcard." }
]

end FerroLean.Registry
