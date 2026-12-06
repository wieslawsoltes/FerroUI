# FerroUI Compositor Motion Engine & Designer Studio Motion Editor Specification

> **Status**: Implementation Specification  
> **Scope**: `ferroui-motion` (compositor-backed motion runtime), `ferroui-motion-editor` (reusable native editor controls), and integration with FerroUI Designer Studio (`ferroui-designer`, `samples/DesignerStudio`).

---

## 1. Goals and Architectural Principles

FerroUI Designer Studio provides native XAML/RSX visual editing, live preview, transactional undo/redo, and timeline authoring. This specification defines a **compositor-backed motion engine** and a **fully reusable visual motion editor** designed for both:

1. **FerroUI Designer Studio (native Rust)**: Visual authoring, live compositor playback, curve/spring/stagger/random/scroll-trigger editing, on-canvas 2D/3D transform gizmo manipulation, version comparison, and direct source synchronization back to XAML and Rust (`rsx!` / compositor builder code).
2. **Any FerroUI application**: Both `ferroui-motion` and `ferroui-motion-editor` are standalone workspace crates. Applications can run compositor-accelerated animations via `ferroui-motion` with zero editor overhead, or embed `MotionEditorWorkspace` (docked or floating) directly over their live UI during development.

### Core Design Tenets

- **Compositor-First Execution**: All supported visual properties compile directly into `ferroui_base::rendering::composition` primitives (`KeyFrameAnimation`, `Spring*NaturalMotionAnimation`, `ExpressionAnimation`, `CompositionAnimationGroup`, `AnimationController`, `CompositionScopedBatch`, and `CompositionVisual` subchannels) so animations run smoothly on the composition server with deterministic scrubbing (`AnimationController::set_progress`) and playback rate control.
- **Deterministic Software Sampling**: Every animation, timeline, spring, easing curve, stagger, and seeded random generator can also be evaluated deterministically at any timestamp `t` without a live display surface—powering curve previews, headless tests, thumbnail rendering, and non-compositor custom targets.
- **Direct Source Synchronization**: Edits made in the visual editor update live compositor instances immediately and synchronize cleanly to document source (XAML `Style.Animations` or Rust `ferroui_motion` builder code) with in-place diffing, transactional undo/redo, and named comparison versions (`SAVED`, `V1`, `V2`, ...).
- **Zero-Restriction Full Visual Toolset**: Every visual editor—cubic Bézier, multi-point linear, power/trigonometric/back/elastic/bounce curves, dual-mode spring (perceived & physics), steps, irregular, stagger distribution, seeded random distribution, scroll trigger threshold map, and 2D/3D transform gizmo—is built natively in FerroUI and available out of the box.

---

## 2. Crate Architecture

