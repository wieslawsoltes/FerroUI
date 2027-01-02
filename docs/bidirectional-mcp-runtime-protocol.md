# Bidirectional AI / MCP Runtime & Live Editing Protocol

FerroUI's inspection and authoring stack (`ferroui-inspect`, `ferroui-mcp`, `ferroui-devtools`,
`ferroui-designer-core`, `ferroui-designer`, `ferroui-headless`, and `ferroui-progpu` /
`ferroui-progpu-rust`) forms a unified **semantic runtime bridge** for AI agents and external tools.

Through either **Model Context Protocol (MCP)** (`ferroui-mcp`) or the **Chrome DevTools Protocol
(CDP)** (`ferroui-devtools`), a connected agent can:

1. **Inspect unified logical + visual trees** with bidirectional runtime ↔ authored document
   identities and live push notifications.
2. **Query computed bounds and style origins** (local/window/physical boxes, DPI scale, 6-element
   affine transform, layout validity, style/theme/template/local frames, per-property effective
   origins, contributor cascades, and inherited ancestor styles).
3. **Inject simulated input natively via `ferroui-headless`** (pointer move/press/release, click,
   double-click, multi-step drag, mouse wheel, keyboard down/up/press, text input, multi-touch, and
   explicit frame pumping) with automatic fallback to platform raw input on non-headless windows.
4. **Capture live ProGPU / compositor framebuffers** directly from GPU-backed composition targets
   (`ProGpuLayer` / `ProGpuPipelinedLayer` render-context affinity readback) or
   `HeadlessWindowImpl::last_frame()`, returning PNG, JPEG, or raw RGBA8 plus backend name,
   pixel/alpha format, scale, frame number, and FNV-1a 64-bit pixel hash.
5. **Apply transactional diffs back into Designer Studio documents with full undo/redo history**
   using semantic operations (by AST `source_id`, live `runtime_node_id`, or `name`), raw AST
   edits, UTF-8 text patches, standard unified diffs, or automatically harvested runtime diffs —
   with optimistic concurrency (`expected_revision`), `dry_run` previews, atomic rollback on error,
   full undo/redo stack inspection, and multi-step undo/redo.

## Architecture

```text
  AI Agent / IDE / Test Runner
       │                   │
       ▼                   ▼
  ferroui-mcp          ferroui-devtools (CDP 1.3)
  (stdio / HTTP+SSE)   (loopback WS / browser bridge)
       │                   │
       └─────────┬─────────┘
                 ▼ (UI-thread Dispatcher)
          ferroui-inspect
   ┌─────────────┼─────────────┬──────────────────────┐
   ▼             ▼             ▼                      ▼
 Tree /       ferroui-      ProGPU / Compositor    DocumentBridge
 Bounds /     headless      Live Framebuffer       (thread-local)
 StyleOrigin  Native Input  Capture + Affinity           │
   │             │             │                         ▼
   └─────────────┴─────────────┘             ferroui-designer (Studio)
                 │                           DesignerWorkspace / Session
                 ▼                                       │
      Live FerroUI Window / Preview                      ▼
         (Shared Inspector IDs)               ferroui-designer-core
                                              (AST + Transactions +
                                               Unified Diff + Undo History)
```

### Shared Identity & UI Thread Safety

- **Single shared `Inspector` per UI thread**: `ferroui-mcp`, `ferroui-devtools`, and
  `ferroui-designer` all assign weak, monotonically increasing node IDs from the same
  `Inspector::shared()`. A live preview control's `node_id` in `get_tree` is identical to its
  `nodeId` in CDP and its `runtime_node_id` in Designer Studio's `studio_document` bindings.
- **Zero reentrancy deadlocks**: Input simulation (`simulate_input`), live compositor framebuffer
  capture (`capture_framebuffer`), and Designer Studio `DocumentBridge` calls release the
  `RefCell` borrow on `Inspector::shared()` before dispatching into application event handlers,
  nested dispatcher frames, or preview reloads (`RuntimePreview::rebuild_map`).
