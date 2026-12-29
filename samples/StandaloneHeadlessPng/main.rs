//! Standalone sample: headless 2D vector + HarfBuzz text rendering to PNG via `ferroui-render`.
//!
//! Compiles with **zero** windowing backend, **zero** `ferroui-base`, and **zero**
//! `ferroui-controls`. Ideal for server-side chart/report rendering, thumbnails, and CI.
//!
//! Run:
//!   `cargo run -p standalone-headless-png -- --out target/standalone-headless-output.png`

use ferroui_render::{Color, Paint, Point, Rect, Renderer, TextStyle};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut output_path = PathBuf::from("target/standalone-headless-output.png");
    while let Some(arg) = args.next() {
        if arg == "--out" || arg == "-o" {
            if let Some(p) = args.next() {
                output_path = PathBuf::from(p);
            }
        }
    }

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let renderer = Renderer::new()?;
    let target = renderer.create_offscreen(800, 420);

    let mut drew_text = false;
    target.draw(|canvas| {
        // Dark indigo canvas background.
        canvas.clear(Color::from_rgb(0x0F, 0x17, 0x2A));

        // Outer frame card.
        canvas.draw_round_rect(
            Rect::new(28.0, 28.0, 744.0, 364.0),
            22.0,
            &Paint::fill_rgb(0x1E, 0x29, 0x3B).with_stroke(Color::from_rgb(0x38, 0xBD, 0xF8), 2.5),
        );

        // Decorative geometric cluster on the left.
        canvas.draw_circle(Point::new(130.0, 145.0), 54.0, &Paint::fill_rgb(0xF9, 0x73, 0x16));
        canvas.draw_circle(
            Point::new(160.0, 175.0),
            34.0,
            &Paint::fill_rgba(0x38, 0xBD, 0xF8, 0xD8).with_stroke(Color::from_rgb(0xFF, 0xFF, 0xFF), 2.0),
        );

        // Filled 5-point star polygon path.
        canvas.draw_path(
            |path| {
                let cx = 660.0_f64;
                let cy = 140.0_f64;
                let outer = 50.0_f64;
                let inner = 22.0_f64;
                for i in 0..10 {
                    let angle = -std::f64::consts::FRAC_PI_2 + (i as f64) * std::f64::consts::PI / 5.0;
                    let r = if i % 2 == 0 { outer } else { inner };
                    let pt = Point::new(cx + r * angle.cos(), cy + r * angle.sin());
                    if i == 0 {
                        path.move_to(pt);
                    } else {
                        path.line_to(pt);
                    }
                }
                path.close();
            },
            &Paint::fill_rgb(0xFA, 0xCC, 0x15).with_stroke(Color::from_rgb(0xFF, 0xFF, 0xFF), 2.0),
        );

        // Smooth cubic Bézier ribbon across the lower third.
        canvas.draw_path(
            |path| {
                path.move_to(Point::new(64.0, 315.0))
                    .cubic_to(Point::new(240.0, 225.0), Point::new(470.0, 385.0), Point::new(736.0, 275.0));
            },
            &Paint::stroke_rgb(0x34, 0xD3, 0x99, 6.0),
        );

        // Mini bar chart illustrating server-side graphic generation.
        let bars = [62.0, 96.0, 134.0, 88.0, 152.0, 118.0];
        for (i, h) in bars.iter().enumerate() {
            let x = 230.0 + (i as f64) * 56.0;
            canvas.draw_round_rect(
                Rect::new(x, 342.0 - h, 38.0, *h),
                6.0,
                &Paint::fill_rgb(0x63, 0x66, 0xF1),
            );
        }

        // HarfBuzz-shaped title & subtitle text.
        if canvas
            .draw_text(
                "FerroUI Standalone Headless PNG",
                Point::new(220.0, 118.0),
                &TextStyle::new(28.0, Color::from_rgb(0xF8, 0xFA, 0xFC)),
            )
            .is_ok()
        {
            drew_text = true;
        }
        let _ = canvas.draw_text(
            "Pure ferroui-render • Zero windowing • Zero ferroui-base / ferroui-controls",
            Point::new(220.0, 154.0),
            &TextStyle::new(14.5, Color::from_rgb(0x94, 0xA3, 0xB8)),
        );
    });

    // Verify raw pixel readback & PNG encoding.
    let pixels = target.read_pixels();
    let bg = pixels.rgba_pixel(4, 4).unwrap_or([0; 4]);
    let circle = pixels.rgba_pixel(130, 145).unwrap_or([0; 4]);
    assert_ne!(bg, circle, "rendered scene must differ from background color");

    target.save_png(&output_path)?;
    let bytes = std::fs::read(&output_path)?;
    assert!(bytes.len() > 512 && &bytes[..8] == b"\x89PNG\r\n\x1a\n", "output must be a valid PNG file");

    println!(
        "Rendered {}x{} PNG ({} bytes, backend={:?}, harfbuzz_text={}) -> {}",
        pixels.width,
        pixels.height,
        bytes.len(),
        renderer.backend_kind(),
        drew_text,
        output_path.display()
    );
    Ok(())
}
