/-!
  # FerroLean.Src.FerroUI.DynamicData.Kernel
-/

namespace FerroLean.DynamicData.Kernel

theorem option_extensions_functor_monad_laws {α β γ : Type}
    (o : Option α) (f : α → β) (g : β → γ) (kf : α → Option β) (kg : β → Option γ) :
    o.map (fun x => g (f x)) = (o.map f).map g ∧
    o.map id = o ∧
    (o.bind kf).bind kg = o.bind (fun x => (kf x).bind kg) := by
  cases o <;> exact ⟨rfl, rfl, rfl⟩

end FerroLean.DynamicData.Kernel
