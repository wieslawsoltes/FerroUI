/-!
  # FerroLean.Src.FerroUI.ControlsPasswordBox
-/

namespace FerroLean.DirectControlsThemes

-- 16. src/FerroUI.Controls.PasswordBox (`password_box.rs:L157-169`)
inductive PasswordRevealMode | peek | hidden | visible
  deriving Repr, DecidableEq

def passwordRevealsPlaintext (m : PasswordRevealMode) : Bool := m == .visible

def passwordShowsPeekBtn (m : PasswordRevealMode) : Bool := m == .peek

theorem controls_password_box_hidden_never_exposes :
    passwordRevealsPlaintext .hidden = false ∧
    passwordShowsPeekBtn .hidden = false ∧
    passwordRevealsPlaintext .peek = false ∧
    passwordRevealsPlaintext .visible = true := by
  decide

end FerroLean.DirectControlsThemes
