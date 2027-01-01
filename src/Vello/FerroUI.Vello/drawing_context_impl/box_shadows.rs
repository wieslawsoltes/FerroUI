//! The box shadows of a rectangle.
//!
//! The geometry is that of the Skia backend: an outset shadow is the box
//! grown by the spread, moved by the offset and blurred, drawn everywhere
//! but in the box; an inset shadow is everything around the box shrunk by
//! the spread, moved and blurred, drawn in the box only. The Skia backend
//! draws both with a paint that carries a blur filter. Here a shadow is
//! drawn
//!
//! - as a plain fill when it has no blur,
//! - by the renderer's blurred rounded rectangle, in closed form, when the
//!   shadow is one for which that form agrees with the Gaussian
//!   ([`closed_form_radius`]),
//! - otherwise as an image: the shape is drawn on the processor into a
//!   scene of its own, through a blur layer, and the picture of it is
//!   composed under the clip of the shadow ([`DrawingContextImpl::draw_blurred_path`]).

use super::DrawingContextImpl;
use crate::scene::{
    VelloSceneBrush, VelloSceneFilter, VelloSceneImage, VelloScenePaint,
};
use crate::vello_extensions::{rect_path, rounded_rect_path, to_kurbo_rect, with_flattened_rounded_rect};
use crate::vello_options::VelloRenderingMode;
use ferroui_rendering_contracts::media::{BoxShadow, BoxShadows};
use ferroui_rendering_contracts::{Matrix, Rect, RoundedRect, Vector};
use kurbo::{Affine, BezPath, Shape};
use peniko::color::{AlphaColor, Srgb};
use peniko::{BlendMode, Extend, Fill, ImageQuality};

/// The standard deviation of the Gaussian of a blur radius, as Skia
/// converts one (`SkBlurMask::ConvertRadiusToSigma`).
pub(crate) fn blur_radius_to_sigma(radius: f64) -> f32 {
    if radius <= 0.0 {
        return 0.0;
    }
    0.288675 * radius as f32 + 0.5
}

/// How far, in standard deviations, a blur reaches: beyond it less than a
/// four-hundredth of the color is left.
pub(super) const BLUR_REACH: f64 = 3.0;

/// A rounded rectangle with every side moved outwards by `delta` (inwards
/// when it is negative), as `SkRRect::outset` and `SkRRect::inset` do it: a
/// corner that is round has its radii changed by as much and a corner that
/// is square stays square. `None` when nothing is left of the rectangle.
pub(crate) fn outset_rounded_rect(rect: &RoundedRect, delta: f64) -> Option<RoundedRect> {
    let r = rect.rect;
    let (width, height) = (r.width + 2.0 * delta, r.height + 2.0 * delta);
    if width <= 0.0 || height <= 0.0 {
        return None;
    }

    let radii = |radii: Vector| {
        let x = if radii.x != 0.0 { radii.x + delta } else { 0.0 };
        let y = if radii.y != 0.0 { radii.y + delta } else { 0.0 };
        // A corner with a radius that is not positive is square.
        if x <= 0.0 || y <= 0.0 {
            Vector::new(0.0, 0.0)
        } else {
            Vector::new(x, y)
        }
    };

    Some(RoundedRect {
        rect: Rect::new(r.x - delta, r.y - delta, width, height),
        radii_top_left: radii(rect.radii_top_left),
        radii_top_right: radii(rect.radii_top_right),
        radii_bottom_left: radii(rect.radii_bottom_left),
        radii_bottom_right: radii(rect.radii_bottom_right),
    })
}

/// The area around a box that casts an inset shadow into it: the box grown
/// by the blur (and by a negative spread), and by the offset on the side the
/// shadow comes from. Adapted from Chromium by the original.
pub(crate) fn area_casting_shadow_in_hole(
    hole_rect: Rect,
    shadow_blur: f64,
    shadow_spread: f64,
    offset_x: f64,
    offset_y: f64,
) -> Rect {
    let mut bounds = hole_rect.inflate(shadow_blur);

    if shadow_spread < 0.0 {
        bounds = bounds.inflate(-shadow_spread);
    }

    let offset_bounds = bounds.translate(Vector::new(-offset_x, -offset_y));
    bounds.union(offset_bounds)
}

