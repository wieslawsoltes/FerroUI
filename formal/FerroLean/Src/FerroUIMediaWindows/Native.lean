/-!
  # FerroLean.Src.FerroUIMediaWindows.Native
-/

namespace FerroLean.Src.FerroUIMediaWindows.Native

def d4Mat (i : Nat) : Int × Int × Int × Int :=
  match i with
  | 0 => (1, 0, 0, 1)
  | 1 => (0, 1, -1, 0)
  | 2 => (-1, 0, 0, -1)
  | 3 => (0, -1, 1, 0)
  | 4 => (-1, 0, 0, 1)
  | 5 => (0, 1, 1, 0)
  | 6 => (1, 0, 0, -1)
  | _ => (0, -1, -1, 0)

def det2 (m : Int × Int × Int × Int) : Int := m.1 * m.2.2.2 - m.2.1 * m.2.2.1

theorem windows_mp4_tkhd_d4_orientation_bijection :
    let idx := [0, 1, 2, 3, 4, 5, 6, 7]
    (idx.all fun i => det2 (d4Mat i) == if i ≥ 4 then -1 else 1) = true ∧
    (idx.all fun i => idx.all fun j => !(i != j) || d4Mat i != d4Mat j) = true ∧
    (idx.all fun i => (i % 4) * 90 ≤ 270) = true := by
  decide

end FerroLean.Src.FerroUIMediaWindows.Native
