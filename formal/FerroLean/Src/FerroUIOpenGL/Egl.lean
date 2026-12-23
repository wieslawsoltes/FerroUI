/-!
  # FerroLean.Src.FerroUIOpenGL.Egl
-/

namespace FerroLean.Src.FerroUIOpenGL.Egl

def needsProfileMask (major minor : Nat) : Bool :=
  decide (major > 3) || (decide (major = 3) && decide (minor ≥ 2))

def attrListLen (major minor : Nat) : Nat :=
  if needsProfileMask major minor then 7 else 5

def surfaceTypeCount (allowPbufferOnly : Bool) : Nat :=
  if allowPbufferOnly then 3 else 2

theorem egl_attr_list_odd_termination_and_surface_types (major minor : Nat) (allow : Bool) :
    attrListLen major minor % 2 = 1 ∧
    (needsProfileMask major minor = true ↔ major > 3 ∨ (major = 3 ∧ minor ≥ 2)) ∧
    (surfaceTypeCount allow = 3 ↔ allow = true) := by
  unfold attrListLen needsProfileMask surfaceTypeCount
  refine ⟨?_, ?_, ?_⟩
  · split <;> decide
  · simp [Bool.or_eq_true, Bool.and_eq_true]
  · cases allow <;> simp

end FerroLean.Src.FerroUIOpenGL.Egl
