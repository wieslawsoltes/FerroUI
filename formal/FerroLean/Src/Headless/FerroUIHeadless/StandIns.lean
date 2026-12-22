/-!
  # FerroLean.Src.Headless.FerroUIHeadless.StandIns

  In the library of a binding of another language nothing unwinds. A call that needs a service nobody registered is refused, and goes on until it
  returns with one that does nothing (`src/Headless/FerroUI.Headless/stand_ins.rs`, `missing_service` in `src/FerroUI.Base/ferro_locator.rs`).

  Nobody keeps that one: the next call without the service is refused again, and from the moment somebody registers it no call is.
-/

namespace FerroLean.Src.Headless.FerroUIHeadless.StandIns

structure World where
  /-- The services of the locator, by their types. -/
  registered : Nat → Option Nat
  /-- `stand_in`. -/
  standIn : Nat → Option Nat
  refusals : Nat := 0

/-- A call that needs a service: what it goes on with, `none` where the process ends. -/
def need (w : World) (service : Nat) : Option Nat × World := match w.registered service with
  | some one => (some one, w)
  | none => match w.standIn service with
    | some one => (some one, { w with refusals := w.refusals + 1 })
    | none => (none, w)

def register (w : World) (service one : Nat) : World :=
  { w with registered := fun other => if other = service then some one else w.registered other }

/-- What a call went on with is in no locator after it. -/
theorem nobody_keeps_a_stand_in (w : World) (service : Nat) :
    (need w service).2.registered = w.registered ∧ (need w service).2.standIn = w.standIn := by
  cases there : w.registered service with
  | some one => simp [need, there]
  | none =>
    cases other : w.standIn service with
    | some one => simp [need, there, other]
    | none => simp [need, there, other]

theorem refused_once (w : World) (service one : Nat) (missing : w.registered service = none) (known : w.standIn service = some one) :
    need w service = (some one, { w with refusals := w.refusals + 1 }) := by
  simp [need, missing, known]

/-- Every call without the service is refused, not the first one alone. -/
theorem refused_each_time (service one : Nat) (calls : Nat) : ∀ w : World, w.registered service = none → w.standIn service = some one →
    ((List.replicate calls service).foldl (fun w service => (need w service).2) w).refusals = w.refusals + calls := by
  induction calls with
  | zero => intro w _ _; rfl
  | succ calls ih =>
    intro w missing known
    have next := ih { w with refusals := w.refusals + 1 } missing known
    rw [List.replicate_succ, List.foldl_cons, refused_once w service one missing known]
    show ((List.replicate calls service).foldl (fun w service => (need w service).2) { w with refusals := w.refusals + 1 }).refusals =
      w.refusals + (calls + 1)
    rw [next]
    show w.refusals + 1 + calls = w.refusals + (calls + 1)
    omega

/-- As soon as somebody registers the service, a call has that one and is not refused. -/
theorem a_service_that_is_there_is_used (w : World) (service one : Nat) :
    need (register w service one) service = (some one, register w service one) := by
  simp [need, register]

end FerroLean.Src.Headless.FerroUIHeadless.StandIns
