use crate::media::Color;
use crate::platform::MultiplyLayerFactors;
use crate::{Matrix, PixelSize, Point, Rect, Vector3D};
use std::sync::Arc;

/// The size of a cell of the light map grid of [`LightMap::size_for`], in
/// units (the grid of 0.4; the render walk samples the map by device pixels,
/// [`LightMap::size_for_scale`]).
pub const LIGHT_MAP_CELL: f64 = 4.0;

/// The largest number of cells of the grid of [`LightMap::size_for`] along a
/// side.
pub const LIGHT_MAP_MAX_CELLS: i32 = 128;

/// The distance, in device pixels, between two samples of a light map.
pub const LIGHT_MAP_SAMPLE_SPACING: f64 = 2.0;

/// The largest number of samples of a light map along a side.
pub const LIGHT_MAP_MAX_SAMPLES: i32 = 1024;

/// The largest factor of a light map: a light up to this many times the
/// full light brightens the content.
pub const LIGHT_MAP_MAX_SCALE: f64 = 16.0;

// --- the light math ----------------------------------------------------------------

/// An amount of light per channel: 0 is none, 1 is full.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LightColor {
    /// The red channel.
    pub r: f64,
    /// The green channel.
    pub g: f64,
    /// The blue channel.
    pub b: f64,
}

impl LightColor {
    /// No light.
    pub const BLACK: LightColor = LightColor { r: 0.0, g: 0.0, b: 0.0 };

    /// Full white light.
    pub const WHITE: LightColor = LightColor { r: 1.0, g: 1.0, b: 1.0 };

    /// A light of the given channels.
    pub const fn new(r: f64, g: f64, b: f64) -> LightColor {
        LightColor { r, g, b }
    }

    /// The light of a colour at an intensity: the channels and the alpha of
    /// the colour as fractions, times the intensity.
    ///
    /// Deviation (winui-composition.md): the alpha of the colour of a light
    /// scales it (a transparent light lights nothing); WinUI does not say.
    pub fn from_color(color: Color, intensity: f64) -> LightColor {
        let scale = intensity.max(0.0) * color.a as f64 / 255.0;
        LightColor {
            r: color.r as f64 / 255.0 * scale,
            g: color.g as f64 / 255.0 * scale,
            b: color.b as f64 / 255.0 * scale,
        }
    }

    /// The light times a factor.
    pub fn scale(self, factor: f64) -> LightColor {
        LightColor { r: self.r * factor, g: self.g * factor, b: self.b * factor }
    }

    /// The sum of two lights.
    pub fn add(self, other: LightColor) -> LightColor {
        LightColor { r: self.r + other.r, g: self.g + other.g, b: self.b + other.b }
    }

    /// The light between `self` (at 0) and `other` (at 1).
    pub fn lerp(self, other: LightColor, t: f64) -> LightColor {
        LightColor {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
        }
    }

    /// Every channel limited to 0..1.
    pub fn clamped(self) -> LightColor {
        LightColor { r: self.r.clamp(0.0, 1.0), g: self.g.clamp(0.0, 1.0), b: self.b.clamp(0.0, 1.0) }
    }

    /// The light-map pixel that turns content into content lit by this
    /// light under source-atop blending: premultiplied `(L - m, 1 - m)`, `m`
    /// the smallest channel, as RGBA bytes.
    pub fn atop_pixel(self) -> [u8; 4] {
        let light = self.clamped();
        let m = light.r.min(light.g).min(light.b);
        let byte = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
        [byte(light.r - m), byte(light.g - m), byte(light.b - m), byte(1.0 - m)]
    }
}

/// The attenuation of a point or spot light with the distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightAttenuation {
    /// The constant term of the denominator.
    pub constant: f64,
    /// The term proportional to the distance.
    pub linear: f64,
    /// The term proportional to the square of the distance.
    pub quadratic: f64,
    /// The distance up to which the light is attenuated as at this distance.
    pub min_cutoff: f64,
    /// The distance beyond which the light lights nothing.
    pub max_cutoff: f64,
}

