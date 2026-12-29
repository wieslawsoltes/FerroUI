//! HDMI display mode queries and asynchronous requests on the CoreWindow thread.

use crate::interop::win_rt::factory;
use crate::interop::{
    IAsyncAction, IAsyncInfo, IAsyncOperationBoolean, IHdmiDisplayInformation,
    IHdmiDisplayInformationStatics, IHdmiDisplayMode,
};
use ferroui_microcom::{ComPtr, HResult};

/// HDMI information for the current view.
pub struct Display(ComPtr<IHdmiDisplayInformation>);

/// A display mode returned by the HDMI broker.
pub struct Mode(ComPtr<IHdmiDisplayMode>);

/// Selected attributes of a display mode in raw pixels, Hz and bits per pixel.
pub struct ModeInfo {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: f64,
    pub bits_per_pixel: u16,
    pub color_space: i32,
    pub pixel_encoding: i32,
    pub sdr_supported: bool,
    pub hdr10_supported: bool,
    pub metadata_2086_supported: bool,
}

/// An in-flight HDR10 mode request.
pub struct HdrRequest(ComPtr<IAsyncOperationBoolean>, ComPtr<IAsyncInfo>);

/// An in-flight request to restore the default mode.
pub struct RestoreRequest(ComPtr<IAsyncAction>, ComPtr<IAsyncInfo>);

impl Display {
    /// Queries the HDMI broker for this application's CoreWindow.
    pub fn current_view() -> Result<Self, HResult> {
        let statics = factory::<IHdmiDisplayInformationStatics>(
            "Windows.Graphics.Display.Core.HdmiDisplayInformation",
        )?;
        Ok(Self(
            statics.get_for_current_view()?.ok_or(HResult::POINTER)?,
        ))
    }

    pub fn current_mode(&self) -> Result<Mode, HResult> {
        Ok(Mode(
            self.0.get_current_display_mode()?.ok_or(HResult::POINTER)?,
        ))
    }

    pub fn supported_modes(&self) -> Result<Vec<Mode>, HResult> {
        let modes = self
            .0
            .get_supported_display_modes()?
            .ok_or(HResult::POINTER)?;
        (0..modes.size()?)
            .map(|index| Ok(Mode(modes.get_at(index)?.ok_or(HResult::POINTER)?)))
            .collect()
    }

    /// Requests the selected mode with HdmiDisplayHdrOption.Eotf2084.
    pub fn request_hdr10(&self, mode: &Mode) -> Result<HdrRequest, HResult> {
        let request = self
            .0
            .request_set_current_display_mode_with_hdr_async(Some(&mode.0), 2)?
            .ok_or(HResult::POINTER)?;
        let info = request.cast()?;
        Ok(HdrRequest(request, info))
    }

    pub fn restore_default(&self) -> Result<RestoreRequest, HResult> {
        let action = self
            .0
            .set_default_display_mode_async()?
            .ok_or(HResult::POINTER)?;
        let info = action.cast()?;
        Ok(RestoreRequest(action, info))
    }
}

impl Mode {
    pub fn info(&self) -> Result<ModeInfo, HResult> {
        Ok(ModeInfo {
            width: self.0.resolution_width_in_raw_pixels()?,
            height: self.0.resolution_height_in_raw_pixels()?,
            refresh_hz: self.0.refresh_rate()?,
            bits_per_pixel: self.0.bits_per_pixel()?,
            color_space: self.0.color_space()?,
            pixel_encoding: self.0.pixel_encoding()?,
            sdr_supported: self.0.is_sdr_luminance_supported()? != 0,
            hdr10_supported: self.0.is_smpte2084supported()? != 0,
            metadata_2086_supported: self.0.is2086metadata_supported()? != 0,
        })
    }
}

impl HdrRequest {
    /// Returns None while the broker is still processing the request.
    pub fn poll(&self) -> Result<Option<bool>, HResult> {
        match self.1.status()? {
            0 => Ok(None),
            _ => self.0.get_results().map(|accepted| Some(accepted != 0)),
        }
    }

    pub fn cancel(&self) -> Result<(), HResult> {
        self.1.cancel()
    }
}

impl RestoreRequest {
    /// Returns false while the broker is still processing the request.
    pub fn poll(&self) -> Result<bool, HResult> {
        match self.1.status()? {
            0 => Ok(false),
            _ => self.0.get_results().map(|()| true),
        }
    }
}
