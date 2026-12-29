/* Hand-written backward-compatible C ABI declarations for `ferroui_base` (#1775).
 *
 * Preserves C ABI compatibility for `ferroui-base` methods whose signatures became generic
 * or moved to extension traits when Layer 0-1 contract crates were extracted.
 */

#ifndef FERROUI_BASE_COMPAT_H
#define FERROUI_BASE_COMPAT_H

#include <stdbool.h>
#include <stdint.h>
#include "ferroui.h"
#include "ferroui_base.h"

#ifdef __cplusplus
extern "C" {
#endif

// Calls `ferroui_base::media::effects::EffectImage::new`. Returns FERRO_OK, or a negative status
// with the message in ferro_last_error(). Any thread.
FerroStatus ferro_effect_image_new(FerroHandle bitmap, FerroHandle* out);

// Calls `ferroui_base::media::GlyphRun::build_geometry`. Returns FERRO_OK, or a negative status
// with the message in ferro_last_error(). Any thread.
FerroStatus ferro_glyph_run_build_geometry(FerroHandle this, FerroHandle* out);

// Calls `ferroui_base::media::GlyphRun::try_build_geometry`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_glyph_run_try_build_geometry(FerroHandle this, FerroHandle* out);

// Calls `ferroui_base::media::ISceneBrush::scene_visual`. Returns FERRO_OK, or a negative status
// with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_scene_brush_scene_visual(FerroHandle this, FerroHandle* out);

// Calls `ferroui_base::media::immutable::ImmutableConicGradientBrush::from_brush`. Returns
// FERRO_OK, or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_immutable_conic_gradient_brush_from_brush(FerroHandle source, FerroHandle* out);

// Calls `ferroui_base::media::immutable::ImmutableGradientBrush::from_brush`. Returns FERRO_OK,
// or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_immutable_gradient_brush_from_brush(FerroHandle source, FerroHandle* out);

// Calls `ferroui_base::media::immutable::ImmutableLinearGradientBrush::from_brush`. Returns
// FERRO_OK, or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_immutable_linear_gradient_brush_from_brush(FerroHandle source, FerroHandle* out);

// Calls `ferroui_base::media::immutable::ImmutableRadialGradientBrush::from_brush`. Returns
// FERRO_OK, or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_immutable_radial_gradient_brush_from_brush(FerroHandle source, FerroHandle* out);

// Calls `ferroui_base::input::KeyGesture::matches`. Returns FERRO_OK, or a negative status with
// the message in ferro_last_error(). Any thread.
FerroStatus ferro_key_gesture_matches(FerroHandle this, FerroHandle key_event, bool* out);

// Calls `ferroui_base::input::KeyGesture::matches` by value. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_key_gesture_matches_by_value(const FerroBaseKeyGesture* this, FerroHandle key_event, bool* out);

// Calls `ferroui_base::media::RenderOptions::get_bitmap_blending_mode`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_render_options_get_bitmap_blending_mode(FerroHandle visual, int32_t* out);

// Calls `ferroui_base::media::RenderOptions::get_bitmap_interpolation_mode`. Returns FERRO_OK, or
// a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_render_options_get_bitmap_interpolation_mode(FerroHandle visual, int32_t* out);

// Calls `ferroui_base::media::RenderOptions::get_edge_mode`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_render_options_get_edge_mode(FerroHandle visual, int32_t* out);

// Calls `ferroui_base::media::RenderOptions::get_requires_full_opacity_handling`. Returns
// FERRO_OK, or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_render_options_get_requires_full_opacity_handling(FerroHandle visual, bool* out, bool* present);

// Calls `ferroui_base::media::RenderOptions::get_text_rendering_mode`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_render_options_get_text_rendering_mode(FerroHandle visual, int32_t* out);

// Calls `ferroui_base::media::RenderOptions::set_bitmap_blending_mode`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_render_options_set_bitmap_blending_mode(FerroHandle visual, int32_t value);

// Calls `ferroui_base::media::RenderOptions::set_bitmap_interpolation_mode`. Returns FERRO_OK, or
// a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_render_options_set_bitmap_interpolation_mode(FerroHandle visual, int32_t value);

// Calls `ferroui_base::media::RenderOptions::set_edge_mode`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_render_options_set_edge_mode(FerroHandle visual, int32_t value);

// Calls `ferroui_base::media::RenderOptions::set_requires_full_opacity_handling`. Returns
// FERRO_OK, or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_render_options_set_requires_full_opacity_handling(FerroHandle visual, bool has_value, bool value);

// Calls `ferroui_base::media::RenderOptions::set_text_rendering_mode`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_render_options_set_text_rendering_mode(FerroHandle visual, int32_t value);

// Calls `ferroui_base::media::TextOptions::get_baseline_pixel_alignment`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_text_options_get_baseline_pixel_alignment(FerroHandle visual, int32_t* out);

// Calls `ferroui_base::media::TextOptions::get_text_hinting_mode`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_text_options_get_text_hinting_mode(FerroHandle visual, int32_t* out);

// Calls `ferroui_base::media::TextOptions::get_text_options`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_text_options_get_text_options(FerroHandle visual, FerroBaseTextOptions* out);

// Calls `ferroui_base::media::TextOptions::get_text_rendering_mode`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_text_options_get_text_rendering_mode(FerroHandle visual, int32_t* out);

// Calls `ferroui_base::media::TextOptions::set_baseline_pixel_alignment`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_text_options_set_baseline_pixel_alignment(FerroHandle visual, int32_t value);

// Calls `ferroui_base::media::TextOptions::set_text_hinting_mode`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_text_options_set_text_hinting_mode(FerroHandle visual, int32_t value);

// Calls `ferroui_base::media::TextOptions::set_text_options`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_text_options_set_text_options(FerroHandle visual, FerroBaseTextOptions value);

// Calls `ferroui_base::media::TextOptions::set_text_rendering_mode`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_text_options_set_text_rendering_mode(FerroHandle visual, int32_t value);

#ifdef __cplusplus
}
#endif

#endif /* FERROUI_BASE_COMPAT_H */
