//! Objects of other programs on a worksheet, such as a presentation. Three parts speak of one: the
//! worksheet names its file and its picture, the drawing part has a hidden shape in its place, and
//! the drawing for older versions shows the picture. Its number in all of them is the same.

use crate::drawings::{read_marker, used_relationships, write_marker, DrawingObject, RelatedPart};
use crate::objects::picture_element;
use crate::sheet::SheetSource;
use crate::text::{Attributes, Build};
use ferroui_openxml::xml::Node;
use ferroui_openxml::{Element, Ns, Package, SmallStr};
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior, Drawing, DrawingContent, Marker};
use ferroui_spreadsheet_core::{CellRef, MAX_COLUMNS, MAX_ROWS};
use std::sync::Arc;

/// The lists of a worksheet part with what has a shape of its number.
pub(crate) const LISTS: [&str; 2] = ["oleObjects", "controls"];

/// An object of another program. The drawing that has it shows its picture. Where it is copied to
/// another worksheet, the picture is all there is of it.
#[derive(Clone, Debug)]
pub struct EmbeddedObject {
    /// The kind of object, such as `PowerPoint.Show.12`.
    pub program: SmallStr,
    /// Its number in the file.
    pub(crate) id: u32,
    /// The hidden shape in its place. Files of Excel 2007 have none.
    pub(crate) place: Option<Arc<DrawingObject>>,
}

/// An entry of one of the lists: itself, or the choice for newer versions.
pub(crate) fn entry_of(item: &Element) -> Option<&Element> {
    if item.ns != Ns::MC {
        return Some(item);
    }
    item.child(Ns::MC, "Choice").or_else(|| item.child(Ns::MC, "Fallback"))?.elements().next()
}

pub(crate) fn number_of(item: &Element) -> Option<u32> {
    entry_of(item)?.parsed("shapeId")
}

fn is_there(id: u32, drawings: &[Drawing]) -> Option<&Drawing> {
    drawings.iter().find(|drawing| drawing.id == id && object_of(drawing).is_some_and(|object| object.id == id))
}

fn object_of(drawing: &Drawing) -> Option<&EmbeddedObject> {
    let DrawingContent::Other(payload) = &drawing.content else { return None };
    payload.as_any().downcast_ref::<DrawingObject>()?.embedded.as_deref()
}

/// Shows the pictures of the objects that a worksheet names. `shapes` is its drawing for older
/// versions, which is the part `uri`.
pub(crate) fn read_objects(
    package: &Package,
    sheet: (&SheetSource, &str),
    shapes: Option<(&Element, &str)>,
    drawings: &mut Vec<Drawing>,
) {
    let (source, sheet_uri) = sheet;
    for entry in LISTS.iter().filter_map(|list| source.child(list)).flat_map(Element::elements).filter_map(entry_of) {
        let Some(id) = entry.parsed::<u32>("shapeId") else { continue };
        if drawings.iter().any(|drawing| drawing.id == id && matches!(drawing.content, DrawingContent::Control(_))) {
            continue;
        }
        let shape = shapes.and_then(|(shapes, uri)| Some((find_shape(shapes, id)?, uri)));
        let about = entry.child_local("objectPr").or_else(|| entry.child_local("controlPr"));
        let image = about.and_then(|about| image_of(package, sheet_uri, about.attr_ns(Ns::R, "id")?)).or_else(|| {
            let (shape, uri) = shape?;
            image_of(package, uri, shape.child_local("imagedata")?.attr_ns(Ns::O, "relid")?)
        });
        let Some((data, content_type)) = image else { continue };
        let embedded = |place: Option<Arc<DrawingObject>>| DrawingObject {
            embedded: Some(Arc::new(EmbeddedObject { program: entry.attr("progId").unwrap_or_default().into(), id, place })),
            ..DrawingObject::new(
                picture_element("rId1", [0; 4], (0, 0)),
                vec![RelatedPart::image("rId1".into(), &data, &content_type)],
            )
        };
        if let Some(drawing) = drawings.iter_mut().find(|drawing| drawing.id == id) {
            let DrawingContent::Other(payload) = &drawing.content else { continue };
            let Some(place) = payload.as_any().downcast_ref::<DrawingObject>().filter(|_| drawing.is_hidden) else { continue };
            let object = embedded(Some(Arc::new(place.clone())));
            drawing.content = DrawingContent::Other(Arc::new(object));
            drawing.is_hidden = false;
        } else if let Some(anchor) = about.and_then(read_place).or_else(|| read_client(shape?.0)) {
            let mut drawing =
                Drawing::new(format!("Object {}", id % 1_024), anchor, DrawingContent::Other(Arc::new(embedded(None))));
            drawing.id = id;
            drawings.push(drawing);
        }
    }
}

