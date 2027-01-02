# Chrome DevTools Protocol

FerroUI can expose its top-level windows and native popup windows as local CDP targets.
This is an opt-in subset of protocol version **1.3**, implemented in `ferroui-devtools` over
`ferroui-inspect`. It inspects native controls; it does not embed a browser or JavaScript engine.
The existing F12 developer tools remain available independently.

## Start the ControlCatalog

```sh
FERROUI_CDP_PORT=9222 cargo run -p control-catalog-desktop --features cdp
```

The feature alone does not open a listener. `FERROUI_CDP_PORT` opts in at runtime; `0` selects
a free port and prints its address. `FERROUI_CDP_TRACE=1` prints connection errors for debugging.
The listener is always on `127.0.0.1`. It accepts at most 16 clients, 16 KiB HTTP headers and
16 MiB incoming WebSocket messages. It rejects other Host headers and ordinary web-page Origins.
Native clients without an Origin and the Chrome DevTools frontend are allowed. Local clients
can inspect and operate the application; only start the endpoint in applications you intend to debug.

For another application, enable the facade feature `devtools` or depend on
`ferroui-devtools` with its `server` feature. After platform setup, call
`DevToolsServer::start(port)` on the UI thread and retain the returned handle until shutdown.
Dropping it closes the listener and clients. It discovers windows from the desktop lifetime
and their native popups. For a custom lifetime, register each top-level explicitly:

```rust,ignore
let server = ferroui_devtools::DevToolsServer::start(9222)?;
server.register(&top_level);
// Keep `server` alive while the application's dispatcher is running.
```

The transport threads post each JSON request to the UI dispatcher; the UI thread does no work
while no client sends one. Framework objects, tree walking, input, highlighting and rendering
stay on the UI thread. Requests that wait longer than five seconds expire before execution. The
endpoint is built on the shared inspector of `ferroui-inspect`, which the MCP server uses too:
node IDs are the same in both, weak, and never assigned to a different control. A control that is
removed from the window is rejected until it is attached again, when it has its old ID. Each
client session has its own tree mode, domain subscriptions and highlight, and the highlights of
all sessions are left out of every tree. Framework logs from Information up are forwarded to the
previous log sink and held in the bounded ring of 1024 entries that the MCP server shares.

## Chrome DevTools

1. Open `chrome://inspect/#devices` in Chrome.
2. Choose **Configure**, add `127.0.0.1:9222`, and enable discovery of network targets.
3. Click **inspect** beside the FerroUI window.

