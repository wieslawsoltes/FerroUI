//! What belongs to some shapes only: adjustments, the crop of pictures, the ends of connectors.

use super::{markup, Area, Shape, ShapeOf};
use crate::excel::failed;
use ferroui_drawingml::geometry::{ConnectionSite, PresetShape};
use ferroui_drawingml::properties::{Geometry, PresetGeometry};
use ferroui_openxml::{Element, Ns, SmallStr};
use ferroui_rendering_contracts::geometry::Size;
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent};
use ferroui_visualbasic_runtime::{CallKind, Fault, HostObject, Library, Object, Outcome, Value};

/// `Adjustments`: the yellow handles of a shape.
pub(super) struct Adjustments(pub Shape);

impl HostObject for Adjustments {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Adjustments")
    }
}

/// `PictureFormat`
pub(super) struct PictureFormat(pub Shape);

impl HostObject for PictureFormat {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "PictureFormat")
    }
}

/// `ConnectorFormat`
pub(super) struct ConnectorFormat(pub Shape);

impl HostObject for ConnectorFormat {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "ConnectorFormat")
    }
}

/// The name of a value, what it is, and whether it is an angle.
type Adjustment = (SmallStr, f64, bool);

impl Adjustments {
    fn all(&self) -> Outcome<(PresetShape, Vec<Adjustment>)> {
        let Some(Geometry::Preset(form)) = self.0.form()? else { return Err(failed("This shape has no adjustments.")) };
        let definition = form.shape.definition();
        let is_angle = |at: usize| {
            let angles = definition.handles.iter().filter(|handle| handle.is_polar).filter_map(|handle| handle.second);
            angles.into_iter().any(|angle| usize::from(angle.adjust) == at)
        };
        let usual = definition.adjusts().enumerate().map(|(at, guide)| {
            let own = form.adjusts.iter().find(|own| *own.0 == *guide.name).map(|own| own.1);
            let ferroui_drawingml::geometry::Operand::Number(usual) = guide.arguments[0] else {
                return (SmallStr::new(&guide.name), own.unwrap_or(0.0), is_angle(at));
            };
            (SmallStr::new(&guide.name), own.unwrap_or(usual), is_angle(at))
        });
        Ok((form.shape, usual.collect()))
    }

    fn unit(is_angle: bool) -> f64 {
        if is_angle {
            60_000.0
        } else {
            100_000.0
        }
    }
}

/// The places where connectors can be attached, in points on the sheet.
pub(super) fn sites_of(shape: &Shape) -> Outcome<Vec<(f64, f64)>> {
    let area = shape.area()?;
    let sites: Vec<ConnectionSite> = match shape.form()? {
        Some(form) => form.evaluate(Size::new(area.width, area.height)).connections,
        None => Vec::new(),
    };
    let mut sites: Vec<(f64, f64)> = sites.iter().map(|site| (site.position.x, site.position.y)).collect();
    if sites.is_empty() {
        let (width, height) = (area.width, area.height);
        sites = vec![(width / 2.0, 0.0), (0.0, height / 2.0), (width / 2.0, height), (width, height / 2.0)];
    }
    let drawing = shape.drawing()?;
    let angle = f64::from(drawing.rotation) / 60_000.0_f64;
    let (sine, cosine) = angle.to_radians().sin_cos();
    let on_sheet = |(mut x, mut y): (f64, f64)| {
        if drawing.flip_horizontal {
            x = area.width - x;
        }
        if drawing.flip_vertical {
            y = area.height - y;
        }
        let (x, y) = (x - area.width / 2.0, y - area.height / 2.0);
        let center = (area.left + area.width / 2.0, area.top + area.height / 2.0);
        (center.0 + x * cosine - y * sine, center.1 + x * sine + y * cosine)
    };
    Ok(sites.into_iter().map(on_sheet).collect())
}

/// Where a line begins and ends.
fn ends_of(shape: &Shape) -> Outcome<((f64, f64), (f64, f64))> {
    let (area, drawing) = (shape.area()?, shape.drawing()?);
    let (mut from, mut to) = ((area.left, area.top), (area.right(), area.bottom()));
    if drawing.flip_horizontal {
        std::mem::swap(&mut from.0, &mut to.0);
    }
    if drawing.flip_vertical {
        std::mem::swap(&mut from.1, &mut to.1);
    }
    Ok((from, to))
}

