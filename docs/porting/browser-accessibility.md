# Accessibility tree of the browser backend

The browser backend draws a view into a canvas. Without more, a screen reader finds nothing in the page, the element picker of the browser's developer tools finds only the canvas, and browser automation cannot find a control by its role or name. The upstream browser backend has no accessibility tree; this is an addition of FerroUI.

FerroUI mirrors the automation tree of a view into the page. That is the tree of automation peers that UI Automation (Windows), AT-SPI (Linux), the native bridge (macOS) and the access helper (Android) read on the other platforms. Canvas-rendered frameworks on the web do the same: Flutter's semantics tree, Uno Platform's semantic DOM (`#uno-semantics-root`) and Qt for WebAssembly build hidden HTML elements with ARIA roles from their accessibility trees.

## What is in the page

Each view has an accessibility host: the element `div.ferroui-accessibility-host` in the container of the view. Like the native control host it has no size of its own; its elements are positioned from its corner, which is the corner of the view. Explicit stacking order places hidden IME inputs at `z-index: -1`, the canvas at `z-index: 0`, the accessibility host at `z-index: 1`, and the native control host at `z-index: 2` (#2219).

The host holds one `div` per automation peer, nested as the peers are. Each element has:

| Of the peer | In the element |
|---|---|
| The automation control type, or the landmark type of a container | `role` (see the mapping in `browser_accessibility.rs`); a text has no role and is read by its text |
| The name (`AutomationProperties.Name`, or the text of the content) | `aria-label`; for a text, its text content |
| The value of a text box or combo box | its text content |
| A text provider that supports multiline editing | `aria-multiline` on its textbox |
| The help text, the placeholder | `aria-description`, `aria-placeholder` |
| Toggle state, expand/collapse state, selection, read-only, the range value, the heading level, the live setting, enabled | `aria-checked` (`aria-pressed` for a toggle button), `aria-expanded`, `aria-selected`, `aria-readonly`, `aria-valuemin`/`max`/`now`, `aria-level`, `aria-live`, `aria-disabled` |
| The class name and the automation id of the control | `data-ferroui-type`, `data-ferroui-name` |
| The bounding rectangle | `left`, `top`, `width`, `height` relative to the parent element |

The elements are transparent, non-selectable (`user-select: none`), inherit the container's cursor, and use `overflow: visible` so children overhanging a parent container are not clipped out of hit testing (#2219). Structural containers and unnamed text nodes keep `pointer-events: none` so wrappers never occlude controls or blank canvas, while interactive and leaf widget roles (`button`, `checkbox`, `textbox`, `slider`, `option`, and similar) use `pointer-events: auto` so `document.elementFromPoint` and browser automation find the mirrored control rather than the canvas. Real pointer events bubble to the container's listeners (`input.ts`) so the view's own pointer input works unchanged, and pointer-originated `click` events are ignored by the mirror's click handler so controls are never invoked twice. Screen-reader activations and programmatic `element.click()` calls still dispatch `OnAction("click")` to the framework.

With the tree on, the container has `role="application"` and its `aria-activedescendant` refers to the focused peer. During text entry, a browser input or textarea receives DOM focus. Both inputs receive the focused text peer's name (falling back to its placeholder), description and read-only state. The focused input's `aria-controls` refers to the mirrored peer, which can expose a document value beyond the current IME context. The bridge clears this metadata when text focus is lost or the mirror is disabled.

A screen reader activates an element by clicking it. The framework then invokes the peer (`IInvokeProvider`), toggles it (`IToggleProvider`), selects it (`ISelectionItemProvider`), expands or collapses it (`IExpandCollapseProvider`), or focuses it, in that order of preference.

## On demand, always or never

A page cannot tell whether a screen reader runs. By default the tree is built on demand, as Flutter and Uno Platform do on the web. The host holds a visually hidden "Enable accessibility" button (`button.ferroui-enable-accessibility`). It is out of the Tab order, so Tab stays the view's, and it is the first element of the view, so a screen reader's reading cursor finds it first. Activating it builds the tree and gives keyboard focus to the view without scrolling the page. If the reading cursor puts browser focus on the button, Enter and Space activate it as an HTML button. The view observes its peers once the tree is enabled.

Applications choose with `BrowserPlatformOptions::accessibility`:

```rust
use ferroui_browser::{BrowserAccessibilityMode, BrowserPlatformOptions};

let options = BrowserPlatformOptions {
    accessibility: BrowserAccessibilityMode::Enabled, // or OnDemand (the default), or Disabled
    ..Default::default()
};
```

At any time, for one view:

```rust
view.set_accessibility_enabled(true);       // FerroView
// or, from the top-level of a control, without the view:
if let Some(tree) = ferroui_browser::BrowserAccessibility::of(&top_level) {
    tree.set_enabled(false);
}
```

From the console of the developer tools, the tree of a view built on demand is turned on with:

```js
document.querySelector(".ferroui-enable-accessibility").click()
```

## Cost

The tree is kept up to date by what changed, once per animation frame:

- A peer whose children changed (`children_changed`) has its subtree walked again. The rest of the tree is not walked. When a large view mounts or tears down, an ancestor and many of its descendants report changed children in the same frame: only the highest of them are walked (a dirty peer whose recorded ancestor is dirty too is covered by that ancestor's walk), so each subtree is walked once a frame (#2215).
- A peer whose properties changed (`property_changed`) has its attributes read again.
- An edit peer whose text provider reports `text_changed` has its current value
  read at the next frame.
- A layout pass of the top-level refreshes bounds incrementally (#2220): newly placed, attribute-dirty, and focused peers update immediately, while unchanged peers are queued with near-viewport peers prioritized ahead of off-screen peers and drained up to `LAYOUT_BOUNDS_BUDGET_PER_FRAME` (128) peers per animation frame so large apps do not stall a single frame.
- The framework diffs each element against what the page has and sends only the changed fields, in one JSON batch per frame. The page creates each element once and writes only the changed attributes.
- Peers that leave the tree are released with their subscriptions; nothing is kept alive by the mirror.
- A frame in which nothing changed returns at once, and a frame for the focus alone reads the focus without going through the nodes.
- `scripts/browser/navigation-cost.mjs --accessibility` measures the frames of the mirror in page switches of the ControlCatalog site (their number and the time the framework takes for them); `tests/navigation_cost.test.mjs` prints them for every pull request of the browser area.

With the tree off (`OnDemand` before activation, or `Disabled`) nothing is subscribed, and the only cost is one hidden button.

## Tests

- `browser_accessibility_tests.rs`: the role mapping, the attributes of real control peers (button, check box, text box, text block) and the diff of the batch (only changed fields, removed states, JSON escaping).
- `scripts/browser/tests/editor_demo.test.mjs` checks the browser accessibility
  tree's multiline textbox role and value through a Unicode edit and undo. It
  checks the actual focused input's accessible name in the editor and Find,
  its link to the editor's mirrored document, and cleanup on leaving the view.
- `scripts/browser/tests/themed_view.test.mjs`, "the accessibility tree is built on demand and mirrors the controls of the view", in headless Chrome:
  - Before activation only the enable button is in the page, and it is out of the Tab order.
  - After activation, the roles, names, states and values of the button, check box, text box, slider, progress bar, list and text are there, and the elements lie over their controls.
  - The elements take no pointer events: a click on the canvas still reaches the button.
  - A click on an element invokes the button and toggles the check box, and the state follows.
  - The container names the focused text box.
  - Turned off, the elements and the focus reference are removed and the button returns.

## Limits

- The hidden browser inputs handle text entry. The separate textbox mirror publishes the automation peer's value. Screen-reader navigation from the focused input to the mirror and editing via document-wide text ranges require platform verification.
- Bounds follow layout passes. A control moved by a render transform alone, with no layout pass, keeps the bounds of the last pass.
