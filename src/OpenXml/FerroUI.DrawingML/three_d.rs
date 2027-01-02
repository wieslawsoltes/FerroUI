//! The 3D settings of a shape: the camera, the light, the bevels, the depth and the contour
//! (ECMA-376 Part 1, 20.1.4.1.35 and 20.1.5).

use crate::color::DrawingColor;
use crate::xml::{a, named_enum, ElementExt, Named};
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_openxml::{Element, Ns, SmallStr};
use std::sync::Arc;

/// Latitude, longitude and revolution, in 60,000ths of a degree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rotation3D {
    pub latitude: i32,
    pub longitude: i32,
    pub revolution: i32,
}

impl Rotation3D {
    fn degrees(latitude: f64, longitude: f64, revolution: f64) -> Self {
        let units = |degrees: f64| (degrees * 60_000.0).round() as i32;
        Self { latitude: units(latitude), longitude: units(longitude), revolution: units(revolution) }
    }

    fn read(element: &Element) -> Self {
        let angle = |name| element.int(name).unwrap_or(0);
        Self { latitude: angle("lat"), longitude: angle("lon"), revolution: angle("rev") }
    }

    fn write(self) -> Element {
        a("rot")
            .with_attr("lat", self.latitude.to_string())
            .with_attr("lon", self.longitude.to_string())
            .with_attr("rev", self.revolution.to_string())
    }

    pub fn is_zero(self) -> bool {
        self == Self::default()
    }
}

/// `a:scene3d`: from where a shape is seen, and how it is lit.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene3D {
    /// A name of `ST_PresetCameraType`.
    pub camera: SmallStr,
    /// The angle of view in 60,000ths of a degree; 0 is without perspective.
    pub field_of_view: Option<i32>,
    pub zoom: Option<i32>,
    /// The rotation in the place of the one of the preset.
    pub rotation: Option<Rotation3D>,
    /// A name of `ST_LightRigType`.
    pub light: SmallStr,
    /// A name of `ST_LightRigDirection`.
    pub light_direction: SmallStr,
    pub light_rotation: Option<Rotation3D>,
    /// `a:backdrop` and the extensions, as they are.
    pub others: Vec<Element>,
}

impl Default for Scene3D {
    fn default() -> Self {
        Self {
            camera: "orthographicFront".into(),
            field_of_view: None,
            zoom: None,
            rotation: None,
            light: "threePt".into(),
            light_direction: "t".into(),
            light_rotation: None,
            others: Vec::new(),
        }
    }
}

impl Scene3D {
    pub fn read(element: &Element) -> Self {
        let mut scene = Self::default();
        for child in element.elements() {
            let rotation = child.child_local("rot").map(Rotation3D::read);
            match &*child.local {
                "camera" => {
                    scene.camera = child.attr("prst").unwrap_or("orthographicFront").into();
                    scene.field_of_view = child.int("fov");
                    scene.zoom = child.percent("zoom");
                    scene.rotation = rotation;
                }
                "lightRig" => {
                    scene.light = child.attr("rig").unwrap_or("threePt").into();
                    scene.light_direction = child.attr("dir").unwrap_or("t").into();
                    scene.light_rotation = rotation;
                }
                _ => scene.others.push(child.clone()),
            }
        }
        scene
    }

    pub fn write(&self) -> Element {
        let mut camera = a("camera").with_attr("prst", self.camera.clone());
        camera.put("fov", self.field_of_view);
        camera.put("zoom", self.zoom);
        camera.push_some(self.rotation.map(Rotation3D::write));
        let mut light =
            a("lightRig").with_attr("rig", self.light.clone()).with_attr("dir", self.light_direction.clone());
        light.push_some(self.light_rotation.map(Rotation3D::write));
        a("scene3d").with_child(camera).with_child(light).with_children(self.others.iter().cloned())
    }

    /// The rotation that is seen: the one of the camera, or the one of its preset.
    pub fn seen_rotation(&self) -> Rotation3D {
        self.view().0
    }