pub(super) fn set_ends(shape: &Shape, from: (f64, f64), to: (f64, f64)) -> Outcome<()> {
    shape.set_area(Area::new(from.0.min(to.0), from.1.min(to.1), (to.0 - from.0).abs(), (to.1 - from.1).abs()))?;
    shape.change(|drawing: &mut Drawing| {
        drawing.rotation = 0;
        (drawing.flip_horizontal, drawing.flip_vertical) = (to.0 < from.0, to.1 < from.1);
    })
}

/// `MsoConnectorType`
pub(super) fn connector_form(number: i32) -> Outcome<&'static str> {
    Ok(match number {
        1 => "straightConnector1",
        2 => "bentConnector3",
        3 => "curvedConnector3",
        _ => return Err(Fault::argument()),
    })
}

impl ConnectorFormat {
    /// The shape and the site that an end is attached to.
    fn end(&self, is_end: bool) -> Outcome<Option<(u32, i32)>> {
        let object = self.0.markup()?;
        let name = if is_end { "endCxn" } else { "stCxn" };
        let found = object.as_ref().and_then(|object| {
            let own = object.content().child_local("nvCxnSpPr")?.child_local("cNvCxnSpPr")?.child_local(name)?;
            Some((own.attr("id")?.parse().ok()?, own.attr("idx")?.parse().ok()?))
        });
        Ok(found)
    }

    fn attach(&self, is_end: bool, to: Option<(&Shape, i32)>) -> Outcome<()> {
        let mut attached = None;
        if let Some((shape, site)) = to {
            let at = usize::try_from(site - 1).map_err(|_| Fault::argument())?;
            let point = *sites_of(shape)?.get(at).ok_or_else(Fault::argument)?;
            let (from, to) = ends_of(&self.0)?;
            if is_end {
                set_ends(&self.0, from, point)?;
            } else {
                set_ends(&self.0, point, to)?;
            }
            attached = Some((shape.id()?, at));
        }
        self.0.change_markup(false, &|element| {
            const ORDER: [&str; 4] = ["cxnSpLocks", "stCxn", "endCxn", "extLst"];
            let Some(holder) = element.child_mut(Ns::XDR, "nvCxnSpPr").and_then(|own| own.child_mut(Ns::XDR, "cNvCxnSpPr"))
            else {
                return;
            };
            let name = ORDER[1 + usize::from(is_end)];
            let mut parts: Vec<Element> = holder.elements().filter(|own| own.local != name).cloned().collect();
            if let Some((id, at)) = attached {
                let link =
                    Element::new(Ns::A, name).with_attr("id", id.to_string().as_str()).with_attr("idx", at.to_string().as_str());
                parts.push(link);
            }
            parts.sort_by_key(|own| ORDER.iter().position(|known| *known == &*own.local));
            holder.children = parts.into_iter().map(ferroui_openxml::xml::Node::Element).collect();
        })
    }

    fn attached(&self, is_end: bool) -> Outcome<(Shape, i32)> {
        let none = || failed("The end of the connector isn't attached.");
        let (id, at) = self.end(is_end)?.ok_or_else(none)?;
        Ok((super::shape(&self.0.place, id), at + 1))
    }
}

/// How a picture is cut, in 1/1000 percent, and the size that it has without that.
fn crop_of(shape: &Shape) -> Outcome<([i32; 4], (f64, f64))> {
    let (drawing, area) = (shape.drawing()?, shape.area()?);
    let crop = match &drawing.content {
        DrawingContent::Picture(picture) => picture.crop,
        _ => {
            let object = shape.markup()?;
            let own = object.as_ref().and_then(|object| object.content().child_local("blipFill")?.child_local("srcRect"));
            ["l", "t", "r", "b"].map(|name| own.and_then(|own| own.attr(name)).and_then(|own| own.parse().ok()).unwrap_or(0))
        }
    };
    let whole = |size: f64, one: i32, other: i32| {
        let rest = 1.0 - f64::from(one + other) / 100_000.0;
        if rest > 0.0 {
            size / rest
        } else {
            size
        }
    };
    Ok((crop, (whole(area.width, crop[0], crop[2]), whole(area.height, crop[1], crop[3]))))
}

