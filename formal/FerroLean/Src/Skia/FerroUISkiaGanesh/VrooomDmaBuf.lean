/-!
# Skia Ganesh Vulkan DMA-BUF External-Object Sync Capability Proof (`src/Skia/FerroUI.Skia.Ganesh`)

Formalizes `VulkanSkiaExternalObjectsFeature::get_synchronization_capabilities`
(`vulkan/vulkan_skia_external_objects_feature.rs`):
When `DMA_BUF_FILE_DESCRIPTOR` is queried and the `dma_buf` feature is active,
`get_synchronization_capabilities` returns `AUTOMATIC` (never unimplemented/panic)
and preserves `NONE` when `dma_buf` is absent.
-/

namespace FerroLean.Src.Skia.FerroUISkiaGanesh.VrooomDmaBuf

inductive ExternalImageHandleKind where
  | dmaBufFd
  | opaquePosixFd
  | androidHardwareBuffer
  | other
  deriving DecidableEq, Repr

inductive SyncCapability where
  | none
  | automatic
  | delegatedToBackend
  deriving DecidableEq, Repr

def ganeshSyncCapabilities (hasDmaBuf : Bool) (handleKind : ExternalImageHandleKind) : SyncCapability :=
  match handleKind with
  | .dmaBufFd => if hasDmaBuf then .automatic else .none
  | _ => .delegatedToBackend

theorem skia_ganesh_dmabuf_sync_capability_automatic_when_enabled :
    ganeshSyncCapabilities true .dmaBufFd = .automatic ∧
    ganeshSyncCapabilities false .dmaBufFd = .none ∧
    ganeshSyncCapabilities true .opaquePosixFd = .delegatedToBackend ∧
    ganeshSyncCapabilities true .androidHardwareBuffer = .delegatedToBackend := by
  decide

end FerroLean.Src.Skia.FerroUISkiaGanesh.VrooomDmaBuf
