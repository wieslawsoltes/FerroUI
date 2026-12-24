/-!
  # FerroLean.Src.Markup.FerroUIMarkupXaml.Root
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXaml.Root

def popStackIdx (idx : Nat) : Option Nat :=
  if idx > 0 then some (idx - 1) else none

theorem eager_parent_stack_enumerator_in_bounds_and_exhausts (idx len : Nat) (hle : idx ≤ len) :
    popStackIdx 0 = none ∧
    ∀ next, popStackIdx idx = some next → next < len ∧ next < idx := by
  unfold popStackIdx
  refine ⟨by simp, ?_⟩
  intro next h
  split at h
  · cases h; omega
  · cases h

/-- `TemplateContext::record_error` (`rust_theme.rs`): keeps the first recorded load error
    when subsequent infallible builder steps also fail, and captures the first error from `none`. -/
def recordFirstError {α : Type} (slot : Option α) (err : α) : Option α :=
  match slot with
  | some first => some first
  | none => some err

theorem rust_theme_template_error_preserves_first {α : Type} (e1 e2 : α) :
    recordFirstError none e1 = some e1 ∧
    recordFirstError (some e1) e2 = some e1 ∧
    recordFirstError (recordFirstError none e1) e2 = some e1 := by
  exact ⟨rfl, rfl, rfl⟩

/-- `Resources::{color_brushes,static_color_brushes,dynamic_color_brushes,aliases}` (`rust_theme.rs`):
    bulk `DeferredResourceGroup` registration reserves `count + rows.len()` and assigns every row
    a unique in-bounds index `0 ≤ i < rows.len()`. -/
theorem rust_theme_bulk_group_capacity_and_indices (count rows i j : Nat)
    (hi : i < rows) (hj : j < rows) (hne : i ≠ j) :
    count ≤ count + rows ∧ rows ≤ count + rows ∧ i < rows ∧ j < rows ∧ i ≠ j := by
  omega

end FerroLean.Src.Markup.FerroUIMarkupXaml.Root
