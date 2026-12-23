/-!
  # FerroLean.Src.Dock.FerroDockModel.Services
-/

namespace FerroLean.Src.Dock.FerroDockModel.Services

def fromDialog (dflt : Nat) (tag : Nat) (res : Option (Nat × Nat)) : Nat :=
  match res with
  | some (t, v) => if t = tag then v else dflt
  | none => dflt

theorem dialog_result_typed_projection_roundtrip_and_fallback (dflt tag v : Nat) :
    fromDialog dflt tag (some (tag, v)) = v ∧
    fromDialog dflt tag none = dflt := by
  simp [fromDialog]

end FerroLean.Src.Dock.FerroDockModel.Services
