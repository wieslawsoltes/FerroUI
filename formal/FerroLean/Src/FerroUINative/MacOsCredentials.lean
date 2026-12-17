/-!
  # src/FerroUI.Native :: `mac_os_credentials.rs` (#2002)
-/

namespace FerroLean.Src.FerroUINative.MacOsCredentials

inductive MacPasskeyError
  | cancelled | failed | invalidResponse | notHandled | notInteractive | unknown
  deriving DecidableEq, Repr

def MacPasskeyError.isUserCancel : MacPasskeyError → Bool
  | .cancelled => true | _ => false

/-- `mac_os_credentials.rs`: only `cancelled` maps to user cancellation; all other native errors
    remain distinct non-cancel failures. -/
theorem mac_credential_error_cancel_exclusive (e : MacPasskeyError) :
    e.isUserCancel = true ↔ e = .cancelled := by
  cases e <;> decide

end FerroLean.Src.FerroUINative.MacOsCredentials
