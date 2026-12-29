//! The generated C ABI of FerroUI platform services, media, pretext, headless, designer,
//! FerroBoard, and target-gated platform/rendering backends (Wave 4, #2102).
//!
//! Every area sits behind its own opt-in Cargo feature (`default = []`), and target-specific
//! backends are further gated with `#[cfg(...)]` and matching `#if` header guards so applications
//! that do not select a platform area pay +0 bytes.

#![allow(clippy::missing_safety_doc, clippy::too_many_arguments)]

#[cfg(feature = "ferroboard-core")]
#[path = "generated/ferroboard_core.rs"]
pub mod ferroboard_core;
#[cfg(feature = "ferroboard-core-ferro")]
#[path = "generated/ferroboard_core_ferro.rs"]
pub mod ferroboard_core_ferro;
#[cfg(feature = "harfbuzz")]
#[path = "generated/harfbuzz.rs"]
pub mod harfbuzz;
#[cfg(feature = "opengl")]
#[path = "generated/opengl.rs"]
pub mod opengl;
#[cfg(all(feature = "metal", target_vendor = "apple"))]
#[path = "generated/metal.rs"]
pub mod metal;
#[cfg(feature = "vulkan")]
#[path = "generated/vulkan.rs"]
pub mod vulkan;
#[cfg(feature = "skia")]
#[path = "generated/skia.rs"]
pub mod skia;
#[cfg(all(feature = "android", target_os = "android"))]
#[path = "generated/android.rs"]
pub mod android;
#[cfg(feature = "ferroboard-controls")]
#[path = "generated/ferroboard_controls.rs"]
pub mod ferroboard_controls;
#[cfg(feature = "vello")]
#[path = "generated/vello.rs"]
pub mod vello;
#[cfg(all(feature = "browser", target_arch = "wasm32"))]
#[path = "generated/browser.rs"]
pub mod browser;
#[cfg(feature = "designer-core")]
#[path = "generated/designer_core.rs"]
pub mod designer_core;
#[cfg(feature = "designer-tools")]
#[path = "generated/designer_tools.rs"]
pub mod designer_tools;
#[cfg(feature = "designer-animation")]
#[path = "generated/designer_animation.rs"]
pub mod designer_animation;
#[cfg(feature = "designer-collaboration")]
#[path = "generated/designer_collaboration.rs"]
pub mod designer_collaboration;
#[cfg(feature = "designer-collaboration-host")]
#[path = "generated/designer_collaboration_host.rs"]
pub mod designer_collaboration_host;
#[cfg(feature = "designer-project")]
#[path = "generated/designer_project.rs"]
pub mod designer_project;
#[cfg(feature = "designer-language")]
#[path = "generated/designer_language.rs"]
pub mod designer_language;
#[cfg(feature = "designer-rsx")]
#[path = "generated/designer_rsx.rs"]
pub mod designer_rsx;
#[cfg(feature = "motion-editor")]
#[path = "generated/motion_editor.rs"]
pub mod motion_editor;
#[cfg(feature = "designer")]
#[path = "generated/designer.rs"]
pub mod designer;
#[cfg(feature = "remote-protocol")]
#[path = "generated/remote_protocol.rs"]
pub mod remote_protocol;
#[cfg(all(feature = "win32", windows))]
#[path = "generated/win32.rs"]
pub mod win32;
#[cfg(feature = "designer-support")]
#[path = "generated/designer_support.rs"]
pub mod designer_support;
#[cfg(feature = "media")]
#[path = "generated/media.rs"]
pub mod media;
#[cfg(all(feature = "direct2d", windows))]
#[path = "generated/direct2d.rs"]
pub mod direct2d;
#[cfg(all(feature = "freedesktop", target_os = "linux"))]
#[path = "generated/freedesktop.rs"]
pub mod freedesktop;
#[cfg(all(feature = "native", target_os = "macos"))]
#[path = "generated/native.rs"]
pub mod native;
#[cfg(feature = "media-opengl")]
#[path = "generated/media_opengl.rs"]
pub mod media_opengl;
#[cfg(all(feature = "media-apple", target_vendor = "apple"))]
#[path = "generated/media_apple.rs"]
pub mod media_apple;
#[cfg(all(feature = "quartz", target_os = "macos"))]
#[path = "generated/quartz.rs"]
pub mod quartz;
#[cfg(all(feature = "x11", target_os = "linux"))]
#[path = "generated/x11.rs"]
pub mod x11;
#[cfg(feature = "desktop")]
#[path = "generated/desktop.rs"]
pub mod desktop;
// Backward-compatible C ABI shims for platform items moved in Epic #1775.
pub mod compat;

#[cfg(feature = "headless")]
#[path = "generated/headless.rs"]
mod headless_generated;

