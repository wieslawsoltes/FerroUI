/-!
  # FerroLean.Src.Dock.FerroDockFerro.Behaviors
-/

namespace FerroLean.Src.Dock.FerroDockFerro.Behaviors

def attachTargets (same : Bool) (own ctx : Nat) : List Nat :=
  if same then [own] else [own, ctx]

def detachTargets (same : Bool) (own ctx : Nat) : List Nat :=
  if same then [own] else [ctx, own]

theorem dock_lifecycle_attach_detach_reverse_and_dedup (same : Bool) (own ctx : Nat) :
    detachTargets same own ctx = (attachTargets same own ctx).reverse ∧
    (attachTargets true own ctx).length = 1 := by
  cases same <;> simp [attachTargets, detachTargets]

end FerroLean.Src.Dock.FerroDockFerro.Behaviors
