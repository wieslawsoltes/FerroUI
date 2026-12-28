/* Hand-written backward-compatible C ABI declarations for `ferroui-capi-platform` (#1775).
 *
 * Preserves C ABI compatibility for platform symbols whose implementations moved into
 * `ferroui-platform-integration`, `ferroui-controls-opengl`, or decoupled Layer 1 contracts.
 */

#ifndef FERROUI_PLATFORM_COMPAT_H
#define FERROUI_PLATFORM_COMPAT_H

#include <stdbool.h>
#include <stdint.h>
#include "ferroui.h"
#include "ferroui_base.h"
#include "ferroui_controls.h"
#include "ferroui_opengl.h"

/* The members of `ferroui_headless::FerroTestIsolationLevel`. */
#define FERRO_HEADLESS_FERRO_TEST_ISOLATION_LEVEL_PER_ASSEMBLY 0
#define FERRO_HEADLESS_FERRO_TEST_ISOLATION_LEVEL_PER_TEST 1

/* `ferroui_headless::FerroTestIsolationAttribute` as a C struct. */
typedef struct FerroHeadlessFerroTestIsolationAttribute {
    int32_t isolation_level;
} FerroHeadlessFerroTestIsolationAttribute;

/* `ferroui_opengl::composition::CompositionGlTextureInfo` as a C struct. */
typedef struct FerroOpenglCompositionGlTextureInfo {
    int32_t texture_id;
    int32_t target;
    int32_t internal_format;
    FerroBasePixelSize size;
} FerroOpenglCompositionGlTextureInfo;