```
src/
├── FerroUI.Motion/                  # crate: ferroui-motion (compositor-backed runtime)
│   ├── Cargo.toml
│   ├── README.md
│   └── src/
│       ├── lib.rs                   # Public API surface & convenience builders
│       ├── eases.rs                 # All easing curves, IEasing impls, 40 presets
│       ├── spring.rs                # Dual-mode spring (perceived bounce/duration + physics)
│       ├── value.rs                 # Typed animated values, units, colors, keyframes, modifiers
│       ├── stagger.rs               # Multi-target & grid stagger distributions
│       ├── random.rs                # Deterministic seeded & unseeded random generators
│       ├── timer.rs                 # Synchronized MotionTimer & playback state machine
│       ├── animation.rs             # MotionAnimation, tracks, blending/composition modes
│       ├── timeline.rs              # Hierarchical MotionTimeline, labels, time positions
│       ├── engine.rs                # MotionEngine, defaults, live MotionRegistry, versions
│       ├── compositor.rs            # Compilation & binding to FerroUI Compositor API
│       ├── scroll.rs                # ScrollTrigger threshold evaluation & sync modes
│       ├── layout.rs                # FLIP LayoutAnimator backed by CompositionVisual
│       ├── scope.rs                 # MotionScope lifecycle & reduced-motion queries
│       ├── animatable.rs            # Retargetable Animatable<T> reactive wrapper
│       ├── path.rs                  # PathMotion, DrawablePath, MorphPath vector helpers
│       ├── draggable.rs             # MotionDraggable physics, bounds, snap & spring settle
│       ├── setter.rs                # Named MotionSetter pose/parameter objects
│       └── codegen.rs               # Rust ferroui-motion & XAML source exporters
│
├── FerroUI.Motion.Editor/           # crate: ferroui-motion-editor (reusable native UI)
│   ├── Cargo.toml
│   ├── README.md
│   └── src/
│       ├── lib.rs                   # Reusable MotionEditorWorkspace & session controller
│       ├── theme.rs                 # Studio dark-chrome palette & styling helpers
│       ├── session.rs               # Editor state, selection, clipboard, versions, shortcuts
│       ├── menu_strip.rs            # Collapsible strip, Save/Versions bar, Settings, Objects
│       ├── timeline_panel.rs        # Transport bar, sidebar tree, segment/keyframe canvas
│       ├── timeline_canvas.rs       # Custom-rendered ruler, segments, diamonds, clamp brackets
│       ├── inspector_panel.rs       # Target, Parameters, Children Defaults, Tween folders
│       ├── ease_editor.rs           # Interactive curve editor, 40 presets, live preview, export
│       ├── stagger_editor.rs        # Visual bar-graph stagger editor
│       ├── random_editor.rs         # Visual seeded random distribution editor
│       ├── scroll_editor.rs         # Interactive viewport/target scroll threshold map
│       ├── gizmo_overlay.rs         # On-canvas 2D/3D transform & pivot gizmo control
│       ├── stats_hud.rs             # Live FPS & active compositor tweens HUD
│       └── shortcuts.rs             # Complete keyboard shortcut dispatcher
│
└── FerroUI.Designer/                # Studio integration (existing crate, extended)
    ├── workspace_motion.rs          # Bridges DesignerWorkspace <-> MotionEditorWorkspace
    └── motion_bridge.rs             # Syncs XAML/RSX AnimationPrograms <-> MotionRegistry
```

---

## 3. `ferroui-motion` Engine Specification

### 3.1 Compositor Mapping

`ferroui-motion` targets `ferroui_base::rendering::composition`:

| Motion Property | `CompositionVisual` / `CompositionObject` Target | Compositor Animation Type |
| --- | --- | --- |
| `x`, `translate_x` | `Translation.X` (or `Offset.X`) | `ScalarKeyFrameAnimation` / `SpringScalarNaturalMotionAnimation` |
| `y`, `translate_y` | `Translation.Y` (or `Offset.Y`) | `ScalarKeyFrameAnimation` / `SpringScalarNaturalMotionAnimation` |
| `z`, `translate_z` | `Translation.Z` (or `Offset.Z`) | `ScalarKeyFrameAnimation` / `SpringScalarNaturalMotionAnimation` |
| `offset` | `Offset` (`Vector3D`) | `Vector3KeyFrameAnimation` / `SpringVector3NaturalMotionAnimation` |
| `translation` | `Translation` (`Vector3D`) | `Vector3KeyFrameAnimation` / `SpringVector3NaturalMotionAnimation` |
| `scale` | `Scale` (`Vector3D`) | `Vector3KeyFrameAnimation` / `SpringVector3NaturalMotionAnimation` |
| `scale_x` / `scale_y` / `scale_z` | `Scale.X` / `Scale.Y` / `Scale.Z` | `ScalarKeyFrameAnimation` / `SpringScalarNaturalMotionAnimation` |
| `rotate` / `rotate_z` | `RotationAngle` (radians; authored in degrees) | `ScalarKeyFrameAnimation` / `SpringScalarNaturalMotionAnimation` |
| `orientation` / `rotate_x` / `rotate_y` | `Orientation` (`Quaternion`) | `QuaternionKeyFrameAnimation` |
| `opacity` | `Opacity` (`f32`) | `ScalarKeyFrameAnimation` / `SpringScalarNaturalMotionAnimation` |
| `size` / `width` / `height` | `Size` / `Size.X` / `Size.Y` | `Vector2KeyFrameAnimation` / `ScalarKeyFrameAnimation` |
| `center_point` | `CenterPoint` (`Vector3D`) | `Vector3KeyFrameAnimation` |
| `anchor_point` | `AnchorPoint` (`Vector`) | `Vector2KeyFrameAnimation` |
| `color` / `background` / `fill` | `CompositionSolidColorBrush.Color` | `ColorKeyFrameAnimation` |
| `trim_start` / `trim_end` / `trim_offset` | `CompositionPathGeometry` trim channels | `ScalarKeyFrameAnimation` |
| `blur_radius` / `shadow_offset` | `DropShadow` properties | `ScalarKeyFrameAnimation` / `Vector3KeyFrameAnimation` |
| Custom property (`--token`, uniform) | `CompositionPropertySet` entry or `MotionTarget` | `Scalar`/`Vector*`/`ColorKeyFrameAnimation` |

