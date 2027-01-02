//! Standalone sample: `ferroui-window` + `ferroui-render` (2D vector + HarfBuzz text).
//!
//! Compiles with **zero** `ferroui-base` and **zero** `ferroui-controls`. Select the
//! 2D backend via Cargo features (`vello` default, `skia`, `quartz`, `direct2d`).
//!
//! Run interactively on a desktop session:
//!   `cargo run -p standalone-canvas-2d`
//! Run deterministically on the headless backend:
//!   `cargo run -p standalone-canvas-2d -- --headless`

use ferroui_render::{Canvas, Color, Paint, Point, Rect, Renderer, Surface, TextStyle};
use ferroui_window::{
    ActiveEventLoop, BackendKind, ControlFlow, EventLoop, EventLoopOptions, Size, Window, WindowAppHandler,
    WindowBuilder, WindowEvent, WindowId,
};

fn draw_scene(canvas: &mut Canvas<'_>, size: Size) {
    // Deep slate background.
    canvas.clear(Color::from_rgb(0x11, 0x18, 0x27));

    // Centered card with rounded corners and cyan border.
    let card = Rect::new(40.0, 40.0, (size.width - 80.0).max(200.0), (size.height - 80.0).max(160.0));
    canvas.draw_round_rect(
        card,
        20.0,
        &Paint::fill_rgb(0x1E, 0x29, 0x3B).with_stroke(Color::from_rgb(0x38, 0xBD, 0xF8), 2.5),
    );

    // Vector badge circles.
    canvas.draw_circle(Point::new(112.0, 118.0), 34.0, &Paint::fill_rgb(0xF9, 0x73, 0x16));
    canvas.draw_circle(
        Point::new(112.0, 118.0),
        18.0,
        &Paint::fill_rgb(0xFD, 0xE0, 0x47).with_stroke(Color::from_rgb(0xFF, 0xFF, 0xFF), 2.0),
    );

    // Custom Bézier wave path.
    canvas.draw_path(
        |p| {
            let y = card.y + card.height - 70.0;
            p.move_to(Point::new(card.x + 28.0, y))
                .cubic_to(
                    Point::new(card.x + card.width * 0.30, y - 55.0),
                    Point::new(card.x + card.width * 0.65, y + 55.0),
                    Point::new(card.x + card.width - 28.0, y - 10.0),
                );
        },
        &Paint::stroke_rgb(0x34, 0xD3, 0x99, 5.0),
    );

    // HarfBuzz-shaped headline and subtitle.
    let _ = canvas.draw_text(
        "FerroUI Standalone Canvas 2D",
        Point::new(172.0, 110.0),
        &TextStyle::new(28.0, Color::from_rgb(0xF8, 0xFA, 0xFC)),
    );
    let _ = canvas.draw_text(
        "Zero ferroui-base • Zero ferroui-controls • Feature-selectable backend",
        Point::new(172.0, 144.0),
        &TextStyle::new(15.0, Color::from_rgb(0x94, 0xA3, 0xB8)),
    );
}

struct App {
    renderer: Renderer,
    window: Option<Window>,
    surface: Option<Surface>,
    exit_after_first_frame: bool,
    frames: u32,
}

impl WindowAppHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let window = event_loop
            .create_window(
                WindowBuilder::new()
                    .with_title("FerroUI Standalone Canvas 2D")
                    .with_inner_size(Size::new(800.0, 480.0)),
            )
            .expect("create window");

        let surface = self.renderer.create_window_surface(&window);
        println!(
            "StandaloneCanvas2D initialized (window={:?}, renderer={:?}, size={}x{})",
            event_loop.backend_kind(),
            self.renderer.backend_kind(),
            window.inner_size().width,
            window.inner_size().height
        );
        window.request_redraw();
        self.surface = Some(surface);
        self.window = Some(window);
        event_loop.set_control_flow(ControlFlow::Wait);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _window_id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::Resized { physical_size, .. } => {
                if let (Some(surface), Some(window)) = (self.surface.as_mut(), self.window.as_ref()) {
                    surface.resize(physical_size, window.scale_factor());
                    window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested { .. } => {
                if let (Some(surface), Some(window)) = (self.surface.as_ref(), self.window.as_ref()) {
                    let size = window.inner_size();
                    if let Err(err) = surface.draw(|canvas| draw_scene(canvas, size)) {
                        eprintln!("frame draw skipped: {err}");
                    }
                }
                self.frames += 1;
                if self.exit_after_first_frame {
                    println!("StandaloneCanvas2D drew {} frame(s); exiting headless mode.", self.frames);
                    event_loop.exit();
                }
            }
            WindowEvent::CloseRequested { .. } => event_loop.exit(),
            _ => {}
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.surface = None;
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
    let event_loop = EventLoop::with_options(options).expect("initialize ferroui-window");
    let is_headless = event_loop.backend_kind() == BackendKind::Headless;
    let renderer = {
        #[cfg(feature = "vello-gpu")]
        {
            let mut opts = ferroui_render::vello::VelloOptions::default();
            opts.rendering_modes = [
                Some(ferroui_render::vello::VelloRenderingMode::Gpu),
                Some(ferroui_render::vello::VelloRenderingMode::Cpu),
                None,
            ];
            Renderer::vello(opts)
        }
        #[cfg(not(feature = "vello-gpu"))]
        {
            Renderer::new().expect("initialize ferroui-render backend")
        }
    };

    let mut app = App {
        renderer,
        window: None,
        surface: None,
        exit_after_first_frame: force_headless || is_headless,
        frames: 0,
    };
    event_loop.run_app(&mut app).expect("run event loop");
}
