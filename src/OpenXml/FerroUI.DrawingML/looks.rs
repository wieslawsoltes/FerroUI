//! Ready-made looks for the galleries of an editor: for texts, for pictures, and the presets of
//! effects, bevels and views. They name the colors of the theme, so they change with it.

use crate::color::{DrawingColor, SchemeColor, SchemeSlot, TransformKind};
use crate::effect::{Effects, InnerShadow, OuterShadow, Reflection};
use crate::fill::{Fill, GradientFill, GradientStop};
use crate::line::{CompoundLine, Line, LineJoin};
use crate::picture::Alignment;
use crate::properties::{Geometry, PresetGeometry, ShapeProperties};
use crate::text::CharacterProperties;
use crate::three_d::{Bevel, BevelKind, Scene3D, Shape3D};
use ferroui_openxml::units::EMU_PER_POINT;
use ferroui_openxml::SmallStr;
use std::sync::Arc;

const TEXT: SchemeColor = SchemeColor::Text1;
const BACK: SchemeColor = SchemeColor::Background1;
const DEEP: SchemeColor = SchemeColor::Text2;

const fn accent(number: usize) -> SchemeColor {
    const ACCENTS: [SchemeSlot; 6] = [
        SchemeSlot::Accent1,
        SchemeSlot::Accent2,
        SchemeSlot::Accent3,
        SchemeSlot::Accent4,
        SchemeSlot::Accent5,
        SchemeSlot::Accent6,
    ];
    SchemeColor::Slot(ACCENTS[number - 1])
}

fn points(points: f64) -> i64 {
    (points * EMU_PER_POINT as f64).round() as i64
}

fn degrees(degrees: f64) -> i32 {
    (degrees * 60_000.0).round() as i32
}

fn color(color: SchemeColor) -> DrawingColor {
    DrawingColor::scheme(color)
}

fn lighter(base: SchemeColor, percent: i32) -> DrawingColor {
    color(base)
        .with(TransformKind::LuminanceModulation, (100 - percent) * 1_000)
        .with(TransformKind::LuminanceOffset, percent * 1_000)
}

fn darker(base: SchemeColor, percent: i32) -> DrawingColor {
    color(base).with(TransformKind::LuminanceModulation, (100 - percent) * 1_000)
}

fn faint(color: DrawingColor, percent: i32) -> DrawingColor {
    color.with(TransformKind::Alpha, percent * 1_000)
}

/// A gradient along a line at an angle in degrees.
fn gradient(angle: f64, stops: &[(i32, DrawingColor)]) -> Fill {
    let stop = |(position, color): &(i32, DrawingColor)| GradientStop { position: *position, color: color.clone() };
    Fill::Gradient(Box::new(GradientFill {
        stops: stops.iter().map(stop).collect(),
        ..GradientFill::linear(angle, [])
    }))
}

/// A gradient from the top to the bottom.
fn falling(stops: &[(i32, DrawingColor)]) -> Fill {
    gradient(90.0, stops)
}

fn shadow(color: DrawingColor, blur: f64, distance: f64, direction: f64) -> OuterShadow {
    OuterShadow::new(color, points(blur), points(distance), degrees(direction))
}

fn black(percent: i32) -> DrawingColor {
    faint(DrawingColor::rgb(0), percent)
}

fn mirrored(height: i32, distance: f64) -> Reflection {
    Reflection {
        blur: 6_350,
        start: (50_000, 0),
        end: (300, height),
        distance: points(distance),
        direction: 5_400_000,
        fade_direction: 5_400_000,
        scale: (100_000, -100_000),
        skew: (0, 0),
        alignment: Alignment::BottomLeft,
        rotates_with_shape: false,
    }
}

fn only_shadow(shadow: OuterShadow) -> Effects {
    Effects { outer_shadow: Some(Box::new(shadow)), ..Effects::default() }
}

fn only_glow(color: DrawingColor, radius: f64) -> Effects {
    Effects { glow: Some(Box::new((color, points(radius)))), ..Effects::default() }
}

/// A look for the letters of a text, as WordArt has them.
#[derive(Debug)]
pub struct TextLook {
    pub name: &'static str,
    make: fn() -> (Fill, Line, Effects),
}

