"""The selection of an application for the C ABI (docs/c-abi.md, section 17; #977): what a
manifest (`ferroui.json`) selects of the API model, shared by the generator of the per-application
library (`scripts/capi/app_library.py`) and the generators of bindings, so that a library and the
bindings of one manifest agree on its fingerprint.

A manifest names classes (`classes`) and, optionally, the groups of calls of the ABI it uses
(`abi`, a subset of `GROUPS`; when it is left out, the groups whose area is a default area,
`"default": true` in `AREAS` and in the model). A group whose area is not a default one is exported
only to the manifests that name it, so that a call added to the ABI does not grow the library of an
application that does not use it (#2081, #2119). The core calls (handles, IDs,
values, events, the application and the thread) are always there. It can also list the
`properties` and `events` the application uses, which narrow its generated bindings, and the
generated functions it calls (`functions`, docs/c-abi-generator.md, section 7): those are
exported, and the library is built with the areas that hold them and no other (#2118). A manifest
can be collected from the sources of the application (`scripts/capi/collect_manifest.py`).
"""

# The groups of calls of the ABI beyond the core, by the prefix of their names.
GROUPS = {
    # Frames (docs/c-abi.md, section 12): views described again on every update.
    "frames": ("ferro_frame_", "ferro_subscribe_dispatch"),
    # Signals shared through memory (section 14).
    "signals": ("ferro_signal_", "ferro_signals_"),
    # Bitmaps and the shared-buffer pattern (section 32), and drawing a bitmap. Before `controls`,
    # whose `ferro_draw_` the drawing call of a bitmap would otherwise fall under.
    "images": ("ferro_bitmap_", "ferro_buffer_", "ferro_draw_image"),
    # Text, gradients, strokes, paths, geometries and effects of custom drawing (section 33), the
    # drawing calls named one by one: the other `ferro_draw_` calls belong to `controls`.
    "drawing": ("ferro_text_layout_", "ferro_text_measure", "ferro_path_", "ferro_geometry_",
                "ferro_draw_linear_gradient", "ferro_draw_radial_gradient", "ferro_draw_conic_gradient",
                "ferro_draw_brush_object", "ferro_draw_stroke", "ferro_draw_text_layout", "ferro_draw_geometry",
                "ferro_draw_push_geometry_clip", "ferro_draw_shadow", "ferro_draw_push_blur",
                "ferro_draw_push_drop_shadow"),
    # The data of the event being handled, routes, pointer capture, focus moves and text input of
    # controls written in another language (section 34). Before `controls`, whose `ferro_class_`
    # the input calls of a class would otherwise fall under.
    "input": ("ferro_event_value", "ferro_event_text", "ferro_event_set_handled", "ferro_event_source",
              "ferro_event_capture", "ferro_focus_move", "ferro_focus_set_adorner", "ferro_subscribe_routes",
              "ferro_class_on_input", "ferro_class_set_text_input", "ferro_text_input_set_caret"),
    # The accessibility of controls written in another language (section 35). Before `controls`, whose
    # `ferro_class_` the automation call of a class would otherwise fall under.
    "accessibility": ("ferro_automation_", "ferro_class_set_automation"),
    # Controls written in another language (section 15), with their drawing and layout calls.
    "controls": ("ferro_class_", "ferro_property_register", "ferro_draw_", "ferro_layout_", "ferro_object_",
                 "ferro_panel_", "ferro_template_part", "ferro_raise"),
    # Asynchronous operations (docs/c-abi.md, section 21).
    "operations": ("ferro_operation_",),
    # The platform services (docs/c-abi.md, section 22): data in several formats, the clipboard, drag and drop, the
    # pickers, the launcher, notifications.
    "services": ("ferro_data_", "ferro_clipboard_", "ferro_drag_", "ferro_event_drag_", "ferro_event_set_drag_effects",
                 "ferro_pick_", "ferro_launch_", "ferro_notification_", "ferro_notifications_"),
    # Lists, templates, the selection of items and commands (section 23); `ferro_selection_fingerprint` is a core
    # call.
    "collections": ("ferro_list_", "ferro_items_", "ferro_selection_count", "ferro_selection_index",
                    "ferro_selection_select", "ferro_selection_deselect", "ferro_selection_clear", "ferro_command_"),
    # Themes, resources, style classes and styles at run time (section 24).
    "theming": ("ferro_theme_", "ferro_resource_", "ferro_resources_", "ferro_style_class_", "ferro_pseudo_class_",
                "ferro_styles_"),
    # Screens, windows and system settings (section 25). The window calls are named one by one: other `ferro_window_`
    # calls belong to other groups.
    "system": ("ferro_screen_", "ferro_screens_", "ferro_system_", "ferro_window_activate", "ferro_window_client_size",
               "ferro_window_on_closing", "ferro_window_on_event", "ferro_window_position", "ferro_window_safe_area",
               "ferro_window_set_position", "ferro_window_set_title_bar"),
    # The log sink, failure locations, DevTools and the counters of a window (section 26).
    "diagnostics": ("ferro_log_", "ferro_last_error_location", "ferro_devtools_", "ferro_diagnostics_"),
    # Tagged values and batches of property values (section 27, #2110).
    "values": ("ferro_set_value", "ferro_get_value", "ferro_set_values", "ferro_get_values", "ferro_subscribe_values"),
    # The function table and feature discovery (section 28, #2111): the table of a library for one
    # application holds the calls of its selection only.
    "api": ("ferro_get_api", "ferro_api_features"),
    # Handle lifetimes for languages with a garbage collector (section 29, #2112).
    "lifetimes": ("ferro_release_any", "ferro_release_drain", "ferro_release_pending", "ferro_weak_", "ferro_wrapper_",
                  "ferro_handle_count", "ferro_handle_counts"),
    # Assets served by the host (section 30, #2113).
    "assets": ("ferro_asset_",),
    # Frames paced by the host and its clock (section 30, #2113).
    "host": ("ferro_app_frames_from_host", "ferro_app_frame", "ferro_app_wants_frame", "ferro_app_set_clock"),
    # Compiled markup (section 31, #2114): a manifest with `markup` has it.
    "compiled": ("ferro_compiled_load",),
    # Key-frame animations of properties, their runs and the manual clock (section 36).
    "animations": ("ferro_animation_",),
    # Transitions on the changes of properties (section 36).
    "transitions": ("ferro_transition_",),
    # Animations of the composition visual, run by the compositor (section 36).
    "composition-animations": ("ferro_composition_",),
    # The headless API: deterministic rendering, frames, input and the testing calls (#2042), and
    # the capture of a window to PNG (section 37), which the area `capture` extends to shown windows.
    "headless": ("ferro_headless_", "ferro_window_capture_png", "ferro_window_compare_frame"),
    # The capture of a shown window from the renderer that drew it (section 37.11, #2257): no calls of
    # its own; it extends `ferro_window_capture_png` of `headless` (`extends` of its area).
    "capture": (),
    # The name of the application (section 5).
    "app-name": ("ferro_app_set_name",),
    # The items of a native menu as children of a `NativeMenu` in `ferro_add_child` and `ferro_remove_child`
    # (section 4): no calls of its own; a manifest that names a menu class has it (`classes` of its area).
    "native-menus": (),
    # Windowless split-thread game engine host API (#1731 Epics E4.1-E4.2).
    "engine-host": (
        "ferro_view_create_external_",
        "ferro_view_create_offscreen_rgba",
        "ferro_view_destroy_external",
        "ferro_view_set_root_external",
        "ferro_view_set_modal_capture",
        "ferro_view_resize",
        "ferro_view_set_hdr_options",
        "ferro_view_set_upscale_options",
        "ferro_view_set_color_vision",
        "ferro_view_update",
        "ferro_view_render_",
        "ferro_view_inject_",
    ),
}


