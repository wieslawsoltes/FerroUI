/-!
  # FerroLean.Src.FerroUIBuildTasks.Root
-/

namespace FerroLean.Src.FerroUIBuildTasks.Root

-- 3. src/FerroUI.Build.Tasks (`deterministic_id_generator.rs:L14-30`)
def detIdAt (k : Nat) : Nat := (1 + k) % 4294967296

theorem build_tasks_deterministic_ids_distinct_mod_u32 (i j : Nat)
    (hi : i < 4294967296) (hj : j < 4294967296) (hne : i ≠ j) :
    detIdAt i ≠ detIdAt j := by
  unfold detIdAt
  omega

end FerroLean.Src.FerroUIBuildTasks.Root
