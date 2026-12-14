/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Icon
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Icon

def attachIcon (initial cfg : Option Nat) : Option Nat × Option Nat :=
  (initial, cfg.orElse (fun _ => initial))

def detachIcon (st : Option Nat × Option Nat) : Option Nat := st.1

theorem path_icon_data_attach_detach_exact_roundtrip (init cfg : Option Nat) :
    detachIcon (attachIcon init cfg) = init ∧
    (attachIcon init none).2 = init := by
  cases cfg <;> simp [attachIcon, detachIcon, Option.orElse]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Icon