/// The corner radius with which the blur of a rounded rectangle in closed
/// form (`IVelloSceneSink::fill_blurred_rounded_rect`) stands for the
/// Gaussian blur of the shape, or `None` when it does not.
///
/// The closed form is an approximation by a distance field. Measured against
/// the Gaussian blur of the same shape (the test
/// `the_closed_form_of_a_blurred_rounded_rectangle_agrees_with_the_gaussian`),
/// it stays within 8 of 255 when the four corners have one circular radius
/// that is at most a quarter of the shorter side, that side is at least
/// five standard deviations long and the deviation is at least a pixel; a
/// capsule or a shape that is thin against its blur is up to 22 of 255 off
/// and is blurred as an image instead, and so is a blur of less than a
/// pixel, where the closed form, which is evaluated at the middle of a
/// pixel, lacks the anti-aliasing of the edge.
pub(crate) fn closed_form_radius(shape: &RoundedRect, std_deviation: f64) -> Option<f64> {
    let min_edge = shape.rect.width.min(shape.rect.height);
    if !(std_deviation.is_finite() && std_deviation >= 1.0) || min_edge < 5.0 * std_deviation {
        return None;
    }

    let radius = shape.radii_top_left.x;
    let corners =
        [shape.radii_top_left, shape.radii_top_right, shape.radii_bottom_left, shape.radii_bottom_right];
    if corners.iter().any(|corner| corner.x != radius || corner.y != radius) {
        return None;
    }

    (radius >= 0.0 && radius <= min_edge / 4.0).then_some(radius)
}

/// Like [`closed_form_radius`], testing the 1-pixel blur floor in device pixels
/// (`std_deviation * min_device_scale >= 1.0`) so GPU/Hybrid/WebGL2 backends use
/// the closed-form blurred rounded rectangle fragment shader on HiDPI displays.
pub(crate) fn closed_form_radius_at_scale(
    shape: &RoundedRect,
    std_deviation: f64,
    min_device_scale: f64,
) -> Option<f64> {
    let min_edge = shape.rect.width.min(shape.rect.height);
    let device_std = std_deviation * min_device_scale;
    if !(device_std.is_finite() && device_std >= 1.0) || min_edge < 5.0 * std_deviation {
        return None;
    }

    let radius = shape.radii_top_left.x;
    let corners =
        [shape.radii_top_left, shape.radii_top_right, shape.radii_bottom_left, shape.radii_bottom_right];
    if corners.iter().any(|corner| corner.x != radius || corner.y != radius) {
        return None;
    }

    (radius >= 0.0 && radius <= min_edge / 3.0).then_some(radius)
}

/// The largest factor by which a transform stretches a length: the larger
/// of its singular values.
pub(crate) fn largest_scale(transform: Affine) -> f64 {
    let [a, b, c, d, _, _] = transform.as_coeffs();
    let sum = a * a + b * b + c * c + d * d;
    let difference = ((a * a + b * b - c * c - d * d).powi(2) + 4.0 * (a * c + b * d).powi(2)).sqrt();
    ((sum + difference) / 2.0).sqrt()
}

/// The smallest factor by which a transform stretches a length: the smaller
/// of its singular values.
fn smallest_scale(transform: Affine) -> f64 {
    let [a, b, c, d, _, _] = transform.as_coeffs();
    let sum = a * a + b * b + c * c + d * d;
    let difference = ((a * a + b * b - c * c - d * d).powi(2) + 4.0 * (a * c + b * d).powi(2)).sqrt();
    ((sum - difference).max(0.0) / 2.0).sqrt()
}

/// A rectangle with its sides in order, as Skia sorts the rectangle it is
/// asked to draw.
fn sorted(rect: Rect) -> Rect {
    let (left, right) = (rect.x.min(rect.x + rect.width), rect.x.max(rect.x + rect.width));
    let (top, bottom) = (rect.y.min(rect.y + rect.height), rect.y.max(rect.y + rect.height));
    Rect::new(left, top, right - left, bottom - top)
}

impl DrawingContextImpl {
    /// The color a shadow is drawn with: its alpha times the opacity of the
    /// context, as a byte.
    fn box_shadow_color(&self, shadow: &BoxShadow) -> AlphaColor<Srgb> {
        let color = shadow.color;
        AlphaColor::from_rgba8(color.r, color.g, color.b, (color.a as f64 * self.current_opacity) as u8)
    }

    /// Draws the shadows of a box that lie outside of it (`inset` false:
    /// before the box is filled) or inside of it (`inset` true: after).
    pub(super) fn draw_box_shadows(&mut self, rect: &RoundedRect, box_shadows: &BoxShadows, inset: bool) {
        for box_shadow in box_shadows.iter() {
            if box_shadow == BoxShadow::default() || box_shadow.is_inset != inset {
                continue;
            }

            if inset {
                self.draw_inset_box_shadow(rect, &box_shadow);
            } else {
                self.draw_outset_box_shadow(rect, &box_shadow);
            }
        }
    }

