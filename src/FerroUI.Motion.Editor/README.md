# FerroUI Motion Editor (`ferroui-motion-editor`)

Fully reusable native FerroUI visual motion editor built on `ferroui-motion` and `ferroui-controls`.
Embed `MotionEditorWorkspace` inside FerroUI Designer Studio or directly inside any FerroUI application.

## Components

- `MotionEditorWorkspace`: Complete docked/floating workspace with collapsible Menu Strip, Save/Version bar (`SAVED`, `V1`, `V2`, ...), Objects drawer (`Setters`, `Animations`, `Timelines`, `Layouts`), hierarchical Timeline, and contextual Inspector.
- `MotionTimelineCanvas`: Custom-rendered ruler, red playhead, color-coded draggable/resizable segments, named labels, keyframe diamonds, marquee selection, and clamp brackets.
- `EaseEditorPanel` & `EaseCurveCanvas`: Interactive curve editor for Bézier, dual-mode Spring (Perceived & Physics), Power, Sine, Quad, Cubic, Quart, Quint, Expo, Circ, Back, Elastic, Bounce, multi-stop Linear, Steps, and Irregular curves, plus 44-preset visual gallery, live motion preview, and Rust/XAML code export.
- `StaggerEditorPanel`, `RandomEditorPanel`, `ScrollEditorPanel`: Dedicated interactive visual editors with live distribution charts and draggable viewport/target threshold pins.
- `TransformGizmoOverlay`: Interactive 2D/3D move/scale/rotate/pivot gizmo overlay.
- `MotionStatsHud`: Compact live FPS and active compositor tweens HUD.
