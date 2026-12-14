/-!
  # FerroLean.External.XamlX.XamlX.Emit
-/

namespace FerroLean.External.XamlX.XamlX.Emit

def getLocalAlloc (locals : List Nat) (node : Nat) (throwUninit : Bool) : Option (List Nat) :=
  if locals.contains node then some locals
  else if throwUninit then none
  else some (node :: locals)

theorem emit_locals_memoizing_allocator_no_dup_growth (locals : List Nat) (node : Nat) (th : Bool) :
    (locals.contains node = true → getLocalAlloc locals node th = some locals) ∧
    (locals.contains node = false → getLocalAlloc locals node true = none) ∧
    (locals.contains node = false → getLocalAlloc locals node false = some (node :: locals)) := by
  unfold getLocalAlloc
  refine ⟨fun h => by rw [h]; rfl, fun h => by rw [h]; rfl, fun h => by rw [h]; rfl⟩

end FerroLean.External.XamlX.XamlX.Emit
