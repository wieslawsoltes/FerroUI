/-!
  # src/FerroUI.Controls :: `autofill.rs`, `credential_manager.rs` (#1820, #1821)

  Attached autofill enablement/group gating and `CredentialManager` feature lookup fail-closed behavior.
-/

namespace FerroLean.Src.FerroUIControls.AutofillCredentials

/-- `autofill.rs`: an autofill session only activates when autofill is enabled and a service exists. -/
def shouldBeginAutofill (enabled hasService : Bool) : Bool := enabled && hasService

theorem autofill_requires_enabled_and_service (b : Bool) :
    shouldBeginAutofill false b = false ∧
    shouldBeginAutofill b false = false ∧
    shouldBeginAutofill true true = true := by
  cases b <;> exact ⟨rfl, rfl, rfl⟩

/-- `credential_manager.rs`: `CredentialManager::is_supported` is true iff a supported platform
    `ICredentialImpl` is registered on the top level. -/
def managerIsSupported (hasImpl implSupported : Bool) : Bool := hasImpl && implSupported

theorem credential_manager_fails_closed_without_impl (s : Bool) :
    managerIsSupported false s = false ∧ managerIsSupported true s = s := by
  cases s <;> exact ⟨rfl, rfl⟩

end FerroLean.Src.FerroUIControls.AutofillCredentials
