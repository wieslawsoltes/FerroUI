//! What a function of a backend gives where it refused something ([`crate::refusal`]): an object that has nothing and does nothing. Not from
//! upstream, where an exception ends the function. The compositor drops it and gives its caller the refusal. Only the library of a binding has it:
//! without one a refusal is a panic and nothing is given.

use super::{
    IBitmapImpl, IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
    IPlatformRenderInterfaceImportedSemaphore, SharedBitmapImpl,
};
use crate::platform::imaging::BitmapEncoderOptions;
use crate::{PixelSize, Vector};
use std::any::Any;
use std::rc::Rc;
use std::sync::Arc;

/// See the module.
struct Refused;

/// What a refused import of an image gives.
#[doc(hidden)]
pub fn refused_image() -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
    Rc::new(Refused)
}

/// What a refused import of a semaphore gives.
#[doc(hidden)]
pub fn refused_semaphore() -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
    Rc::new(Refused)
}

/// What a refused snapshot of an image gives.
#[doc(hidden)]
pub fn refused_bitmap() -> Arc<SharedBitmapImpl> {
    Arc::new(Refused)
}

impl IPlatformRenderInterfaceImportedObject for Refused {
    fn dispose(&self) {}
}

impl IPlatformRenderInterfaceImportedSemaphore for Refused {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IPlatformRenderInterfaceImportedImage for Refused {
    fn snapshot_with_keyed_mutex(&self, _acquire_index: u32, _release_index: u32) -> Arc<SharedBitmapImpl> {
        refused_bitmap()
    }

    fn snapshot_with_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        refused_bitmap()
    }

    fn snapshot_with_timeline_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _wait_for_value: u64,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_value: u64,
    ) -> Arc<SharedBitmapImpl> {
        refused_bitmap()
    }

    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        refused_bitmap()
    }
}

impl IBitmapImpl for Refused {
    fn dpi(&self) -> Vector {
        Vector::new(96.0, 96.0)
    }

    fn pixel_size(&self) -> PixelSize {
        PixelSize::new(1, 1)
    }

    fn version(&self) -> i32 {
        1
    }

    fn save(&self, _stream: &mut dyn std::io::Write, _options: &BitmapEncoderOptions) -> std::io::Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn dispose(&self) {}

    fn as_any(&self) -> &dyn Any {
        self
    }
}
