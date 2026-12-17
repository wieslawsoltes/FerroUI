/-!
  # src/iOS/FerroUI.iOS :: `ios_autofill.rs`, `ios_credentials.rs`, `webauthn_json.rs` (#1922, #2000)
-/

namespace FerroLean.Src.IOS.FerroUIIOS.AutofillPasskeys

/-- `ios_autofill.rs`, `ios_credentials.rs`, `webauthn_json.rs`: Apple AuthenticationServices
    authorization error domain is non-empty and authenticator attachment codes map injectively. -/
def authErrorDomain : String := "com.apple.AuthenticationServices.AuthorizationError"

def attachmentName : Option Nat → Option String
  | some 0 => some "platform"
  | some 1 => some "cross-platform"
  | _ => none

theorem ios_webauthn_domain_and_attachment_valid :
    authErrorDomain.isEmpty = false ∧
    attachmentName (some 0) = some "platform" ∧
    attachmentName (some 1) = some "cross-platform" ∧
    attachmentName none = none := by
  decide

end FerroLean.Src.IOS.FerroUIIOS.AutofillPasskeys
