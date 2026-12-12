# Known warnings: ProGPU crates

The warnings of `ferroui-progpu` (`src/ProGPU/FerroUI.ProGPU`) and `ferroui-progpu-rust`
(`src/ProGPU/FerroUI.ProGPU.Rust`) that are left in the code on purpose, because a fix could
change the performance of the renderer (#2048, part of #2052). The code of each stays as it is,
without an `allow` attribute; the CI gate (#2051) reads this file as the list of known
exceptions.

## Compiler warnings

Every compiler warning below is `dead_code`. They come from three features that only some targets use:

- **Retained groups** (`groups.rs`, #1543): the frames of a Metal window are sent as a tree of
  groups when `FERROUI_PROGPU_GROUPS=1`. Only the Metal render target of macOS and iOS (and the
  tests) builds a `GroupTree`, so on Linux, Windows, Android and the browser the group tree, the
  delta writer, the group submission of the engine and the group counters are never used, and the
  fields that only that path reads are never read.
- **Custom effect prewarm** (`effects.rs`): used by the Metal and browser render targets only.
- **External textures** (`gpu.rs`, `shared_frame.rs`): each import of external objects uses
  a different part of them, per platform.

A fix puts these items, and the fields and the recording code that feed them, under the `cfg` of
the targets that use them. That changes the layout of `Recording` (handed over once per frame),
`GroupContent` and `Piece`, and the code of the drawing context that records a frame and its
fragments, which the gauntlet and wall benchmarks run. It needs a run of the local performance
gate (gauntlet, wall, patchwork) on macOS and on Linux before and after, and the start-up check.

The lines are those of the change of #2048. Targets: L = Linux (the workspace and X11
jobs), B = browser (`wasm32-unknown-emscripten`), and Windows and Android by the same `cfg`.

### `ferroui-progpu`

| Place | Warning | Targets | Path or type | What a fix needs |
|---|---|---|---|---|
| `device.rs:1755`, `:1797` (`ProGpuEngine::submit_scene_stream`, `group_delta_refusal`) | `dead_code`: methods never used | L, B | the group submission of the engine, on the frame path of Metal windows | `cfg` of the Apple targets and tests, after a gate run |
| `drawing_context.rs:737` | `dead_code`: method `with_groups` never used | L, B | the drawing context: turns on the recording of a frame as groups | `cfg` the field `groups` of the context and the recording code with it, after a gate run |
| `effects.rs:640` | `dead_code`: method `prewarm_custom_effect` never used | L | the effect programs of the GPU effects | `cfg` of the Apple and browser targets, after a gate run |
| `gpu.rs:63` | `dead_code`: associated function `from_external` never used | B | `GpuTexture`, the texture of every layer and import | `cfg` of the targets with external objects, after a gate run |
| `gpu.rs:82` | `dead_code`: method `raw` never used | L | `GpuTexture` accessor (inlining) | `cfg` of the targets that copy textures by handle, after a gate run |
| `gpu.rs:162` | `dead_code`: fields `groups` and `has_effects` never read | L, B | `Recording`, the recording of every frame (layout) | `cfg` the fields and their writers in `drawing_context.rs`, after a gate run |
| `gpu.rs:168` | `dead_code`: field `has_effects` never read (test build) | L | `Recording` (layout) | as above |
| `gpu.rs:181` | `dead_code`: method `render_whole` never used | L, B | the frame submission of Metal windows | `cfg` of the Apple targets and tests, after a gate run |
| `groups.rs:55`, `:56`, `:57` | `dead_code`: type aliases `IdBuild`, `IdSet`, `IdMap` never used | L, B | the maps of the group tree | `cfg` with the group tree |
| `groups.rs:83` | `dead_code`: fields `id`, `stream`, `hash`, `images` of `GroupContent` never read | L, B | `GroupContent`, made for every segment and fragment of a frame recorded as groups (layout) | `cfg` the fields and `content_hash` with the group tree, after a gate run |
| `groups.rs:114`, `:116` | `dead_code`: field `0` of `Piece::Segment`, `Piece::Fragment` never read | L, B | `Piece` (layout) | as above |
| `groups.rs:120` | `dead_code`: method `Piece::content` never used | L, B | the group tree | `cfg` with the group tree |
| `groups.rs:140` | `dead_code`: method `GroupFrame::images` never used | L, B | the group tree | as above |
| `groups.rs:149`, `:163`, `:172` | `dead_code`: `GroupTree`, `DeltaCounts` and their items never used | L, B | the group tree and its delta | as above |
| `groups.rs:285`, `:301`, `:306`, `:393`, `:398` | `dead_code`: `default_properties`, `DeltaWriter`, `zeroed_properties`, `write_pod` never used | L, B | the delta writer | as above |
| `groups.rs:407`, `:442`, `:470` | `dead_code`: `render_groups`, `describe`, `render_pieces` never used | L, B | the group submission of a frame | as above |
| `perf.rs:161`, `:185` | `dead_code`: functions `groups`, `groups_drawn_apart` never used | L, B | the frame counters of `FERROUI_PROGPU_PERF` | as above |
| `scene.rs:30` | `dead_code`: function `stream_identity` never used | L, B | the scene stream (a frame drawn as pieces) | as above |
| `shared_frame.rs:166` | `dead_code`: associated function `new_converted` never used | L | the media frames drawn by the GPU | `cfg` of the Apple and browser targets, after a gate run of the media frame path |

### `ferroui-progpu-rust`

The same features, with the same reasons and the same fix.

| Place | Warning | Targets |
|---|---|---|
| `device.rs:1259`, `:1300`, `:1351` (`submit_scene_stream`, `apply_group_delta`, `group_delta_refusal`) | `dead_code`: methods never used | L |
| `drawing_context.rs:713` | `dead_code`: method `with_groups` never used | L |
| `gpu.rs:127` | `dead_code`: fields `groups` and `has_effects` never read | L |
| `gpu.rs:129` | `dead_code`: field `has_effects` never read (test build) | L |
| `gpu.rs:135` | `dead_code`: method `render_whole` never used | L |
| `groups.rs:55`, `:56`, `:57` | `dead_code`: type aliases `IdBuild`, `IdSet`, `IdMap` never used | L |
| `groups.rs:83` | `dead_code`: fields `id`, `stream`, `hash`, `images` never read | L |
| `groups.rs:114`, `:116` | `dead_code`: field `0` never read | L |
| `groups.rs:120`, `:140` | `dead_code`: methods `content`, `images` never used | L |
| `groups.rs:149`, `:163`, `:172` | `dead_code`: `GroupTree`, `DeltaCounts` and their items never used | L |
| `groups.rs:285`, `:301`, `:306`, `:393`, `:398` | `dead_code`: the delta writer never used | L |
| `groups.rs:407`, `:443`, `:471` | `dead_code`: `render_groups`, `describe`, `render_pieces` never used | L |
| `perf.rs:162`, `:186` | `dead_code`: functions `groups`, `groups_drawn_apart` never used | L |
| `scene.rs:30` | `dead_code`: function `stream_identity` never used | L |

## Clippy warnings

`cargo clippy --all-targets` with the default lint levels (macOS) reports no error in either
crate. It reports 567 warnings of the style and complexity groups, left as they are:

| Lint | Count |
|---|---:|
| `clippy::unnecessary_cast` | 497 |
| `clippy::type_complexity` | 20 |
| `clippy::too_many_arguments` | 13 |
| `clippy::manual_div_ceil` | 6 |
| `clippy::collapsible_if` | 6 |
| `clippy::needless_range_loop` | 6 |
| `clippy::manual_range_patterns` | 4 |
| `clippy::assign_op_pattern` | 4 |
| `clippy::question_mark` | 4 |
| `clippy::manual_range_contains` | 4 |
| `clippy::manual_is_multiple_of` | 2 |
| `clippy::useless_vec` | 1 |

Why they stay:

- Almost all of them are in the scene building, the drawing context, the text shaper, the glyph
  runs and the effects: the code every frame runs, which the gauntlet, wall and patchwork
  benchmarks measure. A rewrite of a loop (`needless_range_loop`), of a condition
  (`collapsible_if`, `question_mark`, `manual_range_*`) or of an arithmetic
  (`manual_div_ceil`, `manual_is_multiple_of`, `assign_op_pattern`) can change bounds checks and
  inlining there.
- `unnecessary_cast` is about the constants and types of the C headers of the engine, whose
  integer types can differ between targets (the enums of a C header are unsigned on one target
  and signed on another): a cast that is unnecessary on macOS can be needed on Windows, Linux or
  the browser.
- `too_many_arguments` and `type_complexity` would change the signatures of the drawing and
  effect paths.

What a fix needs: one lint at a time, checked on every target the crates build for (macOS, iOS,
Linux, Windows, Android, the browser), with a run of the local performance gate (gauntlet, wall,
patchwork) on macOS and Linux before and after.

The places (lines of the change of #2048; the test files are only in the test build). The clippy run
was made before main gained the frame-stability changes of #2043. Its lines are carried over to
the files as they are now, and code added by #2043 is not in it:

### `FerroUI.ProGPU`

| File | Lint | Lines |
|---|---|---|
| `bitmap.rs` | `clippy::manual_div_ceil` | 328, 351 |
| `color_glyph.rs` | `clippy::too_many_arguments` | 544 |
| `device.rs` | `clippy::collapsible_if` | 235, 1347 |
| `device.rs` | `clippy::manual_is_multiple_of` | 1383 |
| `device.rs` | `clippy::question_mark` | 179 |
| `device.rs` | `clippy::unnecessary_cast` | 106, 107, 1669, 1740, 1747 |
| `direct_ot_shaper.rs` | `clippy::manual_range_patterns` | 1189 |
| `drawing_context.rs` | `clippy::collapsible_if` | 1808 |
| `drawing_context.rs` | `clippy::type_complexity` | 666 |
| `drawing_context.rs` | `clippy::unnecessary_cast` | 184, 925, 928, 1198, 1202, 1556, 1929, 1955, 1960, 1963, 1965, 1977, 1983, 2045, 2065, 2185, 2191, 2192, 2193, 2276, 2295, 2341, 2342, 2391, 2407, 2630, 2682, 2689, 2692, 2707, 2709, 2866, 2903, 2953, 3013, 3016, 3052, 3053, 3075, 3080, 3090, 3168, 3278, 3312, 3368, 3371, 3373, 3406, 3411, 3529, 3584, 3585, 3595, 3759, 3824, 3829, 3834, 3843, 3861, 3874, 3887, 3901, 3912, 3915, 3983, 4009, 4017, 4038, 4714, 4738, 4746, 4760, 4766, 4771, 4782, 5144, 5149, 5151, 5212, 5218, 5221, 5233, 5238, 5240, 5356, 5363, 5504, 5541, 5610, 5616, 5621, 5632, 5699, 5755, 5765, 5935, 5939, 5982, 5985, 5989 |
| `drawing_tests.rs` | `clippy::type_complexity` | 166 |
| `effect_tests.rs` | `clippy::useless_vec` | 660 |
| `effects.rs` | `clippy::too_many_arguments` | 513 |
| `font.rs` | `clippy::type_complexity` | 154 |
| `font.rs` | `clippy::unnecessary_cast` | 549, 551 |
| `font_manager.rs` | `clippy::type_complexity` | 125, 165, 166, 168 |
| `geometry.rs` | `clippy::unnecessary_cast` | 151, 240, 241, 259, 323, 340, 374, 383, 386, 431, 528, 536, 537, 616, 670, 905, 1161, 1162, 1165, 1261, 1336, 1342, 1393, 1441, 1450, 1459, 1466, 1476, 1552 |
| `glyph_run.rs` | `clippy::type_complexity` | 580 |
| `glyph_run.rs` | `clippy::unnecessary_cast` | 511, 514, 517, 581, 583, 589 |
| `gpu.rs` | `clippy::type_complexity` | 151 |
| `groups.rs` | `clippy::unnecessary_cast` | 383, 384 |
| `lcd_text.rs` | `clippy::unnecessary_cast` | 87, 92, 106 |
| `pipelined_layer.rs` | `clippy::question_mark` | 829 |
| `pipelined_layer.rs` | `clippy::unnecessary_cast` | 349, 350, 511, 541, 557, 573, 579 |
| `platform_tests.rs` | `clippy::manual_range_contains` | 1113 |
| `platform_tests.rs` | `clippy::type_complexity` | 578 |
| `scene.rs` | `clippy::manual_div_ceil` | 151 |
| `scene.rs` | `clippy::too_many_arguments` | 236, 268 |
| `scene.rs` | `clippy::unnecessary_cast` | 20, 310, 311, 326, 327, 342, 343, 397, 398, 424, 446, 468, 471, 494, 495, 507, 512, 513, 531, 532, 545, 553, 554, 571, 588, 589, 604, 605, 625, 626, 651, 652, 670, 675, 676, 703, 704, 723, 735, 736, 754, 763, 764, 796, 797, 818, 819, 857, 858, 867, 868, 893, 894, 903, 904, 931, 932, 941, 942, 960, 961, 971, 972, 997, 998, 1020, 1021, 1038, 1039, 1226, 1229, 1269, 1270, 1271, 1274, 1303, 1304 |
| `tests.rs` | `clippy::unnecessary_cast` | 69, 151, 198 |
| `text_shaper.rs` | `clippy::manual_range_patterns` | 478 |
| `text_shaper.rs` | `clippy::needless_range_loop` | 326, 583, 599 |
| `text_shaper.rs` | `clippy::too_many_arguments` | 610 |
| `text_shaper.rs` | `clippy::unnecessary_cast` | 526, 527, 1191, 1192, 1197 |
| `text_tests.rs` | `clippy::unnecessary_cast` | 480, 530 |
| `tile_brush.rs` | `clippy::assign_op_pattern` | 78, 81 |
| `tile_brush.rs` | `clippy::unnecessary_cast` | 98, 99, 120, 145, 436, 443, 461, 512, 513, 514 |

### `FerroUI.ProGPU.Rust`

| File | Lint | Lines |
|---|---|---|
| `bitmap.rs` | `clippy::manual_div_ceil` | 349, 370 |
| `color_glyph.rs` | `clippy::too_many_arguments` | 233 |
| `device.rs` | `clippy::collapsible_if` | 315, 940 |
| `device.rs` | `clippy::manual_is_multiple_of` | 972 |
| `device.rs` | `clippy::question_mark` | 260 |
| `device.rs` | `clippy::too_many_arguments` | 1195, 1228, 1259, 1323 |
| `device.rs` | `clippy::unnecessary_cast` | 1283 |
| `direct_ot_shaper.rs` | `clippy::manual_range_patterns` | 1189 |
| `drawing_context.rs` | `clippy::collapsible_if` | 1630 |
| `drawing_context.rs` | `clippy::type_complexity` | 648 |
| `drawing_context.rs` | `clippy::unnecessary_cast` | 182, 901, 904, 1135, 1139, 1493, 1754, 1780, 1785, 1788, 1790, 1802, 1808, 1870, 1890, 2010, 2016, 2017, 2018, 2101, 2126, 2158, 2177, 2178, 2227, 2243, 2466, 2518, 2525, 2528, 2543, 2545, 2682, 2719, 2769, 2829, 2832, 2868, 2869, 2891, 2896, 2906, 2984, 3094, 3128, 3184, 3187, 3189, 3333, 3388, 3389, 3399, 3559, 3624, 3629, 3634, 3643, 3661, 3674, 3687, 3701, 3712, 3715, 3783, 3809, 3813, 3832, 4504, 4528, 4536, 4550, 4556, 4561, 4572, 4916, 4921, 4923, 4982, 4988, 4991, 5003, 5008, 5010, 5112, 5119, 5254, 5291, 5360, 5366, 5371, 5382, 5449, 5501, 5511, 5681, 5685, 5728, 5731, 5735 |
| `drawing_tests.rs` | `clippy::type_complexity` | 163 |
| `font.rs` | `clippy::type_complexity` | 197 |
| `font.rs` | `clippy::unnecessary_cast` | 257, 259, 635, 637 |
| `font_manager.rs` | `clippy::type_complexity` | 125, 165, 166, 168 |
| `geometry.rs` | `clippy::unnecessary_cast` | 150, 239, 240, 258, 322, 339, 373, 382, 385, 430, 526, 533, 534, 610, 662, 880, 1108, 1109, 1112, 1198, 1273, 1279, 1330, 1374, 1383, 1392, 1399, 1405 |
| `glyph_run.rs` | `clippy::type_complexity` | 556 |
| `glyph_run.rs` | `clippy::unnecessary_cast` | 487, 490, 493, 557, 559, 565 |
| `gpu.rs` | `clippy::type_complexity` | 111 |
| `groups.rs` | `clippy::unnecessary_cast` | 383, 384 |
| `lcd_text.rs` | `clippy::unnecessary_cast` | 87, 92, 106 |
| `pipelined_layer.rs` | `clippy::question_mark` | 680 |
| `platform_tests.rs` | `clippy::manual_range_contains` | 1111 |
| `platform_tests.rs` | `clippy::type_complexity` | 576 |
| `scene.rs` | `clippy::manual_div_ceil` | 151 |
| `scene.rs` | `clippy::too_many_arguments` | 236, 268 |
| `scene.rs` | `clippy::unnecessary_cast` | 20, 310, 311, 326, 327, 342, 343, 397, 398, 424, 446, 468, 471, 494, 495, 507, 512, 513, 531, 532, 545, 553, 554, 571, 588, 589, 604, 605, 625, 626, 651, 652, 670, 675, 676, 703, 704, 723, 735, 736, 754, 763, 764, 796, 797, 818, 819, 857, 858, 867, 868, 893, 894, 903, 904, 931, 932, 941, 942, 960, 961, 971, 972, 997, 998, 1020, 1021, 1038, 1039, 1226, 1229, 1269, 1270, 1271, 1274, 1303, 1304 |
| `tests.rs` | `clippy::unnecessary_cast` | 29, 60, 143, 179 |
| `text_shaper.rs` | `clippy::manual_range_patterns` | 639 |
| `text_shaper.rs` | `clippy::needless_range_loop` | 487, 715, 731 |
| `text_shaper.rs` | `clippy::too_many_arguments` | 742 |
| `tile_brush.rs` | `clippy::assign_op_pattern` | 78, 81 |
| `tile_brush.rs` | `clippy::unnecessary_cast` | 98, 99, 120, 145, 436, 443, 461, 512, 513, 514 |
