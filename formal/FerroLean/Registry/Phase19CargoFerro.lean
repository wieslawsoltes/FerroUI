import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase19CargoFerro : List LawEntry := [
  LawEntry.mk "FerroLean.Src.Tools.CargoFerro.Root.cargo_ferro_coherence_single_root_invariant" "Tools/CargoFerro" "src/tools/cargo-ferro/coherence.rs" "L160-L285" "cargo-ferro coherence check enforces single-root uniqueness (feature-set count <= 1) across multi-target graphs.",
  LawEntry.mk "FerroLean.Src.Tools.CargoFerro.Root.cargo_ferro_coherence_ansi_strip_bound" "Tools/CargoFerro" "src/tools/cargo-ferro/coherence.rs" "L176-L197" "cargo-ferro strip_ansi_escapes preserves length bound and strips ANSI color markers before parsing cargo tree.",
  LawEntry.mk "FerroLean.Src.Tools.CargoFerro.Root.cargo_ferro_sccache_split_incremental_monotone" "Tools/CargoFerro" "src/tools/cargo-ferro/sccache.rs" "L36-L100" "cargo-ferro build_cargo_plan disables profile incremental globally and emits 2*k per-package split-incremental overrides.",
  LawEntry.mk "FerroLean.Src.Tools.CargoFerro.Root.cargo_ferro_commands_target_partition" "Tools/CargoFerro" "src/tools/cargo-ferro/commands.rs" "L1-L120" "cargo-ferro command parser cleanly partitions BuildTarget::Web vs BuildTarget::Desktop.",
  LawEntry.mk "FerroLean.Src.Tools.CargoFerro.Root.cargo_ferro_doctor_msrv_order_reflexive_transitive" "Tools/CargoFerro" "src/tools/cargo-ferro/doctor.rs" "L1-L120" "cargo-ferro doctor MSRV (major, minor) comparison forms a reflexive, transitive preorder.",
  LawEntry.mk "FerroLean.Src.Tools.CargoFerro.Root.cargo_ferro_json_escape_non_shrinking" "Tools/CargoFerro" "src/tools/cargo-ferro/json.rs" "L1-L80" "cargo-ferro minimal zero-dependency JSON serializer preserves escaped string non-shrinking length invariant.",
  LawEntry.mk "FerroLean.Src.Tools.CargoFerro.Root.cargo_ferro_workspace_member_partition" "Tools/CargoFerro" "src/tools/cargo-ferro/workspace.rs" "L1-L120" "cargo-ferro workspace discovery cleanly partitions editable app packages vs FerroUI framework packages.",
  LawEntry.mk "FerroLean.Src.Tools.CargoFerro.Root.cargo_ferro_lib_normalize_prefix_idempotent" "Tools/CargoFerro" "src/tools/cargo-ferro/lib.rs" "L1-L80" "cargo-ferro normalize_args strips a leading cargo subcommand `ferro` prefix idempotently.",
  LawEntry.mk "FerroLean.Src.Tools.CargoFerro.Root.cargo_ferro_main_exit_code_bounded" "Tools/CargoFerro" "src/tools/cargo-ferro/main.rs" "L1-L15" "cargo-ferro main entrypoint maps Ok/Err cleanly to bounded process exit codes."
]

end FerroLean.Registry
