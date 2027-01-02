# FerroUI desktop composition

The FerroUI compositor mode combines the desktop and independent native Wayland windows in one retained FerroUI visual tree. Smithay implements the child Wayland display, xdg-shell roles and seat. FerroUI owns client placement, stacking, workspaces, hit testing and composition. The Graphite presenter sends the finished output to a host window. In the dedicated login, Sway supplies the physical seat, fullscreen output window and secure lock surface.

## Run it

Start a composited desktop in a window on your existing Wayland or X11 desktop. The shell prints its child socket name when ready. Supply an unused name to make it easy to connect an independent client. The socket lives in your existing `XDG_RUNTIME_DIR`.

```sh
samples/LinuxDesktop/build.sh run -- --compositor=ferro --socket=ferro-lab
```

In another terminal, connect applications to the new display.

```sh
env -u WAYLAND_SOCKET -u DISPLAY -u SWAYSOCK WAYLAND_DISPLAY=ferro-lab foot
env -u WAYLAND_SOCKET -u DISPLAY -u SWAYSOCK WAYLAND_DISPLAY=ferro-lab GDK_BACKEND=wayland gtk3-demo
```

The shell launcher uses a GIO launch context with the child display. Directly spawned applications receive their own environment. Existing single-instance applications on a shared D-Bus session can still route activation to a running instance. For a separate activation bus and the login keybindings, install the sample and run `ferro-desktop-wayland --ferro --nested`. To use the dedicated login, select **Ferro Desktop (FerroUI Compositor)** in the display manager. The supervisor sends the child display to D-Bus-activated applications in this session. It also routes **Super+Return** to a terminal inside the composed desktop.

## What gets composed

| Stage | Implementation |
| --- | --- |
| Client commit | The protocol worker reads ARGB8888 / XRGB8888 shared-memory buffers into owned premultiplied BGRA snapshots, and imports `zwp_linux_dmabuf_v1` client buffers (advertising KMS primary-plane `IN_FORMATS` modifiers, retaining duplicated PRIME fds for zero-copy direct scanout alongside linear-mapped/fallback pixels, and deferring DMA-BUF `wl_buffer.release` until the replacing scene completes presentation). Surface opacity tracks both opaque pixel formats and `wl_surface.set_opaque_region`. |
| Surface tree | Toplevels, synchronized subsurfaces and popups retain their protocol order and positioning. Hidden workspaces and minimized windows stay in the window model. Only visible surfaces enter the output scene. |
| FerroUI visuals & direct scanout | Each client surface has a retained `CompositionSurfaceVisual` and `CompositionDrawingSurface`. When running directly on DRM/KMS (`--platform=drm`), `DirectScanoutPlanner` bypasses FerroUI composition whenever a single fullscreen opaque client matches both logical output geometry and physical KMS mode resolution (including native HiDPI 2x buffers) with no shell overlay visible—scanning out `zwp_linux_dmabuf_v1` buffers zero-copy (`DRM_MODE_ATOMIC_TEST_ONLY` gated) or SHM buffers directly into mapped KMS primary slots, and falling back instantly on any shell overlay or atomic rejection. |
| Hardware cursor | Wayland client cursor requests (`wl_pointer.set_cursor` custom surfaces/hotspots and `wp_cursor_shape_manager_v1` named shapes) are forwarded both to the host `ClientPlane` and directly to `DrmHardwareCursorController` on DRM/KMS outputs (preserving low-latency cursor motion and shape changes even during fullscreen direct scanout). |
| Presentation | The UI dispatcher coalesces commits. The renderer reports completion of the FerroUI composition batch (or KMS direct-scanout flip) to the protocol worker, which completes the matching Wayland frame callbacks and releases superseded DMA-BUF buffers. Skia Vulkan, `--features graphite-vulkan`, `--features progpu`, `--features progpu-rust`, and `--software` are selectable. |
| Shell | The wallpaper sits below the clients. The taskbar, Dock, menus, launcher and passive notification banners sit above them. Fullscreen clients hide edge panels automatically; `--kiosk` locks down panels, wallpaper shortcuts, notifications, and shell hotkeys completely. Appearance changes keep the client connections and visual layer alive. |