# The areas of the ABI beyond the core (docs/c-abi.md, section 17.1; #2118, #2119): a group of calls
# that an application selects, the crate its code lives in (`None`: the core crate `ferroui-capi`; an
# area of its own is an optional dependency behind its features), the Cargo features of
# `ferroui-capi` it needs (`features`: none for an area that is always compiled; a library for a
# manifest that selects the area is built with them, and so is its pay-for-use row), and its
# pay-for-use budget, the
# bytes the stripped library of a manifest may grow by when the manifest adds the area
# (`scripts/capi/size_report.py`, the pay-for-use rows; `None`: reported, not held, until the area
# is first measured). The API model carries them (`areas`).
#
# The rule of a budget (`budget_rule`, beside it in the model): the growth measured when the area
# was first gated, plus 10 %, rounded up to 4 KiB. The growth is the bytes of the sections of the
# library (`size_report.section_bytes`), not its file size, whose segments move in pages of 16 KiB
# on macOS arm64. A budget is tightened, not loosened, unless a pull request says why.
#
# An area without calls of its own (`"calls": False`) changes what existing calls do. It may name the
# calls of another area its feature also compiles (`extends`): a manifest that names the area exports
# them, and the library has them with the features of either area.
#
# An area is a default area (`default`) when a manifest that leaves out `abi` has it: the areas of
# before #2081. Every later area is named by the manifests that use it, and its calls are behind
# the Cargo features of the area, so that a program that does not use it links none of them.
AREAS = [
    {"name": "frames", "prefixes": list(GROUPS["frames"]), "crate": None, "features": [], "default": True,
     "budget_bytes": 65536,
     "budget_rule": "58,520 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main 3f664c786) + 10 %, rounded up to 4 KiB"},
    {"name": "signals", "prefixes": list(GROUPS["signals"]), "crate": None, "features": [], "default": True,
     "budget_bytes": 16384,
     "budget_rule": "13,768 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main 3f664c786) + 10 %, rounded up to 4 KiB"},
    {"name": "controls", "prefixes": list(GROUPS["controls"]), "crate": None, "features": [], "default": True,
     "budget_bytes": 98304,
     "budget_rule": "89,054 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main 3f664c786) + 10 %, rounded up to 4 KiB"},
    {"name": "operations", "prefixes": list(GROUPS["operations"]), "crate": None, "features": ["operations"],
     "default": False, "budget_bytes": 28672,
     "budget_rule": "24,147 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "services", "prefixes": list(GROUPS["services"]), "crate": None, "features": ["services"],
     "default": False, "budget_bytes": 204800,
     "budget_rule": "184,832 bytes of sections measured (2026-12-14, release, macOS arm64, vcheck --size, with MacOSAppNotificationManager) + 10 %, rounded up to 4 KiB"},
    {"name": "collections", "prefixes": list(GROUPS["collections"]), "crate": None, "features": ["collections"],
     "default": False, "budget_bytes": 348160,
     "budget_rule": "313,633 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "theming", "prefixes": list(GROUPS["theming"]), "crate": None, "features": ["theming"],
     "default": False, "budget_bytes": 86016,
     "budget_rule": "75,325 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "system", "prefixes": list(GROUPS["system"]), "crate": None, "features": ["system"],
     "default": False, "budget_bytes": 28672,
     "budget_rule": "25,879 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "diagnostics", "prefixes": list(GROUPS["diagnostics"]), "crate": None, "features": ["diagnostics"],
     "default": False, "budget_bytes": 12288,
     "budget_rule": "8,371 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "values", "prefixes": list(GROUPS["values"]), "crate": None, "features": ["values"],
     "default": False, "budget_bytes": 32768,
     "budget_rule": "28,136 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, capi/2114-compiled 767ea080c on main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "api", "prefixes": list(GROUPS["api"]), "crate": None, "features": ["api-table"],
     "default": False, "budget_bytes": 8192,
     "budget_rule": "4,556 bytes of sections measured (2026-12-13, release, macOS arm64, vcheck --size, capi/2078-animations d65773393 on main 216d56c1f) + 10 %, rounded up to 4 KiB; the table grows by one pointer per function of the ABI, so the calls of #2069-#2078 (about 170) raised it from 2,852"},
    {"name": "lifetimes", "prefixes": list(GROUPS["lifetimes"]), "crate": None, "features": ["lifetimes"],
     "default": False, "budget_bytes": 36864,
     "budget_rule": "30,636 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, capi/2114-compiled 767ea080c on main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "assets", "prefixes": list(GROUPS["assets"]), "crate": None, "features": ["assets"],
     "default": False, "budget_bytes": 36864,
     "budget_rule": "32,359 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, capi/2114-compiled 767ea080c on main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "host", "prefixes": list(GROUPS["host"]), "crate": None, "features": ["host-frames"],
     "default": False, "budget_bytes": 12288,
     "budget_rule": "9,224 bytes of sections measured (2026-12-14, release, macOS arm64, vcheck --size, capi/2260-host-without-base-feature e61bc3b45 on main faed1889b) + 10 %, rounded up to 4 KiB; host integration lives in ferroui-capi via FerroLocator and IRenderLoop::compositor_clock without a ferroui-base feature (#2260)"},
    {"name": "compiled", "prefixes": list(GROUPS["compiled"]), "crate": None, "features": ["compiled-markup"],
     "default": False, "budget_bytes": 4096,
     "budget_rule": "1,812 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, capi/2114-compiled 767ea080c on main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "images", "prefixes": list(GROUPS["images"]), "crate": None, "features": ["images"],
     "default": False, "budget_bytes": 45056,
     "budget_rule": "39,029 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "drawing", "prefixes": list(GROUPS["drawing"]), "crate": None, "features": ["drawing"],
     "default": False, "budget_bytes": 61440,
     "budget_rule": "53,514 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "input", "prefixes": list(GROUPS["input"]), "crate": None, "features": ["input"],
     "default": False, "budget_bytes": 53248,
     "budget_rule": "46,354 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "accessibility", "prefixes": list(GROUPS["accessibility"]), "crate": None,
     "features": ["accessibility"], "default": False, "budget_bytes": 16384,
     "budget_rule": "12,424 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "animations", "prefixes": list(GROUPS["animations"]), "crate": None, "features": ["animations"],
     "default": False, "budget_bytes": 1241088,
     "budget_rule": "1,128,077 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "transitions", "prefixes": list(GROUPS["transitions"]), "crate": None, "features": ["transitions"],
     "default": False, "budget_bytes": 278528,
     "budget_rule": "251,304 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "composition-animations", "prefixes": list(GROUPS["composition-animations"]), "crate": None,
     "features": ["composition-animations"], "default": False, "budget_bytes": 12288,
     "budget_rule": "7,818 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    # Its feature brings the headless platform, Skia on the CPU and the embedded Inter family; it is a default
    # feature of its own, not one of `areas`, whose builds have no renderer.
    {"name": "headless", "prefixes": list(GROUPS["headless"]), "crate": None, "features": ["headless"],
     "default": False, "budget_bytes": 2908160,
     # Raised from 2,199,552 (the capture alone) by the headless API (#2042): its calls, the areas `images`
     # and `input` its frames and its input use, and the outlines read from the bytes of a font (`skrifa`).
     "budget_rule": "2,641,997 bytes of sections measured (2026-12-13, release, macOS arm64, vcheck --size, main 4f1bf1d60, the headless stack 2042) + 10 %, rounded up to 4 KiB"},
    # No calls of its own: it extends `ferro_window_capture_png` to the shown windows of the platform of
    # the operating system, read back from their GPU renderer. Like `headless`, a default feature of its
    # own, not one of `areas`, whose builds have no renderer.
    {"name": "capture", "prefixes": list(GROUPS["capture"]), "crate": None, "features": ["capture"],
     "default": False, "calls": False, "extends": ["ferro_window_capture_png", "ferro_window_compare_frame"],
     "budget_bytes": 32768,
     "budget_rule": "28,638 bytes of sections measured (2026-12-13, release, macOS arm64, vcheck --size, capi/2257-capture-shown 53a6cc354 on the headless stack 2042) + 10 %, rounded up to 4 KiB"},
    {"name": "app-name", "prefixes": list(GROUPS["app-name"]), "crate": None, "features": ["app-name"],
     "default": False, "budget_bytes": 4096,
     "budget_rule": "2,139 bytes of sections measured (2026-12-12, release, macOS arm64, size_report.py by use) + 10 %, rounded up to 4 KiB"},
    # An area without calls of its own (`"calls": False`): its feature changes what existing calls do. It is
    # selected by its classes as well as by name: a manifest that names a class of `classes` has the area.
    {"name": "native-menus", "prefixes": list(GROUPS["native-menus"]), "crate": None, "features": ["native-menus"],
     "default": False, "calls": False,
     "classes": ["NativeMenu", "NativeMenuItem", "NativeMenuItemBase", "NativeMenuItemSeparator"],
     "budget_bytes": 4096,
     "budget_rule": "292 bytes of sections measured (2026-12-12, release, macOS arm64, size_report.py by use) + 10 %, rounded up to 4 KiB"},
    {"name": "engine-host", "prefixes": list(GROUPS["engine-host"]), "crate": None, "features": ["engine-host"],
     "default": False, "budget_bytes": 131072,
     "budget_rule": "windowless split-thread game engine host API (#1731 Epics E4.1-E4.2), estimated section budget + 10 %, rounded up to 4 KiB"},
]

# The groups a manifest without `abi` has.
DEFAULT_GROUPS = tuple(sorted(area["name"] for area in AREAS if area.get("default")))


def area_features(area):
    """The Cargo features of `ferroui-capi` an area needs (`features`; `feature` in a model from
    before the list), sorted."""
    features = area.get("features")
    if features is None:
        features = [area["feature"]] if area.get("feature") else []
    return sorted(set(features))


def group_of(function):
    """The group of a call of the ABI (`core` for the calls every application has)."""
    for group, names in GROUPS.items():
        # A name that ends with `_` is a prefix, any other is one call.
        if any(function.startswith(name) if name.endswith("_") else function == name for name in names):
            return group
    return "core"


def fnv1a(text):
    """The FNV-1a hash of `text` as a signed 64-bit integer (the fingerprints of the model)."""
    value = 0xCBF29CE484222325
    for byte in text.encode("utf-8"):
        value = ((value ^ byte) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return value - (1 << 64) if value >= (1 << 63) else value


def selected_names(model, manifest, key):
    """The names a manifest lists under `properties` or `events` (`key`), or None when it lists
    none: then the bindings have everything the classes of the selection declare. They narrow the
    generated bindings alone. The names of the model stay in the library, whose IDs are their
    positions (all of them are about 37 kB), so they are not part of the fingerprint: one library
    serves the bindings of a manifest with or without these lists."""
    if not manifest or key not in manifest:
        return None
    known = {entry["name"] for entry in model[key]}
    unknown = sorted(set(manifest[key]) - known)
    if unknown:
        raise SystemExit(f"the manifest names {unknown} under `{key}`, not in the model")
    return set(manifest[key])


class AppSelection:
    """What a manifest selects: the classes it names (with their entries), the groups of calls,
    the exports of a library built for it, and its fingerprint."""

    def __init__(self, model, manifest):
        self.properties = selected_names(model, manifest, "properties")
        self.events = selected_names(model, manifest, "events")
        by_name = {cls["name"]: cls for cls in model["classes"]}
        self.classes = []
        for name in manifest.get("classes", []):
            if name not in by_name:
                raise SystemExit(f"the manifest names {name}, which is no class of the model")
            if name not in self.classes:
                self.classes.append(name)
        self.classes.sort()
        self.entries = [by_name[name]["entry"] for name in self.classes if by_name[name].get("entry")]
        # The classes of the selection together with their base classes: used to narrow the event
        # table of a per-application library to the events the selection can reach (#2242).
        closure = set(self.classes)
        for name in list(closure):
            base = by_name[name].get("base")
            while base and base in by_name and base not in closure:
                closure.add(base)
                base = by_name[base].get("base")
        if self.events is not None:
            self.event_entries = sorted(
                (event["id"], event["name"]) for event in model.get("events", [])
                if event["name"] in self.events
            )
        else:
            self.event_entries = sorted(
                (event["id"], event["name"]) for event in model.get("events", [])
                if any(decl["owner"] in closure for decl in event.get("declarations", []))
            )
        groups = list(manifest.get("abi", sorted(DEFAULT_GROUPS)))
        # Markup compiled into the library (section 31): the documents of the manifest, which the
        # call that creates them comes with.
        self.markup = sorted(manifest.get("markup", []))
        if self.markup and "compiled" not in groups:
            groups.append("compiled")
        unknown = set(groups) - set(GROUPS)
        if unknown:
            raise SystemExit(f"unknown groups of calls in the manifest: {sorted(unknown)} (known: {sorted(GROUPS)})")
        # An area that names classes (`classes`) is selected by them too: a manifest that names one has it.
        self.groups = sorted(set(groups) | {area["name"] for area in model.get("areas", [])
                                            if set(area.get("classes", [])) & set(self.classes)})
        # The calls of other areas that a selected area extends (`extends`) are exported too.
        extended = {name for area in model.get("areas", []) if area.get("name") in self.groups
                    for name in area.get("extends", [])}
        self.functions = sorted(function["name"] for function in model["abi"]["functions"]
                                if group_of(function["name"]) in ("core", *self.groups)
                                or function["name"] in extended)
        # The generated functions the manifest names, and the generated areas (with the areas they
        # use) that hold them (`generated_areas` of the model; docs/c-abi-generator.md, section 7).
        areas = {area["name"]: area for area in model.get("generated_areas", [])}
        owner = {name: area["name"] for area in areas.values() for name in area["functions"]}
        self.generated = sorted(set(manifest.get("functions", [])))
        unknown = [name for name in self.generated if name not in owner]
        if unknown:
            raise SystemExit(f"the manifest names {unknown} under `functions`, not generated functions of the model")
        selected = set()
        for name in self.generated:
            pending = [owner[name]]
            while pending:
                area = pending.pop()
                if area not in selected:
                    selected.add(area)
                    pending.extend(areas[area].get("uses", []))
        self.generated_areas = sorted(selected)
        # The library registers its compiled documents with this export (`ferroui_app.h`).
        self.exports = sorted(self.functions + self.entries + self.generated
                              + (["ferro_app_register_markup"] if self.markup else []))
        # The Cargo features of the areas the selection names: the library is built with them.
        self.features = sorted({feature for area in model.get("areas", []) if area.get("name") in self.groups
                                for feature in area_features(area)})
        # The model the IDs come from, the classes and the calls: what a binding and a library of
        # the selection have to agree on.
        # The documents of compiled markup count only for a manifest that has them, so the
        # fingerprints of the others stay.
        markup = ["markup", *self.markup] if self.markup else []
        parts = ["model", str(model["fingerprint"]), "classes", *self.classes, "groups", *self.groups, *markup]
        if self.generated:
            # Only then: a selection without generated functions keeps the fingerprint it had.
            parts += ["functions", *self.generated]
        self.fingerprint = fnv1a("\n".join(parts))
        if self.fingerprint == 0:
            self.fingerprint = 1  # 0 is the library of every class and call
