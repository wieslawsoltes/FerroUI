# FerroUI Motion & Motion Editor

FerroUI provides a compositor-backed motion runtime (`ferroui-motion`) and a fully reusable native visual motion editor (`ferroui-motion-editor`), integrated directly into FerroUI Designer Studio.

## Architecture

1. **`ferroui-motion` (`src/FerroUI.Motion`)**:
   - Compiles property tracks, multi-stop keyframes, curves, and spring physics directly onto `ferroui_base::rendering::composition` (`KeyFrameAnimation`, `Spring*NaturalMotionAnimation`, `AnimationController`, `CompositionVisual` subchannels, and `IEasing`).
   - Supports 44 built-in easing presets (`cubicBezier`, `spring` in Perceived & Physics modes, `power`, `sine`, `quad`, `cubic`, `quart`, `quint`, `expo`, `circ`, `back`, `elastic`, `bounce` across all 4 modes `in`/`out`/`inOut`/`outIn`, multi-stop `linear`, `steps`, and seeded `irregular`).
   - Includes hierarchical `MotionTimeline` with labels and time-position expressions (`+=`, `-=`, `<`, `<<`, `label+=N`, `stagger(...)`), inherited defaults with per-child overrides, range clamping, muting, additive `Blend` composition, `StaggerSpec` (1D & 2D grid), deterministic `RandomSpec`, `ScrollTrigger`, FLIP `LayoutAnimator`, `MotionScope`, `Animatable`, `PathMotion` / `DrawablePath` / `MorphPath`, `MotionDraggable`, `MotionSetter`, named version snapshots (`SAVED`, `V1`, `V2`, ...), and Rust/XAML code generation.

2. **`ferroui-motion-editor` (`src/FerroUI.Motion.Editor`)**:
   - Standalone, embeddable native FerroUI controls usable inside Designer Studio or directly inside any FerroUI application.
   - Includes `MotionEditorWorkspace` (collapsible Menu Strip, Save/Version bar, grouped Objects drawer, interactive Timeline canvas, contextual Inspector), `EaseEditorPanel`, `StaggerEditorPanel`, `RandomEditorPanel`, `ScrollEditorPanel`, `TransformGizmoOverlay`, and `MotionStatsHud`.

3. **FerroUI Designer Studio Integration (`src/FerroUI.Designer`)**:
   - Toggle **Motion** in the Designer Studio top bar to inspect and author document animations on the compositor motion timeline, with automatic projection of XAML `Style.Animations` and named controls.

See the complete architecture and interaction specification in [motion-editor-spec.md](../designer/motion-editor-spec.md).

## Visual Overview

### Reusable Motion Editor Workspace
![Motion Editor Workspace](../designer/images/motion-editor-workspace.png)

### Ease & Spring Studio (44 Presets + Interactive Curve + Code Export)
![Ease & Spring Studio](../designer/images/motion-editor-ease-studio.png)

### Stagger, Random & Scroll Trigger Visual Editors
![Visual Editors](../designer/images/motion-editor-visual-tools.png)

### Integrated inside FerroUI Designer Studio
![Designer Studio Motion Editor](../designer/images/studio-motion-editor.png)
