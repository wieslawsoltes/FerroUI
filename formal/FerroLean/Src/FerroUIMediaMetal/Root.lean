/-!
  # FerroLean.Src.FerroUIMediaMetal.Root
-/

namespace FerroLean.Src.FerroUIMediaMetal.Root

-- 12. src/FerroUI.Media.Metal (`lib.rs:L205-258`)
def metalAllocMatchesReservation (actualBytes resBytes actualStride resStride : Nat) : Bool :=
  decide (actualBytes ≤ resBytes) && (actualStride == resStride)

theorem media_metal_alloc_respects_budget_and_stride (ab rb ast rst : Nat) :
    metalAllocMatchesReservation ab rb ast rst = true ↔ ab ≤ rb ∧ ast = rst := by
  unfold metalAllocMatchesReservation; simp

end FerroLean.Src.FerroUIMediaMetal.Root
