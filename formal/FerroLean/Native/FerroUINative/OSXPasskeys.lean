/-!
  # native/FerroUI.Native :: `src/OSX/FrnPasskeys.mm` (#2002)
-/

namespace FerroLean.Native.FerroUINative.OSXPasskeys

/-- `FrnPasskeys.mm`: `ASAuthorizationController` passkeys API requires macOS >= 12. -/
def minMacOsVersion : Nat := 12

theorem osx_passkeys_min_macos_version :
    minMacOsVersion = 12 ∧ minMacOsVersion ≥ 12 := by
  decide

end FerroLean.Native.FerroUINative.OSXPasskeys
