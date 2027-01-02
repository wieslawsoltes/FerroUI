//! Notes, which are a part with their texts and one with their shapes in VML, and the conversations
//! of newer versions, which are in a part of their own beside a note for the older ones.

use crate::strings::{read_rich_text, write_rich_text};
use crate::text::{encode_text, text_element, Attributes, Build};
use ferroui_openxml::xml::{decode, Node, Writer};
use ferroui_openxml::{Element, Ns, SmallStr};
use ferroui_spreadsheet_core::drawing::Marker;
use ferroui_spreadsheet_core::worksheet::{Comment, RichText, ThreadEntry};
use ferroui_spreadsheet_core::{CellRef, Worksheet};
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// The comments of a worksheet as they were read, and the parts they come from.
#[derive(Clone, Debug, Default)]
pub(crate) struct CommentSource {
    pub comments: Arc<BTreeMap<CellRef, Comment>>,
    /// The shapes of the drawing that are not notes: form controls and pictures of objects.
    pub shapes: Option<Element>,
    /// The entries of conversations by their identifier.
    entries: FxHashMap<String, Element>,
}

/// The people who wrote comments: the identifier and the name.
pub(crate) type People = Vec<(Arc<str>, Arc<str>)>;

pub(crate) fn read_people(element: &Element) -> People {
    let text = |person: &Element, name: &str| person.shared(name).unwrap_or_else(|| "".into());
    element.elements().map(|person| (text(person, "id"), text(person, "displayName"))).collect()
}

/// Reads the comments of a worksheet from its parts.
pub(crate) fn read_comments(
    sheet: &mut Worksheet,
    notes: Option<&Element>,
    drawing: Option<&[u8]>,
    thread: Option<&Element>,
    people: &People,
) -> CommentSource {
    let mut source = CommentSource::default();
    let mut comments: BTreeMap<CellRef, Comment> = BTreeMap::new();
    if let Some(notes) = notes {
        let authors: Vec<Arc<str>> = notes
            .child_local("authors")
            .into_iter()
            .flat_map(Element::elements)
            .map(|author| crate::text::decode_text(&author.text()).as_ref().into())
            .collect();
        for note in notes.child_local("commentList").into_iter().flat_map(Element::elements) {
            let Some(cell) = note.parsed::<CellRef>("ref") else { continue };
            let author = note.parsed::<usize>("authorId").and_then(|author| authors.get(author)).cloned();
            let comment = Comment {
                author: author.unwrap_or_else(|| "".into()),
                text: note.child_local("text").map(read_rich_text).unwrap_or_default(),
                ..Default::default()
            };
            comments.insert(cell, comment);
        }
    }
    if let Some(mut shapes) = drawing.and_then(read_vml) {
        shapes.children.retain(|child| {
            let Node::Element(shape) = child else { return false };
            let Some(data) = shape.child_local("ClientData").filter(|data| data.attr("ObjectType") == Some("Note")) else {
                return true;
            };
            let number = |local: &str| data.child_local(local)?.text().trim().parse::<u32>().ok();
            if let (Some(row), Some(column)) = (number("Row"), number("Column")) {
                if let Some(comment) = comments.get_mut(&CellRef::new(row, column)) {
                    comment.is_visible = data.child_local("Visible").is_some();
                    let anchor = data.child_local("Anchor").map(Element::text).unwrap_or_default();
                    comment.bounds = read_anchor(&anchor, CellRef::new(row, column), sheet);
                }
            }
            false
        });
        let has_others = shapes.elements().any(|shape| !matches!(&*shape.local, "shapelayout" | "shapetype"));
        source.shapes = has_others.then_some(shapes);
    }
    for entry in thread.into_iter().flat_map(Element::elements) {
        let Some(cell) = entry.parsed::<CellRef>("ref") else { continue };
        let text = |name: &str| entry.shared(name).unwrap_or_else(|| "".into());
        let person = text("personId");
        let author = people.iter().find(|(id, _)| *id == person).map(|(_, name)| name.clone());
        let item = ThreadEntry {
            id: text("id"),
            author: author.unwrap_or_else(|| "".into()),
            time: text("dT"),
            text: entry.child_local("text").map(Element::text).unwrap_or_default().into(),
        };
        source.entries.insert(item.id.to_string(), entry.clone());
        let comment = comments.entry(cell).or_default();
        if comment.thread.is_empty() {
            // The note beside it is a hint for versions that do not know conversations.
            comment.author = item.author.clone();
            comment.text = RichText { text: item.text.clone(), runs: None };
            comment.bounds = None;
        }
        comment.is_resolved |= entry.flag("done", false);
        comment.thread.push(item);
    }
    sheet.comments = Arc::new(comments);
    source.comments = sheet.comments.clone();
    source
}

