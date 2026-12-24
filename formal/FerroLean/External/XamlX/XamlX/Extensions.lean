/-!
  # FerroLean.External.XamlX.XamlX.Extensions
-/

namespace FerroLean.External.XamlX.XamlX.Extensions

def queryIface (supported : List Nat) (tag : Nat) : Bool × Option Nat :=
  if supported.contains tag then (true, some tag) else (false, none)

theorem query_node_interface_some_iff_supported (sup : List Nat) (tag : Nat) :
    (queryIface sup tag).1 = true ↔ (queryIface sup tag).2 = some tag := by
  unfold queryIface
  cases sup.contains tag <;> simp

end FerroLean.External.XamlX.XamlX.Extensions