- **Auto-registration in Designer Studio**: `DesignerWorkspace::create` automatically registers a
  weak-referenced `StudioDocumentBridge` for the lifetime of the workspace (released cleanly on
  drop). Custom hosts embedding `DesignerSession` directly can call
  `DesignerSession::register_document_bridge(&session)` and retain the returned
  `DocumentBridgeGuard`.

## Capabilities & Tool Reference

### 1. Unified Logical / Visual Tree & Real-Time Subscriptions

- **MCP**: `get_tree` accepts `tree: "visual" | "logical" | "automation" | "combined"`,
  `include_source: true`, and `include_bounds: true`.
- **CDP**: `DOM.getDocument` and `FerroUI.getSnapshot` accept `tree: "visual" | "logical" | "combined"`,
  and `FerroUI.getSnapshot` accepts `includeSource: true`.
- In `"combined"` mode, each node reports:
  - `in_visual_tree` / `in_logical_tree` (`inVisualTree` / `inLogicalTree` in CDP)
  - `visual_parent_id` / `logical_parent_id`
  - `visual_children` / `logical_children`
  - `source` (XAML or RSX file URI, line, column, revision) when available
  - `bounds` when requested
- **Push notifications**:
  - `ferroui-inspect` maintains a process-wide bounded `RuntimeEvents` ring (1,024 sequenced
    entries) populated by property edits, input injection, framebuffer captures, bridge attach/detach
    (`studio_bridge_attached`, `studio_bridge_detached`), and Designer Studio document
    commits/undo/redo (`document_changed`, `document_undone`, `document_redone`, `property_changed`,
    `input_injected`, `framebuffer_captured`).
  - **MCP** advertises `capabilities.resources.subscribe: true` and exposes 9 resources:
    `ferroui://tree`, `ferroui://tree/visual`, `ferroui://tree/logical`, `ferroui://tree/combined`,
    `ferroui://windows`, `ferroui://logs`, `ferroui://events`, `ferroui://studio/document`, and
    `ferroui://studio/history`. Clients subscribe with `resources/subscribe` and receive live
    `notifications/resources/updated` over stdio or `GET /mcp` SSE.
  - **CDP** streams `FerroUI.runtimeEvent` and `FerroUI.documentChanged` when `FerroUI.enable` is
    active, and provides pull-based cursor inspection via `FerroUI.getRuntimeEvents`.

### 2. Computed Bounds & Style Origins

| MCP Tool | CDP Command | Description |
| --- | --- | --- |
| `get_computed_bounds` | `FerroUI.getComputedBounds` | Returns `dpi_scale`, `dpi`, `local`/`window`/`physical` bounding boxes (`bounds`, `content`, `padding`, `border`, `margin`), `thickness`, 6-element affine `transform_to_window`, `layout` validity (`is_measure_valid`, `is_arrange_valid`, `is_visible`, `is_effectively_visible`, `is_hit_test_visible`, `opacity`, `z_index`), popup status, and authored `source`. |
| `get_style_origins` | `FerroUI.getStyleOrigins` | Returns every applied style frame with classified `origin` (`"local"`, `"style"`, `"theme"`, `"template"`, `"animation"`, `"inherited"`, `"default"`), selectors, setters, and XAML/RSX `source`; per-property effective `origin`, `priority`, and full `contributors` cascade; plus `inherited` ancestor styles. |
| — | `CSS.getMatchedStylesForNode` | Enriched with `origin` metadata, authored source locations, and populated `inherited` ancestor style entries. |

Password controls (`PasswordChar != '\0'` or `TextInputContentType::Password` / `Pin`) are always
redacted in tree snapshots, computed properties, style origins, runtime event logs, and runtime diff
harvesting.

### 3. Simulated Input via `ferroui-headless`

| MCP Tool | CDP Command | Description |
| --- | --- | --- |
| `simulate_input` | `FerroUI.simulateInput` | Dispatches input natively through `ferroui_headless::headless_window_of` (`HeadlessWindowImpl`) and `FerroHeadlessPlatform::force_render_timer_tick` when targeting a headless window (`"backend": "ferroui-headless"`), or falls back to `ITopLevelImpl::input()` (`"backend": "platform-raw-input"`) on non-headless windows. |