impl LightAttenuation {
    /// No attenuation (the default of WinUI: constant 1).
    pub const NONE: LightAttenuation =
        LightAttenuation { constant: 1.0, linear: 0.0, quadratic: 0.0, min_cutoff: 0.0, max_cutoff: f64::MAX };

    /// The factor of the light at `distance`: none beyond the maximum
    /// cutoff, `1 / (constant + linear * d + quadratic * d^2)` with the
    /// distance raised to the minimum cutoff otherwise (1 when the
    /// denominator is not positive).
    ///
    /// Deviation (winui-composition.md): WinUI does not say how the cutoffs
    /// apply; closer than the minimum cutoff the light is attenuated as at
    /// the cutoff, beyond the maximum cutoff it lights nothing.
    pub fn factor(&self, distance: f64) -> f64 {
        if distance > self.max_cutoff {
            return 0.0;
        }
        let d = distance.max(self.min_cutoff).max(0.0);
        let denominator = self.constant + self.linear * d + self.quadratic * d * d;
        if denominator <= 0.0 {
            1.0
        } else {
            1.0 / denominator
        }
    }
}

fn length(v: Vector3D) -> f64 {
    (v.x * v.x + v.y * v.y + v.z * v.z).sqrt()
}

/// `N.L` of a flat visual facing +Z at `point` for a light at `position`:
/// `z / distance`, 0 for a light at or below the plane. Also the distance.
pub fn point_light_incidence(position: Vector3D, point: Point) -> (f64, f64) {
    let to_light = Vector3D::new(position.x - point.x, position.y - point.y, position.z);
    let distance = length(to_light);
    if distance <= 0.0 || position.z <= 0.0 {
        return (0.0, distance);
    }
    (position.z / distance, distance)
}

/// `N.L` of a flat visual facing +Z for a distant light shining in
/// `direction`: `-z / |direction|`, 0 for a light from behind or a zero
/// direction.
pub fn distant_light_incidence(direction: Vector3D) -> f64 {
    let len = length(direction);
    if len <= 0.0 {
        return 0.0;
    }
    (-direction.z / len).max(0.0)
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where `point` is in the cones of a spot light at `position` shining in
/// `direction`: 1 inside the inner cone, 0 outside the outer cone, a smooth
/// step between. The angles are from the direction to the edge of the cone;
/// an inner angle wider than the outer one is the outer one.
pub fn spot_light_cone(
    position: Vector3D,
    direction: Vector3D,
    inner_cone_angle: f64,
    outer_cone_angle: f64,
    point: Point,
) -> f64 {
    let to_point = Vector3D::new(point.x - position.x, point.y - position.y, -position.z);
    let (to_point_length, direction_length) = (length(to_point), length(direction));
    if to_point_length <= 0.0 || direction_length <= 0.0 {
        return 0.0;
    }
    let cos_angle = (to_point.x * direction.x + to_point.y * direction.y + to_point.z * direction.z)
        / (to_point_length * direction_length);
    let outer = outer_cone_angle.clamp(0.0, std::f64::consts::PI);
    let inner = inner_cone_angle.clamp(0.0, outer);
    let (cos_inner, cos_outer) = (inner.cos(), outer.cos());
    if cos_angle >= cos_inner {
        return 1.0;
    }
    if cos_angle <= cos_outer || cos_inner <= cos_outer {
        return 0.0;
    }
    smoothstep((cos_angle - cos_outer) / (cos_inner - cos_outer))
}

/// A light in its coordinate space, on the plane `z = 0` of that space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LightSource {
    /// The same light everywhere.
    Ambient { color: LightColor },
    /// A light from far away shining in `direction`.
    Distant { color: LightColor, direction: Vector3D },
    /// A light at `position`.
    Point { color: LightColor, position: Vector3D, attenuation: LightAttenuation },
    /// A light at `position` shining into the cones around `direction`.
    Spot {
        inner_color: LightColor,
        outer_color: LightColor,
        position: Vector3D,
        direction: Vector3D,
        inner_cone_angle: f64,
        outer_cone_angle: f64,
        attenuation: LightAttenuation,
    },
}

