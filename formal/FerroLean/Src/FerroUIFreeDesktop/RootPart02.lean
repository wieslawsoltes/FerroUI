/-!
  # FerroLean.Src.FerroUIFreeDesktop.RootPart02
-/

namespace FerroLean.Src.FerroUIFreeDesktop.RootPart02

structure DbusQueue where
  processing : Bool
  items : List Nat
  deriving DecidableEq

def beginProcess (q : DbusQueue) : Bool × DbusQueue :=
  if q.processing then (false, q) else (true, { q with processing := true })

def failAll (q : DbusQueue) : Nat × DbusQueue :=
  (q.items.length, { q with items := [] })

theorem dbus_call_queue_single_flight_and_fail_all_drain (q : DbusQueue) :
    (beginProcess { q with processing := true }).1 = false ∧
    (failAll q).2.items = [] ∧ (failAll q).1 = q.items.length := by
  simp [beginProcess, failAll]

end FerroLean.Src.FerroUIFreeDesktop.RootPart02
