/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlLoader.Root
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.Root

def regCaptureRoot (scopeUri : String) (curRoot : Option Nat) (reqUri : Option String) (rootId : Nat) : Option Nat :=
  if reqUri != some scopeUri || curRoot.isSome then curRoot else some rootId

theorem binding_capture_register_root_once_and_uri_guard (u : String) (r1 r2 : Nat) :
    regCaptureRoot u none (some u) r1 = some r1 ∧
    regCaptureRoot u (some r1) (some u) r2 = some r1 ∧
    regCaptureRoot u none none r1 = none := by
  simp [regCaptureRoot]

/-- Model of `built_in_types.rs::unresolved_type_hint`: hints are emitted ONLY for the default
    FerroUI XML namespace AND ONLY when the lookup returns at least one known built-in crate. -/
def ferroDefaultXmlNs : String := "https://github.com/ferroui"

def unresolvedTypeHint (xmlNs : String) (crates : List String) : Option (List String) :=
  if xmlNs = ferroDefaultXmlNs then
    match crates with
    | [] => none
    | cs => some cs
  else
    none

/-- `built_in_types.rs`: non-default XML namespaces never emit a built-in crate hint; empty
    lookup yields `none`; non-empty lookup in the default namespace yields the exact crate list. -/
theorem built_in_types_namespace_hint_guard (xmlNs : String) (c : String) (cs : List String) :
    (xmlNs ≠ ferroDefaultXmlNs → unresolvedTypeHint xmlNs (c :: cs) = none) ∧
    unresolvedTypeHint ferroDefaultXmlNs [] = none ∧
    unresolvedTypeHint ferroDefaultXmlNs (c :: cs) = some (c :: cs) := by
  refine ⟨?_, by simp [unresolvedTypeHint], by simp [unresolvedTypeHint]⟩
  intro hne
  simp [unresolvedTypeHint, hne]

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.Root