/// The root of a VML drawing. Excel writes `<br>` in it, as in HTML.
fn read_vml(bytes: &[u8]) -> Option<Element> {
    let text = decode(bytes).ok()?;
    Element::parse(&text).or_else(|_| Element::parse(&text.replace("<br>", "<br/>"))).ok()
}

/// The width of a column and the height of a row in points, for a font with digits of 7 pixels.
fn size_of(sheet: &Worksheet, column: u32, row: u32) -> (f64, f64) {
    ((sheet.columns.size(column) * 7.0).round() * 0.75, sheet.rows.size(row))
}

/// `left column, offset, top row, offset, right column, offset, bottom row, offset`, with offsets
/// in pixels, as the offset from the cell and the size in points.
fn read_anchor(text: &str, cell: CellRef, sheet: &Worksheet) -> Option<[f64; 4]> {
    let mut numbers = text.split(',').map(|number| number.trim().parse::<f64>());
    let mut next = || numbers.next()?.ok().filter(|number| (0.0..2e6).contains(number));
    let mut place = || -> Option<(u32, f64, u32, f64)> { Some((next()? as u32, next()? * 0.75, next()? as u32, next()? * 0.75)) };
    let (from, to) = (place()?, place()?);
    // Notes are near their cells: sums over more columns or rows come from a damaged file.
    let between = |begin: u32, end: u32, size: &dyn Fn(u32) -> f64| -> Option<f64> {
        let sum = |begin: u32, end: u32| (end - begin <= 10_000).then(|| (begin..end).map(size).sum::<f64>());
        if begin <= end {
            sum(begin, end)
        } else {
            sum(end, begin).map(|sum| -sum)
        }
    };
    let width = |column: u32| size_of(sheet, column, 0).0;
    let height = |row: u32| size_of(sheet, 0, row).1;
    let left = between(cell.column, from.0, &width)? + from.1;
    let top = between(cell.row, from.2, &height)? + from.3;
    let right = between(cell.column, to.0, &width)? + to.1;
    let bottom = between(cell.row, to.2, &height)? + to.3;
    Some([left, top, (right - left).max(0.0), (bottom - top).max(0.0)])
}

/// Where a note is that nobody moved: to the right of its cell, and a little above.
fn default_bounds(sheet: &Worksheet, cell: CellRef) -> [f64; 4] {
    let top = if cell.row == 0 { 1.5 } else { -7.5 };
    [size_of(sheet, cell.column, cell.row).0 + 11.25, top, 108.0, 59.25]
}

fn write_anchor(bounds: [f64; 4], cell: CellRef, sheet: &Worksheet) -> String {
    // Walks from the cell to the place, in points.
    let walk = |start: u32, offset: f64, size: &dyn Fn(u32) -> f64| -> (u32, u32) {
        let (mut index, mut offset) = (start, offset);
        while offset < 0.0 && index > 0 {
            index -= 1;
            offset += size(index);
        }
        let mut offset = offset.max(0.0);
        for _ in 0..10_000 {
            if offset < size(index) {
                break;
            }
            offset -= size(index);
            index += 1;
        }
        (index, (offset / 0.75).round() as u32)
    };
    let width = |column: u32| size_of(sheet, column, 0).0;
    let height = |row: u32| size_of(sheet, 0, row).1;
    let [left, top, w, h] = bounds;
    let (from_column, dx) = walk(cell.column, left, &width);
    let (from_row, dy) = walk(cell.row, top, &height);
    let (to_column, dx2) = walk(cell.column, left + w, &width);
    let (to_row, dy2) = walk(cell.row, top + h, &height);
    format!("{from_column}, {dx}, {from_row}, {dy}, {to_column}, {dx2}, {to_row}, {dy2}")
}

