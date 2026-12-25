# FerroUI Unreal Engine 5 Plugin (`FerroUI-UE5`)

Official Unreal Engine 5.3+ / 5.5+ plugin embedding FerroUI & ProGPU directly into Unreal's RDG / RHI pipeline (Issue #1731, Epic E4.5).

- **`FFerroUiSceneViewExtension`:** Hooks post-TSR / post-FSR4 / post-tonemap via RDG `FRHICommandList::EnqueueLambda` on DirectX 12 (Windows PC & Xbox Series X|S `XSX`), Vulkan, and Metal with zero extra GPU submissions.
- **`UFerroUiWidgetHost`:** Forwards Slate/UMG pointer, keyboard, gamepad, and 3D line-trace UV hits with exact `FERRO_INPUT_CONSUMED_*` arbitration.
- Pairs directly with `bindings/cpp/full/ferroui.hpp` and `bindings/cpp/ferroui_engine_host.hpp`.