impl LightSource {
    /// The light at `point` of the plane `z = 0` (not clamped).
    pub fn light_at(&self, point: Point) -> LightColor {
        match *self {
            LightSource::Ambient { color } => color,
            LightSource::Distant { color, direction } => color.scale(distant_light_incidence(direction)),
            LightSource::Point { color, position, attenuation } => {
                let (incidence, distance) = point_light_incidence(position, point);
                color.scale(incidence * attenuation.factor(distance))
            }
            LightSource::Spot {
                inner_color,
                outer_color,
                position,
                direction,
                inner_cone_angle,
                outer_cone_angle,
                attenuation,
            } => {
                let cone = spot_light_cone(position, direction, inner_cone_angle, outer_cone_angle, point);
                if cone <= 0.0 {
                    return LightColor::BLACK;
                }
                let (incidence, distance) = point_light_incidence(position, point);
                // Deviation (winui-composition.md): between the cones the
                // colour goes from the inner to the outer one and the light
                // falls off to nothing at the edge of the outer cone.
                outer_color.lerp(inner_color, cone).scale(cone * incidence * attenuation.factor(distance))
            }
        }
    }
}

/// How a surface reflects the lights: the amounts of the ambient, diffuse
/// and specular lighting and the shininess of the specular highlight (the
/// members of the scene lighting effect of WinUI).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightingMaterial {
    pub ambient: f64,
    pub diffuse: f64,
    pub specular: f64,
    pub shine: f64,
}

impl LightingMaterial {
    /// The lighting of the content of a visual: ambient and diffuse at full
    /// amount, no specular (WinUI's lights light visuals diffusely).
    pub const VISUAL: LightingMaterial = LightingMaterial { ambient: 1.0, diffuse: 1.0, specular: 0.0, shine: 16.0 };
}

/// The specular (Blinn-Phong) factor of a flat surface facing +Z, seen from
/// +Z, for light arriving from `to_light`: `(N.H)^shine`.
fn specular_factor(to_light: Vector3D, shine: f64) -> f64 {
    let len = length(to_light);
    if len <= 0.0 || to_light.z <= 0.0 {
        return 0.0;
    }
    let half = Vector3D::new(to_light.x / len, to_light.y / len, to_light.z / len + 1.0);
    let half_length = length(half);
    if half_length <= 0.0 {
        return 0.0;
    }
    (half.z / half_length).max(0.0).powf(shine.max(1.0))
}

impl LightSource {
    /// The light at `point` of the plane `z = 0` reflected by `material`
    /// (not clamped): the ambient light times the ambient amount, the other
    /// lights times the diffuse amount and `N.L`, plus their specular
    /// highlight times the specular amount.
    pub fn lit_at(&self, point: Point, material: &LightingMaterial) -> LightColor {
        if let LightSource::Ambient { color } = *self {
            return color.scale(material.ambient);
        }
        let diffuse = if material.diffuse == 0.0 { LightColor::BLACK } else { self.light_at(point).scale(material.diffuse) };
        if material.specular == 0.0 {
            return diffuse;
        }
        let specular = match *self {
            LightSource::Ambient { .. } => LightColor::BLACK,
            LightSource::Distant { color, direction } => {
                color.scale(specular_factor(Vector3D::new(-direction.x, -direction.y, -direction.z), material.shine))
            }
            LightSource::Point { color, position, attenuation } => {
                let to_light = Vector3D::new(position.x - point.x, position.y - point.y, position.z);
                color.scale(specular_factor(to_light, material.shine) * attenuation.factor(length(to_light)))
            }
            LightSource::Spot {
                inner_color,
                outer_color,
                position,
                direction,
                inner_cone_angle,
                outer_cone_angle,
                attenuation,
            } => {
                let cone = spot_light_cone(position, direction, inner_cone_angle, outer_cone_angle, point);
                if cone <= 0.0 {
                    LightColor::BLACK
                } else {
                    let to_light = Vector3D::new(position.x - point.x, position.y - point.y, position.z);
                    outer_color
                        .lerp(inner_color, cone)
                        .scale(cone * specular_factor(to_light, material.shine) * attenuation.factor(length(to_light)))
                }
            }
        };
        diffuse.add(specular.scale(material.specular))
    }
}