    fn draw_outset_box_shadow(&mut self, rect: &RoundedRect, shadow: &BoxShadow) {
        let color = self.box_shadow_color(shadow);
        let std_deviation = blur_radius_to_sigma(shadow.blur) as f64;
        let is_rounded = rect.is_rounded();

        // The shadow: the box grown by the spread.
        let shape = if is_rounded {
            outset_rounded_rect(rect, shadow.spread)
        } else {
            let grown = sorted(rect.rect.inflate(shadow.spread));
            (grown.width > 0.0 && grown.height > 0.0).then(|| RoundedRect::from_rect(grown))
        };

        // Everything around the shadow (excluding the box itself), in device pixels: bounding
        // the EvenOdd cutout to the shadow's inflated reach instead of the full target avoids
        // touching all 16,480 viewport tiles for every card shadow in both GPU and Hybrid modes.
        let transform = self.device_transform();
        let reach = shadow.spread.max(0.0) + std_deviation * 3.5 + 4.0;
        let shadow_bounds = sorted(
            rect.rect
                .inflate(reach)
                .translate(ferroui_rendering_contracts::Vector::new(shadow.offset_x, shadow.offset_y)),
        );
        let outer_local = shadow_bounds.union(rect.rect.inflate(2.0));
        let outer_pts = [
            transform * kurbo::Point::new(outer_local.x, outer_local.y),
            transform * kurbo::Point::new(outer_local.right(), outer_local.y),
            transform * kurbo::Point::new(outer_local.right(), outer_local.bottom()),
            transform * kurbo::Point::new(outer_local.x, outer_local.bottom()),
        ];
        let mut outer_x0 = f64::INFINITY;
        let mut outer_y0 = f64::INFINITY;
        let mut outer_x1 = f64::NEG_INFINITY;
        let mut outer_y1 = f64::NEG_INFINITY;
        for p in outer_pts {
            outer_x0 = outer_x0.min(p.x);
            outer_y0 = outer_y0.min(p.y);
            outer_x1 = outer_x1.max(p.x);
            outer_y1 = outer_y1.max(p.y);
        }
        let target = if self.can_quick_reject() {
            self.current_clip_bounds()
        } else {
            kurbo::Rect::new(
                0.0,
                0.0,
                self.scene().width() as f64,
                self.scene().height() as f64,
            )
        };
        let outer_rect = kurbo::Rect::new(
            outer_x0.floor() - 1.0,
            outer_y0.floor() - 1.0,
            outer_x1.ceil() + 1.0,
            outer_y1.ceil() + 1.0,
        )
        .intersect(target);
        if outer_rect.width() <= 0.0 || outer_rect.height() <= 0.0 {
            return;
        }
        let anti_alias = self.edge_anti_alias(is_rounded);
        let allow_pre_flatten = self.scene().rendering_mode() != VelloRenderingMode::Gpu;
        if is_rounded && allow_pre_flatten {
            with_flattened_rounded_rect(*rect, transform, true, |inner_path, inner_transform| {
                let mut clip = BezPath::with_capacity(inner_path.elements().len() + 6);
                clip.move_to((outer_rect.x0, outer_rect.y0));
                clip.line_to((outer_rect.x1, outer_rect.y0));
                clip.line_to((outer_rect.x1, outer_rect.y1));
                clip.line_to((outer_rect.x0, outer_rect.y1));
                clip.close_path();
                if inner_transform == Affine::IDENTITY {
                    clip.extend(inner_path.elements().iter().copied());
                } else {
                    clip.extend(inner_path.iter().map(|el| inner_transform * el));
                }
                self.sink().push_clip(&clip, Fill::EvenOdd, Affine::IDENTITY, anti_alias);
            });
        } else {
            let mut clip = outer_rect.to_path(0.1);
            clip.extend(transform * rounded_rect_path(*rect));
            self.sink().push_clip(&clip, Fill::EvenOdd, Affine::IDENTITY, anti_alias);
        }

        if let Some(shape) = shape {
            self.with_box_shadow_offset(shadow, |context| {
                context.draw_box_shadow_shape(shape, std_deviation, color);
            });
        }

        self.sink().pop_clip();
    }

    fn draw_inset_box_shadow(&mut self, rect: &RoundedRect, shadow: &BoxShadow) {
        let color = self.box_shadow_color(shadow);
        let std_deviation = blur_radius_to_sigma(shadow.blur) as f64;

        let outer_rect =
            area_casting_shadow_in_hole(rect.rect, shadow.blur, shadow.spread, shadow.offset_x, shadow.offset_y);

        // What casts the shadow: the area around the box, with the box
        // shrunk by the spread as its hole. A box of which the spread
        // leaves nothing has no hole.
        let mut shape = rect_path(outer_rect);
        let hole = if shadow.spread != 0.0 { outset_rounded_rect(rect, -shadow.spread) } else { Some(*rect) };
        if let Some(hole) = hole {
            shape.extend(rounded_rect_path(hole));
        }

        // Inside the box only.
        let transform = self.device_transform();
        if !rect.is_rounded() {
            self.sink().push_clip_rect(to_kurbo_rect(rect.rect), transform, true);
        } else {
            let allow_pre_flatten = self.scene().rendering_mode() != VelloRenderingMode::Gpu;
            with_flattened_rounded_rect(*rect, transform, allow_pre_flatten, |path, path_transform| {
                self.sink().push_clip(path, Fill::NonZero, path_transform, true);
            });
        }

        self.with_box_shadow_offset(shadow, |context| {
            context.draw_shadow_shape(
                &shape,
                Fill::EvenOdd,
                ShadowShape::Around { outer: outer_rect, hole },
                std_deviation,
                color,
            );
        });

        self.sink().pop_clip();
    }

