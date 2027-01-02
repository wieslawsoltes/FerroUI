//! An independent Wayland client verifies protocol ordering, client-owned
//! padded pixels, frame throttling and window state across desktop changes.
use super::{CursorState, Input, Scene, Server, ServerConfig};
use smithay::input::keyboard::xkb;
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::{
        fd::AsFd,
        unix::{fs::DirBuilderExt, net::UnixStream},
    },
    process::Command,
    sync::mpsc,
    time::{Duration, Instant},
};
use wayland_client::{
    delegate_noop,
    globals::{registry_queue_init, GlobalListContents},
    protocol::{
        wl_buffer, wl_callback, wl_compositor, wl_keyboard, wl_output, wl_pointer, wl_registry,
        wl_seat, wl_shm, wl_shm_pool, wl_surface, wl_touch,
    },
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1,
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1, zwp_linux_dmabuf_v1,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Default)]
struct Client {
    configured: bool,
    frames: usize,
    released: usize,
    size: (i32, i32),
    closed: bool,
    keymap_count: usize,
    keyboard: Option<xkb::State>,
    typed: String,
    pointer_enter_serial: Option<u32>,
    output_scale: Option<i32>,
    touch_downs: Vec<(i32, f64, f64)>,
    touch_motions: Vec<(i32, f64, f64)>,
    touch_ups: Vec<i32>,
    touch_frames: usize,
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wp_cursor_shape_manager_v1::WpCursorShapeManagerV1);
delegate_noop!(Client: ignore wp_cursor_shape_device_v1::WpCursorShapeDeviceV1);
delegate_noop!(Client: ignore zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1);
delegate_noop!(Client: ignore zwp_linux_buffer_params_v1::ZwpLinuxBufferParamsV1);
impl Dispatch<wl_output::WlOutput, ()> for Client {
    fn event(
        client: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Scale { factor } = event {
            client.output_scale = Some(factor);
        }
    }
}
impl Dispatch<wl_touch::WlTouch, ()> for Client {
    fn event(
        client: &mut Self,
        _: &wl_touch::WlTouch,
        event: wl_touch::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_touch::Event::Down { id, x, y, .. } => client.touch_downs.push((id, x, y)),
            wl_touch::Event::Motion { id, x, y, .. } => client.touch_motions.push((id, x, y)),
            wl_touch::Event::Up { id, .. } => client.touch_ups.push(id),
            wl_touch::Event::Frame => client.touch_frames += 1,
            _ => {}
        }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for Client {
    fn event(
        client: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Enter { serial, .. } = event {
            client.pointer_enter_serial = Some(serial);
        }
    }
}
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Client {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<wl_buffer::WlBuffer, ()> for Client {
    fn event(
        client: &mut Self,
        _: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, wl_buffer::Event::Release) {
            client.released += 1;
        }
    }
}
delegate_noop!(Client: ignore wl_seat::WlSeat);
impl Dispatch<wl_keyboard::WlKeyboard, ()> for Client {
    fn event(
        client: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap { fd, .. } => {
                let mut text = String::new();
                File::from(fd).read_to_string(&mut text).unwrap();
                let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
                let map = xkb::Keymap::new_from_string(
                    &ctx,
                    text.trim_end_matches(char::from(0)).to_owned(),
                    xkb::KEYMAP_FORMAT_TEXT_V1,
                    xkb::KEYMAP_COMPILE_NO_FLAGS,
                )
                .unwrap();
                client.keyboard = Some(xkb::State::new(&map));
                client.keymap_count += 1;
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                client.keyboard.as_mut().unwrap().update_mask(
                    mods_depressed,
                    mods_latched,
                    mods_locked,
                    0,
                    0,
                    group,
                );
            }
            wl_keyboard::Event::Key { key, state, .. }
                if state == wayland_client::WEnum::Value(wl_keyboard::KeyState::Pressed) =>
            {
                client.typed.push_str(
                    &client
                        .keyboard
                        .as_ref()
                        .unwrap()
                        .key_get_utf8((key + 8).into()),
                );
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for Client {
    fn event(
        client: &mut Self,
        _: &wl_callback::WlCallback,
        event: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, wl_callback::Event::Done { .. }) {
            client.frames += 1;
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
    fn event(
        client: &mut Self,
        surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            surface.ack_configure(serial);
            client.configured = true;
        }
    }
}
impl Dispatch<xdg_toplevel::XdgToplevel, ()> for Client {
    fn event(
        client: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } => client.size = (width, height),
            xdg_toplevel::Event::Close => client.closed = true,
            _ => {}
        }
    }
}

fn snapshot(
    server: &Server,
    wake: &mpsc::Receiver<()>,
    accept: impl Fn(&Scene) -> bool,
) -> std::sync::Arc<Scene> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let scene = server.snapshot();
        if accept(&scene) {
            return scene;
        }
        wake.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("compositor scene");
    }
}