    /// The rotation and the angle of view in degrees: those of the camera, or those of its preset.
    fn view(&self) -> (Rotation3D, f64) {
        let (latitude, longitude, revolution, field_of_view) = match &*self.camera {
            "isometricTopUp" => (324.736, 45.0, 60.0, 0.0),
            "isometricTopDown" => (35.264, 45.0, 300.0, 0.0),
            "isometricLeftUp" => (324.736, 45.0, 0.0, 0.0),
            "isometricLeftDown" => (35.264, 45.0, 0.0, 0.0),
            "isometricRightUp" => (35.264, 315.0, 0.0, 0.0),
            "isometricRightDown" => (324.736, 315.0, 0.0, 0.0),
            "isometricBottomUp" => (35.264, 315.0, 60.0, 0.0),
            "isometricBottomDown" => (324.736, 315.0, 300.0, 0.0),
            "isometricOffAxis1Left" => (18.0, 64.0, 0.0, 0.0),
            "isometricOffAxis1Right" => (18.0, 334.0, 0.0, 0.0),
            "isometricOffAxis1Top" => (301.3, 306.5, 57.7, 0.0),
            "isometricOffAxis2Left" => (18.0, 26.0, 0.0, 0.0),
            "isometricOffAxis2Right" => (18.0, 296.0, 0.0, 0.0),
            "isometricOffAxis2Top" => (301.3, 53.5, 302.3, 0.0),
            "isometricOffAxis3Left" => (342.0, 64.0, 0.0, 0.0),
            "isometricOffAxis3Right" => (342.0, 334.0, 0.0, 0.0),
            "isometricOffAxis3Bottom" => (58.7, 306.5, 302.3, 0.0),
            "isometricOffAxis4Left" => (342.0, 26.0, 0.0, 0.0),
            "isometricOffAxis4Right" => (342.0, 296.0, 0.0, 0.0),
            "isometricOffAxis4Bottom" => (58.7, 53.5, 57.7, 0.0),
            "perspectiveFront" => (0.0, 0.0, 0.0, 45.0),
            "perspectiveLeft" => (0.0, 20.0, 0.0, 45.0),
            "perspectiveRight" => (0.0, 340.0, 0.0, 45.0),
            "perspectiveAbove" => (340.0, 0.0, 0.0, 45.0),
            "perspectiveBelow" => (20.0, 0.0, 0.0, 45.0),
            "perspectiveAboveLeftFacing" => (20.0, 45.0, 0.0, 45.0),
            "perspectiveAboveRightFacing" => (20.0, 315.0, 0.0, 45.0),
            "perspectiveContrastingLeftFacing" => (10.4, 43.9, 356.4, 45.0),
            "perspectiveContrastingRightFacing" => (10.4, 316.1, 3.6, 45.0),
            "perspectiveHeroicLeftFacing" => (8.1, 34.5, 357.1, 80.0),
            "perspectiveHeroicRightFacing" => (8.1, 325.5, 2.9, 80.0),
            "perspectiveHeroicExtremeLeftFacing" => (8.1, 34.5, 357.1, 80.0),
            "perspectiveHeroicExtremeRightFacing" => (8.1, 325.5, 2.9, 80.0),
            "perspectiveRelaxed" => (309.6, 0.0, 0.0, 45.0),
            "perspectiveRelaxedModerately" => (324.8, 0.0, 0.0, 45.0),
            _ => (0.0, 0.0, 0.0, 0.0),
        };
        let rotation = self.rotation.unwrap_or_else(|| Rotation3D::degrees(latitude, longitude, revolution));
        (rotation, self.field_of_view.map_or(field_of_view, |angle| f64::from(angle) / 60_000.0))
    }

