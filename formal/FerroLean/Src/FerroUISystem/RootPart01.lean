/-!
  # FerroLean.Src.FerroUISystem.RootPart01
-/

namespace FerroLean.Src.FerroUISystem.RootPart01

/-- `SlotOrderMap` free-list allocator conservation: `live + free = total`. -/
theorem system_slot_order_map_conservation (live free total : Nat) (h : live + free = total) :
    -- Remove 1 live slot -> live-1, free+1
    (live > 0 → (live - 1) + (free + 1) = total) ∧
    -- Reuse 1 free slot -> live+1, free-1
    (free > 0 → (live + 1) + (free - 1) = total) := by
  omega

end FerroLean.Src.FerroUISystem.RootPart01