Every compiled compositor animation group attaches a shared `AnimationController` (`compositor.create_animation_controller()`):
- `play()` / `resume()` → `controller.resume()`
- `pause()` → `controller.pause()`
- `seek(time_ms)` → `controller.set_progress(normalized)`
- `set_playback_rate(rate)` → `controller.set_playback_rate(rate)`
- `on_complete` → `CompositionScopedBatch::completed` callback

### 3.2 Complete Easing & Spring Library

All curves implement `ferroui_base::animation::easings::IEasing` (`Send + Sync`), enabling direct execution on the compositor server thread as well as high-precision editor sampling:

1. **`Linear(Vec<LinearStop>)`**: Standard linear (`0..1`) or multi-stop piecewise linear with explicit `(value, optional_position)` stops.
2. **`CubicBezier { x1, y1, x2, y2 }`**: Exact Newton-Raphson + bisection X-root inversion, supporting overshoot `y` values outside `[0, 1]`.
3. **`Power { power: f64, mode: EaseMode }`**: Arbitrary polynomial power (`power >= 1.0`, default `1.675`).
4. **Named Mathematical Families** — each supporting **all 4 modes** (`In`, `Out`, `InOut`, `OutIn`):
   - `Sine`, `Quad`, `Cubic`, `Quart`, `Quint`, `Expo`, `Circ`
   - `Back { overshoot: f64 }` (default `1.70158`)
   - `Elastic { amplitude: f64, period: f64 }` (defaults `1.0`, `0.3`)
   - `Bounce`
5. **`Steps { steps: u32, from_start: bool }`**: Discrete stepped interpolation jumping at start or end of each interval.
6. **`Irregular { length: u32, randomness: f64, seed: u64 }`**: Deterministic seeded organic stepped/irregular progression.
7. **`Spring(SpringConfig)`** — Dual-mode analytical damped harmonic oscillator:
   - **Perceived Mode**: `bounce: f64` (`-1.0..=1.0`, negative = overdamped, `0` = critically damped, positive = underdamped bouncy) and `duration_ms: f64` (perceptual settling duration), matching modern UI spring ergonomics.
   - **Physics Mode**: `mass: f64`, `stiffness: f64`, `damping: f64`, `velocity: f64`.
   - Exact bidirectional conversion between Perceived and Physics parameters (`to_physics()`, `to_perceived()`).
   - Automatic settling duration computation (`settling_duration_ms()`), `perceived_duration_ms()`, and `.stretch(target_duration_ms)` time-scaling.
   - Direct lowering to `SpringScalarNaturalMotionAnimation` / `SpringVector2NaturalMotionAnimation` / `SpringVector3NaturalMotionAnimation` via `damping_ratio()` and `period()`.
8. **40 Built-In Visual Presets**: Spring (`default`, `snappy`, `bouncy`, `strong`), Bézier (`in`, `out`, `inOut`, `outIn`), Power (`in`, `out`, `inOut`, `outIn`), Sine/Expo/Circ/Back/Elastic/Bounce × 4 modes, Irregular (`light`, `heavy`), Steps (`start`, `end`).

### 3.3 Values, Keyframes, Stagger, Random, and Composition