/// The lights that reach a visual, each with the transform from the space
/// of the visual to the space of the light.
#[derive(Clone, Debug, Default)]
pub struct LightMap {
    lights: Vec<(LightSource, Matrix)>,
}

impl LightMap {
    /// A map without lights.
    pub fn new() -> LightMap {
        LightMap::default()
    }

    /// Adds a light; `to_light_space` maps the coordinates of the lit visual
    /// to those of the coordinate space of the light.
    pub fn add(&mut self, source: LightSource, to_light_space: Matrix) {
        self.lights.push((source, to_light_space));
    }

    /// Whether the map has no lights.
    pub fn is_empty(&self) -> bool {
        self.lights.is_empty()
    }

    /// The lights, each with the transform from the coordinates of the lit
    /// visual to those of its coordinate space.
    pub fn lights(&self) -> &[(LightSource, Matrix)] {
        &self.lights
    }

    /// The light of a map whose light is the same at every point (no point
    /// or spot light, [`LightingParameters::is_uniform`]) reflected by
    /// `material`, not clamped: what each of its samples is.
    pub fn uniform_light(&self, material: &LightingMaterial) -> LightColor {
        self.lit_at(Point::default(), material)
    }

    /// The sum of the lights at `point` of the lit visual reflected by
    /// `material`, not clamped.
    pub fn lit_at(&self, point: Point, material: &LightingMaterial) -> LightColor {
        let mut light = LightColor::BLACK;
        for (source, to_light_space) in &self.lights {
            light = light.add(source.lit_at(to_light_space.transform(point), material));
        }
        light
    }

    /// The sum of the lights at `point` of the lit visual, clamped to 0..1.
    pub fn light_at(&self, point: Point) -> LightColor {
        self.lit_at(point, &LightingMaterial::VISUAL).clamped()
    }

    /// The size of the light map of `rect` on the grid of 0.4: a cell per
    /// [`LIGHT_MAP_CELL`] units, at least 2 and at most [`LIGHT_MAP_MAX_CELLS`].
    /// The render walk uses [`size_for_scale`](Self::size_for_scale).
    pub fn size_for(rect: Rect) -> PixelSize {
        let cells = |length: f64| ((length / LIGHT_MAP_CELL).ceil() as i32).clamp(2, LIGHT_MAP_MAX_CELLS);
        PixelSize::new(cells(rect.width), cells(rect.height))
    }

    /// The number of samples of the light map of `rect` along each side,
    /// for a visual drawn `device_scale` device pixels per unit: a sample
    /// every [`LIGHT_MAP_SAMPLE_SPACING`] device pixels, at least 2 and at
    /// most [`LIGHT_MAP_MAX_SAMPLES`].
    pub fn size_for_scale(rect: Rect, device_scale: f64) -> PixelSize {
        let scale = if device_scale.is_finite() && device_scale > 0.0 { device_scale } else { 1.0 };
        let samples = |length: f64| {
            ((length * scale / LIGHT_MAP_SAMPLE_SPACING).ceil().min(f64::from(LIGHT_MAP_MAX_SAMPLES)) as i32)
                .clamp(2, LIGHT_MAP_MAX_SAMPLES)
        };
        PixelSize::new(samples(rect.width), samples(rect.height))
    }

    /// The light (reflected by `material`) at the centre of each sample of
    /// the light map of `rect` at `size`, row by row from the top.
    fn samples(&self, rect: Rect, size: PixelSize, material: &LightingMaterial) -> Vec<LightColor> {
        let (columns, rows) = (size.width.max(1), size.height.max(1));
        let mut samples = Vec::with_capacity((columns * rows) as usize);
        for row in 0..rows {
            let y = rect.y + (row as f64 + 0.5) * rect.height / rows as f64;
            for column in 0..columns {
                let x = rect.x + (column as f64 + 0.5) * rect.width / columns as f64;
                samples.push(self.lit_at(Point::new(x, y), material));
            }
        }
        samples
    }

