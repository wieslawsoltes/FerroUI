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

end FerroLean.Src.Browser.FerroUIBrowser.AutofillPasskeys