    /// Draws with the shadow offset applied in local logical space before
    /// the context transform so offsets scale and rotate with the box
    /// (matching Skia's `shadow_offset_transform` from `#2427`, Quartz,
    /// and Direct2D).
    fn with_box_shadow_offset(&mut self, shadow: &BoxShadow, draw: impl FnOnce(&mut Self)) {
        let old_transform = self.current_transform;
        self.current_transform = Matrix::create_translation(shadow.offset_x, shadow.offset_y) * old_transform;
        draw(self);
        self.current_transform = old_transform;
    }

    /// Draws an outset box shadow, skipping `rounded_rect_path` allocation when
    /// the closed-form blurred rounded rectangle or plain fill handles it.
    fn draw_box_shadow_shape(&mut self, shape: RoundedRect, std_deviation: f64, color: AlphaColor<Srgb>) {
        let transform = self.device_transform();
        if std_deviation <= 0.0 {
            let paint = VelloScenePaint::solid(color);
            if !shape.is_rounded() {
                self.sink().fill_rect(to_kurbo_rect(shape.rect), transform, &paint, BlendMode::default(), true);
            } else {
                let allow_pre_flatten = self.scene().rendering_mode() != VelloRenderingMode::Gpu;
                with_flattened_rounded_rect(shape, transform, allow_pre_flatten, |path, path_transform| {
                    self.sink().fill(path, Fill::NonZero, path_transform, &paint, BlendMode::default(), true);
                });
            }
            return;
        }

        if self.try_draw_closed_form_shadow(&shape, std_deviation, transform, color) {
            return;
        }

        let path = rounded_rect_path(shape);
        self.draw_blurred_path(&path, Fill::NonZero, &ShadowShape::Box(shape), std_deviation, color);
    }

    fn try_draw_closed_form_shadow(
        &mut self,
        rounded: &RoundedRect,
        std_deviation: f64,
        transform: Affine,
        color: AlphaColor<Srgb>,
    ) -> bool {
        if !self.sink().filter_capabilities().blurred_rounded_rects {
            return false;
        }
        // On GPU/Hybrid/WebGL2 `fill_blurred_rounded_rect` runs in a fast fragment
        // shader so the HiDPI device-pixel floor avoids CPU blur + texture upload.
        // On CPU mode, `vello_cpu::fill_blurred_rounded_rect` runs per-pixel software
        // `erf` on every frame without caching, so keeping the conservative logical
        // threshold lets small-blur HiDPI card shadows hit the cached `ShadowPictures`
        // image blit path instead.
        let radius = if self.sink().rendering_mode() == VelloRenderingMode::Cpu {
            closed_form_radius(rounded, std_deviation)
        } else {
            closed_form_radius_at_scale(rounded, std_deviation, smallest_scale(transform))
        };
        if let Some(radius) = radius {
            self.sink().fill_blurred_rounded_rect(
                to_kurbo_rect(rounded.rect),
                radius,
                std_deviation,
                false,
                transform,
                color,
            );
            return true;
        }
        false
    }

    /// Draws a shape blurred by a Gaussian of `std_deviation`, in one
    /// color. `rounded` is the shape as a rounded rectangle when it is one.
    fn draw_shadow_shape(
        &mut self,
        path: &BezPath,
        fill_rule: Fill,
        shape: ShadowShape,
        std_deviation: f64,
        color: AlphaColor<Srgb>,
    ) {
        let transform = self.device_transform();

        // Without a blur the paint of the Skia backend has no filter: the
        // shape is filled, with anti-aliased edges whatever the edge mode.
        if std_deviation <= 0.0 {
            self.sink().fill(path, fill_rule, transform, &VelloScenePaint::solid(color), BlendMode::default(), true);
            return;
        }

        if let ShadowShape::Box(rounded) = &shape {
            if self.try_draw_closed_form_shadow(rounded, std_deviation, transform, color) {
                return;
            }
        }

        self.draw_blurred_path(path, fill_rule, &shape, std_deviation, color);
    }

