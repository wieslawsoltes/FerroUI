/-!
  # FerroLean.Src.Dock.FerroDock.DeferredContentControl
-/

namespace FerroLean.Src.Dock.FerroDock.DeferredContentControl

-- 8. src/Dock/FerroDock.Controls.DeferredContentControl (`timeline_queue.rs:L106-219`)
def deferredBatchSize (maxPerPass : Int) (dueLen : Nat) : Nat :=
  min (Int.toNat (max 1 maxPerPass)) dueLen

theorem dock_deferred_batch_size_bounded (maxPerPass : Int) (dueLen : Nat) (hdue : 0 < dueLen) :
    1 ≤ deferredBatchSize maxPerPass dueLen ∧
    deferredBatchSize maxPerPass dueLen ≤ dueLen := by
  unfold deferredBatchSize
  omega

/-! `reveal.rs`: the opacity of content that is revealed, in percent, in a control whose transition of the
opacity is on. -/

/-- The value of the property itself, and the one its transition shows. -/
structure Opacity where
  base : Nat
  shown : Nat

/-- A value set on the property: another one starts the transition, from the value shown, and from the value the
property had where the new one is shown already. -/
def Opacity.set (o : Opacity) (value : Nat) : Opacity :=
  if value = o.base then o
  else { base := value, shown := if o.shown = value then o.base else o.shown }

/-- A current value is set over the running transition, whose property keeps its own. -/
def Opacity.setCurrent (o : Opacity) (value : Nat) : Opacity := { o with shown := value }

/-- The end of every transition is the value of the property. -/
def Opacity.rest (o : Opacity) : Opacity := { o with shown := o.base }

/-- The reveal: dimmed, then full. -/
def Opacity.reveal (o : Opacity) : Opacity := (o.set 85).set 100

/-- Revealed content comes to rest at the full opacity, whatever it showed before. -/
theorem revealed_content_rests_at_the_full_opacity (o : Opacity) : o.reveal.rest.shown = 100 := by
  have base : o.reveal.base = 100 := by
    unfold Opacity.reveal
    generalize o.set 85 = dimmed
    unfold Opacity.set
    split
    · rename_i same; exact same.symm
    · rfl
  exact base

/-- Content at rest is revealed from the dimmed opacity on. -/
theorem reveal_starts_dimmed (o : Opacity) (base : o.base = 100) (shown : o.shown = 100) :
    o.reveal.shown = 85 := by
  simp [Opacity.reveal, Opacity.set, base, shown]

/-- With a current value in the place of the second one it stays dimmed. -/
theorem current_value_leaves_it_dimmed (o : Opacity) : ((o.set 85).setCurrent 100).rest.shown = 85 := by
  simp only [Opacity.rest, Opacity.setCurrent, Opacity.set]
  split <;> simp_all

end FerroLean.Src.Dock.FerroDock.DeferredContentControl
