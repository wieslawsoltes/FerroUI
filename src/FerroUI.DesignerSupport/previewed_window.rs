//! What the window of a previewed document has before it is shown, whoever loads the document.

use crate::remote::PreviewerWindowImpl;
use ferroui_controls::embedding::offscreen::OffscreenTopLevelImplBase;
use ferroui_controls::{SizeToContent, Window};

/// Gives the window the scaling of the one before it, until the client says another. Only a window without a screen has one that is given:
/// that of the previewer, or of another offscreen implementation (`window.PlatformImpl is OffscreenTopLevelImplBase`).
#[doc(hidden)]
pub fn set_render_scaling(window: &Window, render_scaling: f64) {
    let Some(platform_impl) = window.platform_impl() else { return };
    let platform_impl = platform_impl.as_any();
    if let Some(previewer_impl) = platform_impl.downcast_ref::<PreviewerWindowImpl>() {
        previewer_impl.set_render_scaling(render_scaling);
    } else if let Some(offscreen_impl) = platform_impl.downcast_ref::<OffscreenTopLevelImplBase>() {
        offscreen_impl.set_render_scaling(render_scaling);
    }
}

/// Has the window go by the size of its content where the document gives it none, unless it says how it is sized.
#[doc(hidden)]
pub fn size_to_content(window: &Window) {
    if window.is_set(Window::size_to_content_property()) {
        return;
    }
    if window.width().is_nan() {
        window.set_size_to_content(window.size_to_content() | SizeToContent::WIDTH);
    }
    if window.height().is_nan() {
        window.set_size_to_content(window.size_to_content() | SizeToContent::HEIGHT);
    }
}
