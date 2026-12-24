//! Suite 10b: Animations, Transitions, Composition, Shaders, Lighting, Backdrops,
//! Interactive 3D Orbit, 3D Transforms & Complex Layout Panels.

use crate::runner::SuiteContext;
use ferroui_automation::prelude::*;
use std::time::Duration;

pub fn run_2d(ctx: &mut SuiteContext<'_>) {
    // 1. Live Animated Transition Progression (`TransitioningContentControl`)
    ctx.run_case(
        "animations_complex",
        "transitioning_content_control_animation_progression",
        |c| {
            c.navigate("TransitioningContentControl")?;
            let before = c.session.screenshot()?;

            c.step("Trigger Next photo animated transition and capture frame progression", |s| {
                let next_sel = by::type_name("Button").and(by::contains("Next"));
                let _ = s.find(next_sel.clone()).scroll_into_view();
                let _ = s.pump_frame();
                let _ = s.find(next_sel.clone()).wait_stable(Duration::from_secs(2));
                if s.find(next_sel.clone()).click().is_err() {
                    let _ = s.find(next_sel.clone()).invoke()?;
                }
                let mut frames = s.capture_frame_sequence(5, Duration::from_millis(160))?;
                let compute_max_diff = |fs: &[ImageBuffer]| -> u64 {
                    let mut m = 0u64;
                    for f in fs {
                        if f.width == before.width && f.height == before.height {
                            if let Ok((d, _)) = before.diff(f, 6) {
                                m = m.max(d.differing_pixels);
                            }
                        }
                    }
                    m
                };
                let mut max_diff = compute_max_diff(&frames);
                if max_diff < 200u64 {
                    // Fallback via UIA invoke() + extra frame sequence if scroll/click settled late.
                    let _ = s.find(next_sel).invoke();
                    frames.extend(s.capture_frame_sequence(4, Duration::from_millis(180))?);
                    max_diff = compute_max_diff(&frames);
                }
                if max_diff < 200u64 {
                    return Err(AutomationError::assertion(format!(
                        "expected animated transition to change >= 200 pixels, saw only {max_diff}"
                    )));
                }
                Ok(())
            })?;

            c.capture_and_verify(
                Some("54_animation_transition"),
                "TransitioningContentControl animated",
                8,
            )?;
            c.record_video_frame("Animation: TransitioningContentControl", 350);
            Ok(())
        },
    );

    // 2. Implicit, Theme, Connected, Spring/KeyFrame, Page & Parallax Animations
    ctx.run_case(
        "animations_complex",
        "composition_spring_implicit_and_parallax_animations",
        |c| {
            for page in [
                "Implicit transitions",
                "Theme transitions",
                "Connected animations",
                "Implicit animations",
                "Spring and key frame animations",
                "Page transitions",
                "ParallaxView",
                "Parallax",
            ] {
                c.navigate(page)?;
                c.step(&format!("Pump & exercise animation stage on {page}"), |s| {
                    let wins = s.windows()?;
                    if let Some(w) = wins.first() {
                        let p = PointF::new(w.bounds.width * 0.58, w.bounds.height * 0.50);
                        let _ = s
                            .mouse()
                            .move_to(p.x, p.y)
                            .wheel_at(p, 0.0, -140.0)
                            .perform();
                    }
                    let _ = s.capture_frame_sequence(2, Duration::from_millis(50))?;
                    Ok(())
                })?;
                let save = if page == "Spring and key frame animations" {
                    Some("55_spring_animations")
                } else {
                    None
                };
                c.capture_and_verify(save, page, 4)?;
            }
            c.record_video_frame("Animations: Spring, Implicit & Parallax", 350);
            Ok(())
        },
    );

    // 3. Composition Brushes, Shaders, Lighting, Shadows, Acrylic Backdrops & Custom Drawing
    ctx.run_case(
        "animations_complex",
        "shaders_lighting_shadows_backdrops_and_custom_drawing",
        |c| {
            for page in [
                "Composition brushes",
                "Visuals",
                "Shadows and lights",
                "Alpha mask shadows",
                "ThemeShadow",
                "Acrylic",
                "Acrylic brush",
                "BackdropEffect",
                "System backdrops",
                "Reveal",
                "Lighting",
                "Blend and colour effects",
                "Image effects",
                "Shader effects",
                "Custom Drawing",
                "BitmapCache",
                "Zoom and manipulation",
                "Renderer parity",
            ] {
                c.navigate(page)?;
                c.step(&format!("Exercise visual effects & pointer sweep on {page}"), |s| {
                    let wins = s.windows()?;
                    if let Some(w) = wins.first() {
                        let p0 = PointF::new(w.bounds.width * 0.48, w.bounds.height * 0.44);
                        let p1 = PointF::new(w.bounds.width * 0.66, w.bounds.height * 0.56);
                        let _ = s.mouse().move_to(p0.x, p0.y).move_to(p1.x, p1.y).perform();
                    }
                    Ok(())
                })?;
                let save = match page {
                    "Lighting" => Some("56_shaders_lighting"),
                    "Acrylic" => Some("57_acrylic_backdrops"),
                    _ => None,
                };
                c.capture_and_verify(save, page, 4)?;
            }
            c.record_video_frame("Shaders, Lighting & Acrylic Backdrops", 350);
            Ok(())
        },
    );

    // 5. Complex Layout Panels & LayoutTransformControl
    ctx.run_case("animations_complex", "complex_layout_panels_and_transforms", |c| {
        for page in [
            "LayoutTransformControl",
            "RelativePanel",
            "Flex Panel",
            "VariableSizedWrapGrid",
            "Viewbox",
            "WrapPanel",
            "AnnotatedScrollBar",
            "Border",
            "Canvas",
            "HeaderedContentControl",
        ] {
            c.navigate(page)?;
            let audit = c.record_visual_audit()?;
            if audit.inspected_nodes < 5 {
                return Err(AutomationError::assertion(format!(
                    "expected >= 5 visual nodes on {page}, got {}",
                    audit.inspected_nodes
                )));
            }
            c.capture_and_verify(None, page, 4)?;
        }
        Ok(())
    });
}