#ifdef __cplusplus
extern "C" {
#endif

/* ---- Android ---- */

// Calls `ferroui_android::platform::AndroidKeyboardDevice::instance`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_android_keyboard_device_instance(FerroHandle* out);

// Calls `ferroui_android::platform::AndroidKeyboardDevice::new`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_android_keyboard_device_new(FerroHandle* out);

// Calls `ferroui_android::ApplicationLifetime::new`. Returns FERRO_OK, or a negative status with
// the message in ferro_last_error(). Any thread.
FerroStatus ferro_application_lifetime_new(FerroHandle* out);

/* ---- Browser ---- */

// Calls `ferroui_browser::BrowserAccessibility::of`. Returns FERRO_OK, or a negative status with
// the message in ferro_last_error(). Any thread.
FerroStatus ferro_browser_accessibility_of(FerroHandle top_level, FerroHandle* out);

// Calls `ferroui_browser::BrowserAppBuilder::setup_browser_app`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_browser_app_builder_setup_browser_app(FerroHandle this, FerroHandle options);

// Calls `ferroui_browser::BrowserAppBuilder::start_browser_app`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_browser_app_builder_start_browser_app(FerroHandle this, const char* main_div_id, int64_t main_div_id_length, FerroHandle options);

// Calls `ferroui_browser::BrowserAppBuilder::use_browser`. Returns FERRO_OK, or a negative status
// with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_browser_app_builder_use_browser(FerroHandle this, FerroHandle* out);

// Calls `ferroui_browser::BrowserAppBuilder::use_platform_app_notifications`. Returns FERRO_OK, or
// a negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_browser_app_builder_use_platform_app_notifications(FerroHandle this, FerroHandle* out);

// Calls `ferroui_browser::BrowserAppBuilder::use_platform_badge_notifications`. Returns FERRO_OK,
// or a negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_browser_app_builder_use_platform_badge_notifications(FerroHandle this, FerroHandle* out);

// Calls `ferroui_browser::BrowserAppBuilder::with_accessibility_settings`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_browser_app_builder_with_accessibility_settings(FerroHandle this, FerroHandle* out);

// Calls `ferroui_browser::BrowserAppBuilder::with_text_scaling`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_browser_app_builder_with_text_scaling(FerroHandle this, FerroHandle* out);

// Calls `ferroui_browser::BrowserElementBridge::acquire`. Returns FERRO_OK, or a negative status
// with the message in ferro_last_error(). Any thread.
FerroStatus ferro_browser_element_bridge_acquire(FerroHandle this, FerroHandle control, FerroHandle options, FerroHandle* out);

// Calls `ferroui_browser::BrowserElementBridge::for_visual`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_browser_element_bridge_for_visual(FerroHandle visual, FerroHandle* out);

// Calls `ferroui_browser::pre_setup_browser`. Returns FERRO_OK, or a negative status with the
// message in ferro_last_error(). UI thread only.
FerroStatus ferro_browser_pre_setup_browser(FerroHandle builder, FerroHandle options, FerroHandle* out);

// Calls `ferroui_browser::BrowserRenderer::is_available`. Returns FERRO_OK, or a negative status
// with the message in ferro_last_error(). Any thread.
FerroStatus ferro_browser_renderer_is_available(int32_t this, bool* out);

// Calls `ferroui_browser::BrowserRuntimePlatformServices::use_browser_runtime_platform_subsystem`.
// Returns FERRO_OK, or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_browser_runtime_platform_services_use_browser_runtime_platform_subsystem(FerroHandle builder, FerroHandle* out);

// Calls `ferroui_browser::BrowserSingleViewLifetime::new`. Returns FERRO_OK, or a negative status
// with the message in ferro_last_error(). Any thread.
FerroStatus ferro_browser_single_view_lifetime_new(FerroHandle* out);

// Calls `ferroui_browser::BrowserSingleViewLifetime::set_view`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_browser_single_view_lifetime_set_view(FerroHandle this, FerroHandle view);

// Calls `ferroui_browser::BrowserSingleViewLifetime::view`. Returns FERRO_OK, or a negative status
// with the message in ferro_last_error(). Any thread.
FerroStatus ferro_browser_single_view_lifetime_view(FerroHandle this, FerroHandle* out);

// Calls `ferroui_browser::rendering::BrowserSurface::compositor`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_browser_surface_compositor(FerroHandle this, FerroHandle* out);

// Calls `ferroui_browser::rendering::BrowserSurface::new_deferred`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_browser_surface_new_deferred(FerroHandle compositor, FerroHandle* out);

// Calls `ferroui_browser::BrowserTopLevelImpl::input_root`. Returns FERRO_OK, or a negative status
// with the message in ferro_last_error(). Any thread.
FerroStatus ferro_browser_top_level_impl_input_root(FerroHandle this, FerroHandle* out);

// Calls `ferroui_browser::BrowserWindowingPlatform::keyboard`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_browser_windowing_platform_keyboard(FerroHandle* out);

// Calls `ferroui_browser::FerroView::content`. Returns FERRO_OK, or a negative status with the
// message in ferro_last_error(). Any thread.
FerroStatus ferro_ferro_view_content(FerroHandle this, FerroHandle* out);

// Calls `ferroui_browser::FerroView::dispose`. Returns FERRO_OK, or a negative status with the
// message in ferro_last_error(). Any thread.
FerroStatus ferro_ferro_view_dispose(FerroHandle this);

// Calls `ferroui_browser::FerroView::is_accessibility_enabled`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_ferro_view_is_accessibility_enabled(FerroHandle this, bool* out);

// Calls `ferroui_browser::FerroView::new`. Returns FERRO_OK, or a negative status with the message
// in ferro_last_error(). Any thread.
FerroStatus ferro_ferro_view_new(const char* div_id, int64_t div_id_length, FerroHandle* out);

// Calls `ferroui_browser::FerroView::set_accessibility_enabled`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_ferro_view_set_accessibility_enabled(FerroHandle this, bool enabled);

// Calls `ferroui_browser::FerroView::set_content`. Returns FERRO_OK, or a negative status with the
// message in ferro_last_error(). Any thread.
FerroStatus ferro_ferro_view_set_content(FerroHandle this, FerroHandle value);

// Calls `ferroui_browser::FerroView::top_level`. Returns FERRO_OK, or a negative status with the
// message in ferro_last_error(). Any thread.
FerroStatus ferro_ferro_view_top_level(FerroHandle this, FerroHandle* out);

// Calls `ferroui_browser::rendering::RenderTargetBrowserSurface::compositor`. Returns FERRO_OK, or
// a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_render_target_browser_surface_compositor(FerroHandle this, FerroHandle* out);

/* ---- Direct2D ---- */

// Calls `ferroui_direct2d::Direct2DApplicationExtensions::use_direct2d`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_direct2_d_application_extensions_use_direct2d(FerroHandle this, FerroHandle* out);

/* ---- HarfBuzz ---- */

// Calls `ferroui_harfbuzz::HarfBuzzApplicationExtensions::use_harfbuzz`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_harf_buzz_application_extensions_use_harfbuzz(FerroHandle this, FerroHandle* out);

/* ---- Headless ---- */

// Calls `ferroui_headless::FerroHeadlessPlatformExtensions::use_headless`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_ferro_headless_platform_extensions_use_headless(FerroHandle this, FerroHandle opts, FerroHandle* out);

// Calls `ferroui_headless::FerroTestIsolationAttribute::isolation_level`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_ferro_test_isolation_attribute_isolation_level(FerroHandle this, int32_t* out);

// Calls `ferroui_headless::FerroTestIsolationAttribute::isolation_level` by value. Returns
// FERRO_OK, or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_ferro_test_isolation_attribute_isolation_level_by_value(const FerroHeadlessFerroTestIsolationAttribute* this, int32_t* out);

// Calls `ferroui_headless::FerroTestIsolationAttribute::new`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_ferro_test_isolation_attribute_new(int32_t isolation_level, FerroHandle* out);

// Calls `ferroui_headless::FerroTestIsolationAttribute::new` by value. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_ferro_test_isolation_attribute_new_by_value(int32_t isolation_level, FerroHeadlessFerroTestIsolationAttribute* out);

// Calls `ferroui_headless::is_headless_window`. Returns FERRO_OK, or a negative status with the
// message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_is_headless_window(FerroHandle top_level, bool* out);

// Calls `ferroui_headless::key_event`. Returns FERRO_OK, or a negative status with the message in
// ferro_last_error(). UI thread only.
FerroStatus ferro_headless_key_event(FerroHandle top_level, bool down, int32_t key, int32_t modifiers, int32_t physical_key, bool has_key_symbol, const char* key_symbol, int64_t key_symbol_length, int32_t device);

// Calls `ferroui_headless::last_frame`. Returns FERRO_OK, or a negative status with the message in
// ferro_last_error(). UI thread only.
FerroStatus ferro_headless_last_frame(FerroHandle top_level, FerroHandle* out);

// Calls `ferroui_headless::last_frame_number`. Returns FERRO_OK, or a negative status with the message in
// ferro_last_error(). UI thread only.
FerroStatus ferro_headless_last_frame_number(FerroHandle top_level, uint64_t* out);

// Calls `ferroui_headless::HeadlessUnitTestSession::dispose`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_headless_unit_test_session_dispose(FerroHandle this);

// Calls `ferroui_headless::HeadlessUnitTestSession::get_or_start_for_assembly`. Returns FERRO_OK,
// or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_headless_unit_test_session_get_or_start_for_assembly(FerroHandle assembly, FerroHandle* out);

// Calls `ferroui_headless::HeadlessWindowExtensions::capture_rendered_frame`. Returns FERRO_OK, or
// a negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_capture_rendered_frame(FerroHandle this, FerroHandle* out);

// Calls `ferroui_headless::HeadlessWindowExtensions::drag_drop`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_drag_drop(FerroHandle this, FerroBasePoint point, int32_t type_, FerroHandle data, int32_t effects, int32_t modifiers);

// Calls `ferroui_headless::HeadlessWindowExtensions::get_last_rendered_frame`. Returns FERRO_OK,
// or a negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_get_last_rendered_frame(FerroHandle this, FerroHandle* out);

// Calls `ferroui_headless::HeadlessWindowExtensions::key_press`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_key_press(FerroHandle this, int32_t key, int32_t modifiers, int32_t physical_key, bool has_key_symbol, const char* key_symbol, int64_t key_symbol_length);

// Calls `ferroui_headless::HeadlessWindowExtensions::key_press_qwerty`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_key_press_qwerty(FerroHandle this, int32_t physical_key, int32_t modifiers);

// Calls `ferroui_headless::HeadlessWindowExtensions::key_release`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_key_release(FerroHandle this, int32_t key, int32_t modifiers, int32_t physical_key, bool has_key_symbol, const char* key_symbol, int64_t key_symbol_length);

// Calls `ferroui_headless::HeadlessWindowExtensions::key_release_qwerty`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_key_release_qwerty(FerroHandle this, int32_t physical_key, int32_t modifiers);

// Calls `ferroui_headless::HeadlessWindowExtensions::key_text_input`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_key_text_input(FerroHandle this, const char* text, int64_t text_length);

// Calls `ferroui_headless::HeadlessWindowExtensions::mouse_down`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_mouse_down(FerroHandle this, FerroBasePoint point, int32_t button, int32_t modifiers);

// Calls `ferroui_headless::HeadlessWindowExtensions::mouse_move`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_mouse_move(FerroHandle this, FerroBasePoint point, int32_t modifiers);

// Calls `ferroui_headless::HeadlessWindowExtensions::mouse_up`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_mouse_up(FerroHandle this, FerroBasePoint point, int32_t button, int32_t modifiers);

// Calls `ferroui_headless::HeadlessWindowExtensions::mouse_wheel`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_mouse_wheel(FerroHandle this, FerroBasePoint point, FerroBaseVector delta, int32_t modifiers);

// Calls `ferroui_headless::HeadlessWindowExtensions::set_render_scaling`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_set_render_scaling(FerroHandle this, double scaling);

// Calls `ferroui_headless::HeadlessWindowExtensions::touch_begin`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_touch_begin(FerroHandle this, FerroBasePoint point, int32_t modifiers, FerroHandle* out);

// Calls `ferroui_headless::HeadlessWindowExtensions::touch_end`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_touch_end(FerroHandle this, FerroHandle touch_pointer, FerroBasePoint point, int32_t modifiers);

// Calls `ferroui_headless::HeadlessWindowExtensions::touch_move`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_headless_window_extensions_touch_move(FerroHandle this, FerroHandle touch_pointer, FerroBasePoint point, int32_t modifiers);

/* ---- Headless VNC ---- */

// Calls `ferroui_headless_vnc::HeadlessVncFramebufferSource::framebuffer`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_headless_vnc_framebuffer_source_framebuffer(FerroHandle this, FerroHandle* out);

// Calls `ferroui_headless_vnc::HeadlessVncFramebufferSource::new`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_headless_vnc_framebuffer_source_new(FerroHandle session, FerroHandle window, FerroHandle* out);

// Calls `ferroui_headless_vnc::HeadlessVncFramebufferSource::set_window`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_headless_vnc_framebuffer_source_set_window(FerroHandle this, FerroHandle value);

// Calls `ferroui_headless_vnc::HeadlessVncFramebufferSource::window`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_headless_vnc_framebuffer_source_window(FerroHandle this, FerroHandle* out);

/* ---- iOS ---- */

// Calls `ferroui_ios::FerroApplicationDelegate::create_app_builder`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_ferro_application_delegate_create_app_builder(FerroHandle this, FerroHandle app_delegate, FerroHandle* out);

// Calls `ferroui_ios::FerroApplicationDelegate::customize_app_builder`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_ferro_application_delegate_customize_app_builder(FerroHandle this, FerroHandle builder, FerroHandle* out);

/* ---- LinuxFramebuffer ---- */

// Calls `ferroui_linuxframebuffer::raw_event_grouping::AutomaticRawEventGrouperDispatchQueue::new`.
// Returns FERRO_OK, or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_automatic_raw_event_grouper_dispatch_queue_new(FerroHandle dispatcher, FerroHandle* out);

// Calls `ferroui_linuxframebuffer::FramebufferToplevelImpl::input_root`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_framebuffer_toplevel_impl_input_root(FerroHandle this, FerroHandle* out);

// Calls `ferroui_linuxframebuffer::FramebufferToplevelImpl::mouse_device`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_framebuffer_toplevel_impl_mouse_device(FerroHandle this, FerroHandle* out);

// Calls `ferroui_linuxframebuffer::FramebufferToplevelImpl::new`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_framebuffer_toplevel_impl_new(FerroHandle output_backend, FerroHandle input_backend, FerroHandle queue, FerroHandle compositor, FerroHandle* out);

// Calls `ferroui_linuxframebuffer::input::IInputBackend::set_input_root`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_input_backend_set_input_root(FerroHandle this, FerroHandle root);

// Calls `ferroui_linuxframebuffer::raw_event_grouping::ManualRawEventGrouperDispatchQueue::dispatch_next`.
// Returns FERRO_OK, or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_manual_raw_event_grouper_dispatch_queue_dispatch_next(FerroHandle this);

// Calls `ferroui_linuxframebuffer::raw_event_grouping::ManualRawEventGrouperDispatchQueueDispatcherInputProvider::new`.
// Returns FERRO_OK, or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_manual_raw_event_grouper_dispatch_queue_dispatcher_input_provider_new(FerroHandle queue, FerroHandle* out);

// Calls `ferroui_linuxframebuffer::raw_event_grouping::ManualRawEventGrouperDispatchQueue::has_jobs`.
// Returns FERRO_OK, or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_manual_raw_event_grouper_dispatch_queue_has_jobs(FerroHandle this, bool* out);

// Calls `ferroui_linuxframebuffer::raw_event_grouping::ManualRawEventGrouperDispatchQueue::new`.
// Returns FERRO_OK, or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_manual_raw_event_grouper_dispatch_queue_new(FerroHandle* out);

// Calls `ferroui_linuxframebuffer::raw_event_grouping::RawEventGrouper::dispose`. Returns FERRO_OK,
// or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_raw_event_grouper_dispose(FerroHandle this);

/* ---- OpenGL ---- */

// Calls `ferroui_opengl::composition::CompositionGlContextOptions::new`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_composition_gl_context_options_new(FerroHandle* out);

// Calls `ferroui_opengl::composition::CompositionGlTextureInfo::new`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_composition_gl_texture_info_new(int32_t texture_id, int32_t target_, int32_t internal_format, FerroBasePixelSize size, FerroOpenglCompositionGlTextureInfo* out);

// Calls `ferroui_opengl::composition::ICompositionGlContext::compositor`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_composition_gl_context_compositor(FerroHandle this, FerroHandle* out);

// Calls `ferroui_opengl::composition::ICompositionGlContext::create_texture`. Returns FERRO_OK, or
// a negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_composition_gl_context_create_texture(FerroHandle this, FerroHandle surface, FerroBasePixelSize size, FerroHandle* out);

// Calls `ferroui_opengl::composition::ICompositionGlContext::gl_context`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_composition_gl_context_gl_context(FerroHandle this, FerroHandle* out);

// Calls `ferroui_opengl::composition::ICompositionGlContext::is_valid_for_interop`. Returns
// FERRO_OK, or a negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_composition_gl_context_is_valid_for_interop(FerroHandle this, bool* out);

// Calls `ferroui_opengl::composition::ICompositionGlContext::try_create_texture`. Returns
// FERRO_OK, or a negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_composition_gl_context_try_create_texture(FerroHandle this, FerroHandle surface, FerroBasePixelSize size, FerroHandle* out);

// Calls `ferroui_opengl::composition::ICompositionGlTexture::begin_draw`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_composition_gl_texture_begin_draw(FerroHandle this, FerroHandle* out);

// Calls `ferroui_opengl::composition::ICompositionGlTexture::is_ready_for_draw`. Returns FERRO_OK,
// or a negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_composition_gl_texture_is_ready_for_draw(FerroHandle this, bool* out);

// Calls `ferroui_opengl::composition::ICompositionGlTextureLease::texture_info`. Returns FERRO_OK,
// or a negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_composition_gl_texture_lease_texture_info(FerroHandle this, FerroOpenglCompositionGlTextureInfo* out);

// Calls `ferroui_opengl::composition::ICompositionGlTexture::size`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_composition_gl_texture_size(FerroHandle this, FerroBasePixelSize* out);

// Calls `ferroui_opengl::composition::ICompositionGlTexture::try_begin_draw`. Returns FERRO_OK, or
// a negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_composition_gl_texture_try_begin_draw(FerroHandle this, FerroHandle* out);

// Calls `ferroui_opengl::controls::OpenGlControlBase::gl_version`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_open_gl_control_base_gl_version(FerroHandle object, FerroHandle* out);

// Calls `ferroui_opengl::controls::OpenGlControlBase::gl_version` by value. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_open_gl_control_base_gl_version_by_value(FerroHandle object, FerroOpenglGlVersion* out, bool* present);

// Calls `ferroui_opengl::controls::OpenGlControlBase::request_next_frame_rendering`. Returns
// FERRO_OK, or a negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_open_gl_control_base_request_next_frame_rendering(FerroHandle object);

// Calls `ferroui_opengl::register_types`. Returns FERRO_OK, or a negative status with the message
// in ferro_last_error(). UI thread only.
FerroStatus ferro_opengl_register_types(void);

/* ---- Quartz ---- */

// Calls `ferroui_quartz::QuartzApplicationExtensions::use_quartz`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_quartz_application_extensions_use_quartz(FerroHandle this, FerroHandle* out);

/* ---- Skia ---- */

// Calls `ferroui_skia::SkiaApplicationExtensions::use_skia`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_skia_application_extensions_use_skia(FerroHandle this, FerroHandle* out);

/* ---- Vello ---- */

// Calls `ferroui_vello::VelloApplicationExtensions::use_vello`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_vello_application_extensions_use_vello(FerroHandle this, FerroHandle* out);

/* ---- Wayland ---- */

// Calls `ferroui_wayland::FerroWaylandPlatformExtensions::use_wayland`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_ferro_wayland_platform_extensions_use_wayland(FerroHandle this, FerroHandle* out);

// Calls `ferroui_wayland::FerroWaylandPlatformExtensions::use_wayland_with_fallback`. Returns
// FERRO_OK, or a negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_ferro_wayland_platform_extensions_use_wayland_with_fallback(FerroHandle this, FerroHandle* out);

/* ---- Win32 ---- */

// Calls `ferroui_win32::SwapChainTopLevelImpl::input_root`. Returns FERRO_OK, or a negative status
// with the message in ferro_last_error(). Any thread.
FerroStatus ferro_swap_chain_top_level_impl_input_root(FerroHandle this, FerroHandle* out);

#ifdef __cplusplus
}
#endif

#endif /* FERROUI_PLATFORM_COMPAT_H */
