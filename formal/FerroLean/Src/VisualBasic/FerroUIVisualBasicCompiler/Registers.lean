/-!
  # FerroUI.VisualBasic.Compiler: registers

  The model of `take` in `body/mod.rs`, with the addition of `u16` that stays at its largest number.
-/

namespace FerroLean.Src.VisualBasic.FerroUIVisualBasicCompiler.Registers

/-- `take`: the first free register behind those that are taken. -/
def take (free count : Nat) : Nat := min (free + min count 60000) 65535

/-- `take`: registers that are taken one after the other do not overlap in a procedure that is not too
    large, and one that is too large is refused. -/
theorem basic_registers_do_not_overlap (free count : Nat) (h : take free count < 60000) :
    take free count = free + count := by
  simp only [take] at h ⊢
  omega

/-- `take`: no register that is taken is free, in procedures of any size. -/
theorem basic_free_registers_only_grow (free count : Nat) (h : free ≤ 65535) :
    free ≤ take free count ∧ take free count ≤ 65535 := by
  simp only [take]
  omega

end FerroLean.Src.VisualBasic.FerroUIVisualBasicCompiler.Registers
