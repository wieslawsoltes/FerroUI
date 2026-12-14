/-!
  # FerroLean.Src.Dock.FerroDockModel.Io
-/

namespace FerroLean.Src.Dock.FerroDockModel.Io

def msRead (pos len n : Nat) : Nat × Nat :=
  let k := min n (len - pos)
  (k, pos + k)

def msSetLen (pos newLen : Nat) : Nat := min pos newLen

theorem dock_memory_stream_read_clamp_and_set_len_bounds (pos len n newLen : Nat) (h : pos ≤ len) :
    let (k, pos') := msRead pos len n
    k ≤ n ∧ pos' ≤ len ∧ msSetLen pos newLen ≤ newLen ∧
    (len ≤ pos → (msRead pos len n).1 = 0) := by
  dsimp only [msRead, msSetLen]
  omega

end FerroLean.Src.Dock.FerroDockModel.Io
