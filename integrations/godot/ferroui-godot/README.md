# FerroUI Godot 4 GDExtension (`ferroui-godot`)

Official Godot 4.3+ GDExtension plugin sharing Godot's `RenderingDevice` native handles (`get_driver_resource`) directly with FerroUI's windowless engine host (Issue #1731, Epic E4.5).

- Zero-copy Vulkan, DirectX 12, and Metal command-buffer HUD recording (`FerroUiOverlayNode`).
- Input arbitration returning exact consumed status for Godot `_input()` / `Viewport::set_input_as_handled()`.
- Diegetic 3D raycast UV forwarding (`forward_diegetic_uv`).
