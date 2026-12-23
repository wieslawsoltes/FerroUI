//! Suite 6: InkCanvas (mouse + pen + touch strokes + snapshot), Composition, Custom Effects,
//! Media, QR Codes, and 3D Viewport / Interaction / Transforms.

use crate::runner::SuiteContext;
use ferroui_automation::prelude::*;

pub fn run_ink(ctx: &mut SuiteContext<'_>) {
    ctx.run_case("graphics_3d", "ink_canvas_mouse_pen_touch_and_snapshots", |c| {
        c.navigate("InkCanvas")?;
        let surface = c.step("Locate #InkSurface", |s| {
            s.find(by::id("InkSurface")).resolve()
        })?;
        let before = c.session.screenshot()?;

        c.step("Draw mouse, pen (pressure+tilt), and touch strokes", |s| {
            let b = surface.bounds;
            let y1 = b.y + b.height * 0.28;
            let y2 = b.y + b.height * 0.52;
            let y3 = b.y + b.height * 0.75;
            let x0 = b.x + b.width * 0.14;
            let x1 = b.x + b.width * 0.84;

            // 1. Mouse stroke
            s.mouse()
                .drag(PointF::new(x0, y1), PointF::new(x1, y1), 10)
                .perform()?;
            // 2. Pen/Stylus stroke with pressure, tilt, and twist
            s.pen()
                .tilt(18.0, -10.0)
                .twist(45.0)
                .stroke_line(PointF::new(x0, y2), PointF::new(x1, y2), 0.85, 10)
                .perform()?;
            // 3. Touch swipe stroke
            s.touch()
                .swipe(PointF::new(x0, y3), PointF::new(x1, y3), 10)
                .perform()?;
            Ok(())
        })?;
        c.settle()?;

        let drawn = c.session.screenshot()?;
        if before.width == drawn.width && before.height == drawn.height {
            let (diff, _) = before.diff(&drawn, 8)?;
            if diff.differing_pixels == 0 {
                return Err(AutomationError::assertion(
                    "expected InkCanvas pixels to change after drawing mouse/pen/touch strokes",
                ));
            }
        }

        let _ = c
            .session
            .find(by::id("InkSurface"))
            .annotate("Mouse + Pen + Touch Ink", Rgba::PURPLE);
        c.capture_and_verify(Some("50_ink_canvas_drawn"), "InkCanvas multi-input strokes", 5)?;
        c.record_video_frame("InkCanvas: Mouse + Pen + Touch", 400);

        c.step("Save snapshot, Clear, and Restore ink strokes", |s| {
            let _ = s.find(by::id("SaveInk")).click()?;
            let _ = s.find(by::id("ClearInk")).click()?;
            let _ = s.find(by::id("RestoreInk")).click()?;
            Ok(())
        })?;
        Ok(())
    });
}

pub fn run_composition_and_3d(ctx: &mut SuiteContext<'_>) {
    ctx.run_case("graphics_3d", "composition_effects_media_and_3d", |c| {
        for page in [
            "InkToolbar",
            "AnimatedIcon",
            "AnimatedVisualPlayer",
            "QR codes",
            "Composition overview",
            "Pointer position",
            "InteractionTracker",
            "Colour effects",
            "Interactive effects",
            "Viewport3D",
            "3D Interaction",
            "3D Transforms and animation",
        ] {
            c.navigate(page)?;
            c.step(&format!("Exercise pointer/drag interaction on {page}"), |s| {
                let wins = s.windows()?;
                if let Some(w) = wins.first() {
                    let p0 = PointF::new(w.bounds.width * 0.48, w.bounds.height * 0.45);
                    let p1 = PointF::new(w.bounds.width * 0.66, w.bounds.height * 0.58);
                    if page == "InteractionTracker" {
                        let _ = s.mouse().drag(p0, p1, 8).perform();
                    } else {
                        let _ = s.mouse().move_to(p0.x, p0.y).move_to(p1.x, p1.y).perform();
                    }
                }
                Ok(())
            })?;
            let save = match page {
                "Composition overview" => Some("51_composition"),
                "Viewport3D" => Some("52_viewport3d"),
                "Colour effects" => Some("53_colour_effects"),
                _ => None,
            };
            c.capture_and_verify(save, page, 4)?;
            if page == "Viewport3D" || page == "Composition overview" {
                c.record_video_frame(format!("Graphics: {page}"), 350);
            }
        }
        Ok(())
    });
}