    /// Draws the fill of a path blurred by a Gaussian of `std_deviation`
    /// (in the units of the path), in one color.
    ///
    /// The shape is drawn through a blur layer by the CPU renderer, which
    /// every build of the backend has, into a scene of its own that is as
    /// large as the blur reaches inside the target, and the picture is
    /// composed into the scene of the context: under its clips, in every
    /// rendering mode.
    pub(super) fn draw_blurred_path(
        &mut self,
        path: &BezPath,
        fill_rule: Fill,
        shape: &ShadowShape,
        std_deviation: f64,
        color: AlphaColor<Srgb>,
    ) {
        #[cfg(not(feature = "hybrid-webgl"))]
        let _ = shape;
        let transform = self.device_transform();
        let reach = (BLUR_REACH * std_deviation * largest_scale(transform)).ceil() + 1.0;

        let target = kurbo::Rect::new(0.0, 0.0, self.sink().width() as f64, self.sink().height() as f64);
        let bounds = (transform * path).bounding_box().inflate(reach, reach).expand().intersect(target);
        if !(bounds.width() >= 1.0 && bounds.height() >= 1.0) {
            return;
        }
        let (width, height) = (bounds.width() as u16, bounds.height() as u16);

        // What of the shape lies beyond the scene still blurs into it: the
        // renderer draws as much of the content of a filter layer as its
        // filter reaches.
        let scene_transform = Affine::translate((-bounds.x0, -bounds.y0)) * transform;

        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        if self.draw_kept_shadow(path, fill_rule, transform, std_deviation, color, bounds) {
            return;
        }

        #[cfg(feature = "gpu")]
        if self.draw_blurred_path_in_compute_mode(path, fill_rule, scene_transform, std_deviation, color, bounds) {
            return;
        }

        #[cfg(feature = "hybrid-webgl")]
        if self.draw_blurred_shape_on_web_gl(path, fill_rule, shape, transform, scene_transform, std_deviation, color, bounds) {
            return;
        }

        // Nothing but the CPU mode should get here without a scene of the device: counted, so a
        // run shows what is left of this route in a GPU mode (#1139).
        let on_device = self.filter_scene_on_device();
        if !on_device && self.scene().rendering_mode() != crate::VelloRenderingMode::Cpu {
            crate::perf::count(crate::perf::Phase::ShadowOnCpu, u64::from(width) * u64::from(height) * 4);
        }

        // Transform-invariant shadow raster cache for CPU mode: one blurred
        // picture in shape space serves any translation, scale, or rotation,
        // matching the GPU/WebGL2 `shadow_raster` routes so animated shadows
        // are blurred once instead of every frame.
        if !on_device {
            if let Some(raster) = crate::shadow_gaussian::shadow_raster(path.bounding_box(), std_deviation, transform) {
                let (texels_x, texels_y) = (raster.size.0 as u16, raster.size.1 as u16);
                let key = ShadowKey::new(path, fill_rule, raster.to_texels, std_deviation, color, texels_x, texels_y);
                let image = match ShadowPictures::get(&key) {
                    Some(image) => image,
                    None => {
                        let mut scene = self.create_filter_scene(texels_x, texels_y);
                        scene.push_filter_layer(
                            &VelloSceneFilter::Blur { std_deviation: std_deviation as f32 },
                            raster.to_texels,
                        );
                        scene.fill(
                            path,
                            fill_rule,
                            raster.to_texels,
                            &VelloScenePaint::solid(color),
                            BlendMode::default(),
                            true,
                        );
                        scene.pop_layer();
                        let image = self.render_filter_scene_to_image(&mut *scene, crate::perf::Phase::ShadowAsImage);
                        ShadowPictures::insert(key, image.clone());
                        image
                    }
                };
                let place = transform * raster.to_texels.inverse();
                let [pa, pb, pc, pd, ptx, pty] = place.as_coeffs();
                let is_pixel_aligned = pb == 0.0
                    && pc == 0.0
                    && (pa - 1.0).abs() < 1e-4
                    && (pd - 1.0).abs() < 1e-4
                    && (ptx - ptx.round()).abs() < 1e-3
                    && (pty - pty.round()).abs() < 1e-3;
                let paint = VelloScenePaint {
                    brush: VelloSceneBrush::Image(VelloSceneImage {
                        image,
                        x_extend: Extend::Pad,
                        y_extend: Extend::Pad,
                        quality: if is_pixel_aligned { ImageQuality::Low } else { ImageQuality::Medium },
                        alpha: 1.0,
                    }),
                    transform: place,
                };
                self.sink().fill_rect(bounds, Affine::IDENTITY, &paint, BlendMode::default(), false);
                return;
            }
        }

        // A picture the CPU renderer makes is kept: the same shadow at
        // another place on whole pixels, or in the next frame, is the same
        // picture.
        let key = (!on_device)
            .then(|| ShadowKey::new(path, fill_rule, scene_transform, std_deviation, color, width, height));
        if let Some(image) = key.as_ref().and_then(ShadowPictures::get) {
            self.draw_image_at_pixels(image, bounds.x0, bounds.y0);
            return;
        }

        let mut scene = self.create_filter_scene(width, height);
        scene.push_filter_layer(&VelloSceneFilter::Blur { std_deviation: std_deviation as f32 }, scene_transform);
        scene.fill(path, fill_rule, scene_transform, &VelloScenePaint::solid(color), BlendMode::default(), true);
        scene.pop_layer();

        match key {
            Some(key) => {
                let image = self.render_filter_scene_to_image(&mut *scene, crate::perf::Phase::ShadowAsImage);
                ShadowPictures::insert(key, image.clone());
                self.draw_image_at_pixels(image, bounds.x0, bounds.y0);
            }
            None => {
                self.draw_filter_scene(&mut *scene, bounds.x0, bounds.y0, width, height, crate::perf::Phase::ShadowAsImage)
            }
        }
    }