impl TextLook {
    /// The looks of the gallery.
    pub fn all() -> &'static [TextLook] {
        const fn look(name: &'static str, make: fn() -> (Fill, Line, Effects)) -> TextLook {
            TextLook { name, make }
        }
        fn solid(base: DrawingColor) -> Fill {
            Fill::Solid(base)
        }
        fn hard(color: DrawingColor, distance: f64) -> Effects {
            only_shadow(shadow(color, 0.0, distance, 45.0))
        }
        static ALL: [TextLook; 20] = [
            look("Text color with a shadow", || {
                (solid(color(TEXT)), Line::none(), only_shadow(shadow(black(40), 4.0, 2.0, 45.0)))
            }),
            look("Accent 1 with a shadow", || {
                (solid(color(accent(1))), Line::none(), only_shadow(shadow(black(40), 4.0, 2.0, 45.0)))
            }),
            look("Accent 2, outlined", || {
                let line = Line::solid(color(accent(2)), points(1.0));
                (solid(lighter(accent(2), 80)), line, only_shadow(shadow(black(30), 3.0, 1.5, 45.0)))
            }),
            look("Background color, outlined in accent 1", || {
                (solid(color(BACK)), Line::solid(color(accent(1)), points(1.0)), Effects::default())
            }),
            look("Background color with the glow of accent 1", || {
                let glow = only_glow(faint(color(accent(1)), 40), 5.0);
                (solid(color(BACK)), Line::solid(color(accent(1)), points(0.75)), glow)
            }),
            look("Accent 4 with a soft edge of light", || {
                (solid(color(accent(4))), Line::none(), only_glow(faint(lighter(accent(4), 60), 60), 6.0))
            }),
            look("Accent 1 that fades", || {
                let fill = falling(&[(0, lighter(accent(1), 50)), (100_000, darker(accent(1), 25))]);
                (fill, Line::none(), Effects::default())
            }),
            look("Accent 5 that fades, mirrored", || {
                let fill = falling(&[(0, lighter(accent(5), 40)), (100_000, color(accent(5)))]);
                let reflection = Some(Box::new(mirrored(55_500, 0.0)));
                (fill, Line::none(), Effects { reflection, ..Effects::default() })
            }),
            look("Gray that fades", || {
                (falling(&[(0, lighter(TEXT, 65)), (100_000, lighter(TEXT, 15))]), Line::none(), Effects::default())
            }),
            look("Text color with a hard shadow of accent 1", || {
                (solid(color(TEXT)), Line::solid(color(BACK), points(0.75)), hard(color(accent(1)), 3.0))
            }),
            look("Accent 2 with a hard shadow", || {
                (solid(color(accent(2))), Line::solid(color(BACK), points(0.75)), hard(lighter(accent(2), 60), 3.0))
            }),
            look("Background color with a hard shadow of accent 2", || {
                let line = Line::solid(color(accent(2)), points(1.0));
                (solid(color(BACK)), line, hard(color(accent(2)), 2.5))
            }),
            look("Pressed into the slide", || {
                let inner = InnerShadow {
                    color: black(50),
                    blur: points(4.0),
                    distance: points(2.0),
                    direction: degrees(225.0),
                };
                let inner_shadow = Some(Box::new(inner));
                (solid(darker(BACK, 15)), Line::none(), Effects { inner_shadow, ..Effects::default() })
            }),
            look("Accent 3, pressed into the slide", || {
                let inner = InnerShadow {
                    color: black(50),
                    blur: points(4.0),
                    distance: points(2.0),
                    direction: degrees(225.0),
                };
                let inner_shadow = Some(Box::new(inner));
                (solid(color(accent(3))), Line::none(), Effects { inner_shadow, ..Effects::default() })
            }),
            look("Only an outline", || (Fill::None, Line::solid(color(TEXT), points(1.0)), Effects::default())),
            look("Only an outline in accent 6", || {
                (Fill::None, Line::solid(color(accent(6)), points(1.5)), Effects::default())
            }),
            look("Accent 6 with a thick edge", || {
                let line = Line { join: Some(LineJoin::Round), ..Line::solid(darker(accent(6), 50), points(2.0)) };
                (solid(lighter(accent(6), 40)), line, Effects::default())
            }),
            look("Two accents", || {
                let fill = falling(&[
                    (0, color(accent(1))),
                    (50_000, color(accent(1))),
                    (50_000, color(accent(2))),
                    (100_000, color(accent(2))),
                ]);
                (fill, Line::none(), Effects::default())
            }),
            look("All accents", || {
                let stops: Vec<(i32, DrawingColor)> =
                    (0..6).map(|index| (index * 20_000, color(accent(index as usize + 1)))).collect();
                (gradient(0.0, &stops), Line::none(), Effects::default())
            }),
            look("Second text color, mirrored", || {
                let reflection = Some(Box::new(mirrored(45_000, 2.0)));
                (solid(color(DEEP)), Line::none(), Effects { reflection, ..Effects::default() })
            }),
        ];
        &ALL
    }

    /// What the look gives the characters.
    pub fn properties(&self) -> CharacterProperties {
        let (fill, line, effects) = (self.make)();
        CharacterProperties {
            fill: Some(fill),
            line: Some(Arc::new(line)),
            effects: Some(Arc::new(effects)),
            ..CharacterProperties::default()
        }
    }
}

