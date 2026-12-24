/-!
  # FerroLean.Src.ProTranslate.FerroUIProTranslate.Root
-/

namespace FerroLean.Src.ProTranslate.FerroUIProTranslate.Root

-- 19. src/ProTranslate/FerroUI.ProTranslate (`binding_source.rs:L123-157`)
inductive BindingVal | unset | value (v : Nat)
  deriving Repr, DecidableEq

def translationGetValue (notFound : Bool) (v : Nat) : BindingVal :=
  if notFound then .unset else .value v

theorem protranslate_binding_not_found_returns_unset (v : Nat) :
    translationGetValue true v = .unset ∧
    translationGetValue false v = .value v := by
  exact ⟨rfl, rfl⟩

end FerroLean.Src.ProTranslate.FerroUIProTranslate.Root