    /// In a GPU mode, on its device: one picture of the shadow in the space of the shape, which
    /// serves every scale and rotation, so a shadow under an animated transform is blurred once.
    /// `false` when no picture can stand for it (`shadow_raster`) or the device failed.
    #[cfg(any(feature = "hybrid", feature = "gpu"))]
    fn draw_kept_shadow(
        &mut self,
        path: &BezPath,
        fill_rule: Fill,
        transform: Affine,
        std_deviation: f64,
        color: AlphaColor<Srgb>,
        bounds: kurbo::Rect,
    ) -> bool {
        let mode = self.scene().rendering_mode();
        if mode == crate::VelloRenderingMode::Cpu {
            return false;
        }
        let Some(device) = self.scene().device().cloned() else {
            return false;
        };
        if !self.draws_on_device(&device) {
            return false;
        }
        let Some(raster) = crate::shadow_gaussian::shadow_raster(path.bounding_box(), std_deviation, transform) else {
            return false;
        };
        let (texels_x, texels_y) = (raster.size.0 as u16, raster.size.1 as u16);
        let key = ShadowKey::new(path, fill_rule, raster.to_texels, std_deviation, color, texels_x, texels_y);
        let bytes = u64::from(raster.size.0) * u64::from(raster.size.1) * 4;
        let made = || crate::perf::count(crate::perf::Phase::ShadowAsImage, bytes);
        let Some(texture) =
            crate::gpu::shadow_blur::kept_picture(&device, mode, path, fill_rule, &raster, key, color, made)
        else {
            return false;
        };
        let paint = VelloScenePaint {
            brush: VelloSceneBrush::Texture(crate::scene::VelloSceneTexture {
                texture,
                x_extend: Extend::Pad,
                y_extend: Extend::Pad,
                quality: ImageQuality::Medium,
                alpha: 1.0,
            }),
            transform: transform * raster.to_texels.inverse(),
        };
        self.sink().fill_rect(bounds, Affine::IDENTITY, &paint, BlendMode::default(), false);
        true
    }

    /// In the compute mode, on its device: the blur of `gpu/shadow_blur.rs`, which needs no filter
    /// layers, composed over `bounds` under the clips of the context. A failure of the device
    /// draws no shadow rather than a picture of the CPU renderer. `false` in any other scene.
    #[cfg(feature = "gpu")]
    fn draw_blurred_path_in_compute_mode(
        &mut self,
        path: &BezPath,
        fill_rule: Fill,
        to_area: Affine,
        std_deviation: f64,
        color: AlphaColor<Srgb>,
        bounds: kurbo::Rect,
    ) -> bool {
        if self.scene().rendering_mode() != crate::VelloRenderingMode::Gpu {
            return false;
        }
        let Some(device) = self.scene().device().cloned() else {
            return false;
        };
        if !self.draws_on_device(&device) {
            return false;
        }
        let (width, height) = (bounds.width() as u16, bounds.height() as u16);
        crate::perf::count(crate::perf::Phase::ShadowAsImage, u64::from(width) * u64::from(height) * 4);
        let Some(blurred) =
            crate::gpu::shadow_blur::blurred_shape(&device, path, fill_rule, to_area, std_deviation, color, width, height)
        else {
            return true;
        };
        let quality = if blurred.reduced { ImageQuality::Medium } else { ImageQuality::Low };
        let paint = VelloScenePaint {
            brush: VelloSceneBrush::Texture(crate::scene::VelloSceneTexture {
                texture: blurred.texture,
                x_extend: Extend::Pad,
                y_extend: Extend::Pad,
                quality,
                alpha: 1.0,
            }),
            transform: Affine::translate((bounds.x0, bounds.y0)) * blurred.to_area,
        };
        let area = kurbo::Rect::new(bounds.x0, bounds.y0, bounds.x0 + f64::from(width), bounds.y0 + f64::from(height));
        self.sink().fill_rect(area, Affine::IDENTITY, &paint, BlendMode::default(), false);
        true
    }