/// A look for a picture: its outline, its border and its effects.
#[derive(Debug)]
pub struct PictureLook {
    pub name: &'static str,
    make: fn(&mut ShapeProperties),
}

fn outline(properties: &mut ShapeProperties, name: &str, adjusts: &[(&str, f64)]) {
    if let Geometry::Preset(PresetGeometry { shape, .. }) = Geometry::of_name(name) {
        let adjusts = adjusts.iter().map(|(name, value)| (SmallStr::new(name), *value)).collect();
        properties.geometry = Some(Geometry::Preset(PresetGeometry { shape, adjusts }));
    }
}

fn frame(properties: &mut ShapeProperties, color: DrawingColor, width: f64) {
    let line = Line { join: Some(LineJoin::Miter(Some(800_000))), ..Line::solid(color, points(width)) };
    properties.line = Some(Arc::new(line));
}

fn effects(properties: &mut ShapeProperties, effects: Effects) {
    properties.effects = Some(Arc::new(effects));
}

fn bevel(properties: &mut ShapeProperties, kind: BevelKind, size: f64) {
    let bevel = Bevel { kind, width: points(size), height: points(size) };
    properties.shape = Some(Arc::new(Shape3D { top_bevel: Some(bevel), ..Shape3D::default() }));
    properties.scene = Some(Arc::new(Scene3D::default()));
}

fn seen_from(properties: &mut ShapeProperties, camera: &str) {
    properties.scene = Some(Arc::new(Scene3D { camera: camera.into(), ..Scene3D::default() }));
}