Alternatively open the `devtoolsFrontendUrl` returned by
[the local target list](http://127.0.0.1:9222/json/list). The HTTP endpoints are `/json/version`,
`/json/list` (also `/json`) and `/json/protocol`. Discovery includes a browser WebSocket for
multiplexed sessions and a page WebSocket per top-level. A popup hosted within an existing
window remains part of that window's tree.

Elements shows the visual tree with framework type names. Styles shows effective property
values and active value frames (including themes and local setters). The highlight and inspect
picker use the adorner layer and framework hit testing. Console displays framework log messages;
Accessibility reads automation peers. Browser-only panels may report unsupported commands.

## Playwright and Puppeteer

For **full unmodified Playwright & Puppeteer APIs** (`getByRole`, `getByTestId`, `getByPlaceholder`,
`fill`, `click`, `check`, `expect(...)`, `emulateMedia`, `setViewportSize`, `page.screenshot`,
and `locator.screenshot`), connect through the **Semantic CDP Projection Bridge**
(`ferroui-auto bridge`). See [Testing FerroUI with Web Testing Tools](testing-with-web-tools.md)
for setup instructions, helper SDKs (`@ferroui/testing`, `ferroui-testing`), and complete examples.

When connecting directly to `ferroui-devtools` without the bridge, use `chromium.connectOverCDP`
and a **CDP session** to query and drive controls (direct connections do not embed a browser JS
engine; empty script registration and inert browser setup commands are accepted so clients can
attach, while nonempty script evaluation fails explicitly):

```js
import { chromium } from 'playwright';
const browser = await chromium.connectOverCDP('http://127.0.0.1:9222');
const page = browser.contexts()[0].pages()[0];
const cdp = await page.context().newCDPSession(page);
const { root } = await cdp.send('DOM.getDocument', { depth: 1 });
const { nodeId } = await cdp.send('DOM.querySelector', {
  nodeId: root.nodeId, selector: '#SearchBox'
});
await cdp.send('DOM.focus', { nodeId });
await cdp.send('Input.insertText', { text: 'Button' });
const { data } = await cdp.send('Page.captureScreenshot', { format: 'png' });
// Buffer.from(data, 'base64') is a PNG of the native window.
await cdp.detach();
await browser.close(); // Disconnects; leaves the native application running.
```

The runnable ControlCatalog smoke test finds its search box, clicks it through raw input,
types, checks the resulting text and computed properties, reads accessibility, captures a PNG,
and restores the search text:

```sh
npm install --prefix /tmp/ferroui-cdp-client --no-save playwright
PLAYWRIGHT_MODULE=/tmp/ferroui-cdp-client/node_modules/playwright/index.mjs \
  node scripts/cdp/smoke.mjs http://127.0.0.1:9222 target/cdp-smoke.png
```

Other CDP clients can connect directly to a page's `webSocketDebuggerUrl`. Multiplexed clients
use `Target.attachToTarget` with `flatten: true` and include its `sessionId` on subsequent requests.
Closing a target detaches its sessions. Unknown methods return `-32601`; invalid arguments return
`-32602`; framework operation failures return `-32000`; malformed JSON returns `-32700`.

## Supported surface and differences

| Domain | Commands and behavior |
|---|---|
| DOM | `enable`, `disable`, `getDocument`, `getFlattenedDocument`, `requestChildNodes`, `describeNode`, `getAttributes`, `pushNodesByBackendIdsToFrontend`, `pushNodeByPathToFrontend`, `querySelector`, `querySelectorAll`, `setAttributeValue`, `getBoxModel`, `getContentQuads`, `getNodeForLocation`, `focus`, `scrollIntoViewIfNeeded`, `getOuterHTML`, `resolveNode`, `requestNode`, `performSearch`, `getSearchResults`, `discardSearchResults`. |
| CSS | `enable`, `disable`, `getComputedStyleForNode`, `getMatchedStylesForNode` (with rule `origin`, authored source, and `inherited` ancestor styles), `getInlineStylesForNode`; property names and values use FerroUI semantics, not browser CSS. Styles are read-only; use `DOM.setAttributeValue` to set a local property value. |
| Overlay | `enable`, `disable`, `highlightNode`, `hideHighlight`, `setInspectMode` (`none` or `searchForNode`); nodes need an adorner layer for highlights. |
| Page | `enable`, `disable`, `captureScreenshot` (full-window or clipped PNG/JPEG, 96 DPI), `getLayoutMetrics`, `getFrameTree`, `getResourceTree`, `setLifecycleEventsEnabled`, `setInterceptFileChooserDialog`, `addScriptToEvaluateOnNewDocument` (empty script only), `getNavigationHistory`, `navigateToHistoryEntry`, `bringToFront`, `navigate` (`ferroui://` URLs), `reload`, `close`; one frame per target. |
| Emulation | `enable`, `disable`, `setDeviceMetricsOverride` (window resize), `clearDeviceMetricsOverride`, `setEmulatedMedia` (`prefers-color-scheme: dark\|light` mapped to `ThemeVariant`), `setFocusEmulationEnabled`. |
| Input | `dispatchMouseEvent` (move, left/right/middle press/release with `clickCount`, wheel), `dispatchKeyEvent`, `insertText`, `dispatchTouchEvent`, `emulateTouchFromMouseEvent`; window-relative DIPs. Wheel pixels are converted to platform notches at 120 pixels per notch. |
| Accessibility | `enable`, `disable`, `getFullAXTree`, `getRootAXNode`, `getPartialAXTree`, `queryAXTree`; names, roles, state and relationships from control automation peers (including open `PopupRoot` peers). |
| Log / Runtime / Network / Schema | `Log.{enable,disable}`, `Runtime.{enable,disable,runIfWaitingForDebugger}`, `Network.{enable,disable}`, `Schema.getDomains`; `Log.entryAdded` and `Runtime.consoleAPICalled` stream information, warning and error logs. A virtual console context is announced; direct connections have no JS engine. |
| Target / Browser | `Target.{getTargets,getBrowserContexts,getTargetInfo,setDiscoverTargets,setAutoAttach,attachToTarget,detachFromTarget,attachToBrowserTarget,activateTarget,closeTarget}`, `Browser.{getVersion,setDownloadBehavior,getWindowForTarget,getWindowBounds,setWindowBounds,close}`. |
| Performance | `enable`, `disable`, `getMetrics`: the labelled memory counters (`MemoryDiagnostics`, #1909) and the visual tree of the target, each named `category.name` (`Bitmaps.Live bitmaps`, `Bitmaps.Decoded bytes`, `Vello.Image texture bytes`, `Visual tree.Visuals`, `Visual tree.TextBlock`, ...). No timeline. |
| FerroUI | `enable`, `disable`, `getSnapshot` (`tree`, `includeSource`), `getProperties`, `setProperty`, `getComputedBounds`, `getStyleOrigins`, `simulateInput`, `captureFramebuffer`, `getRuntimeEvents`, `getStudioDocument`, `getStudioHistory`, `diffRuntimeToDocument`, `applyDocumentDiff`, `undoDocument`, `redoDocument`, `invokePattern`, `invokeAction`, `listActions`, `getFrameStats`, `visualAudit`; events `FerroUI.runtimeEvent` and `FerroUI.documentChanged`. See [Bidirectional AI / MCP Runtime & Live Editing Protocol](bidirectional-mcp-runtime-protocol.md). |

`DOM.getDocument` has a FerroUI extension, `tree: "visual" | "logical" | "combined"` (default `visual`).
Queries use the framework selector parser, including type, `.class`, `#Name`, `:pseudo`, `>`, and
standard CSS attribute selectors (`[data-testid="..."]`, `[role="..."]`, `[aria-label="..."]`);
its identifiers and ancestry follow FerroUI rules (combinators use logical parents). Attributes
include `id`/`Name`, classes including pseudo-classes, Text and visibility/enabled state when
registered. Names and pseudo-classes are read-only; class edits preserve pseudo-classes.
Tree structure changes issue `DOM.documentUpdated`; clients should reacquire the tree. Attribute changes issue `DOM.attributeModified`/`DOM.attributeRemoved`, preserving the selected element during hover and focus changes.
Depth `-1` is bounded to 256 levels. Box quads are axis-aligned bounds in target coordinates.

Performance timelines and Tracing, arbitrary browser CSS editing, and DOM mutation beyond local
property/class values are outside the direct `ferroui-devtools` listener (use `ferroui-auto bridge`
for full Playwright/Puppeteer DOM/JS workflows, or `FerroUI.applyDocumentDiff` when connected to
Designer Studio). The exact advertised command schema ships in `src/FerroUI.DevTools/protocol.json`.

## Browser platform bridge

The browser platform cannot listen on a TCP port. Build `control-catalog-browser` with
`scripts/build-browser.sh control-catalog-browser --features cdp`, or depend on
`ferroui-devtools` with `default-features = false, features = ["browser"]`. On the UI thread,
retain `BrowserBridge::install(&top_level)` after the browser top-level exists. This installs:

```js
window.ferroui.devtools.handle({ id: 1, method: 'Target.getTargets' });
// An array containing the response and any immediately generated events.
window.ferroui.devtools.poll(); // Asynchronous tree, picker, target and log events.
```

Use the returned target ID with `Target.attachToTarget`, then send its `sessionId` on commands.
Use one polling client at a time for a bridge. The client helper detaches its sessions on `await bridge.close()`. Dropping the Rust bridge removes it and releases all sessions. The bridge is explicit opt-in and
is accessible to scripts in the hosting page.

`scripts/cdp/browser-bridge.mjs` exports `connectBridge(realChromePageCDPSession)`. It relays
commands and polls events through Chrome's actual `Runtime.evaluate`; the inner target uses
exactly the same Rust protocol implementation as the native endpoint:

```js
const bridge = connectBridge(await page.context().newCDPSession(page));
const { targetInfos } = await bridge.send('Target.getTargets');
const { sessionId } = await bridge.send('Target.attachToTarget', {
  targetId: targetInfos[0].targetId, flatten: true
});
const tree = await bridge.send('DOM.getDocument', {}, sessionId);
await bridge.close();
```

## Checks

```sh
node --test scripts/cdp/browser-bridge.test.mjs
cargo test -p ferroui-devtools --lib
cargo check -p ferroui --no-default-features --features devtools
cargo check -p ferroui-devtools --no-default-features --features browser \
  --target wasm32-unknown-emscripten
```

The native smoke test above verifies the transport and real ControlCatalog input/rendering.
The WebAssembly check verifies the bridge without requiring a browser canvas or native server.

The implementation was verified on macOS with Playwright 1.64.1 and Chrome 155.0.8059.85:
CDP discovery and attachment, raw mouse/text/key input, effective and matched properties,
automation peers and PNG capture against the ControlCatalog; the Chrome Elements tree expands
and the Styles panel renders native properties. The browser bridge compiles for
`wasm32-unknown-emscripten`; its JavaScript transport has separate unit tests. A full browser
ControlCatalog deployment was not part of this verification.

The frontend check is reproducible against a running catalog:

```sh
# Set CHROME to an installed Chrome executable, or install Playwright's Chromium first.
PLAYWRIGHT_MODULE=/tmp/ferroui-cdp-client/node_modules/playwright/index.mjs \
  node scripts/cdp/devtools-smoke.mjs http://127.0.0.1:9222
```

Chrome may mark framework property names as unknown CSS. Their original names and effective
values remain readable; changes go through `DOM.setAttributeValue`, not the CSS editor.

## Memory counters (#1909)

`ferroui_base::diagnostics::MemoryDiagnostics` holds labelled counters (`MemoryCounter`: a
category, a name, a value and a unit, count or bytes), read from code with `snapshot()`,
`value("Bitmaps.Live bitmaps")` and `report()`, shown by the Memory tab of the developer tools
(`MemoryPage`, refreshed when the tab is shown and with its button) and by
`Performance.getMetrics` above. Counter collection is controlled by the `memory-diagnostics`
feature of `ferroui-base`, enabled automatically by `ferroui-diagnostics`, `ferroui-devtools`,
and unit tests so applications without developer tools pay no binary-size or runtime cost.

| Category | Counters | Source |
|---|---|---|
| Bitmaps | live platform bitmaps, and their decoded bytes (4 bytes a pixel) | `ferroui-base`: counted when a bitmap takes its platform bitmap and when the last reference releases it |
| Visual tree | the visuals of the inspected top level and its most numerous classes | a tree walk on demand (`visual_tree_counters`) |
| Vello | the textures of images the last render kept, their bytes and the budget | `ferroui-vello` (`scene/image_textures.rs`), registered with its render interface |
| Skia | the glyph cache of the process (bytes, limit, strikes), the resource cache of decoded images (bytes, limit), the glyph bounds pages the typefaces keep | `ferroui-skia` (`memory_counters.rs`), registered with its render interface; read when the counters are read |
| Skia Ganesh | the resources of the GPU resource cache, their bytes, the purgeable bytes and the limit, summed over the live contexts | each Ganesh context reports with every flush (`gpu/ganesh/ganesh_gr_context.rs`) |
| Skia Graphite | the images uploaded for drawing and their bytes, the budgeted bytes and the budgets of the contexts and of their recorders, summed over the live contexts | each Graphite context reports with every flush (`gpu/graphite/graphite_gr_context.rs`) |
| Direct2D | the slots of `ferroui_direct2d::statistics()` by name: surface allocations, path and image draws, presents, readbacks, image uploads, texture imports, GPU copies, errors, media reads, compute dispatches and pixels | `ferroui-direct2d` (`memory_counters.rs`), registered when the backend is set up |
| Quartz Metal | the slots of the Metal statistics by name: surfaces, paint and image operations, presentations, readbacks, image uploads, command buffer errors, submitted command buffers, intermediate textures | `ferroui-quartz` (`memory_counters.rs`), registered when the backend is set up; reading them finishes the GPU work submitted so far |

A crate adds a category with `MemoryDiagnostics::register_source(fn() -> Vec<MemoryCounter>)`,
or with `register_provider::<T>()` for a type that implements `MemoryCounterProvider`, once, when
its subsystem is first used; the sources run only when the counters are read. A leak check in a
test reads a counter, repeats the scenario (navigate to a page and back, scroll a list to the end
and back), lets the dispatcher run, and checks that the counter came back. The Direct2D and Quartz
Metal counters count operations since the start of the process: there the check compares two
readings around the scenario.

The shared image cache (#1907) reports through `MemoryCounterProvider` (category `Image cache`:
entries, used bytes, budget, weak entries, loads in flight, hits, misses, evictions) once both
changes are on main.

