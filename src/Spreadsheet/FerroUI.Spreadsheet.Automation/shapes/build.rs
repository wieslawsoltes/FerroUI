//! Several shapes: aligned, distributed, and made one.

use super::{markup, transform_of, Area, Shape, ShapeLike, ShapeOf, ShapeRange};
use crate::excel::failed;
use crate::sheets::SheetPlace;
use ferroui_drawingml::transform::EmuRect;
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior, Drawing, DrawingContent};
use ferroui_spreadsheet_xlsx::DrawingObject;
use ferroui_visualbasic_runtime::{Fault, Outcome};
use std::sync::Arc;

fn areas(range: &ShapeRange) -> Outcome<Vec<(Shape, Area)>> {
    range.shapes().into_iter().map(|shape| Ok((shape.clone(), shape.area()?))).collect()
}

fn around(areas: impl IntoIterator<Item = Area>) -> Outcome<Area> {
    areas.into_iter().reduce(Area::union).ok_or_else(|| failed("There is no shape."))
}

/// `MsoAlignCmd`: left, center, right, top, middle, bottom.
pub(super) fn align(range: &ShapeRange, command: i32) -> Outcome<()> {
    let shapes = areas(range)?;
    let all = around(shapes.iter().map(|own| own.1))?;
    for (shape, mut area) in shapes {
        match command {
            0 => area.left = all.left,
            1 => area.left = all.left + (all.width - area.width) / 2.0,
            2 => area.left = all.right() - area.width,
            3 => area.top = all.top,
            4 => area.top = all.top + (all.height - area.height) / 2.0,
            5 => area.top = all.bottom() - area.height,
            _ => return Err(Fault::argument()),
        }
        shape.set_area(area)?;
    }
    Ok(())
}

/// Leaves the same room between the shapes.
pub(super) fn distribute(range: &ShapeRange, is_vertical: bool) -> Outcome<()> {
    let mut shapes = areas(range)?;
    if shapes.len() < 3 {
        return Err(failed("You need to select at least three shapes."));
    }
    let of = |area: &Area| if is_vertical { (area.top, area.height) } else { (area.left, area.width) };
    shapes.sort_by(|one, other| of(&one.1).0.total_cmp(&of(&other.1).0));
    let all = around(shapes.iter().map(|own| own.1))?;
    let filled: f64 = shapes.iter().map(|own| of(&own.1).1).sum();
    let gap = (of(&all).1 - filled) / (shapes.len() - 1) as f64;
    let mut at = of(&all).0;
    for (shape, mut area) in shapes {
        if is_vertical {
            area.top = at
        } else {
            area.left = at
        }
        at += of(&area).1 + gap;
        shape.set_area(area)?;
    }
    Ok(())
}

/// Makes several drawings one. Controls and slicers cannot be in a group.
pub(super) fn group(place: &SheetPlace, ids: &[u32]) -> Outcome<Shape> {
    let (digit, mut chosen) = (place.book.digit_width(), Vec::new());
    place.read(|_, sheet| {
        for drawing in sheet.drawings.iter().filter(|own| ids.contains(&own.id)) {
            chosen.push((drawing.clone(), super::area_of(sheet, digit, &drawing.anchor)));
        }
    })?;
    let can_join = |drawing: &Drawing| matches!(drawing.content, DrawingContent::Picture(_) | DrawingContent::Other(_));
    if chosen.len() < 2 || !chosen.iter().all(|own| can_join(&own.0)) {
        return Err(failed("These shapes can't be grouped."));
    }
    let all = around(chosen.iter().map(|own| own.1))?;
    let members: Vec<(&Drawing, EmuRect)> = chosen.iter().map(|(drawing, area)| (drawing, area.to_emu())).collect();
    let object = DrawingContent::Other(Arc::new(DrawingObject::group(&members, all.to_emu())));
    let name = super::insert::new_name(place, "Group")?;
    let made = place.read(|_, sheet| Drawing::new(name, super::new_anchor(sheet, digit, all), object))?;
    let made = place.excel.write(&place.book, |workbook| workbook.replace_drawings(place.id, ids, vec![made]))?;
    let id = made.first().copied().ok_or_else(|| Fault::error(5))?;
    Ok(super::shape(place, id))
}

pub(super) fn ungroup(place: &SheetPlace, ids: &[u32]) -> Outcome<ShapeRange> {
    let digit = place.book.digit_width();
    let mut shapes = Vec::new();
    for id in ids {
        let shape = super::shape(place, *id);
        let (drawing, area) = (shape.drawing()?, shape.area()?);
        let members = markup::object_of(&drawing).map(|object| object.ungroup(transform_of(&drawing, area))).unwrap_or_default();
        if members.is_empty() {
            return Err(failed("This member can only be accessed for a group."));
        }
        let like = Anchor::between_cells(AnchorBehavior::MoveAndSize);
        let members = place.read(|_, sheet| {
            let single = |(object, name, own): (DrawingObject, Arc<str>, ferroui_drawingml::transform::Transform2D)| Drawing {
                name,
                description: "".into(),
                anchor: super::place::anchor_at(sheet, digit, &like, Area::of_emu(own.bounds)),
                rotation: own.rotation,
                flip_horizontal: own.flips_horizontally,
                flip_vertical: own.flips_vertically,
                content: DrawingContent::Other(Arc::new(object)),
                ..drawing.clone()
            };
            members.into_iter().map(single).collect::<Vec<_>>()
        })?;
        let made = place.excel.write(&place.book, |workbook| workbook.replace_drawings(place.id, &[*id], members))?;
        shapes.extend(made.into_iter().map(ShapeOf::Drawing));
    }
    Ok(ShapeRange { place: place.clone(), shapes })
}