    /// Draws an image with its pixels on the pixels of the scene of the
    /// context, its top left pixel at (`x`, `y`).
    pub(super) fn draw_image_at_pixels(&mut self, image: peniko::ImageData, x: f64, y: f64) {
        let (width, height) = (image.width as f64, image.height as f64);
        let brush = VelloSceneBrush::Image(VelloSceneImage {
            image,
            x_extend: Extend::Pad,
            y_extend: Extend::Pad,
            quality: ImageQuality::Low,
            alpha: 1.0,
        });

        self.draw_brush_at_pixels(brush, x, y, width, height);
    }

    /// Fills the rectangle of `width` by `height` pixels at (`x`, `y`) of
    /// the scene of the context with a brush whose first pixel lies there.
    pub(super) fn draw_brush_at_pixels(&mut self, brush: VelloSceneBrush, x: f64, y: f64, width: f64, height: f64) {
        let rect = kurbo::Rect::new(x, y, x + width, y + height);
        let paint = VelloScenePaint { brush, transform: Affine::translate((x, y)) };

        self.sink().fill_rect(rect, Affine::IDENTITY, &paint, BlendMode::default(), false);
    }
}

/// What casts a shadow: a box, or for an inset shadow what lies around its hole.
// Only the passes of WebGL2 read what lies around a hole; the other routes blur the path.
#[cfg_attr(not(feature = "hybrid-webgl"), allow(dead_code))]
#[derive(Clone, Copy, Debug)]
pub(crate) enum ShadowShape {
    Box(RoundedRect),
    Around { outer: Rect, hole: Option<RoundedRect> },
}

#[cfg(feature = "hybrid-webgl")]
impl DrawingContextImpl {
    /// On the canvas of a WebGL2 context: the passes of `web_gl/shadow_programs.rs` over the
    /// bounds of the shadow, composed under the clips of the context. A failure of the context
    /// draws no shadow rather than a picture of the CPU renderer. `false` in any other scene,
    /// which is the gap #1139 keeps open.
    #[allow(clippy::too_many_arguments)]
    fn draw_blurred_shape_on_web_gl(
        &mut self,
        path: &BezPath,
        fill_rule: Fill,
        shape: &ShadowShape,
        transform: Affine,
        to_area: Affine,
        std_deviation: f64,
        color: AlphaColor<Srgb>,
        bounds: kurbo::Rect,
    ) -> bool {
        use crate::web_gl::shadow_programs::{blurred_shadow, kept_shadow};
        let Some(gpu) = self.scene().web_gl_gpu() else {
            return false;
        };
        if self.sink_origin != kurbo::Vec2::ZERO {
            return false;
        }
        // A lost context shows nothing, and what it kept is gone with it.
        if gpu.is_context_lost() {
            return true;
        }
        let (width, height) = (bounds.width() as u16, bounds.height() as u16);
        // One picture in the space of the shape serves every scale and rotation; a shape it cannot
        // stand for is blurred for the pixels of this transform.
        let raster = crate::shadow_gaussian::shadow_raster(path.bounding_box(), std_deviation, transform);
        let key = match &raster {
            Some(raster) => {
                let (x, y) = (raster.size.0 as u16, raster.size.1 as u16);
                ShadowKey::new(path, fill_rule, raster.to_texels, std_deviation, color, x, y)
            }
            None => ShadowKey::new(path, fill_rule, to_area, std_deviation, color, width, height),
        };
        let shadow = match gpu.kept_shadow(&key) {
            Some(shadow) => shadow,
            None => {
                let [red, green, blue, alpha] = color.components;
                let premultiplied = [red * alpha, green * alpha, blue * alpha, alpha];
                let (made, bytes) = match &raster {
                    Some(raster) => (
                        kept_shadow(&gpu, shape, raster, premultiplied),
                        u64::from(raster.size.0) * u64::from(raster.size.1) * 4,
                    ),
                    None => (
                        blurred_shadow(
                            &gpu,
                            shape,
                            to_area,
                            std_deviation,
                            premultiplied,
                            u32::from(width),
                            u32::from(height),
                        ),
                        u64::from(width) * u64::from(height) * 4,
                    ),
                };
                crate::perf::count(crate::perf::Phase::ShadowAsImage, bytes);
                let shadow = match made {
                    Ok(Some(shadow)) => shadow,
                    Ok(None) => return true,
                    Err(error) => {
                        crate::web_gl::log_render_failure(&error);
                        return true;
                    }
                };
                gpu.keep_shadow(key, shadow.clone());
                shadow
            }
        };
        let area = kurbo::Rect::new(bounds.x0, bounds.y0, bounds.x0 + f64::from(width), bounds.y0 + f64::from(height));
        // A kept picture is resampled through the transform; the other lies one texel per pixel.
        let (place, quality) = match &raster {
            Some(raster) => (transform * raster.to_texels.inverse(), ImageQuality::Medium),
            None => (
                Affine::translate((bounds.x0 - shadow.offset, bounds.y0 - shadow.offset)),
                ImageQuality::Low,
            ),
        };
        self.sink().fill_rect_with_web_gl_texture(
            area,
            Affine::IDENTITY,
            &shadow.texture,
            shadow.size,
            place,
            1.0,
            BlendMode::default(),
            quality,
        );
        true
    }
}

