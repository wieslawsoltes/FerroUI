/-!
  # FerroLean.Src.FerroUIX11.Vulkan
-/

namespace FerroLean.Src.FerroUIX11.Vulkan

def xidSurface (desc : Option String) (handle : Nat) : Option Nat :=
  if desc = some "XID" then some handle else none

theorem x11_vulkan_surface_admission_matches_xid_handle (desc : Option String) (h : Nat) :
    (xidSurface desc h).isSome = true ↔ desc = some "XID" := by
  unfold xidSurface
  by_cases hd : desc = some "XID" <;> simp [hd]

end FerroLean.Src.FerroUIX11.Vulkan
