import FerroLean.Core.Models.LayoutCore

/-!
  # FerroLean.Src.StaticViewLocator.FerroUIStaticViewLocator.Root
-/

namespace FerroLean.Src.StaticViewLocator.FerroUIStaticViewLocator.Root
open FerroLean.Core.Models.LayoutCore

-- 23. src/StaticViewLocator/FerroUI.StaticViewLocator (`table.rs:L54-93`)
def firstWinsInsert (m : List (Nat × Nat)) (k v : Nat) : List (Nat × Nat) :=
  if m.any (fun p => p.1 == k) then m else m ++ [(k, v)]

theorem svl_table_first_entry_wins (m : List (Nat × Nat)) (k v : Nat)
    (hex : m.any (fun p => p.1 == k) = true) :
    firstWinsInsert m k v = m := by
  unfold firstWinsInsert; simp [hex]

end FerroLean.Src.StaticViewLocator.FerroUIStaticViewLocator.Root
