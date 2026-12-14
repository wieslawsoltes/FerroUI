/-!
  # FerroLean.Src.Dock.FerroDockSerializerSystemTextJsonReactiveUI.Root
-/

namespace FerroLean.Src.Dock.FerroDockSerializerSystemTextJsonReactiveUI.Root

def customModelAdmissible (existing : List String) (name : String) : Bool :=
  !name.isEmpty && !(name ∈ existing)

theorem dock_serializer_rxui_custom_model_preserves_nodup (existing : List String) (name : String)
    (hnd : existing.Pairwise (· ≠ ·))
    (hadm : customModelAdmissible existing name = true) :
    (name :: existing).Pairwise (· ≠ ·) := by
  unfold customModelAdmissible at hadm
  simp only [Bool.and_eq_true, Bool.not_eq_true', decide_eq_false_iff_not] at hadm
  exact List.Pairwise.cons (fun y hy heq => hadm.2 (heq ▸ hy)) hnd

end FerroLean.Src.Dock.FerroDockSerializerSystemTextJsonReactiveUI.Root
