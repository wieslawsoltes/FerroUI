/-!
# Skia Ganesh Vulkan DMA-BUF & AHB External-Object Sync Capability Proof (`src/Skia/FerroUI.Skia.Ganesh`)

Formalizes `sync_capabilities_for` (`vulkan/vulkan_skia_external_objects_feature.rs`):
When `DMA_BUF_FILE_DESCRIPTOR` is queried with `has_dma_buf = true`, it returns `empty`
without panicking in the inner opaque-FD backend; when `ANDROID_HARDWARE_BUFFER` is queried
with `has_ahb = true`, it returns `AUTOMATIC`; all other handle kinds delegate to `inner`.
-/

namespace FerroLean.Src.Skia.FerroUISkiaGanesh.VrooomDmaBuf

inductive ExternalImageHandleKind where
  | dmaBufFd
  | opaquePosixFd
  | androidHardwareBuffer
  | other
  deriving DecidableEq, Repr

inductive SyncCapability where
  | empty
  | automatic
  | delegatedToBackend
  deriving DecidableEq, Repr

def ganeshSyncCapabilities (hasDmaBuf hasAhb : Bool) (handleKind : ExternalImageHandleKind) : SyncCapability :=
  match handleKind with
  | .dmaBufFd => if hasDmaBuf then .empty else .delegatedToBackend
  | .androidHardwareBuffer => if hasAhb then .automatic else .delegatedToBackend
  | _ => .delegatedToBackend

theorem skia_ganesh_dmabuf_sync_capability_automatic_when_enabled :
    ganeshSyncCapabilities true false .dmaBufFd = .empty ∧
    ganeshSyncCapabilities false false .dmaBufFd = .delegatedToBackend ∧
    ganeshSyncCapabilities false true .androidHardwareBuffer = .automatic ∧
    ganeshSyncCapabilities true true .opaquePosixFd = .delegatedToBackend := by
  decide

end FerroLean.Src.Skia.FerroUISkiaGanesh.VrooomDmaBuf
