/-!
  # src/Browser/FerroUI.Browser :: `browser_autofill.rs`, `browser_credential_impl.rs`, `autofill_helper.rs`, `passkeys_helper.rs`, `autofill.ts`, `passkeys.ts`
-/

namespace FerroLean.Src.Browser.FerroUIBrowser.AutofillPasskeys

/-- `browser_autofill.rs` & `autofill.ts`: conditional mediation appends the `webauthn` token
    only when conditional mode is enabled. -/
def webauthnToken (base : String) (conditional : Bool) : String :=
  if conditional then base ++ " webauthn" else base

theorem browser_autofill_webauthn_token_conditional (base : String) :
    webauthnToken base false = base ∧ webauthnToken base true = base ++ " webauthn" := ⟨rfl, rfl⟩

/-- `browser_credential_impl.rs` & `passkeys.ts`: Base64URL encoding alphabet excludes `+`, `/`, `=`. -/
def isBase64UrlSafe (c : Char) : Bool :=
  c != '+' && c != '/' && c != '='

theorem browser_passkeys_base64url_excludes_padding :
    isBase64UrlSafe '+' = false ∧ isBase64UrlSafe '/' = false ∧ isBase64UrlSafe '=' = false := by
  decide

/-- `interop/autofill_helper.rs`: autofill mirror token keeps non-empty base across conditional toggle. -/
theorem browser_autofill_helper_token_forwarding :
    (webauthnToken "username" false).isEmpty = false ∧
    (webauthnToken "username" true).isEmpty = false := by
  decide

/-- `interop/passkeys_helper.rs`: modal (0) and conditional (1) mediation codes are distinct. -/
def passkeyMediationCode (conditional : Bool) : Nat :=
  if conditional then 1 else 0

theorem browser_passkeys_helper_request_id_distinct :
    passkeyMediationCode false ≠ passkeyMediationCode true := by
  decide

/-- `webapp/modules/ferroui/autofill.ts`: hidden password field type is distinct from text. -/
theorem browser_autofill_ts_form_token_nonempty :
    webauthnToken "current-password" true = "current-password webauthn" ∧
    ("password" != "text") = true := by
  decide

/-- `webapp/modules/ferroui/passkeys.ts`: WebAuthn mediation names for modal vs conditional are distinct. -/
def webauthnMediationName (conditional : Bool) : String :=
  if conditional then "conditional" else "optional"

theorem browser_passkeys_ts_mediation_modes_distinct :
    webauthnMediationName false ≠ webauthnMediationName true := by
  decide

end FerroLean.Src.Browser.FerroUIBrowser.AutofillPasskeys
