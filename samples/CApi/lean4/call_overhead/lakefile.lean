import Lake
open Lake DSL

package call_overhead where
  leanOptions := #[
    ⟨`autoImplicit, false⟩,
    ⟨`relaxedAutoImplicit, false⟩,
    ⟨`warningAsError, true⟩
  ]

require ferroui from "../../../../bindings/lean4/full"

@[default_target]
lean_exe call_overhead where
  root := `Main