pub fn run_3d(ctx: &mut SuiteContext<'_>) {
    // 4. Interactive 3D Orbit + Animated 3D Transforms
    ctx.run_case(
        "animations_complex",
        "viewport3d_interactive_orbit_and_transforms_animation",
        |c| {
            c.navigate("3D Interaction")?;
            let _ = c
                .session
                .find(by::id("PressText"))
                .wait_visible(Duration::from_secs(3));
            let vp_info = c
                .session
                .find(by::id("Viewport").visible())
                .wait_stable(Duration::from_secs(3))
                .or_else(|_| {
                    c.session
                        .find(by::type_name("Viewport3D").visible())
                        .wait_stable(Duration::from_secs(3))
                })
                .ok();
            let before = c.session.screenshot()?;
            let mut target_desc = String::new();
            c.step("Hover & click center 3D cube in Viewport3D", |s| {
                let b = if let Some(ref vp) = vp_info {
                    vp.bounds
                } else {
                    let wins = s.windows()?;
                    let w = wins.first().ok_or_else(|| AutomationError::not_found("no window"))?;
                    RectF::new(w.bounds.width * 0.25, w.bounds.height * 0.20, w.bounds.width * 0.50, w.bounds.height * 0.50)
                };
                let center = PointF::new(b.x + b.width * 0.50, b.y + b.height * 0.50);
                let left = PointF::new(b.x + b.width * 0.25, b.y + b.height * 0.50);
                target_desc = format!(
                    "vp=({:.0},{:.0},{:.0}x{:.0}) center=({:.0},{:.0})",
                    b.x, b.y, b.width, b.height, center.x, center.y
                );
                // Move over left cube then hover and single-click center Green cube so it lights up
                // and stays selected (clicking it twice toggles selection back off!).
                s.mouse()
                    .move_to(left.x, left.y)
                    .move_to(center.x, center.y)
                    .click_at(center.x, center.y)
                    .perform()?;
                std::thread::sleep(Duration::from_millis(240));
                let _ = s.pump_frame();
                Ok(())
            })?;
            c.settle()?;
            let after = c.session.screenshot()?;
            let press_txt = c
                .session
                .find(by::id("PressText").visible())
                .all()?
                .into_iter()
                .last()
                .and_then(|e| e.text)
                .unwrap_or_default();
            let sel_txt = c
                .session
                .find(by::id("SelectedText").visible())
                .all()?
                .into_iter()
                .last()
                .and_then(|e| e.text)
                .unwrap_or_default();
            let over_txt = c
                .session
                .find(by::id("OverText").visible())
                .all()?
                .into_iter()
                .last()
                .and_then(|e| e.text)
                .unwrap_or_default();
            let hit_txt = c
                .session
                .find(by::id("HitText").visible())
                .all()?
                .into_iter()
                .last()
                .and_then(|e| e.text)
                .unwrap_or_default();
            let press_updated = !press_txt.is_empty() && !press_txt.ends_with(": 0");
            if !press_updated && before.width == after.width && before.height == after.height {
                let (d, _) = before.diff(&after, 6)?;
                if d.differing_pixels == 0 {
                    return Err(AutomationError::assertion(format!(
                        "expected 3D Interaction hover/click to update viewport pixels or #PressText ({target_desc}, press={press_txt:?}, sel={sel_txt:?}, over={over_txt:?}, hit={hit_txt:?})"
                    )));
                }
            }
            c.capture_and_verify(Some("58_3d_interaction_orbited"), "3D Interaction orbited", 5)?;

            c.navigate("3D Transforms and animation")?;
            c.step("Capture animated 3D transforms frame sequence", |s| {
                let _ = s.capture_frame_sequence(3, Duration::from_millis(60))?;
                Ok(())
            })?;
            c.capture_and_verify(Some("59_3d_transforms_anim"), "3D Transforms & animation", 5)?;
            c.record_video_frame("3D Orbit & Animated Transforms", 350);
            Ok(())
        },
    );
}
