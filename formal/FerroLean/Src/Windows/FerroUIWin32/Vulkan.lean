/-!
  # FerroLean.Src.Windows.FerroUIWin32.Vulkan
-/

namespace FerroLean.Src.Windows.FerroUIWin32.Vulkan

def vkExtSType (extNum offset : Nat) : Nat :=
  1000000000 + (extNum - 1) * 1000 + offset

theorem vk_win32_surface_stype_khronos_encoding_unique :
    vkExtSType 10 0 = 1000009000 ∧
    vkExtSType 5 0 = 1000004000 ∧
    vkExtSType 10 0 ≠ vkExtSType 5 0 := by
  decide

end FerroLean.Src.Windows.FerroUIWin32.Vulkan
