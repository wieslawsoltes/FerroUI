/-!
  # FerroLean.Src.FerroUIDependencyInjection.Root
-/

namespace FerroLean.Src.FerroUIDependencyInjection.Root

/-- `DependencyInjection` scope validation (`0=Singleton, 1=Scoped, 2=Transient`). -/
def diValidateLifetime (parentLifetime childLifetime : Nat) (fromRoot validateScopes : Bool) : Nat :=
  if !validateScopes then 0
  else if childLifetime == 1 && parentLifetime == 0 then 1  -- ScopedInSingleton
  else if childLifetime == 1 && fromRoot then 2             -- ScopedFromRoot
  else 0

theorem di_scoped_never_captured_by_singleton (fromRoot : Bool) :
    diValidateLifetime 0 1 fromRoot true = 1 := by
  cases fromRoot <;> decide

theorem di_scoped_rejected_from_root :
    diValidateLifetime 2 1 true true = 2 := by
  decide

end FerroLean.Src.FerroUIDependencyInjection.Root