/// Cuts a side of a picture: what is seen of the rest stays where it is.
fn set_crop(shape: &Shape, side: usize, points: f64) -> Outcome<()> {
    let (mut crop, (width, height)) = crop_of(shape)?;
    let size = if side % 2 == 0 { width } else { height };
    let share = if size > 0.0 { points / size } else { 0.0 };
    let old = f64::from(crop[side]) / 100_000.0;
    crop[side] = (share * 100_000.0).round() as i32;
    if crop[side] + crop[(side + 2) % 4] >= 100_000 {
        return Err(failed("The specified value is out of range."));
    }
    let (mut area, by) = (shape.area()?, (share - old) * size);
    match side {
        0 => (area.left, area.width) = (area.left + by, area.width - by),
        1 => (area.top, area.height) = (area.top + by, area.height - by),
        2 => area.width -= by,
        _ => area.height -= by,
    }
    if let (ShapeOf::Drawing(_), DrawingContent::Picture(_)) = (shape.of, shape.drawing()?.content) {
        shape.change(|drawing| {
            if let DrawingContent::Picture(picture) = &mut drawing.content {
                picture.crop = crop;
            }
        })?;
    } else {
        shape.change_markup(true, &|element| {
            let Some(fill) = element.child_mut(Ns::XDR, "blipFill") else { return };
            if fill.child_local("srcRect").is_none() {
                let at = fill.elements().position(|own| own.local == "blip").map_or(0, |at| at + 1);
                fill.children.insert(at, ferroui_openxml::xml::Node::Element(Element::new(Ns::A, "srcRect")));
            }
            if let Some(own) = fill.child_mut(Ns::A, "srcRect") {
                for (name, value) in ["l", "t", "r", "b"].iter().zip(crop) {
                    own.set_attr(Ns::NONE, name, value.to_string().as_str());
                }
            }
        })?;
    }
    shape.set_area(area)
}

/// The brightness or the contrast of a picture: 0.5 leaves it as it is.
fn light_of(shape: &Shape, name: &str) -> Outcome<f64> {
    let (object, mut found) = (shape.markup()?, 0.0);
    if let Some(object) = object {
        object.content().visit(&mut |own| {
            if own.local == "lum" {
                found = own.attr(name).and_then(|own| own.parse::<f64>().ok()).unwrap_or(0.0);
            }
        });
    }
    Ok(found / 200_000.0 + 0.5)
}

fn set_light(shape: &Shape, name: &str, value: f64) -> Outcome<()> {
    let value = ((value.clamp(0.0, 1.0) - 0.5) * 200_000.0).round() as i64;
    shape.change_markup(true, &|element| {
        let Some(blip) = element.child_mut(Ns::XDR, "blipFill").and_then(|own| own.child_mut(Ns::A, "blip")) else { return };
        if blip.child_local("lum").is_none() {
            blip.children.insert(0, ferroui_openxml::xml::Node::Element(Element::new(Ns::A, "lum")));
        }
        if let Some(own) = blip.child_mut(Ns::A, "lum") {
            own.set_attr(Ns::NONE, name, value.to_string().as_str());
        }
    })
}