#[test]
fn commit_present_and_switch_workspace() {
    const CHILD: &str = "FERRO_PRIVATE_PROTOCOL_TEST";
    if std::env::var_os(CHILD).is_none() {
        let dir = std::env::temp_dir().join(format!(
            "ferro-wltest-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "compositor_server::tests::commit_present_and_switch_workspace",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("XDG_RUNTIME_DIR", &dir)
            .status()
            .unwrap();
        fs::remove_dir(&dir).unwrap();
        assert!(status.success());
        return;
    }

    let dir = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
    let (tx, wake) = mpsc::channel();
    let server = Server::start(640, 480, Some("ferro-test"), move || {
        let _ = tx.send(());
    })
    .unwrap();
    assert!(Server::start(640, 480, Some("ferro-test"), || {}).is_err());
    let conn =
        Connection::from_socket(UnixStream::connect(dir.join(server.socket_name())).unwrap())
            .unwrap();
    let (globals, mut queue) = registry_queue_init::<Client>(&conn).unwrap();
    let list = globals.contents().clone_list();
    assert!(
        list.iter().any(|g| g.interface == "zwp_linux_dmabuf_v1"),
        "embedded Wayland server must advertise zwp_linux_dmabuf_v1"
    );
    assert!(
        list.iter().any(|g| g.interface == "wp_cursor_shape_manager_v1"),
        "embedded Wayland server must advertise wp_cursor_shape_manager_v1"
    );
    let handle = queue.handle();
    let compositor: wl_compositor::WlCompositor = globals.bind(&handle, 1..=4, ()).unwrap();
    let shm: wl_shm::WlShm = globals.bind(&handle, 1..=1, ()).unwrap();
    let dmabuf_global: zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1 =
        globals.bind(&handle, 2..=4, ()).unwrap();
    let cursor_shape_mgr: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1 =
        globals.bind(&handle, 1..=1, ()).unwrap();
    let shell: xdg_wm_base::XdgWmBase = globals.bind(&handle, 1..=3, ()).unwrap();
    let seat: wl_seat::WlSeat = globals.bind(&handle, 1..=7, ()).unwrap();
    let _kbd = seat.get_keyboard(&handle, ());
    let pointer = seat.get_pointer(&handle, ());
    let _touch = seat.get_touch(&handle, ());
    let cursor_shape_dev = cursor_shape_mgr.get_pointer(&pointer, &handle, ());
    let surface = compositor.create_surface(&handle, ());
    let role = shell.get_xdg_surface(&surface, &handle, ());
    let top = role.get_toplevel(&handle, ());
    top.set_title("Native test window".into());
    surface.commit();
    let mut client = Client::default();
    queue.roundtrip(&mut client).unwrap();
    assert!(client.configured);

    let path = dir.join("pool");
    let mut file = File::options()
        .create_new(true)
        .write(true)
        .read(true)
        .open(&path)
        .unwrap();
    fs::remove_file(path).unwrap();
    // Two rows of three XRGB pixels, each with a four-byte unused stride tail.
    let src = 0x00112233_u32.to_ne_bytes();
    file.write_all(&[src, src, src, [0x77; 4], src, src, src, [0x88; 4]].concat())
        .unwrap();
    let pool = shm.create_pool(file.as_fd(), 32, &handle, ());
    let buffer = pool.create_buffer(0, 3, 2, 16, wl_shm::Format::Xrgb8888, &handle, ());
    surface.attach(Some(&buffer), 0, 0);
    surface.damage(0, 0, 3, 2);
    surface.frame(&handle, ());
    surface.commit();
    queue.roundtrip(&mut client).unwrap();
    let shown = snapshot(&server, &wake, |s| s.surfaces.len() == 1);
    assert!(shown.surfaces[0].opaque);
    assert_eq!(
        shown.surfaces[0].pixels.bytes,
        [0x33, 0x22, 0x11, 0xff].repeat(6)
    );
    assert_eq!(client.released, 1);
    assert_eq!(client.frames, 0);

    // Move pointer into the mapped surface and verify client cursor forwarding (hidden,
    // custom surface, and wp_cursor_shape_manager_v1 named shape).
    let hit_x = f64::from(shown.surfaces[0].x) + 1.0;
    let hit_y = f64::from(shown.surfaces[0].y) + 1.0;
    server.send(Input::Motion {
        x: hit_x,
        y: hit_y,
        time: 10,
    });
    queue.roundtrip(&mut client).unwrap();
    let enter_serial = client
        .pointer_enter_serial
        .expect("pointer enter event delivered to client");
    pointer.set_cursor(enter_serial, None, 0, 0);
    queue.roundtrip(&mut client).unwrap();
    let hidden_cursor = snapshot(&server, &wake, |s| matches!(s.cursor, CursorState::Hidden));
    assert!(matches!(hidden_cursor.cursor, CursorState::Hidden));

    cursor_shape_dev.set_shape(enter_serial, wp_cursor_shape_device_v1::Shape::Pointer);
    queue.roundtrip(&mut client).unwrap();
    let named_cursor = snapshot(&server, &wake, |s| {
        matches!(&s.cursor, CursorState::Named(name) if name == "pointer")
    });
    assert!(matches!(&named_cursor.cursor, CursorState::Named(name) if name == "pointer"));

    let cursor_surface = compositor.create_surface(&handle, ());
    let cursor_buf = pool.create_buffer(0, 2, 2, 16, wl_shm::Format::Xrgb8888, &handle, ());
    cursor_surface.attach(Some(&cursor_buf), 0, 0);
    cursor_surface.commit();
    pointer.set_cursor(enter_serial, Some(&cursor_surface), 1, 1);
    queue.roundtrip(&mut client).unwrap();
    let custom_cursor = snapshot(&server, &wake, |s| {
        matches!(
            s.cursor,
            CursorState::Surface {
                hotspot_x: 1,
                hotspot_y: 1,
                ..
            }
        )
    });
    if let CursorState::Surface {
        pixels,
        hotspot_x,
        hotspot_y,
    } = &custom_cursor.cursor
    {
        assert_eq!((pixels.width, pixels.height), (2, 2));
        assert_eq!((*hotspot_x, *hotspot_y), (1, 1));
    } else {
        panic!("expected custom cursor surface in compositor scene");
    }

    // Native wl_touch delivery into the mapped surface.
    server.send(Input::TouchDown {
        id: 0,
        x: hit_x,
        y: hit_y,
        time: 20,
    });
    server.send(Input::TouchMotion {
        id: 0,
        x: hit_x + 1.0,
        y: hit_y + 0.5,
        time: 25,
    });
    server.send(Input::TouchUp { id: 0, time: 30 });
    queue.roundtrip(&mut client).unwrap();
    assert_eq!(client.touch_downs, vec![(0, 1.0, 1.0)]);
    assert_eq!(client.touch_motions, vec![(0, 2.0, 1.5)]);
    assert_eq!(client.touch_ups, vec![0]);
    assert_eq!(client.touch_frames, 3);

    // zwp_linux_dmabuf_v1 zero-copy buffer import + deferred wl_buffer.release() until Presented.
    let dmabuf_path1 = dir.join("dmabuf1");
    let mut dma_file1 = File::options()
        .create_new(true)
        .write(true)
        .read(true)
        .open(&dmabuf_path1)
        .unwrap();
    fs::remove_file(dmabuf_path1).unwrap();
    let px1 = 0x00445566_u32.to_ne_bytes();
    dma_file1
        .write_all(&[px1, px1, px1, [0; 4], px1, px1, px1, [0; 4]].concat())
        .unwrap();
    let params1 = dmabuf_global.create_params(&handle, ());
    params1.add(dma_file1.as_fd(), 0, 0, 16, 0, 0);
    let dma_buf1 = params1.create_immed(
        3,
        2,
        0x3432_5258, // DRM_FORMAT_XRGB8888
        zwp_linux_buffer_params_v1::Flags::empty(),
        &handle,
        (),
    );
    let released_before_dma = client.released;
    surface.attach(Some(&dma_buf1), 0, 0);
    surface.commit();
    queue.roundtrip(&mut client).unwrap();
    let dma_scene1 = snapshot(&server, &wake, |s| {
        s.surfaces.first().and_then(|sf| sf.dmabuf.as_ref()).is_some()
    });
    let dmabuf1_meta = dma_scene1.surfaces[0]
        .dmabuf
        .as_ref()
        .expect("dmabuf surface metadata");
    assert_eq!((dmabuf1_meta.width, dmabuf1_meta.height), (3, 2));
    assert_eq!(dmabuf1_meta.stride, 16);
    assert_eq!(dmabuf1_meta.drm_format, 0x3432_5258);
    assert_eq!(dmabuf1_meta.modifier, 0);
    assert_eq!(
        dma_scene1.surfaces[0].pixels.bytes,
        [0x66, 0x55, 0x44, 0xff].repeat(6)
    );
    // DMA-BUF #1 must remain held (not immediately released!) while visible on screen.
    assert_eq!(client.released, released_before_dma);

    // Replace DMA-BUF #1 with DMA-BUF #2: DMA-BUF #1 must wait until scene 2 is Presented.
    let dmabuf_path2 = dir.join("dmabuf2");
    let mut dma_file2 = File::options()
        .create_new(true)
        .write(true)
        .read(true)
        .open(&dmabuf_path2)
        .unwrap();
    fs::remove_file(dmabuf_path2).unwrap();
    let px2 = 0x00778899_u32.to_ne_bytes();
    dma_file2
        .write_all(&[px2, px2, px2, [0; 4], px2, px2, px2, [0; 4]].concat())
        .unwrap();
    let params2 = dmabuf_global.create_params(&handle, ());
    params2.add(dma_file2.as_fd(), 0, 0, 16, 0, 0);
    let dma_buf2 = params2.create_immed(
        3,
        2,
        0x3432_5258,
        zwp_linux_buffer_params_v1::Flags::empty(),
        &handle,
        (),
    );
    surface.attach(Some(&dma_buf2), 0, 0);
    surface.commit();
    queue.roundtrip(&mut client).unwrap();
    let dma_scene2 = snapshot(&server, &wake, |s| s.serial > dma_scene1.serial);
    queue.roundtrip(&mut client).unwrap();
    assert_eq!(
        client.released, released_before_dma,
        "previous DMA-BUF must not be released before replacing frame presents"
    );
    // Present scene 2 (simulating KMS page-flip completion): DMA-BUF #1 is now released!
    server.send(Input::Presented(dma_scene2.serial));
    queue.roundtrip(&mut client).unwrap();
    assert_eq!(
        client.released,
        released_before_dma + 1,
        "previous DMA-BUF must release once replacing scene completes presentation"
    );

    // Re-attach the SHM buffer and verify frame callback throttling & workspace switching.
    let frames_before = client.frames;
    surface.attach(Some(&buffer), 0, 0);
    surface.frame(&handle, ());
    surface.commit();
    queue.roundtrip(&mut client).unwrap();
    let shown_after_dma = snapshot(&server, &wake, |s| {
        s.serial > dma_scene2.serial && s.surfaces.len() == 1 && s.surfaces[0].dmabuf.is_none()
    });
    assert_eq!(client.frames, frames_before);

    let id = shown_after_dma.windows[0].id;
    assert!(shown_after_dma.windows[0].last_activation > 0);
    // Parent uses German layout and holds Shift before the child gained focus.
    // The same physical key then arrives without Shift, without a second map.
    let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let map = xkb::Keymap::new_from_names(
        &ctx,
        "evdev",
        "pc105",
        "de",
        "",
        None,
        xkb::KEYMAP_COMPILE_NO_FLAGS,
    )
    .unwrap();
    let shift = 1 << map.mod_get_index(xkb::MOD_NAME_SHIFT);
    let serialized: std::sync::Arc<str> = map.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1).into();
    let previous_maps = client.keymap_count;
    for depressed in [shift, 0] {
        for pressed in [true, false] {
            server.send(Input::WaylandKey {
                event: ferroui_wayland::WaylandKeyEvent {
                    code: 21,
                    keymap: Some(serialized.clone()),
                    modifiers: ferroui_wayland::WaylandKeyModifiers {
                        depressed,
                        latched: 0,
                        locked: 0,
                        group: 0,
                    },
                    repeat: false,
                },
                pressed,
                time: 42,
            });
        }
    }
    server.send(Input::MoveToWorkspace { id, workspace: 1 });
    let hidden = snapshot(&server, &wake, |s| {
        s.surfaces.is_empty() && s.windows[0].workspace == 1
    });
    server.send(Input::Presented(hidden.serial));
    server.send(Input::AddWorkspace);
    snapshot(&server, &wake, |s| s.current_workspace == 4);
    queue.roundtrip(&mut client).unwrap();
    assert_eq!(client.frames, frames_before);
    assert_eq!(client.typed, "Zz");
    assert_eq!(client.keymap_count, previous_maps + 1);
    server.send(Input::RemoveWorkspace);
    server.send(Input::Activate(id));
    let restored = snapshot(&server, &wake, |s| {
        s.current_workspace == 1 && !s.surfaces.is_empty()
    });
    assert_eq!(restored.workspace_count, 4);
    server.send(Input::Presented(shown_after_dma.serial)); // Obsolete credit from before hiding.
    server.send(Input::AlwaysOnTop(id));
    snapshot(&server, &wake, |s| s.windows[0].above);
    queue.roundtrip(&mut client).unwrap();
    assert_eq!(client.frames, frames_before);
    server.send(Input::Presented(restored.serial));
    server.send(Input::WorkArea {
        top: 20,
        bottom: 40,
    });
    server.send(Input::Maximize(id));
    snapshot(&server, &wake, |s| s.windows[0].maximized);
    queue.roundtrip(&mut client).unwrap();
    assert_eq!(client.frames, frames_before + 1);
    assert_eq!(client.size, (640, 420));
    server.send(Input::Fullscreen(id));
    snapshot(&server, &wake, |s| s.windows[0].fullscreen);
    queue.roundtrip(&mut client).unwrap();
    assert_eq!(client.size, (640, 480));
    server.send(Input::Fullscreen(id));
    snapshot(&server, &wake, |s| !s.windows[0].fullscreen);
    queue.roundtrip(&mut client).unwrap();
    assert_eq!(client.size, (640, 420));
    server.send(Input::Resize {
        width: 641,
        height: 480,
    });
    server.send(Input::Snap { id, right: true });
    let snapped = snapshot(&server, &wake, |s| {
        !s.windows[0].maximized && s.windows[0].x == 320
    });
    queue.roundtrip(&mut client).unwrap();
    assert!(!snapped.windows[0].fullscreen);
    assert_eq!(
        snapped.windows[0].last_activation,
        restored.windows[0].last_activation
    );
    assert_eq!(client.size, (321, 420));
    server.send(Input::Minimize(id));
    snapshot(&server, &wake, |s| {
        s.windows[0].minimized && s.surfaces.is_empty()
    });
    server.send(Input::Close(id));
    server.send(Input::Activate(id));
    let reactivated = snapshot(&server, &wake, |s| !s.surfaces.is_empty());
    assert!(reactivated.windows[0].last_activation > snapped.windows[0].last_activation);
    queue.roundtrip(&mut client).unwrap();
    assert!(client.closed);
    drop(server);
    assert!(!dir.join("ferro-test").exists());

    // Verify ServerConfig HiDPI 2x output scale advertisement and primary-plane IN_FORMATS forwarding.
    let (tx2, _wake2) = mpsc::channel();
    let hidpi_server = Server::start_with_config(
        ServerConfig {
            width: 1920,
            height: 1080,
            scale: 2,
            dmabuf_formats: vec![(0x3432_5258, 0)],
        },
        Some("ferro-hidpi-test"),
        move || {
            let _ = tx2.send(());
        },
    )
    .unwrap();
    let conn2 = Connection::from_socket(
        UnixStream::connect(dir.join(hidpi_server.socket_name())).unwrap(),
    )
    .unwrap();
    let (globals2, mut queue2) = registry_queue_init::<Client>(&conn2).unwrap();
    let handle2 = queue2.handle();
    let _out: wl_output::WlOutput = globals2.bind(&handle2, 2..=4, ()).unwrap();
    let mut client2 = Client::default();
    queue2.roundtrip(&mut client2).unwrap();
    assert_eq!(client2.output_scale, Some(2));
    drop(hidpi_server);
    assert!(!dir.join("ferro-hidpi-test").exists());
}
