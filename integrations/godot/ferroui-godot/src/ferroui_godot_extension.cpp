// Godot 4 GDExtension entry point for FerroUI (`ferroui_godot_library_init`, Issue #1731 E4.5).

#include "ferroui_overlay_node.hpp"

extern "C" {

// Standard GDExtension init symbol declared in `ferroui.gdextension`.
int32_t ferroui_godot_library_init(void* /*get_proc_address*/, void* /*library*/, void* /*initialization*/) {
    return (ferro_abi_version() == FERRO_ABI_VERSION) ? 1 : 0;
}

} // extern "C"
