/-!
  # FerroLean.Src.FerroUIThemesSimple.Root
-/

namespace FerroLean.Src.FerroUIThemesSimple.Root

-- 26. src/FerroUI.Themes.Simple (`build.rs:L80-105`)
def partitionAssets {α : Type} [DecidableEq α] (assets excluded : List α) : List α × List α :=
  (assets.filter (fun a => !(a ∈ excluded)), assets.filter (fun a => a ∈ excluded))

theorem themes_simple_asset_partition_conserves_count {α : Type} [DecidableEq α]
    (assets excluded : List α) :
    let (compiled, embedded) := partitionAssets assets excluded
    compiled.length + embedded.length = assets.length := by
  unfold partitionAssets
  dsimp only
  induction assets with
  | nil => simp
  | cons a tl ih =>
    by_cases h : a ∈ excluded <;> simp [List.filter, h] <;> omega

end FerroLean.Src.FerroUIThemesSimple.Root