- **Typed Values (`MotionValue`)**: `Number(f64)`, `Unit { value: f64, unit: ValueUnit }`, `Vec2([f64; 2])`, `Vec3([f64; 3])`, `Vec4([f64; 4])`, `Color(MotionColor)`, `Discrete(String)`.
- **Value Expressions (`PropertyValueSpec`)**:
  - `Literal(MotionValue)`
  - `FromTo { from: MotionValue, to: MotionValue }`
  - `Relative { op: RelativeOp, value: f64 }` (`Add`, `Sub`, `Mul`)
  - `Keyframes(Vec<MotionKeyframe>)` (both duration-based sequential keyframes and percentage-based `0%..100%` stops, each with optional per-keyframe `ease`, `duration_ms`, `delay_ms`, `composition`)
  - `Stagger(StaggerSpec)`
  - `Random(RandomSpec)`
- **Composition Modes (`CompositionMode`)**:
  - `Replace` (default): new animation replaces active animation on the same target+property.
  - `None`: runs independently without cancelling existing tracks.
  - `Blend`: additive composition summing deltas over base/active tracks.
- **Value Modifiers (`ValueModifier`)**: `Round(u32)`, `Snap(f64)`, `Clamp { min, max }`, `Wrap { min, max }`, `Custom`.
- **Stagger (`StaggerSpec`)**:
  - `value: StaggerRange` (`Single(f64)` or `Range(f64, f64)`)
  - `from: StaggerOrigin` (`First`, `Center`, `Last`, `Random`, `Index(usize)`)
  - `grid: Option<[usize; 2]>` with `axis: Option<StaggerAxis>` (`X`, `Y`, `Z`)
  - `reversed: bool`, `start: f64`, `ease: Option<MotionEase>`, `jitter: f64`, `seed: u64`
  - Works uniformly for numeric property values, delays, and timeline child time positions.
- **Random (`RandomSpec`)**:
  - `min: f64`, `max: f64`, `decimals: u8`, `seed: Option<u64>`, `per_target: bool`
  - Deterministic SplitMix64 generator when seeded; reproducible across scrubs, previews, and exports.

### 3.4 Timelines, Labels, Time Positions & Defaults Inheritance

- **`MotionTimeline`**:
  - Holds `id`, `defaults: MotionDefaults`, `parameters: PlaybackParams`, ordered `children: Vec<TimelineEntry>` (`Animation`, `NestedTimeline`, `Timer`, `Callback`, `Sync`, `Label`), and `muted: bool`.
  - **Time Position Grammar (`TimePosition`)**:
    - `Absolute(f64)` (ms)
    - `RelativeAdd(f64)` (`+=N`), `RelativeSub(f64)` (`-=N`), `RelativeMul(f64)` (`*=N`)
    - `PreviousEnd` (`<`), `PreviousStart` (`<<`)
    - `Label { name: String, offset_ms: f64 }` (`Cover`, `Cover+=200`, `Cover-=100`)
    - `Stagger(StaggerSpec)`
  - **Inherited vs. Overridden Parameters (`ParamValue<T>`)**:
    - Every parameter on a timeline child (`duration`, `delay`, `ease`, `loop_count`, `loop_delay`, `alternate`, `muted`, `reversed`, `autoplay`, `playback_ease`, `playback_rate`, `frame_rate`, `composition`) is represented as `ParamValue::Inherited` or `ParamValue::Override(T)`.
    - Resolving a parameter walks `child -> timeline.defaults -> engine.defaults`. The inspector dims inherited rows and provides one-click override (pencil) and reset-to-default actions.
  - **Playback Control**: `play()`, `pause()`, `restart()`, `reverse()`, `seek(ms)`, `stretch(new_duration_ms)`, `set_clamp(Option<(f64, f64)>)`, `set_playback_rate(f64)`, `set_loop(LoopSpec)`, `mute_child(id, bool)`, `mute_property(child_id, prop, bool)`.

### 3.5 Engine, Registry, Versions & Interactive Modules