fn image_of(package: &Package, source: &str, id: &str) -> Option<(Arc<[u8]>, Arc<str>)> {
    let part = package.part(&package.resolve(source, id)?)?;
    Some((part.data().ok()?, part.content_type().into()))
}

/// The cells an object is on, from the list of the worksheet.
pub(crate) fn read_place(about: &Element) -> Option<Anchor> {
    let anchor = about.child_local("anchor")?;
    let behavior = match (anchor.flag("moveWithCells", false), anchor.flag("sizeWithCells", false)) {
        (_, true) => AnchorBehavior::MoveAndSize,
        (true, _) => AnchorBehavior::Move,
        _ => AnchorBehavior::Fixed,
    };
    Some(Anchor::TwoCells {
        from: read_marker(anchor.child_local("from")?),
        to: read_marker(anchor.child_local("to")?),
        behavior,
    })
}

/// The cells an object is on, from its shape for older versions, with offsets in pixels.
pub(crate) fn read_client(shape: &Element) -> Option<Anchor> {
    let data = shape.child_local("ClientData")?;
    let text = data.child_local("Anchor")?.text();
    let mut numbers = text.split(',').map(|number| number.trim().parse::<u32>().ok());
    let mut next = |limit: u32| numbers.next().flatten().map(|number| number.min(limit - 1));
    let mut marker = || {
        let (column, x) = (next(MAX_COLUMNS)?, next(100_000)?);
        let (row, y) = (next(MAX_ROWS)?, next(100_000)?);
        let offset = |pixels: u32| i64::from(pixels) * 9_525;
        Some(Marker { cell: CellRef::new(row, column), column_offset: offset(x), row_offset: offset(y) })
    };
    let (from, to) = (marker()?, marker()?);
    // The elements say what does not happen.
    let behavior = match (data.child_local("MoveWithCells").is_none(), data.child_local("SizeWithCells").is_none()) {
        (_, true) => AnchorBehavior::MoveAndSize,
        (true, _) => AnchorBehavior::Move,
        _ => AnchorBehavior::Fixed,
    };
    Some(Anchor::TwoCells { from, to, behavior })
}

/// The number of a shape in the drawing for older versions. One with a name of its own as its `id`
/// has it beside that.
pub(crate) fn shape_number(shape: &Element) -> Option<u32> {
    let number = |id: &str| id.strip_prefix("_x0000_s")?.parse().ok();
    shape.attr("id").and_then(number).or_else(|| shape.attr_ns(Ns::O, "spid").and_then(number))
}

fn find_shape(shapes: &Element, id: u32) -> Option<&Element> {
    shapes.elements().find(|shape| shape_number(shape) == Some(id))
}

/// The numbers of the objects that a worksheet part names and that were shown, so that a drawing
/// that is gone was deleted.
pub(crate) fn shown_objects(drawings: &[Drawing]) -> Vec<u32> {
    drawings.iter().filter_map(|drawing| Some(object_of(drawing)?.id).filter(|id| *id == drawing.id)).collect()
}

