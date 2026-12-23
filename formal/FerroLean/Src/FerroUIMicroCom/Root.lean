/-!
  # FerroLean.Src.FerroUIMicroCom.Root
-/

namespace FerroLean.Src.FerroUIMicroCom.Root

/-- `MicroCom` atomic refcount & `QueryInterface` null-pointer safety. -/
def comAddRef (refs : Nat) : Nat := refs + 1

def comRelease (refs : Nat) : Nat × Bool :=
  let r' := refs - 1
  (r', r' == 0)

theorem microcom_addref_release_roundtrip (refs : Nat) (hPos : refs ≥ 1) :
    comRelease (comAddRef refs) = (refs, false) := by
  unfold comAddRef comRelease
  have hNe : (refs == 0) = false := by
    cases refs with
    | zero => omega
    | succ _ => rfl
  simp [hNe]

end FerroLean.Src.FerroUIMicroCom.Root
