/-!
  # src/FerroUI.Base :: `platform/i_autofill_impl.rs`, `platform/i_credential_impl.rs` (#1820, #1821)

  Autofill session/field identifier injectivity and fail-closed default `ICredentialImpl` behavior.
-/

namespace FerroLean.Src.FerroUIWindowingContracts.PlatformAutofillPasskeys

structure AutofillFieldId where
  raw : Nat
  deriving DecidableEq, Repr

structure AutofillSessionId where
  raw : Nat
  deriving DecidableEq, Repr

/-- `i_autofill_impl.rs`: distinct raw field/session IDs denote distinct autofill handles. -/
theorem autofill_ids_injective (a b : Nat) (h : a ≠ b) :
    AutofillFieldId.mk a ≠ AutofillFieldId.mk b ∧
    AutofillSessionId.mk a ≠ AutofillSessionId.mk b := by
  constructor <;> intro heq <;> cases heq <;> exact h rfl

inductive CredentialErrorKind
  | notSupported | cancelled | invalidOptions | securityError | unknown
  deriving DecidableEq, Repr

/-- `i_credential_impl.rs`: default `ICredentialImpl` reports unsupported and fails closed. -/
def defaultCredentialSupported : Bool := false
def defaultCredentialError : CredentialErrorKind := .notSupported

theorem default_credential_impl_fails_closed :
    defaultCredentialSupported = false ∧ defaultCredentialError = .notSupported := ⟨rfl, rfl⟩

end FerroLean.Src.FerroUIWindowingContracts.PlatformAutofillPasskeys