/// What makes the picture of a blurred shape: the shape in the pixels of
/// its scene, how it is filled, the blur, the color and the size of the
/// scene. The numbers are kept as their bits: a picture is reused for the
/// very same shape only.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct ShadowKey {
    path: Vec<u64>,
    fill_rule: u8,
    std_deviation: u64,
    color: [u32; 4],
    size: (u16, u16),
}

impl ShadowKey {
    fn new(
        path: &BezPath,
        fill_rule: Fill,
        transform: Affine,
        std_deviation: f64,
        color: AlphaColor<Srgb>,
        width: u16,
        height: u16,
    ) -> Self {
        let mut points = Vec::with_capacity(path.elements().len() * 5);
        let mut push = |tag: u64, element_points: &[kurbo::Point]| {
            points.push(tag);
            for point in element_points {
                let point = transform * *point;
                points.push(point.x.to_bits());
                points.push(point.y.to_bits());
            }
        };
        for element in path.elements() {
            match *element {
                kurbo::PathEl::MoveTo(p) => push(0, &[p]),
                kurbo::PathEl::LineTo(p) => push(1, &[p]),
                kurbo::PathEl::QuadTo(a, b) => push(2, &[a, b]),
                kurbo::PathEl::CurveTo(a, b, c) => push(3, &[a, b, c]),
                kurbo::PathEl::ClosePath => push(4, &[]),
            }
        }
        Self {
            path: points,
            fill_rule: matches!(fill_rule, Fill::EvenOdd) as u8,
            std_deviation: std_deviation.to_bits(),
            color: color.components.map(f32::to_bits),
            size: (width, height),
        }
    }
}

/// The pictures of blurred shapes the CPU renderer made, kept on the thread
/// that draws: a box shadow without a closed form is the same picture from
/// frame to frame. The pictures used least recently go once they hold more
/// than [`ShadowPictures::BYTES`].
struct ShadowPictures {
    pictures: std::collections::HashMap<ShadowKey, (peniko::ImageData, u64)>,
    bytes: usize,
    uses: u64,
}

ferroui_rendering_contracts::ferro_thread_local! {
    static SHADOW_PICTURES: std::cell::RefCell<Option<ShadowPictures>> = const { std::cell::RefCell::new(None) };
}

impl ShadowPictures {
    /// The most pixel bytes the pictures of a thread hold.
    const BYTES: usize = 32 * 1024 * 1024;

    fn get(key: &ShadowKey) -> Option<peniko::ImageData> {
        SHADOW_PICTURES
            .try_with(|pictures| {
                let mut pictures = pictures.borrow_mut();
                let pictures = pictures.as_mut()?;
                pictures.uses += 1;
                let uses = pictures.uses;
                let (image, used) = pictures.pictures.get_mut(key)?;
                *used = uses;
                Some(image.clone())
            })
            .ok()
            .flatten()
    }

    fn insert(key: ShadowKey, image: peniko::ImageData) {
        let size = image.data.data().len();
        if size > Self::BYTES / 4 {
            return;
        }
        let _ = SHADOW_PICTURES.try_with(|pictures| {
            let mut pictures = pictures.borrow_mut();
            let pictures = pictures.get_or_insert_with(|| ShadowPictures {
                pictures: std::collections::HashMap::new(),
                bytes: 0,
                uses: 0,
            });
            pictures.uses += 1;
            if let Some((old, _)) = pictures.pictures.insert(key, (image, pictures.uses)) {
                pictures.bytes -= old.data.data().len();
            }
            pictures.bytes += size;

            if pictures.bytes > Self::BYTES {
                let mut by_use: Vec<(u64, ShadowKey)> =
                    pictures.pictures.iter().map(|(key, (_, used))| (*used, key.clone())).collect();
                use ferroui_system::collections::SharedSort;
                by_use.sort_shared_by_key(|(used, _)| *used);
                for (_, key) in by_use {
                    if pictures.bytes <= Self::BYTES / 2 {
                        break;
                    }
                    if let Some((image, _)) = pictures.pictures.remove(&key) {
                        pictures.bytes -= image.data.data().len();
                    }
                }
            }
        });
    }
}