pub(super) fn add(library: &mut Library) {
    library.class::<Adjustments>("Adjustments", |class| {
        crate::common(class, |this| &this.0.place.excel, |this| Object::new(this.0.clone()));
        fn place_of(call: &mut ferroui_visualbasic_runtime::Call<'_>, count: usize) -> Outcome<usize> {
            let at = usize::try_from(call.long(0)? - 1).ok().filter(|at| *at < count);
            at.ok_or_else(|| failed("The index into the specified collection is out of bounds."))
        }
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.all().map_or(0, |all| all.1.len()) as i32)))
            .get("Item(Index As Long) As Single", |call, this| {
                let (_, all) = this.all()?;
                let (_, value, is_angle) = &all[place_of(call, all.len())?];
                Ok(Value::Single((value / Adjustments::unit(*is_angle)) as f32))
            })
            .is_default()
            .set("Item(Index As Long, Value As Single)", |call, this| {
                let (shape, mut all) = this.all()?;
                let (at, value) = (place_of(call, all.len())?, call.number(1)?);
                all[at].1 = (value * Adjustments::unit(all[at].2)).round();
                let adjusts = all.into_iter().map(|own| (own.0, own.1)).collect();
                let form = Geometry::Preset(PresetGeometry { shape, adjusts });
                this.0.change_markup(true, &|element| markup::change_look(element, |own| own.geometry = Some(form.clone())))
            });
    });
    library.class::<PictureFormat>("PictureFormat", |class| {
        crate::common(class, |this| &this.0.place.excel, |this| Object::new(this.0.clone()));
        for (side, name) in ["CropLeft", "CropTop", "CropRight", "CropBottom"].into_iter().enumerate() {
            class.member(CallKind::Get, format!("{name} As Single"), move |call| {
                let shape = picture(call)?;
                let (crop, (width, height)) = crop_of(&shape)?;
                let size = if side % 2 == 0 { width } else { height };
                Ok(Value::Single((f64::from(crop[side]) / 100_000.0 * size) as f32))
            });
            class.member(CallKind::Let, format!("{name}(Value As Single)"), move |call| {
                let points = call.number(0)?;
                set_crop(&picture(call)?, side, points).map(|()| Value::Empty)
            });
        }
        for (name, attribute) in [("Brightness", "bright"), ("Contrast", "contrast")] {
            class.member(CallKind::Get, format!("{name} As Single"), move |call| {
                Ok(Value::Single(light_of(&picture(call)?, attribute)? as f32))
            });
            class.member(CallKind::Let, format!("{name}(Value As Single)"), move |call| {
                let value = call.number(0)?;
                set_light(&picture(call)?, attribute, value).map(|()| Value::Empty)
            });
            class.member(CallKind::Method, format!("Increment{name}(Increment As Single)"), move |call| {
                let (by, shape) = (call.number(0)?, picture(call)?);
                set_light(&shape, attribute, light_of(&shape, attribute)? + by).map(|()| Value::Empty)
            });
        }
        fn picture(call: &ferroui_visualbasic_runtime::Call<'_>) -> Outcome<Shape> {
            let own = call.this.as_ref().and_then(|this| this.downcast::<PictureFormat>());
            Ok(own.ok_or_else(|| Fault::error(91))?.0.clone())
        }
    });
    library.class::<ConnectorFormat>("ConnectorFormat", |class| {
        crate::common(class, |this| &this.0.place.excel, |this| Object::new(this.0.clone()));
        fn target(call: &ferroui_visualbasic_runtime::Call<'_>) -> Outcome<Shape> {
            let shape = call.object(0)?;
            shape.downcast::<Shape>().cloned().ok_or_else(Fault::mismatch)
        }
        class
            .get("Type As Long", |_, this| {
                let Some(Geometry::Preset(form)) = this.0.form()? else { return Ok(Value::Long(-2)) };
                let name = form.shape.name();
                Ok(Value::Long(match name {
                    _ if name.starts_with("bent") => 2,
                    _ if name.starts_with("curved") => 3,
                    _ => 1,
                }))
            })
            .set("Type(Value As Long)", |call, this| {
                let form = connector_form(call.long(0)?)?;
                let change =
                    |element: &mut Element| markup::change_look(element, |own| own.geometry = Some(Geometry::of_name(form)));
                this.0.change_markup(true, &change)
            })
            .method("BeginConnect(ConnectedShape As Shape, ConnectionSite As Long)", |call, this| {
                let (shape, site) = (target(call)?, call.long(1)?);
                this.attach(false, Some((&shape, site)))
            })
            .method("EndConnect(ConnectedShape As Shape, ConnectionSite As Long)", |call, this| {
                let (shape, site) = (target(call)?, call.long(1)?);
                this.attach(true, Some((&shape, site)))
            })
            .method("BeginDisconnect", |_, this| this.attach(false, None))
            .method("EndDisconnect", |_, this| this.attach(true, None))
            .get("BeginConnected As Long", |_, this| Ok(Value::Long(super::state(this.end(false)?.is_some()))))
            .get("EndConnected As Long", |_, this| Ok(Value::Long(super::state(this.end(true)?.is_some()))))
            .get("BeginConnectedShape As Shape", |_, this| Ok(Object::new(this.attached(false)?.0).into()))
            .get("EndConnectedShape As Shape", |_, this| Ok(Object::new(this.attached(true)?.0).into()))
            .get("BeginConnectionSite As Long", |_, this| Ok(Value::Long(this.attached(false)?.1)))
            .get("EndConnectionSite As Long", |_, this| Ok(Value::Long(this.attached(true)?.1)));
    });
}
