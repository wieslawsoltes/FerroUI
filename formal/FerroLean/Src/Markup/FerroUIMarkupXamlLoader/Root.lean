/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlLoader.Root
-/

namespace FerroLean.MarkupXamlLoader.Root

def regCaptureRoot (scopeUri : String) (curRoot : Option Nat) (reqUri : Option String) (rootId : Nat) : Option Nat :=
  if reqUri != some scopeUri || curRoot.isSome then curRoot else some rootId

theorem binding_capture_register_root_once_and_uri_guard (u : String) (r1 r2 : Nat) :
    regCaptureRoot u none (some u) r1 = some r1 ∧
    regCaptureRoot u (some r1) (some u) r2 = some r1 ∧
    regCaptureRoot u none none r1 = none := by
  simp [regCaptureRoot]

end FerroLean.MarkupXamlLoader.Root