/// The cells that a place with a size is between, all in EMU. The offsets of the place can be longer
/// than its cell.
pub(crate) fn write_cells(from: Marker, size: (i64, i64), sheet: &Worksheet) -> (Marker, Marker) {
    let walk = |mut index: u32, mut offset: i64, length: &dyn Fn(u32) -> f64| {
        for _ in 0..100_000 {
            let length = (length(index) * 12_700.0).round() as i64;
            if offset < length {
                break;
            }
            offset -= length;
            index += 1;
        }
        (index, offset)
    };
    let corner = |across: i64, down: i64| {
        let (column, column_offset) = walk(from.cell.column, from.column_offset + across, &|column| size_of(sheet, column, 0).0);
        let (row, row_offset) = walk(from.cell.row, from.row_offset + down, &|row| size_of(sheet, 0, row).1);
        Marker { cell: CellRef::new(row, column), column_offset, row_offset }
    };
    (corner(0, 0), corner(size.0, size.1))
}

/// An identifier for an entry that has none: the same one every time it is written.
fn identifier(seed: impl Hash) -> String {
    let mut first = rustc_hash::FxHasher::default();
    seed.hash(&mut first);
    let mut second = rustc_hash::FxHasher::default();
    (first.finish(), "second").hash(&mut second);
    let (a, b) = (first.finish(), second.finish());
    format!(
        "{{{:08X}-{:04X}-4{:03X}-8{:03X}-{:012X}}}",
        a >> 32,
        a >> 16 & 0xFFFF,
        a & 0xFFF,
        b >> 48 & 0xFFF,
        b & 0xFFFF_FFFF_FFFF
    )
}

const THREAD_HINT: &str = "[Threaded comment]\n\nYour version of Excel allows you to read this threaded comment; however, \
any edits to it will get removed if the file is opened in a newer version of Excel. Learn more: \
https://go.microsoft.com/fwlink/?linkid=870924";

/// The parts of the comments of a worksheet.
pub(crate) struct CommentParts {
    pub notes: Option<Vec<u8>>,
    pub drawing: Option<Vec<u8>>,
    pub thread: Option<Vec<u8>>,
}

