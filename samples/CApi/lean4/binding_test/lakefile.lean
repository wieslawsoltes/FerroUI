import Lake
open Lake DSL

package binding_test where
  leanOptions := #[
    ⟨`autoImplicit, false⟩,
    ⟨`relaxedAutoImplicit, false⟩,
    ⟨`warningAsError, true⟩
  ]

require ferroui from "../../../../bindings/lean4/full"

@[default_target]
lean_exe binding_test where
  root := `Main
