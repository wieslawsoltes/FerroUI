/-!
  # FerroLean.Src.Linux.FerroUILinuxFramebuffer.RootPart01
-/

namespace FerroLean.Src.Linux.FerroUILinuxFramebuffer.RootPart01

-- 28. src/Linux/FerroUI.LinuxFramebuffer (`output/fb_dev_back_buffer.rs:L78-114`)
def fbLockedSliceLen (rowBytes height mapLen : Int) : Nat :=
  min ((max 0 rowBytes).toNat * (max 0 height).toNat) mapLen.toNat

theorem linux_fb_locked_slice_never_exceeds_mmap (rb h mapLen : Int) :
    fbLockedSliceLen rb h mapLen ≤ mapLen.toNat := by
  unfold fbLockedSliceLen
  exact Nat.min_le_right _ _

end FerroLean.Src.Linux.FerroUILinuxFramebuffer.RootPart01