/// Writes the comments. `shapes` are the others of their drawing, `number` is that of the worksheet, and `people` get those who are new.
pub(crate) fn write_comments(
    sheet: &Worksheet,
    source: Option<&CommentSource>,
    shapes: Option<&Element>,
    number: u32,
    people: &mut People,
) -> CommentParts {
    let mut authors: Vec<Arc<str>> = Vec::new();
    let mut entries: Vec<Element> = Vec::new();
    let mut notes: Vec<(CellRef, usize, RichText)> = Vec::new();
    for (&cell, comment) in &*sheet.comments {
        let (author, text) = if comment.thread.is_empty() {
            (comment.author.clone(), comment.text.clone())
        } else {
            let first = entries.len();
            write_thread(&mut entries, cell, comment, source, number, people);
            let id = entries.get(first).and_then(|entry| entry.attr("id")).unwrap_or_default();
            let mut text = THREAD_HINT.to_owned();
            for (index, entry) in comment.thread.iter().enumerate() {
                let _ = write!(text, "\n\n{}:\n    {}", if index == 0 { "Comment" } else { "Reply" }, entry.text);
            }
            (format!("tc={id}").into(), RichText { text: text.into(), runs: None })
        };
        let position = authors.iter().position(|known| *known == author).unwrap_or_else(|| {
            authors.push(author);
            authors.len() - 1
        });
        notes.push((cell, position, text));
    }
    let notes_part = (!notes.is_empty()).then(|| {
        let mut writer = Writer::part();
        writer.start_with(Ns::X, "comments", &[(SmallStr::EMPTY, Ns::X)]);
        writer.start(Ns::X, "authors");
        for author in &authors {
            writer.start(Ns::X, "author").text(&encode_text(author)).end();
        }
        writer.end();
        writer.start(Ns::X, "commentList");
        for (cell, author, text) in &notes {
            writer.start(Ns::X, "comment").attr("ref", &cell.to_string()).attr("authorId", &author.to_string());
            writer.attr("shapeId", "0").start(Ns::X, "text");
            write_rich_text(&mut writer, &text.text, text.runs.as_deref());
            writer.end().end();
        }
        writer.end().end();
        writer.finish()
    });
    let thread = (!entries.is_empty()).then(|| {
        let mut root = Element::new(Ns::XLTC, "ThreadedComments");
        root.declarations = vec![(SmallStr::EMPTY, Ns::XLTC), ("x".into(), Ns::X)];
        root.with_children(entries).to_part()
    });
    let drawing = (!sheet.comments.is_empty() || shapes.is_some()).then(|| write_vml(sheet, shapes, number));
    CommentParts { notes: notes_part, drawing, thread }
}

fn write_thread(
    entries: &mut Vec<Element>,
    cell: CellRef,
    comment: &Comment,
    source: Option<&CommentSource>,
    number: u32,
    people: &mut People,
) {
    let mut first: Option<String> = None;
    for (index, entry) in comment.thread.iter().enumerate() {
        let id = if entry.id.is_empty() {
            identifier((number, cell.row, cell.column, index, &entry.text, &entry.time))
        } else {
            entry.id.to_string()
        };
        // An entry that is as it was keeps what the model does not know: whom it mentions.
        let old = source.and_then(|source| source.entries.get(&id));
        let is_same = |old: &&Element| old.child_local("text").is_some_and(|text| text.text() == *entry.text);
        let mut element = old.filter(is_same).cloned().unwrap_or_else(|| {
            let person = people.iter().find(|(_, name)| *name == entry.author).map(|(id, _)| id.clone());
            let person = person.unwrap_or_else(|| {
                let id: Arc<str> = identifier(("person", &entry.author)).into();
                people.push((id.clone(), entry.author.clone()));
                id
            });
            let mut element = Element::new(Ns::XLTC, "threadedComment");
            if !entry.time.is_empty() {
                element.set("dT", &*entry.time);
            }
            element.set("personId", &*person);
            element.set("id", id.clone());
            element.with_child(text_element(Ns::XLTC, "text", &entry.text))
        });
        element.set("ref", cell.to_string());
        match &first {
            Some(first) => element.set("parentId", first.clone()),
            None => {
                element.remove_attr(Ns::NONE, "parentId");
                element.set_flag("done", comment.is_resolved, false);
                first = Some(id);
            }
        }
        entries.push(element);
    }
}

/// Adds the people who are not in the part yet.
pub(crate) fn write_people(old: Option<Element>, people: &People) -> Vec<u8> {
    let mut root = old.unwrap_or_else(|| {
        let mut root = Element::new(Ns::XLTC, "personList");
        root.declarations = vec![(SmallStr::EMPTY, Ns::XLTC), ("x".into(), Ns::X)];
        root
    });
    for (id, name) in people {
        if root.elements().any(|person| person.attr("id") == Some(id)) {
            continue;
        }
        let mut person = Element::new(Ns::XLTC, "person");
        person.set("displayName", encode_text(name).as_ref());
        person.set("id", &**id);
        person.set("userId", encode_text(name).as_ref());
        person.set("providerId", "None");
        root.push(person);
    }
    root.to_part()
}

