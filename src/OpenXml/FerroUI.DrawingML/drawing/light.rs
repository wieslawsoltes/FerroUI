//! The light on a shape with a depth: a light rig (ECMA-376 Part 1, 20.1.10.30) and what a
//! material (20.1.10.50) makes of it.
//!
//! The strengths of the rigs `threePt`, `twoPt` and `harsh` and of the materials were measured in
//! pictures that PowerPoint made. The others are near to how they look there.

use crate::color::Rgba;
use crate::three_d::{Rotation3D, Scene3D};

/// A direction or a light: x to the right, y down, z from the face of the shape to the viewer.
pub(super) type Vector = [f64; 3];

/// The direction out of the face of a shape.
pub(super) const FRONT: Vector = [0.0, 0.0, 1.0];

/// A light from everywhere and two lights from a side. The length of a light is its strength.
#[derive(Clone, Copy)]
struct Rig {
    around: f64,
    key: Vector,
    fill: Vector,
    color: [f64; 3],
}

/// How a material throws light back: in all directions, and like a mirror.
#[derive(Clone, Copy)]
struct Material {
    diffuse: f64,
    gloss: f64,
    /// How narrow the bright spot is.
    polish: i32,
}

/// The light on a shape as a camera sees it.
#[derive(Clone, Copy)]
pub(super) struct Lighting {
    rig: Rig,
    material: Material,
    /// To the viewer.
    view: Vector,
    /// The axes of the shape as the camera sees them, for cameras whose lights stand still while
    /// the shape turns.
    turned: Option<[Vector; 3]>,
}

fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn normalized(vector: Vector) -> Vector {
    let length = dot(vector, vector).sqrt();
    if length == 0.0 {
        vector
    } else {
        vector.map(|part| part / length)
    }
}

impl Rig {
    fn named(name: &str) -> Self {
        const WHITE: [f64; 3] = [1.0; 3];
        let (around, key, fill, color) = match name {
            "twoPt" | "legacyNormal1" | "legacyNormal2" | "legacyNormal3" | "legacyNormal4" => {
                (0.24, [-0.28, 0.0, 0.74], [-0.09, 0.44, 0.0], WHITE)
            }
            "harsh" | "legacyHarsh1" | "legacyHarsh2" | "legacyHarsh3" | "legacyHarsh4" => {
                (0.45, [-0.95, -0.35, 0.37], [-0.09, 0.42, 0.02], WHITE)
            }
            "balanced" => (0.3, [-0.35, 0.5, 0.45], [0.3, -0.2, 0.25], WHITE),
            "soft" => (0.45, [-0.2, -0.45, 0.5], [0.1, 0.2, 0.05], WHITE),
            "flood" => (0.45, [-0.15, -0.5, 0.45], [0.15, 0.3, 0.1], WHITE),
            "contrasting" => (0.1, [-0.6, -0.5, 0.6], [0.5, 0.45, 0.25], WHITE),
            "glow" | "brightRoom" => (0.6, [-0.1, -0.35, 0.4], [0.1, 0.15, 0.05], WHITE),
            "morning" => (0.3, [-0.35, -0.55, 0.6], [0.1, 0.35, 0.1], [1.0, 0.98, 0.9]),
            "sunrise" | "sunset" => (0.25, [-0.55, -0.45, 0.6], [0.2, 0.35, 0.15], [1.0, 0.93, 0.8]),
            "chilly" | "freezing" => (0.35, [-0.3, -0.55, 0.55], [0.15, 0.35, 0.1], [0.93, 0.97, 1.0]),
            _ => (0.14, [-0.37, -0.6, 0.93], [-0.11, 0.91, 0.0], WHITE),
        };
        Self { around, key, fill, color }
    }

    fn map(self, change: impl Fn(Vector) -> Vector) -> Self {
        Self { key: change(self.key), fill: change(self.fill), ..self }
    }
}

impl Material {
    /// `None` is the material that no light changes.
    fn named(name: &str) -> Option<Self> {
        let (diffuse, gloss, polish) = match name {
            "flat" => return None,
            "matte" | "legacyMatte" | "powder" | "translucentPowder" => (1.0, 0.0, 1),
            "plastic" | "legacyPlastic" | "clear" | "dkEdge" => (1.0, 0.84, 10),
            "metal" | "softmetal" => (1.0, 1.0, 10),
            "legacyMetal" => (0.68, 1.4, 14),
            _ => (1.0, 0.37, 7),
        };
        Some(Self { diffuse, gloss, polish })
    }
}

