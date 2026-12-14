/-!
  # FerroLean.Src.Dock.FerroDockModel.Adapters
-/

namespace FerroLean.Src.Dock.FerroDockModel.Adapters

structure TrackState where
  vis : Nat
  pin : Nat
  tab : Nat
  ptr : Nat
  scr : Nat
  deriving DecidableEq

theorem tracking_adapter_five_coordinate_slots_noninterference (s : TrackState) (v : Nat) :
    ({ s with vis := v }).vis = v ∧
    ({ s with vis := v }).pin = s.pin ∧
    ({ s with vis := v }).tab = s.tab ∧
    ({ s with vis := v }).ptr = s.ptr ∧
    ({ s with vis := v }).scr = s.scr := by
  cases s; simp

end FerroLean.Src.Dock.FerroDockModel.Adapters