#[cfg(feature = "headless")]
pub mod headless {
    pub use crate::compat::headless::*;
    pub use crate::headless_generated::*;
}
#[cfg(feature = "headless-vnc")]
#[path = "generated/headless_vnc.rs"]
pub mod headless_vnc;
#[cfg(all(feature = "ios", target_os = "ios"))]
#[path = "generated/ios.rs"]
pub mod ios;
#[cfg(all(feature = "linuxframebuffer", target_os = "linux"))]
#[path = "generated/linuxframebuffer.rs"]
pub mod linuxframebuffer;
#[cfg(all(feature = "media-android", target_os = "android"))]
#[path = "generated/media_android.rs"]
pub mod media_android;
#[cfg(feature = "media-qr")]
#[path = "generated/media_qr.rs"]
pub mod media_qr;
#[cfg(all(feature = "media-browser", target_arch = "wasm32"))]
#[path = "generated/media_browser.rs"]
pub mod media_browser;
#[cfg(feature = "media-camera")]
#[path = "generated/media_camera.rs"]
pub mod media_camera;
#[cfg(all(feature = "media-camera-android", target_os = "android"))]
#[path = "generated/media_camera_android.rs"]
pub mod media_camera_android;
#[cfg(all(feature = "media-camera-apple", target_vendor = "apple"))]
#[path = "generated/media_camera_apple.rs"]
pub mod media_camera_apple;
#[cfg(all(feature = "media-camera-browser", target_arch = "wasm32"))]
#[path = "generated/media_camera_browser.rs"]
pub mod media_camera_browser;
#[cfg(all(feature = "media-linux", target_os = "linux"))]
#[path = "generated/media_linux.rs"]
pub mod media_linux;
#[cfg(all(feature = "media-camera-linux", target_os = "linux"))]
#[path = "generated/media_camera_linux.rs"]
pub mod media_camera_linux;
#[cfg(all(feature = "media-windows", windows))]
#[path = "generated/media_windows.rs"]
pub mod media_windows;
#[cfg(all(feature = "media-camera-windows", windows))]
#[path = "generated/media_camera_windows.rs"]
pub mod media_camera_windows;
#[cfg(all(feature = "media-metal", target_vendor = "apple"))]
#[path = "generated/media_metal.rs"]
pub mod media_metal;
#[cfg(all(feature = "media-qr-android", target_os = "android"))]
#[path = "generated/media_qr_android.rs"]
pub mod media_qr_android;
#[cfg(all(feature = "media-qr-apple", target_vendor = "apple"))]
#[path = "generated/media_qr_apple.rs"]
pub mod media_qr_apple;
#[cfg(feature = "media-video")]
#[path = "generated/media_video.rs"]
pub mod media_video;
#[cfg(all(feature = "media-video-android", target_os = "android"))]
#[path = "generated/media_video_android.rs"]
pub mod media_video_android;
#[cfg(all(feature = "media-video-apple", target_vendor = "apple"))]
#[path = "generated/media_video_apple.rs"]
pub mod media_video_apple;
#[cfg(all(feature = "media-video-browser", target_arch = "wasm32"))]
#[path = "generated/media_video_browser.rs"]
pub mod media_video_browser;
#[cfg(all(feature = "media-video-linux", target_os = "linux"))]
#[path = "generated/media_video_linux.rs"]
pub mod media_video_linux;
#[cfg(all(feature = "media-video-windows", windows))]
#[path = "generated/media_video_windows.rs"]
pub mod media_video_windows;
#[cfg(feature = "pretext-contracts")]
#[path = "generated/pretext_contracts.rs"]
pub mod pretext_contracts;
#[cfg(feature = "pretext-layout")]
#[path = "generated/pretext_layout.rs"]
pub mod pretext_layout;
#[cfg(feature = "pretext-media")]
#[path = "generated/pretext_media.rs"]
pub mod pretext_media;
#[cfg(feature = "reactive-testing")]
#[path = "generated/reactive_testing.rs"]
pub mod reactive_testing;
#[cfg(feature = "reactiveui-testing")]
#[path = "generated/reactiveui_testing.rs"]
pub mod reactiveui_testing;
#[cfg(all(feature = "wayland", target_os = "linux"))]
#[path = "generated/wayland.rs"]
pub mod wayland;
#[cfg(all(feature = "winui", windows))]
#[path = "generated/winui.rs"]
pub mod winui;

