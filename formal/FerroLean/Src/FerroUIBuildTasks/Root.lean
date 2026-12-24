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

/-- `stmt_cfg_active` (`src/FerroUI.Build.Tasks/rust_theme.rs`): a statement carrying feature gates
    is active iff every `#[cfg(feature = "...")]` predicate is satisfied (fail-closed conjunction). -/
def cfgAllActive (gates : List Bool) : Bool :=
  gates.foldl (fun acc g => acc && g) true

private theorem cfg_all_active_foldl_false (gs : List Bool) :
    gs.foldl (fun acc g => acc && g) false = false := by
  induction gs with
  | nil => rfl
  | cons _ rest ih => simpa using ih

theorem build_tasks_rust_theme_cfg_gate_fail_closed (g : Bool) (rest : List Bool) :
    cfgAllActive [] = true ∧
    cfgAllActive (false :: rest) = false ∧
    (cfgAllActive (g :: rest) = true ↔ g = true ∧ cfgAllActive rest = true) := by
  unfold cfgAllActive
  refine ⟨rfl, cfg_all_active_foldl_false rest, ?_⟩
  cases g
  · simp [cfg_all_active_foldl_false]
  · simp

end FerroLean.Src.FerroUIBuildTasks.Root