The input seat targets the topmost eligible client surface, including its popups and subsurfaces, forwarding mouse, keyboard, and native `wl_touch` multi-touch events. On a native Wayland host, the seat receives the parent’s current XKB map, layout group, modifier state and evdev codes. The X11-hosted preview uses the default evdev layout. Child applications exchange clipboard selections over the private display. Use **Alt+primary drag** to move and **Alt+secondary drag** to resize a client. The task overview exposes activate, close, minimize, maximize, restore, snap, fullscreen and workspace operations. **Super+1–9** switches to an existing workspace and **Super+Shift+1–9** moves the focused client. **Super+Left/Right**, **Super+Up/Down** and **Super+F** control snap, maximize/minimize and fullscreen. A windowed host may reserve system shortcuts. Its shell controls provide the same operations. With a child focused, its own shortcuts, including Ctrl+W, go to that application.

The same GTK and Qt windows stay mapped as the compositor switches between Windows, macOS and Material profiles, continuing to receive keyboard input and repaint their buffers.

## WinUI appearance

Open Appearance in the Windows profile to select Light, Dark, High Contrast or Compact density. The shell installs FerroUI’s compiled WinUI theme, including the control dictionaries merged by [WinUIControls.xaml](../../src/FerroUI.Themes.WinUI/Controls/WinUIControls.xaml). Controls resolve semantic brushes, flyout materials and elevation from the active resources. Microsoft’s Windows App SDK hosts the Windows-specific WinUI runtime and interop APIs. Linux uses the FerroUI implementations. macOS and Material remain independent profiles. GTK and Qt clients draw their content and client-side decorations with their own toolkits. See [appearance profiles and extension points](APPEARANCE.md).

In the composed scene, WinUI acrylic flyouts sample the actual native GTK and Qt surfaces beneath them in the same output.

## Shell motion

Start and Windows system flyouts rise 14 DIPs over 155 ms. Spotlight and macOS system panels fade in over 105 ms. Material sheets enter from their anchored edge over 200 ms. Top shades descend 28 DIPs, and bottom sheets rise by the same distance. These are finite compositor key frames. Animating `Translation.Y` preserves the elevation in `Translation.Z`. The input target becomes available as soon as the sheet opens, and closing it immediately restores the underlying target. The shell skips entry motion in Windows High Contrast and when the active theme or platform disables animations.

### Wallpaper reuse on the composed output

The private compositor caches the static wallpaper in an output-scale FerroUI bitmap layer. Client damage and acrylic sampling can reuse that layer. The cache follows the output scale and extent. Delegated Wayland sessions already put the wallpaper on a separate surface.

Two alternating pairs of local Graphite development builds ran `tests/wayland-session.sh --ferro` with `FERRO_TEST_BENCHMARK=1` on the same 1280 × 800 headless Mesa software Vulkan output. Each run opened and closed Start ten times after two warm-up cycles, with independent GTK and Qt clients visible.

| Median command-to-captured-frame latency | Direct vector drawing | Cached wallpaper |
| --- | ---: | ---: |
| Open, first run | 329.1 ms | 231.0 ms |
| Open, second run | 348.4 ms | 235.5 ms |
| Close, first run | 164.6 ms | 163.5 ms |
| Close, second run | 168.8 ms | 134.2 ms |

Across 20 opens per configuration, the median fell from 339.7 ms to 234.5 ms. The measurement includes process startup, D-Bus, shell motion, composition and the screenshot observer. All four runs recorded zero shell CPU ticks during the five-second idle sample. The same 1,050 × 500 wallpaper crop matched pixel-for-pixel in both pairs.

## Live window previews

Open the window overview with **Super+Tab** in the composed session. Task View, Mission Control and Recents show each visible client from the same retained visual tree that presents it on the desktop. A toplevel has a container positioned at its xdg window geometry. Its surface, synchronized children and popups retain their local positions and stacking order. Popups can extend beyond that geometry on the desktop.

Each overview thumbnail binds a FerroUI `CompositionVisualSurface` to the client container. A uniformly scaled surface brush shows the window in its natural proportions, including portions obscured by other windows. The overview creates these brushes only while mounted. A client buffer update feeds both views through the existing drawing surface. The shell uses an icon for minimized clients and for clients owned by a separate compositor.