impl Lighting {
    /// `None` when the colors stay as they are.
    pub(super) fn new(scene: &Scene3D, material: Option<&str>) -> Option<Self> {
        if matches!(&*scene.light, "flat" | "legacyFlat1" | "legacyFlat2" | "legacyFlat3" | "legacyFlat4") {
            return None;
        }
        let material = Material::named(material.unwrap_or_default())?;
        let rotation = scene.light_rotation.unwrap_or_default();
        let side =
            ["t", "tr", "r", "br", "b", "bl", "l", "tl"].iter().position(|name| *name == &*scene.light_direction);
        let turn = side.unwrap_or(0) as f64 * 45.0 + Rotation3D::to_degrees(rotation.revolution);
        let (sin, cos) = turn.to_radians().sin_cos();
        let (sin_lat, cos_lat) = Rotation3D::to_degrees(rotation.latitude).to_radians().sin_cos();
        let (sin_lon, cos_lon) = Rotation3D::to_degrees(rotation.longitude).to_radians().sin_cos();
        let rig = Rig::named(&scene.light).map(|[x, y, z]| {
            let (x, y) = (x * cos - y * sin, x * sin + y * cos);
            let (y, z) = (y * cos_lat - z * sin_lat, y * sin_lat + z * cos_lat);
            [x * cos_lon + z * sin_lon, y, -x * sin_lon + z * cos_lon]
        });
        let axes = scene.axes();
        let turned = scene.camera.starts_with("legacy").then_some(axes);
        let view = if turned.is_some() { FRONT } else { axes.map(|axis| axis[2]) };
        Some(Self { rig, material, view, turned })
    }

    /// What a surface does with its color: the factor of it, and the light that is thrown back.
    pub(super) fn on(&self, normal: Vector) -> (f64, f64) {
        let normal = match self.turned {
            Some([x, y, z]) => [0, 1, 2].map(|part| dot(normal, [x[part], y[part], z[part]])),
            None => normal,
        };
        let Rig { around, key, fill, .. } = self.rig;
        let diffuse = around + dot(key, normal).max(0.0) + dot(fill, normal).max(0.0);
        let mirrored = |light: Vector| {
            let strength = dot(light, light).sqrt();
            let [x, y, z] = normalized(light);
            let half = normalized([x + self.view[0], y + self.view[1], z + self.view[2]]);
            strength * dot(half, normal).max(0.0).powi(self.material.polish)
        };
        let gloss = if self.material.gloss > 0.0 { mirrored(key) + 0.25 * mirrored(fill) } else { 0.0 };
        (self.material.diffuse * diffuse, self.material.gloss * gloss)
    }

    /// The color of a surface. A flat one has no bright spot before an old camera.
    pub(super) fn shade(&self, normal: Vector, is_curved: bool, color: Rgba) -> Rgba {
        let (factor, gloss) = self.on(normal);
        self.apply(factor, if is_curved || self.turned.is_none() { gloss } else { 0.0 }, color)
    }

    /// The color of the face or the back of a shape, which have no bright spot.
    pub(super) fn face(&self, normal: Vector, color: Rgba) -> Rgba {
        self.apply(self.on(normal).0, 0.0, color)
    }

    fn apply(&self, factor: f64, gloss: f64, color: Rgba) -> Rgba {
        let [red, green, blue] = self.rig.color;
        let lit = |part: f64, tint: f64| ((part * factor + gloss) * tint).clamp(0.0, 1.0);
        Rgba {
            red: lit(color.red, red),
            green: lit(color.green, green),
            blue: lit(color.blue, blue),
            alpha: color.alpha,
        }
    }

    /// What is laid over a face of about this color to make it as light as a surface.
    pub(super) fn cover(&self, normal: Vector, color: Rgba) -> Rgba {
        let ((factor, gloss), face) = (self.on(normal), self.on(FRONT));
        let (factor, gloss) = (factor / face.0.max(0.01), (gloss - face.1).max(0.0));
        let (dark, rest) = (1.0 - factor, 1.0 - factor - gloss);
        if rest > 0.0 {
            let gray = gloss / dark;
            return Rgba { red: gray, green: gray, blue: gray, alpha: dark.min(1.0) };
        }
        let color = ((color.red + color.green + color.blue) / 3.0).clamp(0.2, 0.8);
        Rgba { alpha: ((gloss - dark * color) / (1.0 - color)).clamp(0.0, 1.0), ..Rgba::WHITE }
    }
}