    /// The matrix that shows the plane `depth` behind (or, negative, before) the face of a shape as
    /// the camera sees it. `None` when the shape is seen from the front without a change.
    pub fn projection(&self, bounds: Rect, depth: f64) -> Option<Matrix> {
        let (rotation, field_of_view) = self.view();
        let oblique = self.oblique();
        if rotation.is_zero() && oblique == (0.0, 0.0) && (field_of_view == 0.0 || depth == 0.0) {
            return None;
        }
        let radians = |angle: i32| (f64::from(angle) / 60_000.0).to_radians();
        let (sin_lat, cos_lat) = radians(rotation.latitude).sin_cos();
        let (sin_lon, cos_lon) = radians(rotation.longitude).sin_cos();
        let (sin_rev, cos_rev) = radians(-rotation.revolution).sin_cos();
        // Where the unit vectors of the shape go: x to the right, y down, z away from the viewer.
        let rotate = |x: f64, y: f64, z: f64| {
            let (x, z) = (x * cos_lon + z * sin_lon, -x * sin_lon + z * cos_lon);
            let (y, z) = (y * cos_lat + z * sin_lat, -y * sin_lat + z * cos_lat);
            (x * cos_rev - y * sin_rev, x * sin_rev + y * cos_rev, z)
        };
        let center = bounds.center();
        let (ax, ay, az) = rotate(1.0, 0.0, 0.0);
        let (bx, by, bz) = rotate(0.0, 1.0, 0.0);
        let (cx, cy, cz) = rotate(0.0, 0.0, depth);
        let (cx, cy) = (cx + oblique.0 * depth, cy + oblique.1 * depth);
        // The eye is where the shape fills the angle of view.
        let inverse_distance = if field_of_view > 0.0 {
            2.0 * (field_of_view.min(170.0) / 2.0).to_radians().tan() / bounds.width.max(bounds.height).max(1.0)
        } else {
            0.0
        };
        let plane = Matrix::new_3x3(
            ax,
            ay,
            az * inverse_distance,
            bx,
            by,
            bz * inverse_distance,
            cx,
            cy,
            1.0 + cz * inverse_distance,
        );
        Some(Matrix::create_translation(-center.x, -center.y) * plane * Matrix::create_translation(center.x, center.y))
    }

    /// How far a point at a depth of 1 is moved by an oblique camera.
    fn oblique(&self) -> (f64, f64) {
        let Some(direction) = self.camera.find("blique").map(|index| &self.camera[index + 6..]) else {
            return (0.0, 0.0);
        };
        let x = if direction.ends_with("Left") {
            -0.35
        } else if direction.ends_with("Right") {
            0.35
        } else {
            0.0
        };
        let y = if direction.starts_with("Top") {
            -0.35
        } else if direction.starts_with("Bottom") {
            0.35
        } else {
            0.0
        };
        (x, y)
    }

    /// The direction the light comes from, in the plane of the shape: x to the right, y down.
    pub fn light_vector(&self) -> Point {
        let (x, y) = match &*self.light_direction {
            "tl" => (-1.0, -1.0),
            "tr" => (1.0, -1.0),
            "l" => (-1.0, 0.0),
            "r" => (1.0, 0.0),
            "bl" => (-1.0, 1.0),
            "b" => (0.0, 1.0),
            "br" => (1.0, 1.0),
            _ => (0.0, -1.0),
        };
        let turn = self.light_rotation.map_or(0.0, |rotation| (f64::from(rotation.revolution) / 60_000.0).to_radians());
        let (sin, cos) = turn.sin_cos();
        let length = f64::hypot(x, y);
        Point::new((x * cos - y * sin) / length, (x * sin + y * cos) / length)
    }
}

named_enum! {
    /// The profile of a bevel.
    pub enum BevelKind {
        RelaxedInset = "relaxedInset", Circle = "circle", Slope = "slope", Cross = "cross", Angle = "angle",
        SoftRound = "softRound", Convex = "convex", CoolSlant = "coolSlant", Divot = "divot", Riblet = "riblet",
        HardEdge = "hardEdge", ArtDeco = "artDeco",
    }
}

/// An edge cut off a shape: its profile and its width and height in EMU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bevel {
    pub kind: BevelKind,
    pub width: i64,
    pub height: i64,
}

impl Bevel {
    fn read(element: &Element) -> Self {
        Self {
            kind: element.named("prst").unwrap_or(BevelKind::Circle),
            width: element.emu("w").unwrap_or(76_200),
            height: element.emu("h").unwrap_or(76_200),
        }
    }

    fn write(self, local: &str) -> Element {
        a(local)
            .with_attr("w", self.width.to_string())
            .with_attr("h", self.height.to_string())
            .with_attr("prst", self.kind.name())
    }
}

