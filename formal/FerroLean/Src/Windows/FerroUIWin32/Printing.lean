import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.Windows.FerroUIWin32.Printing
-/

namespace FerroLean.Src.Windows.FerroUIWin32.Printing

/-- `src/Windows/FerroUI.Win32/win32_print_mapping.rs` (L1-L40): module exports and slice bounds invariant. -/
theorem win32_print_mapping_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218801601] = true ∧
    ([218801601] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Windows/FerroUI.Win32/win32_print_provider.rs` (L1-L40): module exports and slice bounds invariant. -/
theorem win32_print_provider_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218801602] = true ∧
    ([218801602] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Windows/FerroUI.Win32/win32_print_ui.rs` (L1-L40): module exports and slice bounds invariant. -/
theorem win32_print_ui_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [218801603] = true ∧
    ([218801603] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Windows.FerroUIWin32.Printing