Supported `action` values:
- Pointer: `pointer_move`, `pointer_leave`, `pointer_down`, `pointer_up`, `click`, `double_click`, `drag` (`to_x`, `to_y`, `steps`)
- Scroll: `wheel` / `scroll` (`delta_x`, `delta_y`)
- Keyboard & Text: `key_down`, `key_up`, `key_press`, `text`
- Touch: `touch_down`, `touch_move`, `touch_up`, `touch_cancel` (`touch_id`)
- Batched macro: `sequence` (`sequence: [{ action, ... }, ...]`, up to 64 steps, each optionally specifying `node_id` or inheriting the outer target)
- Rendering: `pump_frame` (`frames`, `update_layout`), or set `pump_frame: true` on any action

Existing `click`, `type_text`, `press_key`, and `scroll` tools also route through
`HeadlessWindowImpl` automatically when the target window is headless.

### 4. Live ProGPU & Headless Framebuffer Capture

| MCP Tool | CDP Command | Description |
| --- | --- | --- |
| `capture_framebuffer` | `FerroUI.captureFramebuffer` | Captures live rendered pixels without re-rendering offscreen by default. |

Capture priority order:
1. **Live compositor / ProGPU GPU readback**: Calls `CompositionTarget::capture_frame()`. Both
   `ferroui-progpu` and `ferroui-progpu-rust` implement `IDrawingContextLayerWithRenderContextAffinityImpl`
   on `ProGpuLayer` and `ProGpuPipelinedLayer`, allowing `ServerCompositionTarget` to read back the
   live GPU texture directly (flushing pending pipelined/band frames cleanly before readback).
2. **Headless live framebuffer**: Reads `HeadlessWindowImpl::last_frame()` (optionally pumping a
   frame first via `pump_frame: true`).
3. **Explicit fallback** (only when `allow_fallback: true`): Renders into a `RenderTargetBitmap`.

Arguments: `node_id` (optional — crops to child control bounds when non-root), `format`
(`"png"` | `"jpeg"` | `"rgba8"`), `quality` (0–100), `clip` (`{ x, y, width, height }`, in
child-local DIPs when `node_id` is a child unless `window_coordinates: true`), `window_coordinates`,
`prefer_live` (default `true`), `allow_fallback` (default `true`), `pump_frame` (default `true`),
`timeout_ms`.

Metadata returned alongside base64 `data` (and native MCP image content block for PNG/JPEG):
`mimeType`, `format`, `width`, `height`, `logical_width`, `logical_height`, `scale`, `backend`
(e.g. `"ProGPU"`, `"ProGPU.Rust"`, `"Skia"`, `"Vello"`, `"Headless"`), `source`, `live_gpu`,
`frame_number`, `pixel_format`, `alpha_format`, `pixel_hash` (16-hex FNV-1a 64-bit), `byte_length`.

### 5. Transactional Diffs & Full Undo History in Designer Studio

| MCP Tool | CDP Command | Write Permission Required | Description |
| --- | --- | --- | --- |
| `studio_document` | `FerroUI.getStudioDocument` | No | Active URI, language, revision, source, AST summary, diagnostics, preview status, and bidirectional `runtime_to_source` / `source_to_runtime` map. |
| `studio_history` | `FerroUI.getStudioHistory` | No | Complete `undo_stack` (newest-first) and `redo_stack` with monotonic `sequence`, `label`, `delta_bytes`, `can_undo`, `can_redo`, and `limit`. |
| `studio_diff_runtime` | `FerroUI.diffRuntimeToDocument` | No | Compares live local property values on mapped preview controls against authored XAML/RSX attributes (skipping bindings, layout-derived properties, and password text) and returns `differences`, optional `unchanged` (when `include_unchanged: true`), structured `edits`, and a `unified_diff` preview. |
| `studio_apply_diff` | `FerroUI.applyDocumentDiff` | Only when `dry_run != true` | Applies a single atomic, undoable transaction from any of 5 input modes (`operations`, `edits`, `patches`, `unified_diff`, or `from_runtime: true`), with optional `expected_revision` optimistic lock and `dry_run: true` preview (for both XAML and Rust/RSX documents). |
| `studio_undo` | `FerroUI.undoDocument` | Yes | Atomically undoes `steps` (default `1`) transactions, reloading the live preview and returning the diff and updated history stacks. |
| `studio_redo` | `FerroUI.redoDocument` | Yes | Atomically redoes `steps` (default `1`) transactions, reloading the live preview and returning the diff and updated history stacks. |

