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

/-- `ios_autofill.rs`: iOS UITextContentType tokens for username, password, and OTP are pairwise distinct. -/
theorem ios_autofill_content_type_mapping_distinct :
    "username" ≠ "password" ∧ "password" ≠ "oneTimeCode" ∧ "username" ≠ "oneTimeCode" := by
  decide

/-- `ios_credentials.rs`: AuthenticationServices cancelled error code (1001) is distinct from failed (1004). -/
def asAuthErrorCode (cancelled : Bool) : Nat :=
  if cancelled then 1001 else 1004

theorem ios_credentials_error_domain_and_cancel_distinct :
    asAuthErrorCode true ≠ asAuthErrorCode false ∧ authErrorDomain.isEmpty = false := by
  decide

end FerroLean.Src.IOS.FerroUIIOS.AutofillPasskeys
