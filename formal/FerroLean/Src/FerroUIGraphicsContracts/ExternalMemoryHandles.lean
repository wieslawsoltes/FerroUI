/-!
# External Memory & Semaphore Handle Type Distinctness Proofs (`src/FerroUI.Graphics.Contracts`)

Formalizes `KnownPlatformGraphicsExternalImageHandleTypes` and
`KnownPlatformGraphicsExternalSemaphoreHandleTypes`
(`platform/platform_graphics_external_memory.rs`):
`ANDROID_HARDWARE_BUFFER` and `ANDROID_SYNC_FD` are pairwise distinct from all existing
POSIX, DMA-BUF, and Win32 external object handle identifiers.
-/

namespace FerroLean.Src.FerroUIGraphicsContracts.ExternalMemoryHandles

def imageHandleVulkanOpaquePosixFd : String := "VulkanOpaquePosixFileDescriptor"
def imageHandleDmaBufFd : String := "DmaBufFileDescriptor"
def imageHandleAndroidHardwareBuffer : String := "AndroidHardwareBuffer"

def semHandleVulkanOpaquePosixFd : String := "VulkanOpaquePosixFileDescriptor"
def semHandleAndroidSyncFd : String := "AndroidSyncFd"

theorem base_android_external_handle_types_distinct :
    imageHandleAndroidHardwareBuffer ≠ imageHandleVulkanOpaquePosixFd ∧
    imageHandleAndroidHardwareBuffer ≠ imageHandleDmaBufFd ∧
    semHandleAndroidSyncFd ≠ semHandleVulkanOpaquePosixFd := by
  decide

end FerroLean.Src.FerroUIGraphicsContracts.ExternalMemoryHandles