#### Supported `studio_apply_diff` Operations

Each item in `operations` targets a node by `source_id`, live `runtime_node_id` (or `node_id`),
or authored `name`:

- `set_property` / `set_attribute`: `{ "op": "set_property", "runtime_node_id": 42, "property": "Width", "value": "200" }`
- `remove_attribute` / `clear_property`: `{ "op": "remove_attribute", "name": "SubmitBtn", "property": "Width" }`
- `insert_child`: `{ "op": "insert_child", "parent_source_id": 1, "index": 0, "source": "<TextBlock Text=\"Hi\" />" }`
- `remove_node`: `{ "op": "remove_node", "source_id": 5 }`
- `move_node`: `{ "op": "move_node", "source_id": 5, "parent_source_id": 2, "index": 1 }`
- `replace_source`: `{ "op": "replace_source", "source": "<Canvas ... />" }`

## Security & Permission Model

- **Explicit opt-in only**: Linking `ferroui-mcp` or `ferroui-devtools` never starts a listener.
- **Loopback + auth**: MCP HTTP binds strictly to `127.0.0.1` with a per-run 256-bit Bearer token
  and Origin/Host validation. CDP binds strictly to `127.0.0.1` with Host/Origin checks.
- **Independent permissions**:
  - `Permissions::allow_input` gates `simulate_input`, `click`, `type_text`, `press_key`, `scroll`,
    `window_keyboard`, and `invoke_pattern`.
  - `Permissions::allow_property_writes` gates `set_property`, committing `studio_apply_diff`
    (`dry_run != true`), `studio_undo`, and `studio_redo`. Read-only inspection and
    `studio_apply_diff(dry_run: true)` previews remain available when writes are disabled.
- **Atomic failure semantics**: Failed transactions (stale `expected_revision`, invalid XAML,
  mismatched unified diff context, or out-of-bounds multi-step undo/redo) roll back completely
  without mutating authored source, document revision, live preview, or history stacks.

## Running Designer Studio with MCP & CDP

```sh
# Headless Designer Studio with authenticated loopback MCP (read/write + headless input)
cargo run -p designer-studio --no-default-features --features headless,mcp -- \
  --headless --mcp-port 8765 --mcp-write --mcp-input

# Designer Studio with both MCP and CDP enabled
cargo run -p designer-studio --no-default-features --features headless,mcp,cdp -- \
  --headless --mcp-port 8765 --mcp-write --mcp-input --cdp-port 9222
```

## Example Agent Loop

1. `resources/subscribe` to `ferroui://studio/document` and `ferroui://tree/combined`.
2. Call `get_tree(tree: "combined", include_source: true, include_bounds: true)` and
   `studio_document()` to correlate live controls with authored AST nodes.
3. Call `get_computed_bounds(node_id)` and `get_style_origins(node_id, include_inherited: true)`
   to diagnose layout or styling issues.
4. Drive interactions via `simulate_input(node_id, action: "click", pump_frame: true)` and visually
   verify pixels with `capture_framebuffer(format: "png", pump_frame: true)`.
5. Experiment live with `set_property` or craft semantic `operations` / `unified_diff`, verify
   with `studio_apply_diff(..., dry_run: true)`, commit atomically with `expected_revision`, and
   inspect/roll back anytime via `studio_history` + `studio_undo` / `studio_redo`.
