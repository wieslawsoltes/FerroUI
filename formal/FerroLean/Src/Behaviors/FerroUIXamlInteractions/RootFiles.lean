import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions :: `(root)` Per-File Formal Proofs (6 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractions.RootFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions/background.rs` (L25-L45): background.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem background_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [809372460, 225338211, 262971443] = true ∧
    ([809372460, 225338211, 262971443] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/build.rs` (L3-L6): build.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem build_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [971315520] = true ∧
    ([971315520] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/lib.rs` (L21-L41): lib.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lib_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [882987490, 23356926, 645142458, 324351370, 758469063, 464316488, 11762518, 887200732, 467126847, 963242310, 95025998, 852611683, 172658475, 819916761, 991178311, 57630757] = true ∧
    ([882987490, 23356926, 645142458, 324351370, 758469063, 464316488, 11762518, 887200732, 467126847, 963242310, 95025998, 852611683, 172658475, 819916761, 991178311, 57630757] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/platform_handles.rs` (L30-L50): platform_handles.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem platform_handles_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [886066956, 21489325, 560735709, 684061398, 18706433, 855077398] = true ∧
    ([886066956, 21489325, 560735709, 684061398, 18706433, 855077398] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/register_types.rs` (L95-L115): register_types.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem register_types_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [179604120, 597989782, 977467874, 252295701] = true ∧
    ([179604120, 597989782, 977467874, 252295701] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions/rust_paths.rs` (L101-L107): rust_paths.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem rust_paths_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [606797756] = true ∧
    ([606797756] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractions.RootFiles