/// A drawing for older versions without shapes.
pub(crate) fn empty_shapes(number: u32) -> Element {
    let mut root = Element::new(Ns::NONE, "xml");
    root.declarations = vec![("v".into(), Ns::V), ("o".into(), Ns::O), ("x".into(), Ns::XVML)];
    let mut map = Element::new(Ns::O, "idmap");
    map.set_attr(Ns::V, "ext", "edit");
    map.set("data", number.to_string());
    let mut layout = Element::new(Ns::O, "shapelayout");
    layout.set_attr(Ns::V, "ext", "edit");
    root.push(layout.with_child(map));
    root
}

/// The drawing of the notes. Each worksheet has the identifiers of 1024 shapes for itself.
fn write_vml(sheet: &Worksheet, shapes: Option<&Element>, number: u32) -> Vec<u8> {
    let v = |local: &str| Element::new(Ns::V, local);
    let mut root = shapes.cloned().unwrap_or_else(|| empty_shapes(number));
    if !sheet.comments.is_empty()
        && !root.elements().any(|shape| shape.local == "shapetype" && shape.attr("id") == Some("_x0000_t202"))
    {
        let mut kind = v("shapetype");
        for (name, value) in [("id", "_x0000_t202"), ("coordsize", "21600,21600"), ("path", "m,l,21600r21600,l21600,xe")] {
            kind.set(name, value);
        }
        kind.set_attr(Ns::O, "spt", "202");
        let mut path = v("path");
        path.set("gradientshapeok", "t");
        path.set_attr(Ns::O, "connecttype", "rect");
        kind = kind.with_child(v("stroke").with_attr("joinstyle", "miter")).with_child(path);
        root.push(kind);
    }
    // Shapes of form controls have numbers of the same range, which begin at its start.
    let used = root.elements().filter_map(|shape| shape.attr("id")?.strip_prefix("_x0000_s")?.parse::<u32>().ok()).max();
    let mut id = used.unwrap_or(number.saturating_mul(1024));
    for (&cell, comment) in &*sheet.comments {
        id += 1;
        let bounds = comment.bounds.unwrap_or_else(|| default_bounds(sheet, cell));
        let mut shape = v("shape");
        shape.set("id", format!("_x0000_s{id}"));
        shape.set("type", "#_x0000_t202");
        let visibility = if comment.is_visible { "" } else { ";visibility:hidden" };
        shape.set(
            "style",
            format!(
                "position:absolute;margin-left:{:.2}pt;margin-top:{:.2}pt;width:{:.2}pt;height:{:.2}pt;z-index:1{visibility}",
                bounds[0].max(0.0),
                bounds[1].max(0.0),
                bounds[2],
                bounds[3]
            ),
        );
        shape.set("fillcolor", "#ffffe1");
        shape.set_attr(Ns::O, "insetmode", "auto");
        let mut shadow = v("shadow");
        for (name, value) in [("on", "t"), ("color", "black"), ("obscured", "t")] {
            shadow.set(name, value);
        }
        let x = |local: &str| Element::new(Ns::XVML, local);
        let mut data = x("ClientData");
        data.set("ObjectType", "Note");
        data = data
            .with_child(x("MoveWithCells"))
            .with_child(x("SizeWithCells"))
            .with_child(x("Anchor").with_text(write_anchor(bounds, cell, sheet)))
            .with_child(x("AutoFill").with_text("False"))
            .with_child(x("Row").with_text(cell.row.to_string()))
            .with_child(x("Column").with_text(cell.column.to_string()));
        if comment.is_visible {
            data.push(x("Visible"));
        }
        root.push(
            shape
                .with_child(v("fill").with_attr("color2", "#ffffe1"))
                .with_child(shadow)
                .with_child(v("path").with_attr_ns(Ns::O, "connecttype", "none"))
                .with_child(
                    v("textbox")
                        .with_attr("style", "mso-direction-alt:auto")
                        .with_child(Element::new(Ns::NONE, "div").with_attr("style", "text-align:left")),
                )
                .with_child(data),
        );
    }
    root.to_part()
}
