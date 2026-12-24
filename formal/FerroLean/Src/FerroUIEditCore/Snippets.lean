/-!
  # FerroLean.Src.FerroUIEditCore.Snippets
-/

namespace FerroLean.Src.FerroUIEditCore.Snippets

inductive CapFmt | ifPresent (t : Nat) | defaultVal (t : Nat) | cond (y n : Nat)
  deriving DecidableEq, Repr

def renderCap (fmt : CapFmt) (val : Option Nat) : Option Nat :=
  match fmt, val with
  | .ifPresent t, some _ => some t
  | .ifPresent _, none => none
  | .defaultVal _, some v => some v
  | .defaultVal t, none => some t
  | .cond y _, some _ => some y
  | .cond _ n, none => some n

theorem capture_format_render_presence_dispatch (v t y n : Nat) :
    renderCap (.ifPresent t) none = none ∧
    renderCap (.ifPresent t) (some v) = some t ∧
    renderCap (.defaultVal t) (some v) = some v ∧
    renderCap (.defaultVal t) none = some t ∧
    renderCap (.cond y n) (some v) = some y ∧
    renderCap (.cond y n) none = some n := by
  simp [renderCap]

end FerroLean.Src.FerroUIEditCore.Snippets
