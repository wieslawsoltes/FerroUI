import Lake
open Lake DSL

package hello_world where
  leanOptions := #[
    ⟨`autoImplicit, false⟩,
    ⟨`relaxedAutoImplicit, false⟩,
    ⟨`warningAsError, true⟩
  ]

require ferroui_sel from "ferroui"

@[default_target]
lean_exe hello_world where
  root := `Main
