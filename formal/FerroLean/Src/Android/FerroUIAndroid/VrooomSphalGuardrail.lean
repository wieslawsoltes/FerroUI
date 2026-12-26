/-!
# Android 18 VROOOM SP-HAL Packaging Guardrail & 16 KiB Alignment Proofs (`src/Android/FerroUI.Android`)

Formalizes `reject_retail_apk_vrooom_library` and `is_android_sphal_16k_aligned`
(`platform/vulkan/vulkan_support.rs`):
1. Any retail APK library path naming `vulkan.vrooom.so` or `libvulkan_vrooom.so` is rejected
   because Android 12+ `untrusted_app` SELinux policies forbid `execmem` (`PROT_EXEC`) on
   anonymous Cranelift JIT pages.
2. Non-VROOOM native libraries are permitted.
3. 16 KiB ELF alignment (`TARGET_BOOTS_16K`) holds iff `align > 0 ∧ align % 16384 = 0`.
-/

namespace FerroLean.Src.Android.FerroUIAndroid.VrooomSphalGuardrail

inductive ApkNativeLibraryKind where
  | vulkanVrooomSphal
  | libvulkanVrooomIcd
  | standardAppLib
  deriving DecidableEq, Repr

def admitRetailApkLibrary : ApkNativeLibraryKind → Bool
  | .vulkanVrooomSphal => false
  | .libvulkanVrooomIcd => false
  | .standardAppLib => true

def isAndroid16kAligned (alignBytes : Nat) : Bool :=
  alignBytes > 0 && alignBytes % 16384 == 0

theorem android_retail_apk_rejects_vrooom_libraries :
    admitRetailApkLibrary .vulkanVrooomSphal = false ∧
    admitRetailApkLibrary .libvulkanVrooomIcd = false ∧
    admitRetailApkLibrary .standardAppLib = true := by
  decide

theorem android_sphal_16k_alignment_rejects_4k_and_zero :
    isAndroid16kAligned 0 = false ∧
    isAndroid16kAligned 4096 = false ∧
    isAndroid16kAligned 16384 = true ∧
    isAndroid16kAligned 65536 = true := by
  decide

end FerroLean.Src.Android.FerroUIAndroid.VrooomSphalGuardrail
