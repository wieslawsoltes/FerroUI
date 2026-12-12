"""The selection of an application for the C ABI (docs/c-abi.md, section 17; #977): what a
manifest (`ferroui.json`) selects of the API model, shared by the generator of the per-application
library (`scripts/capi/app_library.py`) and the generators of bindings, so that a library and the
bindings of one manifest agree on its fingerprint.

A manifest names classes (`classes`) and, optionally, the groups of calls of the ABI it uses
(`abi`, a subset of `GROUPS`; all of them when it is left out). The core calls (handles, IDs,
values, events, the application and the thread) are always there. It can also list the
`properties` and `events` the application uses, which narrow its generated bindings. A manifest
can be collected from the sources of the application (`scripts/capi/collect_manifest.py`).
"""

# The groups of calls of the ABI beyond the core, by the prefix of their names.
GROUPS = {
    # Frames (docs/c-abi.md, section 12): views described again on every update.
    "frames": ("ferro_frame_", "ferro_subscribe_dispatch"),
    # Signals shared through memory (section 14).
    "signals": ("ferro_signal_", "ferro_signals_"),
    # Controls written in another language (section 15), with their drawing and layout calls.
    "controls": ("ferro_class_", "ferro_property_register", "ferro_draw_", "ferro_layout_", "ferro_object_",
                 "ferro_panel_", "ferro_template_part", "ferro_raise"),
}


# The groups a manifest has only when it names them under `abi` (a manifest without `abi` has the
# groups above, not these): the hand-written parts of #2081, each compiled by a Cargo feature of
# `ferroui-capi` that a library for one application turns on only for its manifest
# (docs/c-abi.md, section 17). The full library has every one of them (its default features).
OPTIONAL_GROUPS = {
    # Tagged values and batches of property values (section 26, #2110).
    "values": ("ferro_set_value", "ferro_get_value", "ferro_set_values", "ferro_get_values", "ferro_subscribe_values"),
    # The function table and feature discovery (section 27, #2111): the table of a library for one
    # application holds the calls of its selection only.
    "api": ("ferro_get_api", "ferro_api_features"),
    # Handle lifetimes for languages with a garbage collector (section 28, #2112).
    "lifetimes": ("ferro_release_any", "ferro_release_drain", "ferro_release_pending", "ferro_weak_", "ferro_wrapper_",
                  "ferro_handle_count", "ferro_handle_counts"),
    # Assets served by the host (section 29, #2113).
    "assets": ("ferro_asset_",),
    # Frames paced by the host and its clock (section 29, #2113).
    "host": ("ferro_app_frames_from_host", "ferro_app_frame", "ferro_app_wants_frame", "ferro_app_set_clock"),
    # Compiled markup (section 30, #2114): a manifest with `markup` has it.
    "compiled": ("ferro_compiled_load",),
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
AREAS = [
    {"name": "frames", "prefixes": list(GROUPS["frames"]), "crate": None, "features": [],
     "budget_bytes": 65536, "budget_rule": "58,520 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main 3f664c786) + 10 %, rounded up to 4 KiB"},
    {"name": "signals", "prefixes": list(GROUPS["signals"]), "crate": None, "features": [],
     "budget_bytes": 16384, "budget_rule": "13,768 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main 3f664c786) + 10 %, rounded up to 4 KiB"},
    {"name": "controls", "prefixes": list(GROUPS["controls"]), "crate": None, "features": [],
     "budget_bytes": 98304, "budget_rule": "89,054 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, main 3f664c786) + 10 %, rounded up to 4 KiB"},
    # The hand-written parts of #2081: opt-in groups (`OPTIONAL_GROUPS`), each behind its feature.
    {"name": "values", "prefixes": list(OPTIONAL_GROUPS["values"]), "crate": None, "features": ["values"],
     "budget_bytes": 32768, "budget_rule": "28,136 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, capi/2114-compiled 767ea080c on main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "api", "prefixes": list(OPTIONAL_GROUPS["api"]), "crate": None, "features": ["api-table"],
     "budget_bytes": 4096, "budget_rule": "2,852 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, capi/2114-compiled 767ea080c on main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "lifetimes", "prefixes": list(OPTIONAL_GROUPS["lifetimes"]), "crate": None, "features": ["lifetimes"],
     "budget_bytes": 36864, "budget_rule": "30,636 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, capi/2114-compiled 767ea080c on main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "assets", "prefixes": list(OPTIONAL_GROUPS["assets"]), "crate": None, "features": ["assets"],
     "budget_bytes": 36864, "budget_rule": "32,359 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, capi/2114-compiled 767ea080c on main dc7438fd7) + 10 %, rounded up to 4 KiB"},
    {"name": "host", "prefixes": list(OPTIONAL_GROUPS["host"]), "crate": None, "features": ["host-frames"],
     "budget_bytes": 16384, "budget_rule": "14,188 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, capi/2114-compiled 767ea080c on main dc7438fd7) + 10 %, rounded up to 4 KiB; about 1 kB is the code of the area, the rest the code generation of ferroui-base, which the feature host-frames compiles again (link maps of the core and host rows)"},
    {"name": "compiled", "prefixes": list(OPTIONAL_GROUPS["compiled"]), "crate": None, "features": ["compiled-markup"],
     "budget_bytes": 4096, "budget_rule": "1,812 bytes of sections measured (2026-12-12, release, macOS arm64, vcheck --size, capi/2114-compiled 767ea080c on main dc7438fd7) + 10 %, rounded up to 4 KiB"},
]


def area_features(area):
    """The Cargo features of `ferroui-capi` an area needs (`features`; `feature` in a model from
    before the list), sorted."""
    features = area.get("features")
    if features is None:
        features = [area["feature"]] if area.get("feature") else []
    return sorted(set(features))


def group_of(function):
    """The group of a call of the ABI (`core` for the calls every application has)."""
    for group, names in {**GROUPS, **OPTIONAL_GROUPS}.items():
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
        groups = list(manifest.get("abi", sorted(GROUPS)))
        # Markup compiled into the library (section 30): the documents of the manifest, which the
        # call that creates them comes with.
        self.markup = sorted(manifest.get("markup", []))
        if self.markup and "compiled" not in groups:
            groups.append("compiled")
        known = set(GROUPS) | set(OPTIONAL_GROUPS)
        unknown = set(groups) - known
        if unknown:
            raise SystemExit(f"unknown groups of calls in the manifest: {sorted(unknown)} (known: {sorted(known)})")
        self.groups = sorted(set(groups))
        self.functions = sorted(function["name"] for function in model["abi"]["functions"]
                                if group_of(function["name"]) in ("core", *self.groups))
        # The library registers its compiled documents with this export (`ferroui_app.h`).
        self.exports = sorted(self.functions + self.entries + (["ferro_app_register_markup"] if self.markup else []))
        # The Cargo features of the areas the selection names: the library is built with them.
        self.features = sorted({feature for area in model.get("areas", []) if area.get("name") in self.groups
                                for feature in area_features(area)})
        # The model the IDs come from, the classes and the calls: what a binding and a library of
        # the selection have to agree on.
        # The documents of compiled markup count only for a manifest that has them, so the
        # fingerprints of the others stay.
        markup = ["markup", *self.markup] if self.markup else []
        self.fingerprint = fnv1a("\n".join(["model", str(model["fingerprint"]), "classes", *self.classes,
                                            "groups", *self.groups, *markup]))
        if self.fingerprint == 0:
            self.fingerprint = 1  # 0 is the library of every class and call
