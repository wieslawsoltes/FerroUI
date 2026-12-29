//! Pure GPU external-object synchronization capabilities and shared-context descriptors.

use bitflags::bitflags;

bitflags! {
    /// The ways the access to an imported GPU image can be synchronized.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct CompositionGpuImportedImageSynchronizationCapabilities: i32 {
        /// Pre-render and after-render semaphores must be provided alongside with the image
        const SEMAPHORES = 1;
        /// Image must be created with D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX or in other compatible way
        const KEYED_MUTEX = 2;
        /// Synchronization and ordering is somehow handled by the underlying platform
        const AUTOMATIC = 4;
        /// Pre-render and after-render timeline semaphores must be provided alongside with the image
        const TIMELINE_SEMAPHORES = 8;
    }
}

/// A GPU object descriptor obtained from a context from the same share group as one used by the compositor.
pub trait ICompositionImportableSharedGpuContextObject {
    fn dispose(&self);
}

/// A GPU image descriptor obtained from a context from the same share group as one used by the compositor.
pub trait ICompositionImportableSharedGpuContextImage: Send + Sync {
    /// Releases the image. Either thread may call it, more than once.
    fn dispose(&self);

    /// Lets the backend that made the image recover its concrete type.
    fn as_any(&self) -> &dyn std::any::Any;
}

/// A GPU semaphore descriptor obtained from a context from the same share group as one used by the compositor.
pub trait ICompositionImportableSharedGpuContextSemaphore {
    fn dispose(&self);
}