- **`MotionEngine` & `MotionRegistry`**:
  - Tracks all registered `MotionSetter`, `MotionAnimation`, `MotionTimeline`, and `LayoutAnimator` instances by unique `id`.
  - **Version Stack (`VersionStack`)**: Maintains baseline `SAVED` snapshot plus arbitrary user snapshots (`V1`, `V2`, ...), switching instantaneously to compare motion alternatives before saving.
  - **Dirty Tracking & Surgical Revert**: Computes exact diff between active state and `SAVED` per object and per property row; supports single-row revert, single-object revert, and global revert.
  - **Undo/Redo History**: Full transactional command stack for all parameter, keyframe, segment, property, and gizmo edits.
  - **Telemetry (`MotionStats`)**: Live rolling FPS and active tween count.
- **Additional Parity Modules**:
  - `ScrollTrigger`: Evaluates container/target scroll positions against `enter` & `leave` threshold pairs (`Top`/`Center`/`Bottom`/percentage/px) on `X` or `Y` axis; supports `SyncMode` (`Boolean`, `Smooth(f64)`, `Ease(MotionEase)`, `Methods`), `repeat`, and `debug` marker telemetry.
  - `LayoutAnimator` (FLIP): Records target `Rect` snapshots, diffs post-layout bounds, and launches compositor `Translation` + `Scale` inverse animations.
  - `MotionScope`: Scoped lifecycle container that tracks animations created within it, responds to `reduced_motion` media state, and cleanly reverts all active properties on drop.
  - `Animatable<T>`: Retargetable single-property or multi-property reactive animator.
  - `PathMotion` / `DrawablePath` / `MorphPath`: Samples 2D path position and tangent angle, drives stroke trim (`TrimStart`/`TrimEnd`), and interpolates compatible point paths.
  - `MotionDraggable`: Pointer drag physics with axis locking, container bounds, snap increments, velocity tracking, and spring release settle.

---

## 4. Reusable `ferroui-motion-editor` UI Specification

### 4.1 Workspace Layout Anatomy

```
┌──────┬───────────────────────┬────────────────────────────────────────────┬──────────────────────────┐
│ Strip│ Objects / Save /      │                                            │ Inspector Header (id,    │
│ [👁] │ Settings / Status     │         Live Artboard / Stage              │ dock toggle, close)      │
│ [→]  │                       │      (+ Optional 2D/3D Transform           ├──────────────────────────┤
│ [⊞]  │  [SAVE] [REVERT]      │         Gizmo & Stats HUD)                 │ ▾ Target                 │
│ [●]  │  [SAVED ▾] [+]        │                                            │   controls [✛][⌖][2D][3D]│
│ [⚙]  │                       │                                            │   selector  Border#Card  │
│ [∿]  │  ▾ Setters            │                                            │   ◇ x       │  120.0   ↕ │
│ [📁] │    ⊕ Scene colors     │                                            │   ◇ y       │   48.0   ↕ │
│      │  ▾ Animations         │                                            │   ◇ rotate  │   12.0   ↕ │
│      │    ▷ Card hover       │                                            │   + Add property         │
│      │  ▾ Timelines          │                                            │ ▾ Parameters             │
│      │    ≡ Hero sequence    │                                            │   id        Hero seq     │
│      │  ▾ Layouts            │                                            │   duration  │  1200    ✎ │
│      │    ⊞ Grid reflow      │                                            │   delay     │  0       ✎ │
├──────┴───────────────────────┴────────────────────────────────────────────┤   ease      [ ∿ curve ] ↕│
│ Timeline Header: [×][↓][◧][◨]  [|<][▶][↻][1240 ms 1×][🔁][[ ]][🧲]  [──] [⛶] │   loop      │  0       ✎ │
├────────────────────┬──────────────────────────────────────────────────────┤   alternate   false     ✎  │
│ 📁 Hero sequence   │ 0ms          500ms         1000ms         1500ms     │   muted       false     ✎  │
│ ≡ Timeline      👁 │ ████████████████ Hero sequence ██████████████████ ∞ │   composition replace   ✎  │
│   ▾ Card in     👁 │   [▷ Card in ═══════════]                           │ ▾ Children default       │
│       x         👁 │   ◆──────────────────────◆                          │   duration  │  800     ✎ │
│       opacity   👁 │   ◆──────────────────────◆                          │ ▾ Tween (selected prop)  │
│   🏷 Cover          │                    🏷 Cover                         │   from / to / ease       │
│   ▸ Badge pop   👁 │                    [▷ Badge pop ═════════]          │                          │
└────────────────────┴──────────────────────────────────────────────────────┴──────────────────────────┘
```

