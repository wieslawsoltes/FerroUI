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

impl GeometryDefinition {
    /// A geometry with the outlines `paths`, whose points are in a rectangle from 0, 0 to `width`,
    /// `height`. The coordinates are rounded to the unit, so EMU keep their shape.
    pub fn of_paths(paths: &[ShapePath], width: f64, height: f64) -> Self {
        let point = |point: &ferroui_geometry::Point| -> PointDefinition {
            (Operand::Number(point.x.round()), Operand::Number(point.y.round()))
        };
        let paths = paths.iter().map(|path| PathDefinition {
            fill: path.fill,
            is_stroked: path.is_stroked,
            is_extrusion_allowed: path.is_extrusion_allowed,
            width: width.round(),
            height: height.round(),
            commands: path
                .commands
                .iter()
                .map(|command| match command {
                    PathCommand::MoveTo(to) => CommandDefinition::MoveTo(point(to)),
                    PathCommand::LineTo(to) => CommandDefinition::LineTo(point(to)),
                    PathCommand::CubicTo(first, second, to) => {
                        CommandDefinition::CubicTo([point(first), point(second), point(to)])
                    }
                    PathCommand::Close => CommandDefinition::Close,
                })
                .collect(),
        });
        let text_rectangle = Some(["l", "t", "r", "b"].map(|side| Self::default().operand(side)));
        Self { paths: paths.collect(), text_rectangle, ..Self::default() }
    }

    /// Writes `a:custGeom`.
    pub fn write(&self) -> Element {
        let name = |operand: &Operand| self.operand_name(*operand);
        let guides = |guides: &[super::definition::Guide]| -> Vec<Element> {
            let formula = |guide: &super::definition::Guide| {
                let arguments = guide.arguments.iter().take(guide.op.argument_count());
                arguments.fold(guide.op.name().to_owned(), |formula, argument| formula + " " + &name(argument))
            };
            let element = |guide| (guide, formula(guide));
            guides
                .iter()
                .map(element)
                .map(|(guide, formula)| a("gd").with_attr("name", &*guide.name).with_attr("fmla", formula))
                .collect()
        };
        let (adjusts, others) = self.guides.split_at(self.adjust_count.min(self.guides.len()));
        let point = |local: &str, (x, y): &PointDefinition| a(local).with_attr("x", name(x)).with_attr("y", name(y));
        let handles = self.handles.iter().map(|handle| {
            let names = match handle.is_polar {
                true => [("gdRefR", "minR", "maxR"), ("gdRefAng", "minAng", "maxAng")],
                false => [("gdRefX", "minX", "maxX"), ("gdRefY", "minY", "maxY")],
            };
            let mut element = a(if handle.is_polar { "ahPolar" } else { "ahXY" });
            for (range, (reference, minimum, maximum)) in [&handle.first, &handle.second].into_iter().zip(names) {
                if let Some(range) = range {
                    element.put(reference, Some(name(&Operand::Guide(range.adjust))));
                    element.put(minimum, Some(name(&range.minimum)));
                    element.put(maximum, Some(name(&range.maximum)));
                }
            }
            element.with_child(point("pos", &handle.position))
        });
        let connections = self
            .connections
            .iter()
            .map(|(angle, position)| a("cxn").with_attr("ang", name(angle)).with_child(point("pos", position)));
        let paths = self.paths.iter().map(|path| {
            let mut element = a("path");
            element.put("w", (path.width != 0.0).then_some(path.width.round() as i64));
            element.put("h", (path.height != 0.0).then_some(path.height.round() as i64));
            element.put_named("fill", (path.fill != PathFill::Normal).then_some(path.fill));
            element.put_flag("stroke", (!path.is_stroked).then_some(false));
            element.put_flag("extrusionOk", (!path.is_extrusion_allowed).then_some(false));
            element.with_children(path.commands.iter().map(|command| {
                match command {
                    CommandDefinition::MoveTo(to) => a("moveTo").with_child(point("pt", to)),
                    CommandDefinition::LineTo(to) => a("lnTo").with_child(point("pt", to)),
                    CommandDefinition::ArcTo { width_radius, height_radius, start, sweep } => a("arcTo")
                        .with_attr("wR", name(width_radius))
                        .with_attr("hR", name(height_radius))
                        .with_attr("stAng", name(start))
                        .with_attr("swAng", name(sweep)),
                    CommandDefinition::QuadraticTo(points) => {
                        a("quadBezTo").with_children(points.iter().map(|to| point("pt", to)))
                    }
                    CommandDefinition::CubicTo(points) => {
                        a("cubicBezTo").with_children(points.iter().map(|to| point("pt", to)))
                    }
                    CommandDefinition::Close => a("close"),
                }
            }))
        });
        let mut element = a("custGeom")
            .with_child(a("avLst").with_children(guides(adjusts)))
            .with_child(a("gdLst").with_children(guides(others)))
            .with_child(a("ahLst").with_children(handles))
            .with_child(a("cxnLst").with_children(connections));
        if let Some(sides) = &self.text_rectangle {
            let sides = ["l", "t", "r", "b"].into_iter().zip(sides);
            element.push(sides.fold(a("rect"), |rect, (side, operand)| rect.with_attr(side, name(operand))));
        }
        element.with_child(a("pathLst").with_children(paths))
    }
}

/// A custom geometry (`a:custGeom`) with the outlines `paths`; see [`GeometryDefinition::of_paths`].
pub fn custom_geometry(paths: &[ShapePath], width: f64, height: f64) -> Element {
    GeometryDefinition::of_paths(paths, width, height).write()
}