#[cfg(all(test, feature = "ferroboard-core"))]
#[path = "generated/ferroboard_core_tests.rs"]
mod ferroboard_core_tests;
#[cfg(all(test, feature = "ferroboard-core-ferro"))]
#[path = "generated/ferroboard_core_ferro_tests.rs"]
mod ferroboard_core_ferro_tests;
#[cfg(all(test, feature = "harfbuzz"))]
#[path = "generated/harfbuzz_tests.rs"]
mod harfbuzz_tests;
#[cfg(all(test, feature = "opengl"))]
#[path = "generated/opengl_tests.rs"]
mod opengl_tests;
#[cfg(all(test, feature = "metal", target_vendor = "apple"))]
#[path = "generated/metal_tests.rs"]
mod metal_tests;
#[cfg(all(test, feature = "vulkan"))]
#[path = "generated/vulkan_tests.rs"]
mod vulkan_tests;
#[cfg(all(test, feature = "skia"))]
#[path = "generated/skia_tests.rs"]
mod skia_tests;
#[cfg(all(test, feature = "android", target_os = "android"))]
#[path = "generated/android_tests.rs"]
mod android_tests;
#[cfg(all(test, feature = "ferroboard-controls"))]
#[path = "generated/ferroboard_controls_tests.rs"]
mod ferroboard_controls_tests;
#[cfg(all(test, feature = "vello"))]
#[path = "generated/vello_tests.rs"]
mod vello_tests;
#[cfg(all(test, feature = "browser", target_arch = "wasm32"))]
#[path = "generated/browser_tests.rs"]
mod browser_tests;
#[cfg(all(test, feature = "designer-core"))]
#[path = "generated/designer_core_tests.rs"]
mod designer_core_tests;
#[cfg(all(test, feature = "designer-tools"))]
#[path = "generated/designer_tools_tests.rs"]
mod designer_tools_tests;
#[cfg(all(test, feature = "designer-animation"))]
#[path = "generated/designer_animation_tests.rs"]
mod designer_animation_tests;
#[cfg(all(test, feature = "designer-collaboration"))]
#[path = "generated/designer_collaboration_tests.rs"]
mod designer_collaboration_tests;
#[cfg(all(test, feature = "designer-collaboration-host"))]
#[path = "generated/designer_collaboration_host_tests.rs"]
mod designer_collaboration_host_tests;
#[cfg(all(test, feature = "designer-project"))]
#[path = "generated/designer_project_tests.rs"]
mod designer_project_tests;
#[cfg(all(test, feature = "designer-language"))]
#[path = "generated/designer_language_tests.rs"]
mod designer_language_tests;
#[cfg(all(test, feature = "designer-rsx"))]
#[path = "generated/designer_rsx_tests.rs"]
mod designer_rsx_tests;
#[cfg(all(test, feature = "motion-editor"))]
#[path = "generated/motion_editor_tests.rs"]
mod motion_editor_tests;
#[cfg(all(test, feature = "designer"))]
#[path = "generated/designer_tests.rs"]
mod designer_tests;
#[cfg(all(test, feature = "remote-protocol"))]
#[path = "generated/remote_protocol_tests.rs"]
mod remote_protocol_tests;
#[cfg(all(test, feature = "win32", windows))]
#[path = "generated/win32_tests.rs"]
mod win32_tests;
#[cfg(all(test, feature = "designer-support"))]
#[path = "generated/designer_support_tests.rs"]
mod designer_support_tests;
#[cfg(all(test, feature = "media"))]
#[path = "generated/media_tests.rs"]
mod media_tests;
#[cfg(all(test, feature = "direct2d", windows))]
#[path = "generated/direct2d_tests.rs"]
mod direct2d_tests;
#[cfg(all(test, feature = "freedesktop", target_os = "linux"))]
#[path = "generated/freedesktop_tests.rs"]
mod freedesktop_tests;
#[cfg(all(test, feature = "native", target_os = "macos"))]
#[path = "generated/native_tests.rs"]
mod native_tests;
#[cfg(all(test, feature = "media-opengl"))]
#[path = "generated/media_opengl_tests.rs"]
mod media_opengl_tests;
#[cfg(all(test, feature = "media-apple", target_vendor = "apple"))]
#[path = "generated/media_apple_tests.rs"]
mod media_apple_tests;
#[cfg(all(test, feature = "quartz", target_os = "macos"))]
#[path = "generated/quartz_tests.rs"]
mod quartz_tests;
#[cfg(all(test, feature = "x11", target_os = "linux"))]
#[path = "generated/x11_tests.rs"]
mod x11_tests;
#[cfg(all(test, feature = "desktop"))]
#[path = "generated/desktop_tests.rs"]
mod desktop_tests;
#[cfg(all(test, feature = "headless"))]
#[path = "generated/headless_tests.rs"]
mod headless_tests;
#[cfg(all(test, feature = "headless-vnc"))]
#[path = "generated/headless_vnc_tests.rs"]
mod headless_vnc_tests;
#[cfg(all(test, feature = "ios", target_os = "ios"))]
#[path = "generated/ios_tests.rs"]
mod ios_tests;
#[cfg(all(test, feature = "linuxframebuffer", target_os = "linux"))]
#[path = "generated/linuxframebuffer_tests.rs"]
mod linuxframebuffer_tests;
#[cfg(all(test, feature = "media-android", target_os = "android"))]
#[path = "generated/media_android_tests.rs"]
mod media_android_tests;
#[cfg(all(test, feature = "media-qr"))]
#[path = "generated/media_qr_tests.rs"]
mod media_qr_tests;
#[cfg(all(test, feature = "media-browser", target_arch = "wasm32"))]
#[path = "generated/media_browser_tests.rs"]
mod media_browser_tests;
#[cfg(all(test, feature = "media-camera"))]
#[path = "generated/media_camera_tests.rs"]
mod media_camera_tests;
#[cfg(all(test, feature = "media-camera-android", target_os = "android"))]
#[path = "generated/media_camera_android_tests.rs"]
mod media_camera_android_tests;
#[cfg(all(test, feature = "media-camera-apple", target_vendor = "apple"))]
#[path = "generated/media_camera_apple_tests.rs"]
mod media_camera_apple_tests;
#[cfg(all(test, feature = "media-camera-browser", target_arch = "wasm32"))]
#[path = "generated/media_camera_browser_tests.rs"]
mod media_camera_browser_tests;
#[cfg(all(test, feature = "media-linux", target_os = "linux"))]
#[path = "generated/media_linux_tests.rs"]
mod media_linux_tests;
#[cfg(all(test, feature = "media-camera-linux", target_os = "linux"))]
#[path = "generated/media_camera_linux_tests.rs"]
mod media_camera_linux_tests;
#[cfg(all(test, feature = "media-windows", windows))]
#[path = "generated/media_windows_tests.rs"]
mod media_windows_tests;
#[cfg(all(test, feature = "media-camera-windows", windows))]
#[path = "generated/media_camera_windows_tests.rs"]
mod media_camera_windows_tests;
#[cfg(all(test, feature = "media-metal", target_vendor = "apple"))]
#[path = "generated/media_metal_tests.rs"]
mod media_metal_tests;
#[cfg(all(test, feature = "media-qr-android", target_os = "android"))]
#[path = "generated/media_qr_android_tests.rs"]
mod media_qr_android_tests;
#[cfg(all(test, feature = "media-qr-apple", target_vendor = "apple"))]
#[path = "generated/media_qr_apple_tests.rs"]
mod media_qr_apple_tests;
#[cfg(all(test, feature = "media-video"))]
#[path = "generated/media_video_tests.rs"]
mod media_video_tests;
#[cfg(all(test, feature = "media-video-android", target_os = "android"))]
#[path = "generated/media_video_android_tests.rs"]
mod media_video_android_tests;
#[cfg(all(test, feature = "media-video-apple", target_vendor = "apple"))]
#[path = "generated/media_video_apple_tests.rs"]
mod media_video_apple_tests;
#[cfg(all(test, feature = "media-video-browser", target_arch = "wasm32"))]
#[path = "generated/media_video_browser_tests.rs"]
mod media_video_browser_tests;
#[cfg(all(test, feature = "media-video-linux", target_os = "linux"))]
#[path = "generated/media_video_linux_tests.rs"]
mod media_video_linux_tests;
#[cfg(all(test, feature = "media-video-windows", windows))]
#[path = "generated/media_video_windows_tests.rs"]
mod media_video_windows_tests;
#[cfg(all(test, feature = "pretext-contracts"))]
#[path = "generated/pretext_contracts_tests.rs"]
mod pretext_contracts_tests;
#[cfg(all(test, feature = "pretext-layout"))]
#[path = "generated/pretext_layout_tests.rs"]
mod pretext_layout_tests;
#[cfg(all(test, feature = "pretext-media"))]
#[path = "generated/pretext_media_tests.rs"]
mod pretext_media_tests;
#[cfg(all(test, feature = "reactive-testing"))]
#[path = "generated/reactive_testing_tests.rs"]
mod reactive_testing_tests;
#[cfg(all(test, feature = "reactiveui-testing"))]
#[path = "generated/reactiveui_testing_tests.rs"]
mod reactiveui_testing_tests;
#[cfg(all(test, feature = "wayland", target_os = "linux"))]
#[path = "generated/wayland_tests.rs"]
mod wayland_tests;
#[cfg(all(test, feature = "winui", windows))]
#[path = "generated/winui_tests.rs"]
mod winui_tests;

#[cfg(test)]
mod tests;