### 4.2 Visual Design Language

- **Surface Palette**: Deep obsidian studio chrome (`#16171A` canvas rail, `#1E2024` panels, `#262930` elevated controls, `#323640` hairline dividers, `#E8EAEE` primary text, `#9BA2B0` secondary text, `#636A78` dimmed inherited rows).
- **Accent & Semantic Colors**:
  - Playhead: `#F25F5C` crisp 1.5 px vertical line with top triangle cap.
  - Timeline Segments: Harmonized categorical hues (sage green `#67C568`, sky cyan `#4EB8D4`, violet `#9D7CE8`, amber `#E8A849`, rose `#E86A8C`) with selected highlight ring and subtle `∞` loop badge.
  - Unsaved / Dirty Indicator: `#E8B949` amber dot next to modified objects and inspector rows (click to revert).
  - Keyframe Diamonds: Crisp 7×7 px rotated squares — hollow outline unselected, solid accent fill when selected, white border when primary.
  - Clamp Brackets: Bright amber/blue `[ ]` range overlay dimming out-of-range regions on the timeline.

### 4.3 Panels & Controls

1. **Menu Strip & Left Drawer**:
   - **Hide/Show** (`Cmd+;`), **Expand/Collapse Drawer**, **Docked/Floating Mode**, **Save Bar Toggle** (green dot = clean, amber badge = unsaved count, red dot = error), **Settings Toggle**, **Status Toggle**, **Objects List Toggle**.
   - **Save & Version Bar**: `SAVE` (`Cmd+S`), `REVERT`, Version Dropdown (`SAVED`, `V1`, `V2`, ...), `+` (snapshot current state as new version), Delete version button.
   - **Settings**: UI Scale (`75%..150%`, `-`, `+`, `Reset`), `Show stats` checkbox (toggles `MotionStatsHud`).
   - **Status**: Engine version, active compositor backend status, registered object counts.
   - **Objects List**: Collapsible folders for **Setters**, **Animations**, **Timelines**, **Layouts** with selection highlight and clickable dirty dots.

2. **Interactive Motion Timeline**:
   - **Transport Controls**: Go to Start (`|<`), Play/Pause (`Space`), Restart (`Shift+Space`), Clickable Playhead ms + Speed selector (`0.1×`, `0.25×`, `0.5×`, `1×`, `2×`, `4×`, `Shift+S`), Loop toggle (`Shift+L`), Clamp Range `[ ]` (`Shift+C`), Snap to Grid (`Shift+G`), Zoom slider (`Cmd+Wheel`), Fit to Width (`;`).
   - **Tree Sidebar**: Object title, Expand/Collapse All (`Cmd+Alt+E`), per-row Mute eye icon, dirty dot, collapsible child animations, named Labels (tag icon), and property sub-rows.
   - **Interactive Track Canvas**:
     - Click/drag ruler to scrub; `Cmd+drag` snaps to grid.
     - Drag segment bodies to shift `delay`/`time_position`; drag left/right edge handles to resize `duration`; `Shift+click` or `Cmd+A` multi-select.
     - Keyframe diamonds: click select, `Shift+click` / marquee drag multi-select, drag to move, `Alt+drag` to duplicate, double-click to seek playhead, `Cmd+C/V` copy/paste at playhead, `Backspace` delete.
     - Right-click context menu: Add Property, Copy Parameters, Paste Parameters, Expand/Collapse Row, Clamp to Segment, Go to Start, Go to End, Delete.

