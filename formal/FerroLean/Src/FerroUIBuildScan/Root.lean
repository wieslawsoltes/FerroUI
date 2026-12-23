/-!
  # FerroLean.Src.FerroUIBuildScan.Root
-/

namespace FerroLean.Src.FerroUIBuildScan.Root

-- 2. src/FerroUI.Build.Scan (`compiled_names.rs:L137-160`)
def isDeferredOf (a b : String) : Bool := a == b ++ "_deferred"

def namesCollide (a b : String) : Bool := a == b || isDeferredOf a b || isDeferredOf b a

theorem build_scan_names_collide_refl_symm (a b : String) :
    namesCollide a a = true ∧ namesCollide a b = namesCollide b a := by
  unfold namesCollide
  constructor
  · simp
  · by_cases h : a = b
    · subst h; simp
    · have h1 : (a == b) = false := beq_false_of_ne h
      have h2 : (b == a) = false := beq_false_of_ne (Ne.symm h)
      simp [h1, h2, Bool.or_comm]

end FerroLean.Src.FerroUIBuildScan.Root
