# FerroUI Unity Package (`com.ferroui.unity`)

Official Unity 2022.3+ / Unity 6 UPM package integrating FerroUI & ProGPU into URP and HDRP pipelines (Issue #1731, Epic E4.5).

- **Native Graphics Interop:** Shares `IUnityGraphicsD3D12v7`, `IUnityGraphicsVulkan`, or `IUnityGraphicsMetal` device/command queues via `ferro_view_create_external_*` + `ferro_view_render_*`.
- **Render Pass Timing:** Defaults to `AfterRenderingPostProcessing` for native-resolution 4K HUD clarity over FSR 4.1.2 / DLSS / TAAU upscaled 3D frames, with optional `FrameGenHudLessOverlay` and `BeforeUpscalingDiegetic` passes.
- **C# Bindings:** Pairs directly with `bindings/csharp/full/FerroUI.cs` and `bindings/csharp/FerroUiEngineHost.cs` (IL2CPP & NativeAOT compatible).