/// A list of the worksheet part without the objects that were deleted, and with the places of the
/// others. `None` where nothing is left.
pub(crate) fn write_list(list: &Element, shown: &[u32], drawings: &[Drawing]) -> Option<Element> {
    let mut list = list.clone();
    list.children.retain(|item| {
        let Node::Element(item) = item else { return true };
        number_of(item).is_none_or(|id| !shown.contains(&id) || is_there(id, drawings).is_some())
    });
    list.visit_mut(&mut |element| {
        let Some(drawing) = element.parsed("shapeId").and_then(|id| is_there(id, drawings)) else { return };
        let about = element.elements_mut().find(|child| matches!(&*child.local, "objectPr" | "controlPr"));
        let Some(anchor) = about.and_then(|about| about.child_mut(Ns::X, "anchor")) else { return };
        let Anchor::TwoCells { from, to, behavior } = drawing.anchor else { return };
        if read_marker_of(anchor, "from") == Some(from) && read_marker_of(anchor, "to") == Some(to) {
            return;
        }
        for (local, marker) in [("from", from), ("to", to)] {
            if let Some(place) = anchor.child_mut(Ns::X, local) {
                let mut written = write_marker(local, marker);
                (written.ns, written.declarations) = (place.ns, std::mem::take(&mut place.declarations));
                *place = written;
            }
        }
        anchor.set_flag("moveWithCells", behavior != AnchorBehavior::Fixed, false);
        anchor.set_flag("sizeWithCells", behavior == AnchorBehavior::MoveAndSize, false);
    });
    let has_more = list.elements().next().is_some();
    has_more.then_some(list)
}

fn read_marker_of(anchor: &Element, local: &str) -> Option<Marker> {
    anchor.child_local(local).map(read_marker)
}

/// The relationships of a worksheet part that only the deleted objects had.
pub(crate) fn lost_relationships(source: &SheetSource, shown: &[u32], drawings: &[Drawing]) -> Vec<SmallStr> {
    let lists = || LISTS.iter().filter_map(|list| source.child(list));
    let (mut lost, mut used) = (Vec::new(), Vec::new());
    for item in lists().flat_map(Element::elements) {
        let is_lost = number_of(item).is_some_and(|id| shown.contains(&id) && is_there(id, drawings).is_none());
        let list = if is_lost { &mut lost } else { &mut used };
        list.extend(used_relationships(item));
    }
    lost.retain(|id| !used.contains(id));
    lost
}

/// Takes the deleted objects out of the drawing for older versions, and puts the others where they
/// are now.
pub(crate) fn update_shapes(shapes: &mut Element, shown: &[u32], drawings: &[Drawing]) {
    shapes.children.retain(|item| {
        let Node::Element(shape) = item else { return true };
        shape_number(shape).is_none_or(|id| !shown.contains(&id) || is_there(id, drawings).is_some())
    });
    for shape in shapes.elements_mut() {
        let Some(drawing) = shape_number(shape).and_then(|id| is_there(id, drawings)) else { continue };
        let Anchor::TwoCells { from, to, .. } = drawing.anchor else { continue };
        let Some(place) = shape.child_mut(Ns::XVML, "ClientData").and_then(|data| data.child_mut(Ns::XVML, "Anchor")) else {
            continue;
        };
        let text = [from, to].map(|marker| {
            let pixels = |offset: i64| (offset as f64 / 9_525.0).round() as i64;
            let (row, column) = (marker.cell.row, marker.cell.column);
            format!("{column}, {}, {row}, {}", pixels(marker.column_offset), pixels(marker.row_offset))
        });
        place.children = vec![Node::Text(text.join(", ").into())];
    }
}

/// Gives a new drawing for older versions the pictures that the old one had.
pub(crate) fn copy_pictures(source: &Package, old: &str, package: &mut Package, new: &str, shapes: &Element) {
    let mut used = Vec::new();
    shapes.visit(&mut |element| {
        used.extend(
            element
                .attributes
                .iter()
                .filter(|attribute| matches!(&*attribute.local, "relid" | "id" | "pict"))
                .map(|attribute| attribute.value.clone()),
        );
    });
    for item in source.rels(old).iter().filter(|item| used.contains(&item.id)) {
        let mut item = item.clone();
        if !item.external {
            let uri = ferroui_openxml::resolve_target(old, &item.target);
            if let (None, Some(part)) = (package.part(&uri), source.part(&uri)) {
                let Ok(data) = part.data() else { continue };
                package.add_part(&uri, part.content_type(), data);
            }
            item.target = ferroui_openxml::relative_target(new, &uri).into();
        }
        package.rels_mut(new).insert(item);
    }
}