impl PictureLook {
    /// The looks of the gallery.
    pub fn all() -> &'static [PictureLook] {
        const fn look(name: &'static str, make: fn(&mut ShapeProperties)) -> PictureLook {
            PictureLook { name, make }
        }
        fn white() -> DrawingColor {
            DrawingColor::rgb(0xFF_FFFF)
        }
        static ALL: [PictureLook; 24] = [
            look("White frame", |picture| {
                frame(picture, white(), 7.0);
                effects(picture, only_shadow(shadow(black(35), 5.0, 1.5, 90.0)));
            }),
            look("Thin frame", |picture| frame(picture, lighter(TEXT, 50), 1.0)),
            look("Black frame", |picture| frame(picture, DrawingColor::rgb(0), 6.0)),
            look("Double black frame", |picture| {
                frame(picture, DrawingColor::rgb(0), 7.0);
                if let Some(line) = &mut picture.line {
                    Arc::make_mut(line).compound = Some(CompoundLine::ThickThin);
                }
            }),
            look("Frame of the theme", |picture| frame(picture, color(accent(1)), 5.0)),
            look("Metal frame", |picture| {
                let metal = falling(&[
                    (0, DrawingColor::rgb(0xF2_F2F2)),
                    (45_000, DrawingColor::rgb(0x9E_A3A8)),
                    (55_000, DrawingColor::rgb(0xD9_DCDF)),
                    (100_000, DrawingColor::rgb(0x6F_757B)),
                ]);
                let line = Line { width: Some(points(8.0)), fill: Some(metal), ..Line::default() };
                picture.line = Some(Arc::new(Line { join: Some(LineJoin::Miter(Some(800_000))), ..line }));
            }),
            look("Shadow at the corner", |picture| {
                effects(picture, only_shadow(shadow(black(50), 8.0, 5.0, 45.0)));
            }),
            look("Shadow all around", |picture| {
                effects(picture, only_shadow(shadow(black(55), 14.0, 0.0, 0.0)));
            }),
            look("Shadow on the floor", |picture| {
                let mut floor = shadow(black(45), 6.0, 12.0, 90.0);
                (floor.scale, floor.alignment) = ((92_000, 14_000), Alignment::Bottom);
                effects(picture, only_shadow(floor));
            }),
            look("Soft edges", |picture| {
                effects(picture, Effects { soft_edge: Some(points(10.0)), ..Effects::default() });
            }),
            look("Soft oval", |picture| {
                outline(picture, "ellipse", &[]);
                effects(picture, Effects { soft_edge: Some(points(12.0)), ..Effects::default() });
            }),
            look("Glow of the theme", |picture| {
                effects(picture, only_glow(faint(color(accent(1)), 45), 11.0));
            }),
            look("Rounded corners", |picture| outline(picture, "roundRect", &[("adj", 9_000.0)])),
            look("Rounded and mirrored", |picture| {
                outline(picture, "roundRect", &[("adj", 9_000.0)]);
                let reflection = Some(Box::new(mirrored(38_000, 2.0)));
                effects(picture, Effects { reflection, ..Effects::default() });
            }),
            look("Two round corners", |picture| {
                outline(picture, "round2DiagRect", &[("adj1", 18_000.0), ("adj2", 0.0)]);
                frame(picture, white(), 5.0);
                effects(picture, only_shadow(shadow(black(40), 7.0, 2.0, 60.0)));
            }),
            look("Two cut corners", |picture| {
                outline(picture, "snip2DiagRect", &[("adj1", 0.0), ("adj2", 14_000.0)]);
                frame(picture, white(), 5.0);
                effects(picture, only_shadow(shadow(black(40), 7.0, 2.0, 60.0)));
            }),
            look("Oval", |picture| outline(picture, "ellipse", &[])),
            look("Oval with a dark frame", |picture| {
                outline(picture, "ellipse", &[]);
                frame(picture, darker(DEEP, 25), 6.0);
                effects(picture, only_shadow(shadow(black(45), 8.0, 3.0, 90.0)));
            }),
            look("Raised edge", |picture| bevel(picture, BevelKind::Circle, 6.0)),
            look("Raised edge with a white frame", |picture| {
                frame(picture, white(), 6.0);
                bevel(picture, BevelKind::SoftRound, 5.0);
                effects(picture, only_shadow(shadow(black(40), 6.0, 2.0, 90.0)));
            }),
            look("Turned to the left", |picture| {
                seen_from(picture, "perspectiveContrastingRightFacing");
                effects(picture, only_shadow(shadow(black(35), 8.0, 4.0, 0.0)));
            }),
            look("Turned to the right", |picture| {
                seen_from(picture, "perspectiveContrastingLeftFacing");
                effects(picture, only_shadow(shadow(black(35), 8.0, 4.0, 180.0)));
            }),
            look("Leaned back", |picture| {
                frame(picture, white(), 6.0);
                seen_from(picture, "perspectiveRelaxed");
                effects(picture, only_shadow(shadow(black(40), 10.0, 6.0, 90.0)));
            }),
            look("Mirrored", |picture| {
                let reflection = Some(Box::new(mirrored(45_000, 0.0)));
                effects(picture, Effects { reflection, ..Effects::default() });
            }),
        ];
        &ALL
    }

    /// Gives a picture the look, in the place of the one that it has.
    pub fn apply(&self, properties: &mut ShapeProperties) {
        properties.geometry = Some(Geometry::rectangle());
        properties.line = Some(Arc::new(Line::none()));
        properties.effects = Some(Arc::default());
        (properties.scene, properties.shape) = (None, None);
        (self.make)(properties);
    }
}

/// The effects that have presets of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EffectGroup {
    Shadow,
    Reflection,
    Glow,
    SoftEdges,
}

/// One of the presets of an effect. The first one of each group has no effect.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectPreset {
    pub group: EffectGroup,
    pub name: String,
    /// Only what the group is about.
    effects: Effects,
}

