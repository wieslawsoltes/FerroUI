/-!
  # FerroLean.Src.FerroUICompositor.ObservedMask

  A visual draws again when its opacity mask changes, so it observes the mask
  (`src/FerroUI.Compositor/server/server_composition_visual/opacity_mask.rs`). It stops before the mask is replaced, begins with the
  new one after, and stops when it is disposed.

  * It observes its mask and nothing else, whatever masks it had, so a mask it gave away never draws it again and never keeps it.
-/

namespace FerroLean.Src.FerroUICompositor.ObservedMask

structure Visual where
  /-- The render resource of the mask, if it has one. -/
  mask : Option Nat := none
  /-- The resources that have the visual as an observer, once for each time it was added. -/
  observed : List Nat := []

/-- `observe_opacity_mask`. -/
def observe (v : Visual) (on : Bool) : Visual :=
  match v.mask with
  | none => v
  | some mask => { v with observed := if on then mask :: v.observed else v.observed.erase mask }

/-- `on_opacity_mask_brush_changing`, the write, and `on_opacity_mask_brush_changed`. -/
def set (v : Visual) (mask : Option Nat) : Visual := observe { observe v false with mask := mask } true

/-- `dispose`. -/
def dispose (v : Visual) : Visual := observe v false

/-- Whether a change of `resource` draws the visual again: it hears of it, and it is the mask. -/
def drawn_again (v : Visual) (resource : Nat) : Bool := v.observed.contains resource && v.mask == some resource

theorem one_write (v : Visual) (mask : Option Nat) (fits : v.observed = v.mask.toList) : (set v mask).observed = (set v mask).mask.toList := by
  obtain ⟨before, observed⟩ := v
  change observed = before.toList at fits
  subst fits
  cases before <;> cases mask <;> simp [set, observe]

/-- After any masks it observes the one it has, once, and nothing else. -/
theorem it_observes_its_mask (masks : List (Option Nat)) : ∀ v : Visual, v.observed = v.mask.toList →
    (masks.foldl set v).observed = (masks.foldl set v).mask.toList := by
  induction masks with
  | nil => intro v fits; exact fits
  | cons mask rest ih => intro v fits; exact ih _ (one_write v mask fits)

/-- A change of its mask draws it again, and a change of nothing else does. -/
theorem drawn_again_for_its_mask (v : Visual) (fits : v.observed = v.mask.toList) (resource : Nat) :
    drawn_again v resource = true ↔ v.mask = some resource := by
  obtain ⟨mask, observed⟩ := v
  change observed = mask.toList at fits
  subst fits
  cases mask <;> simp [drawn_again]
  intro is; exact is.symm

/-- After the end no resource has the visual. -/
theorem nothing_keeps_it_after_the_end (masks : List (Option Nat)) : (dispose (masks.foldl set {})).observed = [] := by
  have fits := it_observes_its_mask masks {} rfl
  generalize masks.foldl set {} = v at fits ⊢
  obtain ⟨mask, observed⟩ := v
  change observed = mask.toList at fits
  subst fits
  cases mask <;> simp [dispose, observe]

end FerroLean.Src.FerroUICompositor.ObservedMask