3. **Contextual Motion Inspector**:
   - **Target Folder**: Gizmo mode toggles (`Target`/`Pivot` `D`, `2D`/`3D` `E`), target selector display, animated property rows (keyframe diamond toggle, scrubbable numeric input, color swatch, value-type selector `auto`/`number`/`color`/`string`/`random`/`stagger`/`delete`), inline **Add Property** (`Shift+N`), per-row dirty dot revert.
   - **Parameters Folder**: All playback & timing fields (`id`, `duration`, `delay`, `ease` miniature curve button, `loop`, `loopDelay`, `alternate`, `muted`, `reversed`, `autoplay`, `playbackEase`, `playbackRate`, `frameRate`, `composition`, `time position`). Inherited rows render dimmed with a pencil override button; resetting reverts to inherited/default.
   - **Children Defaults Folder**: Shared defaults for timeline children.
   - **Tween Folder**: Selected property/keyframe details (`property`, `from`, `to`, `duration`, `delay`, `ease`, `composition`, `muted`).

4. **Dedicated Visual Editors**:
   - **Ease Curve Editor (`EaseCurveEditor`)**: Interactive 2D curve plot with grid, draggable tangent/stop/spring handles, `type` selector (`cubicBezier`, `spring`, `power`, `sine`, `expo`, `circ`, `back`, `elastic`, `bounce`, `linear`, `steps`, `irregular`), mode selector (`in`/`out`/`inOut`/`outIn` or `perceived`/`physics`), parameter sliders, 40-preset visual grid, live multi-property motion preview, and Rust/XAML code snippet copy.
   - **Stagger Editor (`StaggerEditor`)**: Live horizontal bar-graph distribution visualizer with `type` (`value`/`range`), `min`/`max`, `reversed`, `grid` (`auto`, `[cols, rows]`), `axis` (`x`/`y`/`z`), `from` (`first`/`center`/`last`/`random`/index), `start`, `ease`, `jitter`, `seed`.
   - **Random Editor (`RandomEditor`)**: Live seeded vertical bar distribution graph with `seed` (unseeded/numeric), `min`, `max`, `decimals`, `perTarget`.
   - **Scroll Trigger Editor (`ScrollTriggerEditor`)**: Interactive viewport/target scroll map with draggable green/red `C` (Container) and `T` (Target) enter/leave threshold markers, `axis` (`y`/`x`), `sync` mode, `repeat`, `debug` toggle.
   - **Transform Gizmo Overlay (`TransformGizmoOverlay`)**: Direct on-canvas X/Y/Z translation arrows, scale handles, rotation ring, center free-move handle, and pivot crosshair; `D` toggles Target/Pivot, `E` toggles 2D/3D, `Shift` constrains axis/angle, `Alt` scales uniformly, `Cmd` snaps (10 px, 0.1 scale, 15°). Every committed drag records keyframes at the playhead.

### 4.4 Keyboard Shortcuts

| Context | Shortcut | Action |
| --- | --- | --- |
| Playback | `Space` | Play / Pause |
| Playback | `Shift + Space` | Restart from start / clamp in-point |
| Playback | `Shift + S` | Toggle slow motion (`0.25×` ↔ `1×`) |
| Playback | `Shift + L` | Toggle loop |
| Playback | `Shift + C` | Clamp playback to selection / release clamp |
| Playback | `Left` / `Right` | Step 1 grid unit (`+Shift` 10×, `+Alt` 0.1×) |
| Playback | `Cmd/Ctrl + Shift + Left/Right` | Jump playhead to previous / next keyframe or segment edge |
| Timeline | `;` | Fit selection / full timeline to viewport width |
| Timeline | `Shift + G` | Toggle snap to grid |
| Timeline | `Shift + E` | Expand / collapse selected rows |
| Timeline | `Cmd/Ctrl + Alt + E` | Expand / collapse all rows |
| Timeline | `Cmd/Ctrl + A` | Select all segments in active timeline |
| Editing | `Shift + K` | Add keyframe at playhead |
| Editing | `Shift + N` | Focus Add Property input |
| Editing | `Cmd/Ctrl + C` / `V` | Copy / paste selected keyframes at playhead |
| Editing | `Cmd/Ctrl + Alt + C` / `V` | Copy / paste segment/tween parameters |
| Editing | `Backspace` / `Delete` | Delete selected keyframes, property, or child |
| Editing | `Cmd/Ctrl + Z` / `Shift + Z` | Undo / Redo |
| Editing | `Cmd/Ctrl + S` | Save edits to document source |
| Versions | `Shift + 0` | Switch to `SAVED` baseline |
| Versions | `Shift + 1..9` | Switch to version `V1`..`V9` |
| Versions | `Shift + V` / `Shift + Alt + V` | Next / previous version |
| Gizmo | `D` | Toggle Target / Pivot gizmo mode |
| Gizmo | `E` | Toggle 2D / 3D gizmo mode |
| Workspace | `Cmd/Ctrl + ;` | Show / hide Motion Editor |
| Workspace | `Cmd/Ctrl + -` / `+` / `0` | Decrease / increase / reset UI scale |
| Workspace | `Esc` | Close active popup or clear inner selection |