impl EffectPreset {
    /// The presets of a group.
    pub fn all(group: EffectGroup) -> Vec<Self> {
        let preset = |name: &str, effects: Effects| Self { group, name: name.to_owned(), effects };
        match group {
            EffectGroup::Shadow => {
                const PLACES: [(&str, f64, f64); 9] = [
                    ("Bottom Right", 45.0, 3.0),
                    ("Bottom", 90.0, 3.0),
                    ("Bottom Left", 135.0, 3.0),
                    ("Right", 0.0, 3.0),
                    ("Center", 0.0, 0.0),
                    ("Left", 180.0, 3.0),
                    ("Top Right", 315.0, 3.0),
                    ("Top", 270.0, 3.0),
                    ("Top Left", 225.0, 3.0),
                ];
                let outer = PLACES.map(|(name, angle, distance)| {
                    preset(&format!("Offset: {name}"), only_shadow(shadow(black(40), 4.0, distance, angle)))
                });
                let inner = PLACES.map(|(name, angle, distance)| {
                    let (blur, distance, direction) = (points(5.0), points(distance + 1.0), degrees(angle));
                    let inner = InnerShadow { color: black(50), blur, distance, direction };
                    preset(
                        &format!("Inside: {name}"),
                        Effects { inner_shadow: Some(Box::new(inner)), ..Effects::default() },
                    )
                });
                // Shadows on a floor: their height is a part of the one of the shape, and they lean.
                let cast = [
                    ("Upper Left", 0.0, 225.0, (100_000, 23_000), 20.0, Alignment::BottomRight),
                    ("Upper Right", 0.0, 315.0, (100_000, 23_000), -20.0, Alignment::BottomLeft),
                    ("Below", 25.0, 90.0, (90_000, -19_000), 0.0, Alignment::Bottom),
                    ("Lower Left", 1.0, 135.0, (100_000, -23_000), 13.0, Alignment::BottomRight),
                    ("Lower Right", 1.0, 45.0, (100_000, -23_000), -13.0, Alignment::BottomLeft),
                ];
                let cast = cast.map(|(name, distance, angle, scale, lean, alignment)| {
                    let mut shadow = shadow(black(20), 6.0, distance, angle);
                    (shadow.scale, shadow.skew, shadow.alignment) = (scale, (degrees(lean), 0), alignment);
                    preset(&format!("Perspective: {name}"), only_shadow(shadow))
                });
                let none = [preset("No Shadow", Effects::default())];
                none.into_iter().chain(outer).chain(inner).chain(cast).collect()
            }
            EffectGroup::Reflection => {
                let sizes = [("Tight", 35_000), ("Half", 55_500), ("Full", 90_000)];
                let all = [0.0, 4.0, 8.0].into_iter().flat_map(|distance| {
                    sizes.map(|(name, height)| {
                        let place = match distance {
                            0.0 => "touching".to_owned(),
                            distance => format!("{distance} point offset"),
                        };
                        let reflection = Some(Box::new(mirrored(height, distance)));
                        preset(&format!("{name}: {place}"), Effects { reflection, ..Effects::default() })
                    })
                });
                std::iter::once(preset("No Reflection", Effects::default())).chain(all).collect()
            }
            EffectGroup::Glow => {
                let all = [5.0, 8.0, 11.0, 18.0].into_iter().flat_map(|radius| {
                    (1..=6).map(move |number| {
                        let color = faint(color(accent(number)), 40);
                        (format!("{radius} point, accent {number}"), only_glow(color, radius))
                    })
                });
                let all = all.map(|(name, effects)| preset(&name, effects));
                std::iter::once(preset("No Glow", Effects::default())).chain(all).collect()
            }
            EffectGroup::SoftEdges => {
                let all = [1.0, 2.5, 5.0, 10.0, 25.0, 50.0].map(|radius| {
                    let soft_edge = Some(points(radius));
                    preset(&format!("{radius} point"), Effects { soft_edge, ..Effects::default() })
                });
                std::iter::once(preset("No Soft Edges", Effects::default())).chain(all).collect()
            }
        }
    }

    /// Takes what the group is about out of some effects.
    fn part(&self, effects: &Effects) -> Effects {
        let none = Effects::default();
        match self.group {
            EffectGroup::Shadow => Effects {
                inner_shadow: effects.inner_shadow.clone(),
                outer_shadow: effects.outer_shadow.clone(),
                preset_shadow: effects.preset_shadow.clone(),
                ..none
            },
            EffectGroup::Reflection => Effects { reflection: effects.reflection.clone(), ..none },
            EffectGroup::Glow => Effects { glow: effects.glow.clone(), ..none },
            EffectGroup::SoftEdges => Effects { soft_edge: effects.soft_edge, ..none },
        }
    }

    /// Whether some effects have this preset.
    pub fn is_of(&self, effects: &Effects) -> bool {
        self.part(effects) == self.effects
    }

