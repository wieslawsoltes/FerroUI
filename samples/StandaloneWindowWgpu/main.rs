//! Standalone sample: `ferroui-window` + `wgpu` via `raw-window-handle` 0.6.
//!
//! Compiles with **zero** `ferroui-base`, **zero** `ferroui-controls`, and **zero**
//! FerroUI rendering backends — demonstrating FerroUI's OS windowing layer as a
//! direct `winit`/`SDL3`-class host for third-party GPU engines.
//!
//! Run interactively on a desktop session:
//!   `cargo run -p standalone-window-wgpu`
//! Run a deterministic headless smoke check (works in CI without a display server):
//!   `cargo run -p standalone-window-wgpu -- --headless`

use ferroui_window::{
    ActiveEventLoop, BackendKind, ControlFlow, DisplayHandle, EventLoop, EventLoopOptions, HandleError,
    HasDisplayHandle, HasWindowHandle, RawDisplayHandle, Size, Window, WindowAppHandler, WindowBuilder, WindowEvent,
    WindowId,
};
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

const SHADER_WGSL: &str = r#"
@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 0.55),
        vec2<f32>(-0.55, -0.45),
        vec2<f32>(0.55, -0.45),
    );
    return vec4<f32>(pos[idx], 0.0, 1.0);
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return vec4<f32>(0.24, 0.68, 0.96, 1.0);
}
"#;

/// Minimal synchronous future poller for `wgpu::Instance::request_adapter` / `request_device`
/// without pulling in an async runtime crate.
fn poll_sync<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(val) => return val,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

/// Send+Sync wrapper around a `RawDisplayHandle` kept strictly shorter-lived than `Window`
/// (dropped inside `GpuState` before `App::window` is cleared in `App::exiting`).
#[derive(Debug)]
struct OwnedRawDisplayHandle(RawDisplayHandle);
// SAFETY: `OwnedRawDisplayHandle` is only dropped inside `GpuState` before `App::window` closes.
unsafe impl Send for OwnedRawDisplayHandle {}
unsafe impl Sync for OwnedRawDisplayHandle {}

impl HasDisplayHandle for OwnedRawDisplayHandle {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: the underlying OS display handle stays alive for at least the lifetime of `GpuState`.
        Ok(unsafe { DisplayHandle::borrow_raw(self.0) })
    }
}

struct GpuState {
    surface: wgpu::Surface<'static>,
    _instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
}

impl GpuState {
    fn try_create(window: &Window) -> Result<Self, String> {
        // Verify raw-window-handle 0.6 interop directly on `ferroui_window::Window`.
        let wh = window.window_handle().map_err(|e| format!("window_handle: {e}"))?;
        let dh = window.display_handle().map_err(|e| format!("display_handle: {e}"))?;

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
            OwnedRawDisplayHandle(dh.as_raw()),
        )));

        // SAFETY: `surface` and `_instance` are destroyed before `window` in `App::exiting` / `Drop`.
        let surface = unsafe {
            let target = wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(dh.as_raw()),
                raw_window_handle: wh.as_raw(),
            };
            instance
                .create_surface_unsafe(target)
                .map_err(|e| format!("create_surface_unsafe: {e}"))?
        };

        let adapter = poll_sync(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .map_err(|e| format!("request_adapter: {e}"))?;

        let (device, queue) = poll_sync(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("standalone-window-wgpu-device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| format!("request_device: {e}"))?;

        let phys = window.physical_size();
        let config = surface
            .get_default_config(&adapter, phys.width.max(1) as u32, phys.height.max(1) as u32)
            .ok_or_else(|| "get_default_config returned None".to_string())?;
        let format = config.format;
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("triangle-shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER_WGSL.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("triangle-layout"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("triangle-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        Ok(Self { surface, _instance: instance, device, queue, config, pipeline })
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    fn render(&mut self) {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(tex) | wgpu::CurrentSurfaceTexture::Suboptimal(tex) => tex,
            _ => return,
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("triangle-encoder") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("triangle-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.07, g: 0.09, b: 0.14, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit(Some(encoder.finish()));
        self.queue.present(frame);
    }
}

struct App {
    gpu: Option<GpuState>,
    window: Option<Window>,
    exit_after_first_frame: bool,
    awaiting_initial_configure: bool,
    frames: u32,
}

impl WindowAppHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let window = event_loop
            .create_window(
                WindowBuilder::new()
                    .with_title("FerroUI Standalone Window + wgpu (raw-window-handle 0.6)")
                    .with_inner_size(Size::new(960.0, 640.0)),
            )
            .expect("create window");

        match GpuState::try_create(&window) {
            Ok(gpu) => self.gpu = Some(gpu),
            Err(err) => {
                if event_loop.backend_kind() != BackendKind::Headless {
                    eprintln!("StandaloneWindowWgpu: wgpu surface init failed: {err}");
                }
                self.gpu = None;
            }
        }
        // Per xdg-shell, Wayland clients must not commit a buffer (via wgpu present) until
        // the compositor sends the initial `xdg_surface.configure` (delivered as `Resized`).
        self.awaiting_initial_configure = event_loop.backend_kind() == BackendKind::Wayland;
        println!(
            "StandaloneWindowWgpu initialized on {:?} backend (size={}x{}, wgpu_surface={})",
            event_loop.backend_kind(),
            window.inner_size().width,
            window.inner_size().height,
            self.gpu.is_some()
        );
        if !self.awaiting_initial_configure {
            window.request_redraw();
        }
        self.window = Some(window);
        event_loop.set_control_flow(ControlFlow::Wait);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _window_id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::Resized { physical_size, .. } => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.resize(physical_size.width.max(1) as u32, physical_size.height.max(1) as u32);
                }
                if self.awaiting_initial_configure {
                    self.awaiting_initial_configure = false;
                    if let Some(window) = self.window.as_ref() {
                        window.request_redraw();
                    }
                }
            }
            WindowEvent::RedrawRequested { .. } => {
                if self.awaiting_initial_configure {
                    return;
                }
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.render();
                }
                self.frames += 1;
                if self.exit_after_first_frame {
                    println!("StandaloneWindowWgpu rendered {} frame(s); exiting smoke mode.", self.frames);
                    event_loop.exit();
                }
            }
            WindowEvent::CloseRequested { .. } => {
                event_loop.exit();
            }
            _ => {}
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        // Drop wgpu surface BEFORE dropping the underlying OS window.
        self.gpu = None;
        self.window = None;
    }
}

fn main() {
    let force_headless = std::env::args().any(|a| a == "--headless" || a == "--smoke");
    let options = EventLoopOptions {
        backend: if force_headless { BackendKind::Headless } else { BackendKind::Auto },
        allow_headless_fallback: true,
        ..EventLoopOptions::default()
    };
    let event_loop = EventLoop::with_options(options).expect("initialize ferroui-window event loop");
    let is_headless = event_loop.backend_kind() == BackendKind::Headless;

    let mut app = App {
        gpu: None,
        window: None,
        exit_after_first_frame: force_headless || is_headless,
        awaiting_initial_configure: false,
        frames: 0,
    };
    event_loop.run_app(&mut app).expect("run event loop");
}
