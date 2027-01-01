//! The video part of the desktop providers, for samples that have no camera.
use ferroui_base::rendering::composition::{frames::*, ICompositionGpuInterop};
use ferroui_media::MediaError;
use std::rc::Rc;
#[cfg(target_vendor = "apple")]
pub(super) fn unavailable(message: impl Into<String>) -> MediaError {
    MediaError::new(ferroui_media::MediaErrorKind::Unsupported, message)
}
#[allow(clippy::type_complexity)]
pub fn video(
    interop: &dyn ICompositionGpuInterop,
    budget: FrameBudget,
) -> Result<
    (Rc<dyn ferroui_media_video::MediaPlayerProvider>, Rc<dyn ferroui_media_controls::TextureFrameImporter>),
    MediaError,
> {
    #[cfg(target_vendor = "apple")]
    {
        if interop.shared_context_id().is_some() {
            return Err(unavailable("The catalog uses the Metal media profile on Apple platforms."));
        }
        let device =
            DeviceIdentity::Luid(interop.device_luid().ok_or_else(|| unavailable("No admitted Metal device"))?);
        Ok((
            Rc::new(ferroui_media_video_apple::AppleVideoProvider {
                device,
                device_generation: interop.shared_context_generation(),
                budget,
            }),
            Rc::new(ferroui_media_apple::AppleTextureImporter),
        ))
    }
    #[cfg(windows)]
    {
        Ok((
            Rc::new(ferroui_media_video_windows::WindowsVideoProvider {
                frames: ferroui_media_windows::WindowsFrameProducer::from_interop(interop, budget)?,
            }),
            Rc::new(ferroui_media_windows::NativeGlTextureImporter),
        ))
    }
    #[cfg(target_os = "linux")]
    {
        Ok((
            Rc::new(ferroui_media_video_linux::LinuxVideoProvider {
                frames: ferroui_media_linux::LinuxFrameSource::from_interop(interop, budget)?,
            }),
            Rc::new(ferroui_media_linux::NativeGlTextureImporter),
        ))
    }
}