---

## 5. FerroUI Designer Studio Integration

Inside `ferroui-designer` (`DesignerWorkspace` & `Workspace.xaml`):

1. **Motion Mode & Dockable Panel**:
   - The Studio top chrome adds a **Motion** mode button alongside Design / Split / Source and integrates the reusable `MotionEditorWorkspace` directly into the Studio's live artboard and timeline workflow.
   - Existing `Style.Animations` programs, property transitions, and visual states automatically project into `MotionRegistry` on document load/edit via `MotionStudioBridge`, while edits in the Motion Editor write back cleanly as native XAML `Style.Animations` (or Rust `ferroui_motion` builder code for RSX documents) through `DesignerSession`'s transactional undo/redo pipeline.
2. **Compositor-Backed Artboard Preview**:
   - During playback and scrubbing in Designer Studio, visual targets bound to `ElementComposition::get_element_visual` run through `ferroui_motion::compositor` with live `AnimationController` synchronization, falling back gracefully to deterministic property sampling for non-compositor properties and headless screenshots.
3. **Artboard Transform Gizmo**:
   - When the Motion Editor's gizmo is active, `TransformGizmoOverlay` mounts cleanly over the artboard selection so dragging move/rotate/scale/pivot handles immediately updates the live preview and inserts/updates keyframes at the current playhead.
4. **Reusable Everywhere**:
   - Because `ferroui-motion-editor` depends only on `ferroui-base`, `ferroui-controls`, and `ferroui-motion` (NOT on `ferroui-designer`), any FerroUI application can drop `MotionEditorWorkspace::new(registry)` into its own window to visually author, scrub, version, and export compositor animations at runtime.

---

## 6. Verification & Screenshot Milestones

1. **Unit & Compositor Tests (`ferroui-motion`)**:
   - All easing curves (all 4 modes, Bezier root inversion, Steps, Irregular determinism, Perceived↔Physics spring equivalence, settling duration, stretch).
   - Timeline time-position resolution, defaults inheritance & override tracking, stagger (1D/2D grid/axis/from/jitter), seeded random, scroll triggers, FLIP layout, path motion, draggable physics, version stack & revert, and live `Compositor` compilation + `AnimationController` scrubbing tests.
2. **Reusable Editor & Visual Widget Tests (`ferroui-motion-editor`)**:
   - Session state, undo/redo, version switching, clipboard copy/paste, mute/clamp/zoom, keyboard shortcuts.
   - Headless Vello render tests capturing screenshots of:
     - Full reusable `MotionEditorWorkspace` (Objects list + Timeline + Inspector)
     - Interactive `EaseCurveEditor` (Bézier & Spring & 40-preset gallery)
     - `StaggerEditor`, `RandomEditor`, `ScrollTriggerEditor`, and `TransformGizmoOverlay`
3. **Designer Studio Integration & Render Verification (`ferroui-designer`)**:
   - Existing `ferroui-designer-animation` and `ferroui-designer` tests continue passing.
   - New integration tests verifying bidirectional `MotionStudioBridge` sync and capturing full FerroUI Designer Studio screenshots with the new Motion Editor active.
