/-!
  # FerroLean.Src.FerroUIMcp.SetupTools

  Formal invariant for `src/FerroUI.Mcp/setup_tools.rs`:
  `SetupToolsServiceProvider` enforces cancellation before dispatch and propagates
  `Permissions.allow_property_writes` to mutating scaffolding calls (`ferroui_init`).
-/

namespace FerroLean.Src.FerroUIMcp.SetupTools

/-- Service call admission (`src/FerroUI.Mcp/setup_tools.rs:SetupToolsServiceProvider::call`):
    cancelled requests always fail closed, and mutating tools require `allowPropertyWrites`. -/
def setupToolCallAllowed (cancelled isReadOnly allowPropertyWrites : Bool) : Bool :=
  !cancelled && (isReadOnly || allowPropertyWrites)

theorem ferroui_mcp_setup_tools_write_permission_enforced (ro wr : Bool) :
    setupToolCallAllowed true ro wr = false ∧
    setupToolCallAllowed false false false = false ∧
    setupToolCallAllowed false false true = true ∧
    setupToolCallAllowed false true false = true := by
  cases ro <;> cases wr <;> decide

end FerroLean.Src.FerroUIMcp.SetupTools
