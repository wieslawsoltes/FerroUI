/-!
  # FerroLean.Src.Linux.FerroUILinuxFramebuffer.OpenedDevices

  The devices of the input are opened by a caller that wants to hear of a failure, or else when the input begins
  (`src/Linux/FerroUI.LinuxFramebuffer/input/ev_dev/ev_dev_backend.rs`).

  * After a failure none is open: the list is given to the input when all of it is there.
  * They are opened once: what the caller opened is what the input begins with, also when a device could not be opened any more.
-/

namespace FerroLean.Src.Linux.FerroUILinuxFramebuffer.OpenedDevices

/-- `EvDevBackend::open`: the devices that are open after it, and whether it went well. `works` says which can be opened now. -/
def opened (works : Nat → Bool) (described handlers : List Nat) : List Nat × Bool :=
  if handlers ≠ [] then (handlers, true)
  else if described.all works then (described, true)
  else (handlers, false)

theorem all_or_none (works : Nat → Bool) (described : List Nat) :
    (opened works described []).1 = if (opened works described []).2 then described else [] := by
  simp only [opened, ne_eq, not_true_eq_false, ite_false]
  split <;> rfl

/-- The one that failed is among those described. -/
theorem a_failure_has_a_device (works : Nat → Bool) (described handlers : List Nat) (failed : (opened works described handlers).2 = false) :
    ∃ device ∈ described, works device = false := by
  unfold opened at failed
  split at failed
  · simp at failed
  · split at failed
    · simp at failed
    · rename_i _ some_fails
      simpa [List.all_eq_true] using some_fails

theorem opened_once (works later : Nat → Bool) (described handlers : List Nat) (some_described : described ≠ [])
    (well : (opened works described handlers).2 = true) :
    opened later described (opened works described handlers).1 = ((opened works described handlers).1, true) := by
  have there : (opened works described handlers).1 ≠ [] := by
    unfold opened at well ⊢
    split
    · assumption
    · split
      · exact some_described
      · rename_i has fails
        simp [has, fails] at well
  generalize (opened works described handlers).1 = open_now at there ⊢
  simp [opened, there]

end FerroLean.Src.Linux.FerroUILinuxFramebuffer.OpenedDevices