The overview hides the client plane at its presentation parent. The underlying windows and their Wayland buffers stay attached. Task View puts the workspace strip below its window cards. Mission Control puts Spaces above the cards. Both strips draw workspace outlines from the positions of the mapped windows. Android Recents lays out tasks horizontally in activation order. Select a preview to return to its window, or open More for the window commands.

The integration test checks both relocated swatches and a new GTK buffer delivered while the overview holds keyboard focus across Windows Task View, macOS Mission Control, and Android Recents.

## Embedded DRM/KMS and Kiosk Mode

Ferro Desktop can run standalone directly on a Linux KMS console without Sway, Xorg, or any outer Wayland compositor:

```sh
samples/LinuxDesktop/build.sh --progpu-rust
samples/LinuxDesktop/session/ferro-desktop-drm \
  --card=/dev/dri/card0 --mode=1920x1080 --hw-cursor=touch-hide --vrr \
  --kiosk --kiosk-app="my-hmi-client --fullscreen" --kiosk-restart
```

When `--platform=drm` is active:
- `ProGpuDrmOutput` (with `--renderer=progpu-rust` or `--renderer=progpu`), `VulkanDrmOutput`, or `DrmOutput` drives the physical connector via atomic KMS (`--atomic` / `--no-atomic`), hardware cursor planes (`--hw-cursor=auto|on|touch-hide|off`), display rotation (`--orientation=0|90|180|270`), and optional VRR (`--vrr`).
- `--kiosk` strips all shell panels, desktop shortcuts, notification banners, and shell hotkeys, while `--kiosk-app=CMD` starts the application bound directly to the private `WAYLAND_DISPLAY` socket, optionally restarts it on crash (`--kiosk-restart`), and sends graceful `SIGTERM` (with `SIGKILL` fallback) on `SIGINT`/`SIGTERM` or session exit.

## Scope

The child compositor exposes one logical output (with configurable integer HiDPI scaling), native xdg-shell clients, `wl_touch` multi-touch, shared-memory and `zwp_linux_dmabuf_v1` buffer import (with deferred release), `wp_cursor_shape_manager_v1` and surface cursor forwarding (including DRM hardware cursor planes), and fullscreen DRM/KMS primary-plane direct scanout. Multi-output KMS cloning/spanning, Xwayland, tablet seats, and a child screen-capture portal remain outside this mode; the Sway-managed login remains available for native multi-output management, Xwayland, and portal integration. See [Wayland sessions](WAYLAND.md).

The integration tests use Sway’s headless backend, GTK 3, PyQt5/Qt Wayland, Pillow, Weston clients, grim, wtype, jq, ImageMagick, a C compiler, libwayland development files and wayland-scanner. The pointer fixture uses the wlr protocol XML from the Cargo registry or the installed wlr-protocols package. Run the tests with a Graphite development build.

```sh
samples/LinuxDesktop/build.sh build --profile dev
samples/LinuxDesktop/tests/ferro-compositor.sh target/debug/ferro-desktop /tmp/ferro-compositor
FERRO_TEST_BENCHMARK=1 samples/LinuxDesktop/tests/wayland-session.sh --ferro target/debug/ferro-desktop /tmp/ferro-composed-login
```

## Launch the WinUI Control Gallery

The existing Linux `control-catalog-desktop` sample can be installed as a separate application. Supply its executable as the installer’s optional second argument.

```sh
cargo build --release --locked -p control-catalog-desktop
sudo samples/LinuxDesktop/session/install.sh target/release/ferro-desktop target/release/control-catalog-desktop
```

Open Start and search for **FerroUI WinUI Gallery**. The desktop entry selects the catalog’s WinUI theme and native Wayland shared-memory presentation. The shell passes its child display to the launched process and composes the catalog’s buffers into the desktop scene. Controls inside that window belong to the catalog.

To reproduce the gallery capture, point the compositor test at both built executables. The test drives the production launcher, verifies the private socket and checks the stable external catalog on the parent output.

```sh
FERRO_TEST_CATALOG=target/release/control-catalog-desktop \
  samples/LinuxDesktop/tests/ferro-compositor.sh target/release/ferro-desktop /tmp/ferro-catalog-captures
```
