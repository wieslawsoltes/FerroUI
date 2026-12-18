/-!
  # FerroLean.Src.Dock.FerroDockModel.MarkupExtension
-/

namespace FerroLean.Src.Dock.FerroDockModel.MarkupExtension

-- 17. src/Dock/FerroDock.MarkupExtension (`reference_extension.rs:L38-55`)
def refExtProvide (found : Option Nat) (converted : Option Nat) : Option Nat :=
  match found with
  | none => none
  | some v => converted.orElse (fun _ => some v)

theorem dock_markup_ext_fallback_preserves_hit (v : Nat) (conv : Option Nat) :
    (refExtProvide (some v) conv).isSome = true ∧
    refExtProvide none conv = none := by
  cases conv <;> exact ⟨rfl, rfl⟩

end FerroLean.Src.Dock.FerroDockModel.MarkupExtension