/// `a:sp3d`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape3D {
    /// The distance from the plane of the slide, in EMU.
    pub elevation: i64,
    pub depth: i64,
    pub contour_width: i64,
    /// A name of `ST_PresetMaterialType`.
    pub material: Option<SmallStr>,
    pub top_bevel: Option<Bevel>,
    pub bottom_bevel: Option<Bevel>,
    pub depth_color: Option<DrawingColor>,
    pub contour_color: Option<DrawingColor>,
    pub extensions: Option<Arc<Element>>,
}

impl Shape3D {
    pub fn read(element: &Element) -> Self {
        let length = |name| element.emu(name).unwrap_or(0);
        let bevel = |name| element.child_local(name).map(Bevel::read);
        let color = |name| element.child_local(name).and_then(DrawingColor::find);
        Self {
            elevation: length("z"),
            depth: length("extrusionH"),
            contour_width: length("contourW"),
            material: element.attr("prstMaterial").map(SmallStr::new),
            top_bevel: bevel("bevelT"),
            bottom_bevel: bevel("bevelB"),
            depth_color: color("extrusionClr"),
            contour_color: color("contourClr"),
            extensions: element.extensions(),
        }
    }

    pub fn write(&self) -> Element {
        let mut element = a("sp3d");
        for (name, length) in [("z", self.elevation), ("extrusionH", self.depth), ("contourW", self.contour_width)] {
            element.put(name, (length != 0).then_some(length));
        }
        element.put("prstMaterial", self.material.as_ref());
        element.push_some(self.top_bevel.map(|bevel| bevel.write("bevelT")));
        element.push_some(self.bottom_bevel.map(|bevel| bevel.write("bevelB")));
        element.push_some(self.depth_color.as_ref().map(|color| color.write_in(Ns::A, "extrusionClr")));
        element.push_some(self.contour_color.as_ref().map(|color| color.write_in(Ns::A, "contourClr")));
        element.push_some(self.extensions.as_deref().cloned());
        element
    }

    /// Whether the face of the shape is flat and nothing of its depth shows.
    pub fn is_flat(&self) -> bool {
        self.depth == 0 && self.contour_width == 0 && self.top_bevel.is_none() && self.bottom_bevel.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse;

    #[test]
    fn three_d_settings_are_written_as_they_were_read() {
        let scene = parse(
            r#"<a:scene3d><a:camera prst="perspectiveLeft" fov="3600000"><a:rot lat="1" lon="2" rev="3"/></a:camera><a:lightRig rig="balanced" dir="tr"/></a:scene3d>"#,
        );
        assert_eq!(Scene3D::read(&scene).write(), scene);
        let shape = parse(
            r#"<a:sp3d extrusionH="76200" contourW="12700" prstMaterial="metal"><a:bevelT w="1" h="2" prst="artDeco"/><a:contourClr><a:srgbClr val="FF0000"/></a:contourClr></a:sp3d>"#,
        );
        assert_eq!(Shape3D::read(&shape).write(), shape);
    }

    #[test]
    fn a_camera_from_the_front_changes_nothing_and_the_side_gets_narrower() {
        let bounds = Rect::new(0.0, 0.0, 100.0, 50.0);
        assert_eq!(Scene3D::default().projection(bounds, 0.0), None);
        let scene = Scene3D { rotation: Some(Rotation3D::degrees(0.0, 60.0, 0.0)), ..Scene3D::default() };
        let matrix = scene.projection(bounds, 0.0).unwrap();
        let right = Point::new(100.0, 25.0) * matrix;
        assert!((right.x - 75.0).abs() < 1e-9 && (right.y - 25.0).abs() < 1e-9, "{right:?}");
        // With perspective the side that is turned away is the smaller one.
        let scene = Scene3D { camera: "perspectiveLeft".into(), ..Scene3D::default() };
        let matrix = scene.projection(bounds, 0.0).unwrap();
        let height = |x| (Point::new(x, 50.0) * matrix).y - (Point::new(x, 0.0) * matrix).y;
        assert!((height(0.0) - height(100.0)).abs() > 1.0);
    }
}