#[cfg(test)]
mod tests {
    use crate::{read, write, DrawingObject, Source};
    use ferroui_openxml::{ct, rel, Package};
    use ferroui_spreadsheet_core::drawing::{Anchor, Drawing, DrawingContent};
    use ferroui_spreadsheet_core::{CellRef, CellValue, Workbook};
    use std::sync::Arc;

    const MC: &str = r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006""#;
    const XDR: &str = r#"xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing""#;

    const OLE_OBJECT: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject";

    fn marker(column: u32, row: u32) -> String {
        format!("<xdr:col>{column}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{row}</xdr:row><xdr:rowOff>9525</xdr:rowOff>")
    }

    /// A workbook with two objects: one as newer versions write it, and one of Excel 2007.
    fn file() -> Vec<u8> {
        let mut package = Package::open(write(&Workbook::default(), &Source::default()).unwrap()).unwrap();
        let sheet = "/xl/worksheets/sheet1.xml";
        for (name, data) in [("one", b"first object"), ("two", b"other object")] {
            package.add_part(
                &format!("/xl/embeddings/{name}.bin"),
                "application/vnd.openxmlformats-officedocument.oleObject",
                data.to_vec(),
            );
            package.add_part(&format!("/xl/media/{name}.png"), ct::PNG, format!("picture {name}").into_bytes());
        }
        let shape = |id: u32, picture: &str, anchor: &str| {
            format!(
                "<v:shape id=\"_x0000_s{id}\"><v:imagedata o:relid=\"{picture}\"/><x:ClientData ObjectType=\"Pict\">\
                 <x:SizeWithCells/><x:Anchor>{anchor}</x:Anchor></x:ClientData></v:shape>"
            )
        };
        let shapes = format!(
            "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" \
             xmlns:x=\"urn:schemas-microsoft-com:office:excel\">{}{}</xml>",
            shape(1025, "rId1", "1, 0, 1, 1, 3, 0, 4, 1"),
            shape(1026, "rId2", "5, 10, 6, 20, 7, 30, 8, 40"),
        );
        let drawing = format!(
            "<xdr:wsDr {XDR} xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><mc:AlternateContent {MC}>\
             <mc:Choice xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" Requires=\"a14\"><xdr:twoCellAnchor>\
             <xdr:from>{}</xdr:from><xdr:to>{}</xdr:to><xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"1025\" name=\"Object 1\" hidden=\"1\"/>\
             <xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr/></xdr:sp><xdr:clientData/></xdr:twoCellAnchor></mc:Choice><mc:Fallback/>\
             </mc:AlternateContent></xdr:wsDr>",
            marker(1, 1),
            marker(3, 4),
        );
        package.add_related(sheet, rel::DRAWINGS, "/xl/drawings/drawing1.xml", ct::DRAWINGS, drawing.into_bytes());
        let vml = "/xl/drawings/vmlDrawing1.vml";
        package.add_related(sheet, rel::VML_DRAWING, vml, ct::VML_DRAWING, shapes.into_bytes());
        for (source, kind, target) in [
            (vml, rel::IMAGE, "../media/one.png"),
            (vml, rel::IMAGE, "../media/two.png"),
            (sheet, OLE_OBJECT, "../embeddings/one.bin"),
            (sheet, rel::IMAGE, "../media/one.png"),
            (sheet, OLE_OBJECT, "../embeddings/two.bin"),
        ] {
            package.rels_mut(source).add(kind, target, false);
        }
        let object =
            |about: &str| format!("<oleObject progId=\"PowerPoint.Show.12\" shapeId=\"1025\" r:id=\"rId3\">{about}</oleObject>");
        let place = format!(
            "<objectPr defaultSize=\"0\" r:id=\"rId4\"><anchor moveWithCells=\"1\"><from>{}</from><to>{}</to></anchor></objectPr>",
            marker(1, 1),
            marker(3, 4)
        );
        let objects = format!(
            "<drawing r:id=\"rId1\"/><legacyDrawing r:id=\"rId2\"/><oleObjects><mc:AlternateContent {MC}>\
             <mc:Choice {XDR} xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" Requires=\"x14\">{}</mc:Choice>\
             <mc:Fallback>{}</mc:Fallback></mc:AlternateContent>\
             <oleObject progId=\"SoundRec\" shapeId=\"1026\" r:id=\"rId5\"/></oleObjects></worksheet>",
            object(&place),
            object(""),
        );
        let part = package.part_mut(sheet).unwrap();
        let text = String::from_utf8(part.data().unwrap().to_vec()).unwrap().replace("</worksheet>", &objects);
        part.set_data(text.into_bytes());
        package.save().unwrap()
    }

