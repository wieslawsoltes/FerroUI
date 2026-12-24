# FerroUI Motion (`ferroui-motion`)

Compositor-backed motion engine for FerroUI built directly on `ferroui_base::rendering::composition`.

## Features

- **Compositor-First Execution**: Compiles property tracks, multi-stop keyframes, easing curves, and natural spring motion directly onto `Compositor` (`ScalarKeyFrameAnimation`, `Vector2KeyFrameAnimation`, `Vector3KeyFrameAnimation`, `Vector4KeyFrameAnimation`, `ColorKeyFrameAnimation`, `QuaternionKeyFrameAnimation`, `Spring*NaturalMotionAnimation`, `CompositionAnimationGroup`, `AnimationController`, and `CompositionScopedBatch`).
- **Complete Easing & Spring Library**: Cubic Bézier, multi-stop Linear, Power, Sine, Quad, Cubic, Quart, Quint, Expo, Circ, Back, Elastic, Bounce (all 4 modes: `In`, `Out`, `InOut`, `OutIn`), Steps, deterministic Irregular, and dual-mode Springs (Perceived `bounce`/`duration` and Physics `mass`/`stiffness`/`damping`/`velocity`), all implementing `IEasing`.
- **Timelines & Orchestration**: Hierarchical timelines with named labels, full time-position grammar (`+=`, `-=`, `<`, `<<`, `label+=N`, `stagger(...)`), inherited defaults with per-child override tracking, range clamping, muting, stretching, and additive/blend composition.
- **Stagger, Seeded Random & Scroll Triggers**: 1D/2D grid staggers with ease/jitter/origin, deterministic SplitMix64 random distributions, and threshold-based `ScrollTrigger` playback syncing.
- **Interactive Modules**: FLIP `LayoutAnimator`, `MotionScope` (with reduced-motion support), `Animatable<T>`, `PathMotion` / `DrawablePath` / `MorphPath`, `MotionDraggable`, named `MotionSetter` poses, `MotionRegistry` with version stack (`SAVED`, `V1`, `V2`, ...) and surgical revert, plus Rust & XAML code generation.
