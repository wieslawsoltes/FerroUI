# Known warnings: ferroui-base, ferroui-system, ferroui-media

The warnings these crates still report, left as they are because a fix could change the performance
of the framework (epic #2052, ticket #2044). The code of each entry is untouched and carries no
`allow` attribute: a fix lands only after a run of the local performance gate shows it neutral
(`scripts/perf/gate.py`). The CI check of warnings (#2051) reads this file as its list of known
exceptions.

Lines are those of main when the list was written; the lint is the name `rustc` reports.

## Deprecated calls

`fetch_update` of the atomic types is deprecated in favour of `try_update`, which is newer than the
minimum Rust version of the workspace (1.89). The fix is either the new name once the minimum
version allows it, or a compare-and-swap loop written out.

| Location | Lint | Why it is performance-sensitive | What a fix needs |
|---|---|---|---|
| `src/FerroUI.Base/property_store/hot_value.rs:36` | `deprecated` (`AtomicU32::fetch_update`) | The metadata generation of the property system: every kept copy of a property value (`HotValue`) compares against it on each read of a property. | Replace the call, then a gate run of `property_subsystem`, `styling_subsystem` and `layout_subsystem`. |
| `src/FerroUI.Base/rendering/composition/frames/lifetime.rs:280` | `deprecated` (`AtomicU64::fetch_update`) | The GPU read budget of a frame, taken on each read of a frame by the compositor. | Replace the call, then a gate run of `gauntlet` and `wall`. |
| `src/FerroUI.Base/rendering/composition/frames/lifetime.rs:499` | `deprecated` (`AtomicU64::fetch_update`) | The publication epoch of a frame, advanced on each publication of a frame to the compositor. | Replace the call, then a gate run of `gauntlet` and `wall`. |

## Dead code in the property system

| Location | Lint | Why it is performance-sensitive | What a fix needs |
|---|---|---|---|
| `src/FerroUI.Base/data/core/typed_binding_expression.rs:230` | `dead_code` (method `notifier`) | The typed binding expression, on the get and set path of compiled bindings. | Remove the method, then a gate run of `property_subsystem`. |
| `src/FerroUI.Base/ferro_property_changed_event_args.rs:146` | `dead_code` (method `with_sender`) | The change arguments raised on every property change. | Remove the method, then a gate run of `property_subsystem`. |
| `src/FerroUI.Base/ferro_property_metadata.rs:607` | `dead_code` (trait method `base` of `PropertyMetadata`) | A trait method of the metadata of every property; removing it changes the trait the generic metadata table is monomorphised over. | Remove the method from the trait and its implementations, then a gate run of `property_subsystem` and `styling_subsystem`. |
| `src/FerroUI.Base/ferro_property_metadata.rs:971` | `dead_code` (method `default_metadata`) | An `#[inline]` accessor of the generic metadata table read on each metadata lookup. | Remove the method, then a gate run of `property_subsystem`. |
| `src/FerroUI.Base/ferro_property_registry.rs:77` | `dead_code` (method `properties`) | The property registry, read on each lookup of a property by name. | Remove the method, then a gate run of `property_subsystem`. |
| `src/FerroUI.Base/property_store/value_frame.rs:32` | `dead_code` (associated function `new_shared`) | The state of a value frame of the value store (styles, templates). | Remove the function, then a gate run of `property_subsystem` and `styling_subsystem`. |
| `src/FerroUI.Base/property_store/value_store.rs:1185`, `:1233` | `dead_code` (methods `remove_frame` and `get_priority`) | The value store of every object, on the get and set path of every property. | Remove the methods, then a gate run of `property_subsystem`, `styling_subsystem` and `trees`. |

## Dead code in the visual tree and the compositor

| Location | Lint | Why it is performance-sensitive | What a fix needs |
|---|---|---|---|
| `src/FerroUI.Base/rendering/composition/server/server_composition_target.rs:146` | `dead_code` (method `is_disposed`) | The composition target, on the render path of every frame. | Remove the method, then a gate run of `gauntlet` and `wall`. |
| `src/FerroUI.Base/visual.rs:2690` | `dead_code` (associated function `rooted_visual_children_count`) | `Visual`, the base of every element of the tree, on the attach and detach path of the tree. | Remove the function, then a gate run of `trees` and `layout_subsystem`. |

All of the entries above are reported by the Linux and the browser (wasm32) builds alike.