    fn pictures(workbook: &Workbook) -> Vec<(u32, String, String)> {
        let about = |drawing: &Drawing| {
            let DrawingContent::Other(payload) = &drawing.content else { panic!("an object") };
            let object = payload.as_any().downcast_ref::<DrawingObject>().unwrap();
            assert!(!drawing.is_hidden);
            let data = object.related[0].clone();
            let crate::RelatedTarget::Part(part) = data.target else { panic!("a picture") };
            let crate::PartContent::Data(data) = &part.content else { panic!("its data") };
            let program = object.embedded.as_ref().map_or("", |embedded| &embedded.program);
            (drawing.id, program.to_owned(), String::from_utf8(data.to_vec()).unwrap())
        };
        workbook.active().unwrap().drawings.iter().map(about).collect()
    }

    fn has(file: &[u8], uri: &str) -> bool {
        Package::open(file.to_vec()).unwrap().part(uri).is_some()
    }

    #[test]
    fn objects_of_other_programs_are_pictures_that_keep_their_files() {
        let (workbook, source) = read(file()).unwrap();
        let (first, other) = (
            (1025, "PowerPoint.Show.12".to_owned(), "picture one".to_owned()),
            (1026, "SoundRec".to_owned(), "picture two".to_owned()),
        );
        assert_eq!(pictures(&workbook), [first.clone(), other.clone()]);
        let sheet = workbook.active_sheet;

        // They stay when something else changes, and they move.
        let mut changed = workbook.clone();
        changed.sheet_mut(sheet).unwrap().cells.set_value(CellRef::new(0, 0), &CellValue::text("Hello"));
        let mut anchors = Vec::new();
        for drawing in Arc::make_mut(&mut changed.sheet_mut(sheet).unwrap().drawings) {
            let Anchor::TwoCells { from, to, .. } = &mut drawing.anchor else { panic!("it is on cells") };
            (from.cell.column, to.cell.column) = (from.cell.column + 2, to.cell.column + 2);
            anchors.push(drawing.anchor);
        }
        let written = write(&changed, &source).unwrap();
        let (again, source) = read(written.clone()).unwrap();
        assert_eq!(pictures(&again), [first.clone(), other]);
        assert_eq!(again.active().unwrap().drawings.iter().map(|drawing| drawing.anchor).collect::<Vec<_>>(), anchors);
        let text = Package::open(written).unwrap();
        let text = text.parts().iter().find(|part| part.uri().ends_with(".vml")).unwrap().data().unwrap();
        assert!(String::from_utf8_lossy(&text).contains("7, 10, 6, 20, 9, 30, 8, 40"));

        // One that is deleted takes its file with it.
        let mut less = again.clone();
        Arc::make_mut(&mut less.sheet_mut(sheet).unwrap().drawings).pop();
        let written = write(&less, &source).unwrap();
        assert_eq!(pictures(&read(written.clone()).unwrap().0), [first]);
        assert!(has(&written, "/xl/embeddings/one.bin") && !has(&written, "/xl/embeddings/two.bin"));
        assert!(!has(&written, "/xl/media/two.png"));

        // A copy on another worksheet is a picture.
        let mut copied = Workbook::default();
        let id = copied.active_sheet;
        copied.sheet_mut(id).unwrap().drawings = Arc::clone(&less.active().unwrap().drawings);
        let (copied, _) = read(write(&copied, &Source::default()).unwrap()).unwrap();
        assert!(matches!(copied.active().unwrap().drawings[0].content, DrawingContent::Picture(_)));
    }
}
