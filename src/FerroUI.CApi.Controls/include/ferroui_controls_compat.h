/* Hand-written backward-compatible C ABI declarations for `ferroui_controls` (#1775).
 *
 * Preserves C ABI compatibility for `ferroui-controls` items whose signatures became generic
 * or decoupled when Layer 1 windowing contracts were extracted.
 */

#ifndef FERROUI_CONTROLS_COMPAT_H
#define FERROUI_CONTROLS_COMPAT_H

#include <stdbool.h>
#include <stdint.h>
#include "ferroui.h"
#include "ferroui_controls.h"

#ifdef __cplusplus
extern "C" {
#endif

// Calls `ferroui_controls::platform::MANAGED_STORAGE_FALLBACK_KEY`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_controls_managed_storage_fallback_key(char* buffer, int64_t capacity, int64_t* length);

// Calls `ferroui_controls::platform::IStorageProviderFactory::create_provider`. Returns FERRO_OK,
// or a negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_storage_provider_factory_create_provider(FerroHandle this, FerroHandle top_level, FerroHandle* out);

// Calls `ferroui_controls::platform::ITopLevelImpl::compositor`. Returns FERRO_OK, or a negative
// status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_top_level_impl_compositor(FerroHandle this, FerroHandle* out);

// Calls `ferroui_controls::platform::ITopLevelImpl::set_input_root`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_i_top_level_impl_set_input_root(FerroHandle this, FerroHandle input_root);

// Calls `ferroui_controls::RichEditBox::set_input_scope`. Returns FERRO_OK, or a negative status
// with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_rich_edit_box_set_input_scope(FerroHandle object, FerroHandle value);

#ifdef __cplusplus
}
#endif

#endif /* FERROUI_CONTROLS_COMPAT_H */
