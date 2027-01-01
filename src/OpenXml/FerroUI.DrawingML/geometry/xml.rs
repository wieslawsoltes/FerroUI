//! Custom geometry (`a:custGeom`) in the markup.

use super::{
    CommandDefinition, GeometryDefinition, HandleDefinition, HandleRange, Operand, PathCommand, PathDefinition,
    PathFill, PointDefinition, ShapePath,
};
use crate::xml::{a, ElementExt, Named};
use ferroui_openxml::Element;

impl Named for PathFill {
    const NAMES: &'static [(Self, &'static str)] = &[
        (PathFill::None, "none"),
        (PathFill::Normal, "norm"),
        (PathFill::Lighten, "lighten"),
        (PathFill::LightenLess, "lightenLess"),
        (PathFill::Darken, "darken"),
        (PathFill::DarkenLess, "darkenLess"),
    ];

    fn name(self) -> &'static str {
        Self::NAMES.iter().find(|(fill, _)| *fill == self).map_or("norm", |(_, name)| name)
    }
}

impl GeometryDefinition {
    /// Reads `a:custGeom`. A formula that cannot be read is zero, as for Office.
    pub fn read(element: &Element) -> Self {
        let mut definition = Self::default();
        for (list, is_adjust) in [("avLst", true), ("gdLst", false)] {
            for guide in element.child_local(list).into_iter().flat_map(Element::elements) {
                let (Some(name), Some(formula)) = (guide.attr("name"), guide.attr("fmla")) else { continue };
                if definition.add_guide(name, formula, is_adjust).is_err() {
                    // The name stays defined: guides after it may use it.
                    let _ = definition.add_guide(name, "val 0", is_adjust);
                }
            }
        }
        let operand =
            |element: &Element, name| element.attr(name).map_or(Operand::Number(0.0), |t| definition.operand(t));
        let point = |element: &Element| -> PointDefinition { (operand(element, "x"), operand(element, "y")) };
        let position =
            |element: &Element| element.child_local("pos").map_or((Operand::Number(0.0), Operand::Number(0.0)), point);

        let handles = element
            .child_local("ahLst")
            .into_iter()
            .flat_map(Element::elements)
            .map(|handle| {
                let range = |reference, minimum, maximum| {
                    let adjust = definition.adjust_index(handle.attr(reference)?)?;
                    Some(HandleRange { adjust, minimum: operand(handle, minimum), maximum: operand(handle, maximum) })
                };
                let is_polar = handle.local == "ahPolar";
                let (first, second) = if is_polar {
                    (range("gdRefR", "minR", "maxR"), range("gdRefAng", "minAng", "maxAng"))
                } else {
                    (range("gdRefX", "minX", "maxX"), range("gdRefY", "minY", "maxY"))
                };
                HandleDefinition { is_polar, first, second, position: position(handle) }
            })
            .collect();
        let connections = element
            .child_local("cxnLst")
            .into_iter()
            .flat_map(Element::elements)
            .map(|site| (operand(site, "ang"), position(site)))
            .collect();
        let text_rectangle =
            element.child_local("rect").map(|rect| ["l", "t", "r", "b"].map(|side| operand(rect, side)));
        let paths = element
            .child_local("pathLst")
            .into_iter()
            .flat_map(Element::elements)
            .map(|path| {
                let size = |name| path.emu(name).unwrap_or(0) as f64;
                PathDefinition {
                    fill: path.named("fill").unwrap_or(PathFill::Normal),
                    is_stroked: path.flag("stroke").unwrap_or(true),
                    is_extrusion_allowed: path.flag("extrusionOk").unwrap_or(true),
                    width: size("w"),
                    height: size("h"),
                    commands: path
                        .elements()
                        .filter_map(|command| {
                            let mut points = command.elements().map(point);
                            Some(match &*command.local {
                                "moveTo" => CommandDefinition::MoveTo(points.next()?),
                                "lnTo" => CommandDefinition::LineTo(points.next()?),
                                "quadBezTo" => CommandDefinition::QuadraticTo([points.next()?, points.next()?]),
                                "cubicBezTo" => {
                                    CommandDefinition::CubicTo([points.next()?, points.next()?, points.next()?])
                                }
                                "arcTo" => CommandDefinition::ArcTo {
                                    width_radius: operand(command, "wR"),
                                    height_radius: operand(command, "hR"),
                                    start: operand(command, "stAng"),
                                    sweep: operand(command, "swAng"),
                                },
                                "close" => CommandDefinition::Close,
                                _ => return None,
                            })
                        })
                        .collect(),
                }
            })
            .collect();
        definition.handles = handles;
        definition.connections = connections;
        definition.text_rectangle = text_rectangle;
        definition.paths = paths;
        definition
    }
}

/// A custom geometry (`a:custGeom`) with the outlines `paths`, whose points are in a rectangle from
/// 0, 0 to `width`, `height`. The coordinates are rounded to the unit, so EMU keep their shape.
pub fn custom_geometry(paths: &[ShapePath], width: f64, height: f64) -> Element {
    let number = |value: f64| (value.round() as i64).to_string();
    let point =
        |point: &ferroui_geometry::Point| a("pt").with_attr("x", number(point.x)).with_attr("y", number(point.y));
    let paths = paths.iter().map(|path| {
        let mut element = a("path").with_attr("w", number(width)).with_attr("h", number(height));
        element.put_named("fill", (path.fill != PathFill::Normal).then_some(path.fill));
        element.put_flag("stroke", (!path.is_stroked).then_some(false));
        element.put_flag("extrusionOk", (!path.is_extrusion_allowed).then_some(false));
        element.with_children(path.commands.iter().map(|command| match command {
            PathCommand::MoveTo(to) => a("moveTo").with_child(point(to)),
            PathCommand::LineTo(to) => a("lnTo").with_child(point(to)),
            PathCommand::CubicTo(first, second, to) => {
                a("cubicBezTo").with_child(point(first)).with_child(point(second)).with_child(point(to))
            }
            PathCommand::Close => a("close"),
        }))
    });
    a("custGeom")
        .with_children(["avLst", "gdLst", "ahLst", "cxnLst"].map(a))
        .with_child(["l", "t", "r", "b"].iter().fold(a("rect"), |rect, side| rect.with_attr(side, *side)))
        .with_child(a("pathLst").with_children(paths))
}