    /// The factors of the multiply layer that lights the content of `rect`:
    /// the light at each sample (reflected by `material`), over a scale of
    /// the brightest channel (at least 1, at most
    /// [`LIGHT_MAP_MAX_SCALE`]). `None` when the light is exactly full
    /// everywhere, so the layer would change nothing.
    pub fn factors(&self, rect: Rect, size: PixelSize, material: &LightingMaterial) -> Option<MultiplyLayerFactors> {
        let samples = self.samples(rect, size, material);
        if samples.iter().all(|light| light.r == 1.0 && light.g == 1.0 && light.b == 1.0) {
            return None;
        }
        let brightest = samples.iter().fold(0.0f64, |max, light| max.max(light.r).max(light.g).max(light.b));
        let scale = brightest.clamp(1.0, LIGHT_MAP_MAX_SCALE);
        let byte = |value: f64| (value / scale * 255.0).round().clamp(0.0, 255.0) as u8;
        let mut rgba = Vec::with_capacity(samples.len() * 4);
        for light in samples {
            rgba.extend_from_slice(&[byte(light.r), byte(light.g), byte(light.b), 255]);
        }
        Some(MultiplyLayerFactors { size, rgba: Arc::new(rgba), scale: scale as f32 })
    }

    /// The RGBA pixels (premultiplied, row by row from the top) of the
    /// source-atop light map of `rect` at `size` (for a drawing context
    /// without layer effects): each pixel the [`LightColor::atop_pixel`] of
    /// the light at the centre of its sample. `None` when the light is full
    /// everywhere, so the map would change nothing.
    pub fn pixels(&self, rect: Rect, size: PixelSize) -> Option<Vec<u8>> {
        let samples = self.samples(rect, size, &LightingMaterial::VISUAL);
        let mut pixels = Vec::with_capacity(samples.len() * 4);
        let mut changes = false;
        for light in samples {
            let pixel = light.atop_pixel();
            changes |= pixel[3] != 0;
            pixels.extend_from_slice(&pixel);
        }
        changes.then_some(pixels)
    }

    /// The opaque RGBA pixels (row by row from the top) of the lighting of
    /// a scene lighting effect over `rect` at `size`: the lights reflected
    /// by `material`, clamped to 1, at the centre of each sample.
    pub fn scene_pixels(&self, rect: Rect, size: PixelSize, material: &LightingMaterial) -> Vec<u8> {
        let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
        let mut pixels = Vec::with_capacity((size.width.max(1) * size.height.max(1) * 4) as usize);
        for light in self.samples(rect, size, material) {
            let light = light.clamped();
            pixels.extend_from_slice(&[channel(light.r), channel(light.g), channel(light.b), 255]);
        }
        pixels
    }
}

impl LightAttenuation {
    /// The attenuation with distances measured in units of `unit` pixels.
    pub fn in_units_of(self, unit: f64) -> LightAttenuation {
        LightAttenuation { linear: self.linear / unit, quadratic: self.quadratic / (unit * unit), ..self }
    }
}

impl LightSource {
    /// The light with its attenuation in units of `unit` pixels.
    pub fn with_distance_unit(self, unit: f64) -> LightSource {
        match self {
            LightSource::Point { color, position, attenuation } => {
                LightSource::Point { color, position, attenuation: attenuation.in_units_of(unit) }
            }
            LightSource::Spot {
                inner_color,
                outer_color,
                position,
                direction,
                inner_cone_angle,
                outer_cone_angle,
                attenuation,
            } => LightSource::Spot {
                inner_color,
                outer_color,
                position,
                direction,
                inner_cone_angle,
                outer_cone_angle,
                attenuation: attenuation.in_units_of(unit),
            },
            other => other,
        }
    }
}
