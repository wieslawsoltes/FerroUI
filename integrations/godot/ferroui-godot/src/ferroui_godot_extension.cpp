// Godot 4 GDExtension entry point for FerroUI (`ferroui_godot_library_init`, Issue #1731 E4.5).

#include "ferroui_overlay_node.hpp"

extern "C" {

// Minimal ABI-compatible subset of Godot 4's `GDExtensionInitialization` layout
// so `ferroui_godot_library_init` can be compiled standalone without requiring
// godot-cpp headers while still populating Godot's lifecycle callbacks cleanly.
struct FerroGodotExtensionInitialization {
    int32_t minimum_initialization_level;
    void* userdata;
    void (*initialize)(void* userdata, int32_t level);
    void (*deinitialize)(void* userdata, int32_t level);
};

static void ferroui_godot_initialize_level(void* /*userdata*/, int32_t /*level*/) {}
static void ferroui_godot_deinitialize_level(void* /*userdata*/, int32_t /*level*/) {}

// Standard GDExtension init symbol declared in `ferroui.gdextension`.
int32_t ferroui_godot_library_init(void* /*get_proc_address*/, void* /*library*/, void* initialization) {
    if (ferro_abi_version() != FERRO_ABI_VERSION) {
        return 0;
    }
    if (initialization != nullptr) {
        auto* init = static_cast<FerroGodotExtensionInitialization*>(initialization);
        init->minimum_initialization_level = 2; // GDEXTENSION_INITIALIZATION_SCENE
        init->userdata = nullptr;
        init->initialize = &ferroui_godot_initialize_level;
        init->deinitialize = &ferroui_godot_deinitialize_level;
    }
    return 1;
}

} // extern "C"
