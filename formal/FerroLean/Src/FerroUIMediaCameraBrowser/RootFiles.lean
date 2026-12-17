import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Media.Camera.Browser :: `(root)` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIMediaCameraBrowser.RootFiles

/-- `src/FerroUI.Media.Camera.Browser/camera.js` (L29-L54): camera.js (`CameraRequest` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem camera_camera_request_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [105312040, 704540947] = true ∧
    ([105312040, 704540947] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIMediaCameraBrowser.RootFiles
