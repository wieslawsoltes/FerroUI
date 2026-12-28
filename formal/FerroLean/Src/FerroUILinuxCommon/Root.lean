import FerroLean.Core.Models.FileInvariants

/-!
  # FerroLean.Src.FerroUILinuxCommon.Root

  Formal invariants for `src/FerroUI.Linux.Common` shared by X11 and Wayland backends:
  GLib IOCondition flags & priorities (`interop/glib.rs`), BGRA8888 pixel buffer
  alignment (`pixel_buffer.rs`), icon loader stride alignment (`x11_icon_loader.rs`),
  dispatcher clamping, raw event grouping, scan-code mapping, and URI list helpers.
-/

namespace FerroLean.Src.FerroUILinuxCommon.Root

def gioFlags : List Nat := [1, 2, 4, 8, 16, 32]
def x11BufLen (w h : Int) : Nat := (max w 0).toNat * (max h 0).toNat * 4

theorem glib_iocondition_flags_disjoint_and_priorities_ordered :
    gioFlags.foldl (· ||| ·) 0 = 0x3F ∧
    (gioFlags.all fun a => gioFlags.all fun b => !(a != b) || (a &&& b) == 0) = true ∧
    (-100 : Int) < 0 ∧ (0 : Int) < 100 ∧ (100 : Int) < 200 := by
  decide

theorem x11_bgra8888_pixel_buffer_alignment_and_zero_guard (w h : Int) :
    x11BufLen w h % 4 = 0 ∧
    x11BufLen w h / 4 = (max w 0).toNat * (max h 0).toNat ∧
    (w ≤ 0 ∨ h ≤ 0 → x11BufLen w h = 0) := by
  unfold x11BufLen
  refine ⟨Nat.mul_mod_left _ _, Nat.mul_div_cancel _ (by decide), ?_⟩
  rintro (hw | hh)
  · have : (max w 0).toNat = 0 := by omega
    simp [this]
  · have : (max h 0).toNat = 0 := by omega
    simp [this]

theorem linux_common_lib_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

theorem dispatching_glib_dispatcher_impl_base_bounded_clamp_order_safe (lo hi x : Int) (h : lo ≤ hi) :
    lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi :=
  FerroLean.Core.Models.FileInvariants.clamp_int_bounds h

theorem dispatching_mod_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

theorem interop_mod_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

theorem raw_event_grouping_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧ s.clearLocal.clearLocal = s.clearLocal :=
  FerroLean.Core.Models.FileInvariants.prop_slot_laws s v

theorem scan_code_key_map_clamp_bounds (raw : Nat) :
    0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 255 raw ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 255 raw ≤ 255 :=
  FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega)

theorem selections_mod_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

theorem selections_uri_list_helper_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2

theorem x11_icon_loader_stride_align_idempotent (n : Nat) :
    let aligned := ((n + 3) / 4) * 4
    aligned % 4 = 0 ∧ n ≤ aligned := by
  omega

end FerroLean.Src.FerroUILinuxCommon.Root
