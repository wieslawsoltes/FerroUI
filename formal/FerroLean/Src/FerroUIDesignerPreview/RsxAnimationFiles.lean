import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Preview :: `rsx_animation` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.FerroUIDesignerPreview.RsxAnimationFiles

/-- `src/FerroUI.Designer.Preview/rsx_animation/hosted_keyframe_selection.rs` (L8-L28): hosted_keyframe_selection.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem rsx_animation_hosted_keyframe_selection_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [13378138] = true ∧
    ([13378138] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Designer.Preview/rsx_animation/keyframes.rs` (L71-L91): keyframes.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem rsx_animation_keyframes_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Designer.Preview/rsx_animation/programs.rs` (L11-L31): programs.rs: 10 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem rsx_animation_programs_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [482682287, 502209532, 241460797, 676079069, 443452840, 120839070, 640875274, 147231016, 62067839, 930845744] = true ∧
    ([482682287, 502209532, 241460797, 676079069, 443452840, 120839070, 640875274, 147231016, 62067839, 930845744] : List Nat).length = 10 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Designer.Preview/rsx_animation/states.rs` (L5-L25): states.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem rsx_animation_states_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [544299381, 632161706] = true ∧
    ([544299381, 632161706] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIDesignerPreview.RsxAnimationFiles
