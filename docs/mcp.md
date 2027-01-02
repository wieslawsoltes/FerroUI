# Inspecting and driving FerroUI with MCP

`ferroui-inspect` is the UI-thread inspection core. `ferroui-mcp` exposes it to agents through
Model Context Protocol (MCP), with newline-delimited JSON-RPC over stdio or Streamable HTTP.
Neither crate starts a service merely by being linked. Applications must opt in and retain the
handle returned by `ferroui_mcp::serve`. Property writes and input are disabled by default.

The [FerroUI VS Code extension](../editors/vscode/README.md#drive-the-designer-with-mcp) publishes its editor designer through the same MCP transport. Its command **FerroUI: Connect to Running MCP Server** also attaches the existing endpoint of Designer Studio or an application, with the permissions chosen by that process.

## ControlCatalog and Claude Code

Build the optional integration:

```sh
cargo build -p control-catalog-desktop --features mcp
```

Register the built executable, using its **absolute path**, with Claude Code:

```sh
claude mcp add --transport stdio ferroui -- /absolute/path/to/FerroUI/target/debug/control-catalog-desktop --mcp-stdio --mcp-headless --mcp-allow-input --mcp-allow-writes
```

The client launches the catalog. `--mcp-headless` uses the headless windowing platform and the
real renderer, so inspection, input and PNG screenshots work without a desktop. Omit this flag
to inspect visible windows. Omit either permission flag to disable that category of mutation.
For another MCP client, use the same executable and arguments in its stdio server configuration.

To attach to a running catalog instead:

```sh
cargo run -p control-catalog-desktop --features mcp -- --mcp-http=8765 --mcp-allow-input --mcp-allow-writes
```

Startup prints its loopback URL and a fresh bearer token to stderr. Port `0` chooses a free port.
Copy the token into the client's HTTP configuration:

```sh
claude mcp add --transport http ferroui http://127.0.0.1:8765/mcp --header "Authorization: Bearer TOKEN_FROM_STARTUP"
```

The token changes on every run. Do not commit it. HTTP binds only to loopback, validates Host and
Origin, requires the bearer token for every method, and does not enable cross-origin access.

An app that delivers its endpoint through a private channel can start the inspector with
`ferroui_mcp::serve_private` and use the address and token from the returned handle. The Android
Live App helper delivers these values in the debuggable app’s private files directory. VS Code reads
the receipt through ADB and connects over its session’s port forward. [Run or attach an Android app in VS Code](designer/vscode/runtime.md#run-or-attach-an-android-app)

Example agent request: “Find SearchBox, type Button, inspect the resulting tree, and show me a
screenshot.” The schema descriptions returned by `tools/list` describe all arguments.

## Embedding in an application

Make the dependency optional in the application's Cargo.toml:

```toml
[dependencies]
ferroui-mcp = { path = "../../src/FerroUI.Mcp", optional = true }

[features]
mcp = ["dep:ferroui-mcp"]
```

After application setup, on its UI thread, start the server and retain the handle until shutdown:

```rust,ignore
#[cfg(feature = "mcp")]
let mcp = ferroui_mcp::serve(ferroui_mcp::Options {
    permissions: ferroui_mcp::Permissions {
        allow_property_writes: false,
        allow_input: false,
    },
    ..Default::default() // HTTP on 127.0.0.1, ephemeral port
})?;
// Run the application's dispatcher/lifetime here, keeping `mcp` alive.
```

This is available in release builds only when the application includes the dependency and makes
the call; there is no automatic release listener or debug listener. The catalog requires both
`--features mcp` and a transport switch.

Classic desktop lifetime windows are discovered on every request. With a custom lifetime
or the single-window `ferroui_view::launch` helpers, register each top level with the shared
inspector of the UI thread:
`ferroui_inspect::Inspector::shared().borrow_mut().register_root(&top_level)`. The MCP server and
the [Chrome DevTools Protocol endpoint](devtools-cdp.md) use that one inspector, so a node has the
same ID in both. The inspector holds only weak object/root references. IDs remain stable for the
life of the object, are never reused, and return a tool error after the object is destroyed. Automation trees retain separate
peer IDs, including peers without visual owners. Property and input tools map a control peer to
its owner. A nonvisual peer still supports its automation patterns.

When VS Code launches a debug app with **FerroUI: Run with Hot Reload**, a loopback HTTP
inspector started through `serve` or `serve_with_tools` is also offered as **FerroUI Managed
Application**. The extension consumes the private startup record and supplies the bearer
to its MCP transport. The application still chooses its listener and permissions.
[FerroUI for VS Code](../editors/vscode/README.md#drive-the-designer-with-mcp)

For stdio, reserve stdout **before platform/application initialization**:

```rust,ignore
let output = ferroui_mcp::reserve_stdout()?;
// Set up the application, then on its UI thread:
let mcp = ferroui_mcp::serve(ferroui_mcp::Options {
    transport: ferroui_mcp::Transport::Stdio,
    stdio_output: Some(output),
    ..Default::default()
})?;
```

Reserving stdout redirects ordinary stdout to stderr for the rest of the process and returns a
private protocol writer. On Unix this includes native/library output (descriptor 1 is
redirected); on Windows it covers output through the process's standard handle, such as Rust's
`println!`, while the C runtime's descriptor 1 keeps the original handle. Without a supplied writer, `serve`
reserves stdout when called. Start only one stdio server per process. Stdio EOF stops requests
(and closes ControlCatalog in stdio mode);
dropping the handle stops HTTP acceptance, invalidates queued operations, and releases inspection
state. An OS-blocked stdio reader remains parked until EOF or process exit.

## Application tools and background services

An application adds its own tools to the same transport, permissions, cancellation and dispatcher:

- `serve_with_tools(options, provider)` takes a `UiToolProvider`, whose methods run on the UI
  thread that started the server, so it may hold controls and other thread-affine state. Its tool
  descriptions are read once when the server starts. A tool must not shadow an inspector tool. A
  tool not marked `readOnlyHint: true` also needs `Permissions::allow_property_writes`, and a tool
  that synthesizes input must check `allow_input` itself. Keep the returned `UiServerHandle` on
  that thread; dropping it cancels queued requests before the provider is disposed.
- `serve_service(options, provider)` serves a `ServiceToolProvider` without the inspector: its
  state is `Send + Sync` and it runs on the transport threads, with a `RequestContext` that
  carries the permissions, cancellation and deadline of each request. `serve_service_with_token`
  uses a persisted 256-bit bearer (64 hexadecimal digits) instead of a fresh one, so peers keep
  their endpoint across restarts; the provider stays responsible for its own identity and access
  rules.

HTTP binds to loopback only. A service server does not report its bearer at startup. An
inspector server prints its URL and fresh token to stderr for standalone attachment. When
managed by VS Code, the extension consumes these values without forwarding them to its
Hot Reload output.

## Tools and resources

For the full bidirectional workflow across MCP, CDP, `ferroui-headless`, ProGPU framebuffers, and
Designer Studio transactions, see [Bidirectional AI / MCP Runtime & Live Editing Protocol](bidirectional-mcp-runtime-protocol.md).

| Tool | Behavior |
| --- | --- |
| `list_windows` | Current windows, node IDs, bounds and automation metadata |
| `get_tree` | Visual, logical, automation or unified `combined` snapshot; optional root, depth, `include_source`, `include_bounds` and property filters |
| `find_elements` | Combined type, Name, automation ID, text substring and parsed FerroUI selector filters |
| `get_properties` | Registered and attached properties, values, types, read-only flags, binding presence, effective priorities |
| `get_template_sources` | The selected control’s effective control, item and cell templates, with source locations when the app records a source revision |
| `get_property_trace` | The effective value of one property, its ordered contributors, and available authored source locations. Pass `node_id` and `property`. |
| `get_computed_bounds` | Local, window and physical bounding boxes, DPI scale, margin/padding/border thickness, 6-element affine `transform_to_window`, layout validity and source location |
| `get_style_origins` | All applied frames with classified `origin` (`local`, `style`, `theme`, `template`, `animation`, `inherited`, `default`), XAML/RSX source, per-property contributor cascades and inherited ancestor styles |
| `set_property` | Validated local value or clear; booleans, numbers, null, and strings through framework converters |
| `get_styles` | Applied style/theme/template/local value frames, selectors, active state, origin, source, priority and setters |
| `get_resources` | Scoped lookup of specified string keys, or local dictionary keys including type keys |
| `click` | Raw pointer move/down/up at node center or local x/y; routes natively through `ferroui-headless` when headless |
| `type_text` | Focus the control, then deliver raw text input (natively via `ferroui-headless` when headless) |
| `press_key` | Focus and deliver key down/up for a framework key gesture such as `Ctrl+A` or `Return` |
| `window_keyboard` | Focus or type in a window from `list_windows`. Pass `input` with `kind` set to `focus`, `key`, or `text`. Each call returns the focused control’s name and role or `null`. |
| `scroll` | Raw wheel event at the node center with horizontal/vertical deltas |
| `simulate_input` | Rich input injection (`pointer_move`, `pointer_down`, `pointer_up`, `click`, `double_click`, `drag`, `wheel`/`scroll`, `key_down`, `key_up`, `key_press`, `text`, `touch_*`, `pump_frame`) natively via `ferroui-headless` with fallback on non-headless windows |
| `invoke_pattern` | Invoke, Toggle, Expand/Collapse, SelectionItem, or Value provider actions |
| `screenshot` | PNG of a visual at an optional scale; first window when no ID is supplied |
| `capture_framebuffer` | Capture live ProGPU/compositor or headless framebuffer (PNG, JPEG or raw RGBA8) with cropping, backend/pixel metadata, frame number and FNV-1a 64-bit `pixel_hash` |
| `wait_for` | Exists, absent, visible, enabled, or property equality, with a bounded timeout |
| `get_logs` | Up to 1024 recent diagnostics, including binding errors; incremental `after` cursor |
| `get_runtime_events` | Sequenced runtime and Designer Studio mutation event stream (`after` cursor, up to 1024 entries) |
| `get_frame_stats` | Observed rendered scene updates, update interval and last layout pass timing |
| `start_ui_profile` | Record native layout and declarative component activity for one window |
| `get_ui_profile` | Read the current or completed recording, with per-phase work and live node IDs |
| `stop_ui_profile` | End the specified recording early and return its measurements |
| `studio_document` | Active Designer Studio document source, revision, AST summary, preview status and bidirectional `runtime_to_source` / `source_to_runtime` bindings |
| `studio_history` | Complete Designer Studio undo/redo stacks with sequence IDs, labels, byte deltas and revision |
| `studio_diff_runtime` | Harvest live preview property differences against authored Designer Studio source as structured edits and a unified diff |
| `studio_apply_diff` | Apply an atomic undoable transaction (`operations`, `edits`, `patches`, `unified_diff`, or `from_runtime: true`) with `expected_revision` and `dry_run` preview |
| `studio_undo` | Atomically undo one or more Designer Studio transactions and reload the live preview |
| `studio_redo` | Atomically redo one or more Designer Studio transactions and reload the live preview |

`set_property`, committing `studio_apply_diff` (`dry_run != true`), `studio_undo`, and `studio_redo`
require `allow_property_writes` (dry-run previews and read-only studio tools do not). Input and
automation actions (including `simulate_input`) require `allow_input`; the Value provider's
`set_value` requires both. Disabled/hidden controls reject raw input. Unsupported automation patterns
and invalid values return explicit tool errors. `click` uses hit testing, so another control covering
the target receives the click as with a real pointer. Text input inserts at the selection/caret; it
does not replace the entire value.

Property priority distinguishes local, style, template, inherited and default values; `get_styles`
and `get_style_origins` identify theme frames and authored sources. Binding presence is reported
separately because a binding can occupy a local or style priority. Opaque values are represented as
`{"opaque":true}` instead of pretending they are editable JSON. Attached properties use
`Owner.Property` names.

The frame tracker observes composition scene updates after rendering, starting when a window is
first inspected. It does not claim to count idle display refreshes or report GPU presentation
latency. Layout counts/timing come from the renderer's existing diagnostics.

### Record a UI profile

Call `list_windows`, then `start_ui_profile` with `window_id` and `duration_ms`. Reproduce
the interaction while the capture runs. Use `get_ui_profile` with the returned ID as
`profile_id`, or use `stop_ui_profile` with that ID to finish early. The report includes
each control’s measure and arrange operations and each RSX component’s render and
reconciliation activity. Follow a live row’s `node_id` with `get_source` to locate
authored code. [VS Code workflow](designer/vscode/runtime.md#profile-a-running-window)

Each phase reports its call count, total elapsed milliseconds, self time after subtracting
nested operations, and longest single self time. The report sorts rows by sum of self time.
The native inspector accepts one active capture per UI thread, for up to 30 seconds and
1,024 rows. Captures observe UI work with the inspector’s ordinary read permissions.

JSON resources exposed by `resources/list` and `resources/read`: `ferroui://tree`,
`ferroui://tree/visual`, `ferroui://tree/logical`, `ferroui://tree/combined`, `ferroui://windows`,
`ferroui://logs`, `ferroui://events`, `ferroui://studio/document`, and `ferroui://studio/history`.
Clients may call `resources/subscribe` and `resources/unsubscribe` to receive live
`notifications/resources/updated` pushes on stdio or an HTTP GET SSE stream whenever runtime or
Designer Studio state mutates. Use `logging/setLevel` to receive `notifications/message` on the same
stream. The log capture is one per process, shared with the CDP endpoint: the first server installs a
tee of the framework's log sink, which forwards to the previous sink, and the last one to stop
restores it; thread-local log sinks still take precedence. Events from Information up are captured,
and from Verbose up once a client sets the level `debug`. Messages preserve templates and values
separately. The ring keeps 1024 entries, so a slow reader can miss older ones.

## Protocol and execution

The implementation uses a small JSON-RPC adapter rather than an async MCP SDK: UI objects are
thread-affine and the dispatcher already owns scheduling. The protocol version is `2025-11-25`,
with `2025-06-18` and `2025-03-26` accepted; a session of `2025-03-26` also takes JSON-RPC batches
(arrays), which the later versions removed. Send `initialize`, then
`notifications/initialized`, before tool/resource requests. HTTP initialization returns
`Mcp-Session-Id`; include it and `MCP-Protocol-Version` on subsequent POST/GET/DELETE requests.
Sessions expire after 30 minutes without HTTP activity. Each HTTP connection carries one request
(`Connection: close`); bodies need a `Content-Length` of at most 1 MiB, and a connection that
stalls for 10 seconds is closed. DELETE ends a session. GET streams log and resource-update
notifications; POST returns JSON responses or 202 for accepted notifications. The service advertises
`resources.subscribe: true` and does not advertise resumable SSE, prompts, sampling, or tasks.

Invalid tool arguments are a tool result with `isError: true`, which the model can correct; an
unknown tool is a protocol error (`-32602`). Requests marshal JSON to the UI dispatcher, never
moving UI references between threads. Input tools release the shared inspector before the
application handles the input.
`wait_for` polls on the transport worker so input, timers, layout and rendering can continue.
`notifications/cancelled` cancels waits and queued operations, also when it arrives before its
request has reached a worker. Dispatcher queue timeouts invalidate
unstarted callbacks; an action that has already begun cannot be rolled back. The core's
`ferroui_inspect::execute("wait_for", ...)` is a single nonblocking probe; a future bridge can schedule
its own polling with the same semantics.

Limits: 1 MiB incoming messages, 16 transport workers, 64 HTTP sessions, 10,000 traversed nodes
(a search that reaches the limit returns the matches it found, and an error if none), 64 tree
levels, 60-second condition waits, and 16-megapixel screenshots at scales 0.1–4. These limits and
argument schemas are checked before mutation. Prefer a scoped node ID for large trees.

## Browser Live App

Debug WebAssembly apps can enable `ferroui-browser`’s `live-inspector` feature and register the app
host element with `live_inspector::install`. This connects the browser’s UI thread to
`ferroui-inspect` with the app’s chosen input and property permissions. The workspace extension
host uses Chromium’s DevTools connection to read the page’s inspector and capture the rendered app
frame. It publishes the browser session through the VS Code editor MCP server. Use the session’s
runtime ID and generation with `ferroui_runtime_tools`, `ferroui_runtime_query`, and
`ferroui_runtime_call`. [Browser setup](designer/vscode/runtime.md#run-or-attach-a-browser-app) · [Browser app MCP tools](designer/vscode/reference.md#run-or-attach-a-browser-app-with-mcp)

## Verification

```sh
cargo test -p ferroui-inspect -p ferroui-mcp --lib
cargo build -p control-catalog-desktop --features mcp
python3 scripts/test-mcp.py
scripts/release/readme-crates-table.sh --check
```

The core tests drive a live headless window with the Simple theme and Skia; the protocol tests
cover dispatch, cancellation/timeouts, invalid requests, authentication, Origin, sessions and
resources. The smoke script launches ControlCatalog over each transport, drives SearchBox,
reads all three trees, changes a property, validates PNG output and checks read-only mode.

Protocol reference: [MCP transports](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)
and [MCP tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools).
Client setup: [Claude Code MCP documentation](https://code.claude.com/docs/en/mcp).
