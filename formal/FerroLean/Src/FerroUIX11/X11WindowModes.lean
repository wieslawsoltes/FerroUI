/-!
  # FerroLean.Src.FerroUIX11.X11WindowModes
-/

namespace FerroLean.Src.FerroUIX11.X11WindowModes

structure EmbedState where
  focused : Bool
  activated : Bool
  disabled : Bool
  deriving DecidableEq

def EmbedState.active (s : EmbedState) : Bool := s.focused && s.activated
def EmbedState.onNotify (_s : EmbedState) : EmbedState := ⟨false, false, false⟩
def EmbedState.setModality (s : EmbedState) (d : Bool) : EmbedState := { s with disabled := d }

theorem xembed_state_active_and_modality_invariance (s : EmbedState) (d : Bool) :
    s.onNotify.active = false ∧
    (s.setModality d).active = s.active := by
  cases s; simp [EmbedState.active, EmbedState.onNotify, EmbedState.setModality]

end FerroLean.Src.FerroUIX11.X11WindowModes
