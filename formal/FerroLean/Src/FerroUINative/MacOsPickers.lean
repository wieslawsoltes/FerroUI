/-!
  # src/FerroUI.Native :: `mac_os_platform_pickers.rs` (#1855)

  The color and font panels of macOS as pickers: they are an option (never the default) and only
  for colors and fonts; a font panel closed after a pick gives the family and a positive size; the
  picker of a generation is completed once, by the close of its own panel, with the value only
  when the user changed it; a new picker dismisses the open one, and a panel the native side
  refused completes nothing.
-/

namespace FerroLean.Src.FerroUINative.MacOsPickers

/-- `picked_font` on a family name of characters and a finite size. -/
def pickedFont (changed : Bool) (family : Option (List Char)) (size : Int) :
    Option (List Char × Option Int) :=
  match family with
  | some name => if changed && !name.isEmpty then some (name, if 0 < size then some size else none)
                 else none
  | none => none

/-- The size `pick_font` gives the panel: a positive size, else 0 (the panel then uses the system
    size). -/
def panelSize (size : Option Int) : Int :=
  match size with
  | some s => if 0 < s then s else 0
  | none => 0

/-- `mac_os_platform_pickers.rs` (L42-L47, L129-L137): a font panel closed without a pick, or with
    no family, gives no font; a positive size is kept and any other is none; the panel gets a
    positive size or 0. -/
theorem mac_picked_font_needs_change_and_family (n : List Char) (s : Int) (hn : n ≠ []) (hs : 0 < s) :
    pickedFont false (some n) s = none ∧ pickedFont true none s = none ∧
    pickedFont true (some []) s = none ∧
    pickedFont true (some n) s = some (n, some s) ∧
    pickedFont true (some n) (-s) = some (n, none) ∧
    panelSize (some s) = s ∧ panelSize (some (-s)) = 0 ∧ panelSize none = 0 := by
  have he : n.isEmpty = false := by cases n <;> simp_all
  refine ⟨rfl, rfl, rfl, by simp [pickedFont, he, hs], ?_, by simp [panelSize, hs], ?_, rfl⟩
  · simp only [pickedFont, he, Bool.not_false, Bool.and_self, ↓reduceIte]
    split
    · omega
    · rfl
  · simp only [panelSize]
    split
    · omega
    · rfl

inductive Kind | color | font
  deriving DecidableEq, Repr

/-- The pickers: the kind of the open picker, the generation, and what the `completed` got. -/
structure Pickers where
  pending : Option Kind
  generation : Nat
  log : List (Kind × Option Nat)
  deriving DecidableEq, Repr

/-- `begin`: an open picker is closed and completed with `None`; the generation moves on. -/
def begin (p : Pickers) : Pickers :=
  match p.pending with
  | some k => ⟨none, p.generation + 1, p.log ++ [(k, none)]⟩
  | none => ⟨none, p.generation + 1, p.log⟩

/-- `pick_color` / `pick_font`: pending only when the native panel is shown. -/
def pick (p : Pickers) (k : Kind) (shown : Bool) : Pickers :=
  let q := begin p
  if shown then { q with pending := some k } else q

/-- `color_panel_closed` / `font_panel_closed` of a generation: the value only for a change; a
    picker of the other kind is dismissed; a panel of another generation is not read. -/
def panelClosed (p : Pickers) (k : Kind) (generation : Nat) (changed : Bool) (value : Nat) :
    Pickers :=
  if generation ≠ p.generation then p else
  match p.pending with
  | some k' => ⟨none, p.generation,
      p.log ++ [(k', if k' = k ∧ changed then some value else none)]⟩
  | none => p

/-- `dismiss`. -/
def dismiss (p : Pickers) : Pickers :=
  match p.pending with
  | some k => ⟨none, p.generation + 1, p.log ++ [(k, none)]⟩
  | none => p

def idle : Pickers := ⟨none, 0, []⟩

/-- `mac_os_platform_pickers.rs` (L71-L107, L120-L146): a color picker gets the last color when
    its panel closes after a change and `None` without one, once; a close of an older panel does
    nothing; a refused panel leaves nothing open; a new picker dismisses the open one with `None`;
    `dismiss` completes the open picker with `None` and does nothing when none is open. -/
theorem mac_panels_complete_once (p : Pickers) (k : Kind) (c : Bool) (v w g : Nat)
    (hg : g ≠ (pick p k true).generation) :
    (panelClosed (pick p k true) k (pick p k true).generation c v).log =
      (begin p).log ++ [(k, if c then some v else none)] ∧
    panelClosed (pick p k true) k g c v = pick p k true ∧
    (panelClosed (pick idle .color true) .color 1 true v).log = [(.color, some v)] ∧
    (panelClosed (panelClosed (pick idle .color true) .color 1 true v) .color 1 true w).log =
      [(.color, some v)] ∧
    (panelClosed (pick idle .color true) .color 1 false v).log = [(.color, none)] ∧
    panelClosed (pick (pick idle .color true) .font true) .color 1 true v =
      pick (pick idle .color true) .font true ∧
    (pick (pick idle .color true) .font true).log = [(.color, none)] ∧
    (pick idle .color false).pending = none ∧ (pick idle .color false).log = [] ∧
    (dismiss (pick idle .font true)).log = [(.font, none)] ∧
    (∀ g c, dismiss ⟨none, g, c⟩ = ⟨none, g, c⟩) := by
  refine ⟨?_, by simp [panelClosed, hg], rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, fun _ _ => rfl⟩
  cases c <;> simp [panelClosed, pick]

/-- `is_supported` and `is_default` by kind value (date 0, time 1, color 2, font 3, item 4). -/
def supported (kind : Nat) : Bool := kind == 2 || kind == 3
def isDefault (_kind : Nat) : Bool := false

/-- `mac_os_platform_pickers.rs` (L111-L118): macOS offers the color and font panels only, and
    as an option: no kind is the default, so the controls keep their drawn flyouts unless
    `UseSystemPicker` asks for the panels. -/
theorem mac_panels_optional :
    (List.range 5).map supported = [false, false, true, true, false] ∧
    (List.range 5).all (fun k => !isDefault k) = true := ⟨rfl, rfl⟩

end FerroLean.Src.FerroUINative.MacOsPickers
