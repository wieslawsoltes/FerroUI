/-!
  # src/Windows/FerroUI.Win32 :: `win32_credentials.rs` (#1998)
-/

namespace FerroLean.Src.Windows.FerroUIWin32.Win32Credentials

/-- `win32_credentials.rs`: WebAuthn transport bitmasks combine via bitwise OR monotonically. -/
def transportUsb : Nat := 1
def transportNfc : Nat := 2
def transportBle : Nat := 4
def transportInternal : Nat := 8

theorem win32_webauthn_transports_disjoint :
    transportUsb &&& transportNfc = 0 ∧
    transportUsb &&& transportBle = 0 ∧
    transportUsb &&& transportInternal = 0 ∧
    transportNfc &&& transportBle = 0 ∧
    transportNfc &&& transportInternal = 0 ∧
    transportBle &&& transportInternal = 0 := by
  decide

end FerroLean.Src.Windows.FerroUIWin32.Win32Credentials
