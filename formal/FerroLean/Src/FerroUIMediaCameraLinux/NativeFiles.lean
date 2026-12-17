import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Media.Camera.Linux :: `native` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIMediaCameraLinux.NativeFiles

/-- `src/FerroUI.Media.Camera.Linux/native/portal_unavailable.c` (L8-L15): portal_unavailable.c: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem native_portal_unavailable_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIMediaCameraLinux.NativeFiles
