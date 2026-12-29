import Lake
open Lake DSL

package cranpose_bench where
  leanOptions := #[
    ⟨`autoImplicit, false⟩,
    ⟨`relaxedAutoImplicit, false⟩,
    ⟨`warningAsError, true⟩
  ]

require ferroui from "../../../../bindings/lean4/full"

@[default_target]
lean_exe cranpose_bench where
  root := `Main