    /// Puts the preset in the place of what the effects have of its group; the others stay.
    pub fn apply(&self, effects: &mut Effects) {
        let own = self.effects.clone();
        match self.group {
            EffectGroup::Shadow => {
                effects.preset_shadow = None;
                (effects.inner_shadow, effects.outer_shadow) = (own.inner_shadow, own.outer_shadow);
            }
            EffectGroup::Reflection => effects.reflection = own.reflection,
            EffectGroup::Glow => effects.glow = own.glow,
            EffectGroup::SoftEdges => effects.soft_edge = own.soft_edge,
        }
    }
}

/// The bevels of a gallery with their names, all of them six points wide.
pub fn bevel_presets() -> [(&'static str, Bevel); 12] {
    const KINDS: [(&str, BevelKind); 12] = [
        ("Round", BevelKind::Circle),
        ("Relaxed Inset", BevelKind::RelaxedInset),
        ("Cross", BevelKind::Cross),
        ("Cool Slant", BevelKind::CoolSlant),
        ("Angle", BevelKind::Angle),
        ("Soft Round", BevelKind::SoftRound),
        ("Convex", BevelKind::Convex),
        ("Slope", BevelKind::Slope),
        ("Divot", BevelKind::Divot),
        ("Riblet", BevelKind::Riblet),
        ("Hard Edge", BevelKind::HardEdge),
        ("Art Deco", BevelKind::ArtDeco),
    ];
    KINDS.map(|(name, kind)| (name, Bevel { kind, width: points(6.0), height: points(6.0) }))
}

/// The views of a gallery: the name of the camera in the markup, and the one for people. The first
/// one is without any rotation.
pub const CAMERAS: [(&str, &str); 20] = [
    ("orthographicFront", "No Rotation"),
    ("isometricLeftDown", "Isometric: Left Down"),
    ("isometricRightUp", "Isometric: Right Up"),
    ("isometricTopUp", "Isometric: Top Up"),
    ("isometricBottomDown", "Isometric: Bottom Down"),
    ("isometricOffAxis1Left", "Off Axis 1: Left"),
    ("isometricOffAxis1Right", "Off Axis 1: Right"),
    ("isometricOffAxis1Top", "Off Axis 1: Top"),
    ("isometricOffAxis2Left", "Off Axis 2: Left"),
    ("isometricOffAxis2Right", "Off Axis 2: Right"),
    ("isometricOffAxis2Top", "Off Axis 2: Top"),
    ("perspectiveFront", "Perspective: Front"),
    ("perspectiveLeft", "Perspective: Left"),
    ("perspectiveRight", "Perspective: Right"),
    ("perspectiveBelow", "Perspective: Below"),
    ("perspectiveAbove", "Perspective: Above"),
    ("perspectiveRelaxedModerately", "Perspective: Relaxed Moderately"),
    ("perspectiveRelaxed", "Perspective: Relaxed"),
    ("perspectiveContrastingLeftFacing", "Perspective: Contrasting Left"),
    ("perspectiveContrastingRightFacing", "Perspective: Contrasting Right"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_are_read_as_they_are_written() {
        for look in TextLook::all() {
            let properties = look.properties();
            let again = CharacterProperties::read(&properties.write("rPr"));
            assert_eq!(again, properties, "{}", look.name);
        }
        for look in PictureLook::all() {
            let mut properties = ShapeProperties::default();
            look.apply(&mut properties);
            let element = properties.write(ferroui_openxml::Ns::P, "spPr");
            assert_eq!(ShapeProperties::read(&element), properties, "{}", look.name);
        }
    }

    #[test]
    fn a_preset_changes_only_its_group() {
        let groups = [EffectGroup::Shadow, EffectGroup::Reflection, EffectGroup::Glow, EffectGroup::SoftEdges];
        let mut effects = Effects::default();
        for group in groups {
            let all = EffectPreset::all(group);
            assert!(all[0].is_of(&effects), "the first one is none");
            for preset in &all {
                preset.apply(&mut effects);
                assert!(preset.is_of(&effects));
                assert_eq!(all.iter().filter(|other| other.is_of(&effects)).count(), 1, "{}", preset.name);
            }
        }
        // The last one of every group is there together with the others.
        assert!(effects.outer_shadow.is_some() && effects.reflection.is_some() && effects.glow.is_some());
        assert_eq!(Effects::read(&effects.write()), effects);
        EffectPreset::all(EffectGroup::Shadow)[0].apply(&mut effects);
        assert!(effects.outer_shadow.is_none() && effects.glow.is_some());
    }
}
