//! The forms of Office: the streams that the controls are in, as the tree of controls that a form
//! of Visual Basic 6 has in its `.frm` file, and back ([MS-OFORMS] 2.1.2).
//!
//! The names and the units are those that a program sees: sizes and places are in points.

mod fields;
mod tables;
mod values;

use crate::schema::{ItemClass, Schema};
use crate::FormError;
use ferroui_visualbasic_project::{CodePage, Designer, DesignerNode, Property, PropertyValue, Resources};
use fields::{Raw, Reader, Record, Writer};
use values::number_of;
pub(crate) use values::{is_usual, parse_length, real, Shelf, ID};

/// The class of the forms of Office in their descriptions.
pub const USER_FORM: &str = "{C62A69F0-16DC-11CE-9E98-00AA00574A4F}";

/// What a form is wider and higher than the place for its controls: the edges and the title.
pub const EDGES: (f64, f64) = (12.0, 29.25);

/// How deep controls can be in each other.
const MOST_LEVELS: usize = 30;
/// The bits that `BooleanProperties` of a form has beside `Enabled`.
const HAS_DESIGN: i32 = 1 << 14;
const HAS_NO_CLASSES: i32 = 1 << 15;
/// The first number of a class that a form describes itself.
const OWN_CLASSES: i32 = 0x8000;

/// The properties that hold what this crate does not understand, as it is in the file.
const DATA: &str = "_Data";
const CLASS_INFO: &str = "_ClassInfo";
const DESIGN: &str = "_Design";
const PARTS: &str = "_Parts";

type Result<T> = std::result::Result<T, FormError>;

/// The library and the name of a class in a tree of controls.
fn full_name(class: &ItemClass) -> String {
    format!("{}.{}", class.library, class.name)
}

/// The class of a control of Office.
pub(crate) fn class_of(node: &DesignerNode) -> Option<&'static ItemClass> {
    Schema::office().class(node.class.strip_prefix("MSForms.")?)
}

/// Whether a form is one of Office.
pub fn is_office(designer: &Designer) -> bool {
    !designer.streams.is_empty() || designer.root.class.eq_ignore_ascii_case(USER_FORM) || class_of(&designer.root).is_some()
}

/// The streams of a form or a control that others are in, below a path.
struct Folder<'a> {
    streams: &'a [(String, Vec<u8>)],
    path: String,
}

impl Folder<'_> {
    fn stream(&self, name: &str) -> &[u8] {
        let path = format!("{}{name}", self.path);
        self.streams.iter().find(|own| own.0.eq_ignore_ascii_case(&path)).map_or(&[], |own| &own.1)
    }

    /// The folder of a control by its number.
    fn inner(&self, id: i32) -> Self {
        Folder { streams: self.streams, path: format!("{}i{id:02}/", self.path) }
    }
}

/// Reads the controls of a form. In the result they are in the root, and their pictures are in the
/// resources.
pub fn open(designer: &Designer) -> Result<Designer> {
    let mut shelf = Shelf::default();
    let folder = Folder { streams: &designer.streams, path: String::new() };
    let class = Schema::office().class("UserForm").ok_or(FormError::Damaged("the classes"))?;
    let mut root = DesignerNode { class: full_name(class), name: designer.root.name.clone(), ..DesignerNode::default() };
    let twips = |name: &str| designer.root.property(name).and_then(PropertyValue::number).map(|number| number / 20.0);
    if !folder.stream("f").is_empty() {
        read_surface(&folder, class, &mut root, &mut shelf, 0)?;
    }
    // The title and the place of the form are not in the streams.
    let (width, height) = (twips("ClientWidth"), twips("ClientHeight"));
    let size = |client: Option<f64>, own: &str, edge: f64| {
        let client = client.or_else(|| number_of(&root, own));
        client.map(|client| values::real(values::rounded(client + edge)))
    };
    let (width, height) = (size(width, "Width", EDGES.0), size(height, "Height", EDGES.1));
    for (name, value) in [("Width", width), ("Height", height)] {
        root.set(name, value);
    }
    for Property { name, value, note } in &designer.root.properties {
        match name.as_str() {
            "ClientWidth" | "ClientHeight" => {}
            "ClientLeft" | "ClientTop" => {
                let place = value.number().map(|number| values::real(values::rounded(number / 20.0)));
                root.set(name.trim_start_matches("Client"), place);
            }
            _ => {
                root.set(name, None);
                root.properties.push(Property { name: name.clone(), value: value.clone(), note: note.clone() });
            }
        }
    }
    Ok(Designer { root, objects: designer.objects.clone(), streams: Vec::new(), resources: shelf.bytes })
}

/// What a form says of a control in it, beside the record of the control itself.
struct Site {
    record: Record,
    class: i32,
    id: i32,
    /// The bytes of the description of the class, for a control of another library.
    info: Option<Vec<u8>>,
    guid: Option<[u8; 16]>,
}

/// The descriptions of classes and the controls behind the record of a form.
fn read_sites(reader: &mut Reader<'_>, has_classes: bool) -> Result<Vec<Site>> {
    let mut classes: Vec<(Vec<u8>, Option<[u8; 16]>)> = Vec::new();
    if has_classes {
        for _ in 0..reader.word()? {
            let start = reader.at;
            let record = reader.record(tables::CLASS_INFO, false)?;
            let guid = match record.get("ClsID") {
                Some(Raw::Guid(guid)) => Some(*guid),
                _ => None,
            };
            classes.push((reader.data[start..reader.at].to_vec(), guid));
        }
    }
    let count = reader.long()? as usize;
    let size = reader.long()? as usize;
    let end = reader.at.checked_add(size).filter(|end| *end <= reader.data.len()).ok_or(FormError::Damaged("the controls"))?;
    let (mut kinds, start) = (0_usize, reader.at);
    while kinds < count {
        reader.byte()?;
        let kind = reader.byte()?;
        if kind & 0x80 == 0 {
            kinds += 1;
        } else {
            reader.byte()?;
            kinds += usize::from(kind & 0x7F).max(1);
        }
    }
    reader.at = start + (reader.at - start).next_multiple_of(4);
    let mut sites = Vec::new();
    for _ in 0..count {
        let record = reader.record(tables::SITE, false)?;
        let class = record.number("ClsidCacheIndex").unwrap_or(0x7FFF);
        let own = usize::try_from(class - OWN_CLASSES).ok().and_then(|at| classes.get(at));
        let id = record.number("ID").unwrap_or_default();
        sites.push(Site { class, id, info: own.map(|own| own.0.clone()), guid: own.and_then(|own| own.1), record });
    }
    reader.at = end;
    Ok(sites)
}

/// Reads a form, a frame or a page with the controls in it.
fn read_surface(folder: &Folder<'_>, class: &ItemClass, node: &mut DesignerNode, shelf: &mut Shelf, level: usize) -> Result<()> {
    let sites = read_form_stream(folder, class, node, shelf)?;
    let objects = folder.stream("o");
    let mut at = 0_usize;
    for site in sites {
        let size = site.record.number("ObjectStreamSize").unwrap_or_default().max(0) as usize;
        let data = objects.get(at..at.saturating_add(size)).unwrap_or_default();
        at = at.saturating_add(size);
        node.children.push(read_control(folder, &site, data, shelf, level)?);
    }
    Ok(())
}

/// Reads the stream `f`: the properties of a surface, and the places of its controls.
fn read_form_stream(folder: &Folder<'_>, class: &ItemClass, node: &mut DesignerNode, shelf: &mut Shelf) -> Result<Vec<Site>> {
    let mut reader = Reader::new(folder.stream("f"));
    let record = reader.record(tables::FORM, false)?;
    values::take(node, class, &record, shelf);
    let flags = record.number("BooleanProperties").unwrap_or(4);
    let sites = read_sites(&mut reader, flags & HAS_NO_CLASSES == 0)?;
    if flags & HAS_DESIGN != 0 && !reader.rest().is_empty() {
        node.set(DESIGN, Some(shelf.add(reader.rest())));
    }
    Ok(sites)
}

/// Reads a control: what the form says of it, and its own record or folder.
fn read_control(folder: &Folder<'_>, site: &Site, data: &[u8], shelf: &mut Shelf, level: usize) -> Result<DesignerNode> {
    let schema = Schema::office();
    let name = site.record.text("Name").unwrap_or_default();
    let named = |class: &ItemClass| DesignerNode { class: full_name(class), name: name.to_owned(), ..DesignerNode::default() };
    let inner = folder.inner(site.id);
    let class_by = |number: i32| schema.classes.iter().find(|own| i32::from(own.number) == number && number != 0);
    let mut node;
    match site.class {
        7 | 14 if level < MOST_LEVELS => {
            let class = schema.class(if site.class == 7 { "Page" } else { "Frame" }).ok_or(FormError::Damaged("the classes"))?;
            node = named(class);
            read_surface(&inner, class, &mut node, shelf, level + 1)?;
        }
        57 if level < MOST_LEVELS => {
            let class = class_by(57).ok_or(FormError::Damaged("the classes"))?;
            node = named(class);
            read_pages(&inner, class, &mut node, shelf, level + 1)?;
        }
        12 | 15..=18 | 21 | 23..=28 | 47 => {
            let mut reader = Reader::new(data);
            let table = table_of(site.class);
            let record = reader.record(table, is_wide(site.class))?;
            let class = match site.class {
                15 | 23..=28 => schema.class(values::class_of_display(record.number("DisplayStyle"))),
                number => class_by(number),
            };
            let class = class.ok_or(FormError::Damaged("the classes"))?;
            node = named(class);
            values::take(&mut node, class, &record, shelf);
            values::take_behind(&mut node, class, &record, &mut reader)?;
            if class.name == "TabStrip" {
                let (flags, tab) = (values::tab_flags(&record, &mut reader), schema.class("Tab"));
                for (at, name) in record.texts("TabNames").iter().enumerate() {
                    let class = tab.map(full_name).unwrap_or_default();
                    let mut tab = DesignerNode { class, name: name.clone(), ..DesignerNode::default() };
                    values::take_tab(&mut tab, &record, &flags, at);
                    node.children.push(tab);
                }
            }
        }
        _ => {
            node = DesignerNode { name: name.to_owned(), ..DesignerNode::default() };
            node.class = site.guid.map_or_else(|| "{00000000-0000-0000-0000-000000000000}".to_owned(), |guid| guid_text(&guid));
            if !data.is_empty() {
                node.set(DATA, Some(shelf.add(data)));
            }
            if let Some(info) = &site.info {
                node.set(CLASS_INFO, Some(shelf.add(info)));
            }
            let parts = pack(inner.streams.iter().filter_map(|(path, data)| Some((path.strip_prefix(&inner.path)?, data))));
            if !parts.is_empty() {
                node.set(PARTS, Some(shelf.add(&parts)));
            }
        }
    }
    values::take_site(&mut node, &site.record);
    Ok(node)
}

/// Reads the pages of a control that shows one at a time.
fn read_pages(folder: &Folder<'_>, class: &ItemClass, node: &mut DesignerNode, shelf: &mut Shelf, level: usize) -> Result<()> {
    let mut reader = Reader::new(folder.stream("f"));
    let record = reader.record(tables::FORM, false)?;
    values::take(node, class, &record, shelf);
    let flags = record.number("BooleanProperties").unwrap_or(4);
    let sites = read_sites(&mut reader, flags & HAS_NO_CLASSES == 0)?;
    // The titles of the pages are those of the tabs beside them.
    let mut tabs = Record::default();
    let objects = folder.stream("o");
    let mut at = 0_usize;
    let (mut pages, mut flags) = (Vec::new(), Vec::new());
    for site in &sites {
        let size = site.record.number("ObjectStreamSize").unwrap_or_default().max(0) as usize;
        let data = objects.get(at..at.saturating_add(size)).unwrap_or_default();
        at = at.saturating_add(size);
        if site.class == 18 {
            let mut reader = Reader::new(data);
            tabs = reader.record(tables::TAB_STRIP, false)?;
            values::take(node, class, &tabs, shelf);
            values::take_behind(node, class, &tabs, &mut reader)?;
            flags = values::tab_flags(&tabs, &mut reader);
        } else {
            pages.push((site.id, read_control(folder, site, data, shelf, level)?));
        }
    }
    let mut extended = Reader::new(folder.stream("x"));
    let mut looks = Vec::new();
    for _ in 0..=pages.len() {
        looks.push(extended.record(tables::PAGE, false).unwrap_or_default());
    }
    let own = extended.record(tables::MULTI_PAGE, false).unwrap_or_default();
    if own.get("Flags").is_some() {
        node.set("Enabled", Some(PropertyValue::Boolean(false)));
    }
    let order: Vec<i32> = std::iter::from_fn(|| extended.long().ok().map(|id| id as i32)).collect();
    let place = |id: i32| order.iter().position(|own| *own == id).unwrap_or(usize::MAX);
    pages.sort_by_key(|(id, _)| place(*id));
    for (at, (_, mut page)) in pages.into_iter().enumerate() {
        values::take_tab(&mut page, &tabs, &flags, at);
        for name in ["TransitionEffect", "TransitionPeriod"] {
            if let Some(number) = looks.get(at + 1).and_then(|look| look.number(name)) {
                page.set(name, Some(PropertyValue::Whole(number)));
            }
        }
        for name in ["Left", "Top", "TabIndex", "TabStop"] {
            page.set(name, None);
        }
        node.children.push(page);
    }
    Ok(())
}

fn table_of(class: i32) -> &'static [fields::Field] {
    match class {
        12 => tables::IMAGE,
        16 => tables::SPIN_BUTTON,
        17 => tables::COMMAND_BUTTON,
        18 => tables::TAB_STRIP,
        21 => tables::LABEL,
        47 => tables::SCROLL_BAR,
        _ => tables::MORPH_DATA,
    }
}

fn is_wide(class: i32) -> bool {
    matches!(class, 15 | 23..=28)
}

fn guid_text(guid: &[u8; 16]) -> String {
    let long = u32::from_le_bytes([guid[0], guid[1], guid[2], guid[3]]);
    let (one, two) = (u16::from_le_bytes([guid[4], guid[5]]), u16::from_le_bytes([guid[6], guid[7]]));
    let rest: String =
        guid[8..].iter().enumerate().map(|(at, byte)| format!("{}{byte:02X}", if at == 2 { "-" } else { "" })).collect();
    format!("{{{long:08X}-{one:04X}-{two:04X}-{rest}}}")
}

/// The bytes of a GUID that is written as text.
fn guid_bytes(text: &str) -> [u8; 16] {
    let digits: Vec<u32> = text.chars().filter_map(|character| character.to_digit(16)).collect();
    let mut bytes = [0; 16];
    // The first three parts are numbers, and so the other way around.
    for (place, pair) in [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15].into_iter().zip(digits.as_chunks::<2>().0) {
        bytes[place] = (pair[0] * 16 + pair[1]) as u8;
    }
    bytes
}

/// Streams in one piece: the sizes and the contents of their names and of themselves.
fn pack<'a>(streams: impl Iterator<Item = (&'a str, &'a Vec<u8>)>) -> Vec<u8> {
    let mut bytes = Vec::new();
    for part in streams.flat_map(|(path, data)| [path.as_bytes(), data]) {
        bytes.extend((part.len() as u32).to_le_bytes());
        bytes.extend(part);
    }
    bytes
}

fn unpack(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut reader = Reader::new(bytes);
    let mut next = || {
        let size = reader.long().ok()? as usize;
        reader.take(size).ok().map(<[u8]>::to_vec)
    };
    std::iter::from_fn(|| Some((String::from_utf8_lossy(&next()?).into_owned(), next()?))).collect()
}

/// A tree of controls that is written to streams.
struct Out<'a> {
    resources: Resources<'a>,
    streams: Vec<(String, Vec<u8>)>,
    /// The highest number of a control.
    last: i32,
}

/// Writes the controls of a form into streams. In the result the root has only what the description
/// of the form has.
pub fn save(designer: &Designer) -> Result<Designer> {
    let class = Schema::office().class("UserForm").ok_or(FormError::Damaged("the classes"))?;
    let mut root = designer.root.clone();
    let mut last = 0;
    number_all(&mut root, &mut Vec::new(), &mut last);
    let resources = Resources { bytes: &designer.resources, page: CodePage::default() };
    let mut out = Out { resources, streams: Vec::new(), last };
    // The streams have the size of the place for the controls.
    let inner = |name: &str, usual: f64, edge: f64| (number_of(&root, name).unwrap_or(usual) - edge).max(0.0);
    let (width, height) = (inner("Width", 240.0, EDGES.0), inner("Height", 180.0, EDGES.1));
    let mut surface = root.clone();
    surface.set("Width", Some(values::real(width)));
    surface.set("Height", Some(values::real(height)));
    out.surface("", class, &surface, 0)?;
    let twips = |points: f64| PropertyValue::Whole((points * 20.0).round() as i32);
    let place = |name: &str, usual: f64| twips(number_of(&root, name).unwrap_or(usual));
    let mut frame = DesignerNode { class: USER_FORM.to_owned(), name: root.name.clone(), ..DesignerNode::default() };
    let text = |name: &str| root.property(name).cloned();
    let list = [
        ("Caption", Some(text("Caption").unwrap_or(PropertyValue::Text(String::new())))),
        ("ClientHeight", Some(twips(height))),
        ("ClientLeft", Some(place("Left", 6.0))),
        ("ClientTop", Some(place("Top", 23.25))),
        ("ClientWidth", Some(twips(width))),
        ("Enabled", text("Enabled")),
        ("HelpContextID", text("HelpContextID")),
        ("RightToLeft", text("RightToLeft")),
        ("ShowModal", text("ShowModal")),
        ("StartUpPosition", Some(text("StartUpPosition").unwrap_or(PropertyValue::Whole(1)))),
        ("Tag", text("Tag")),
        ("TypeInfoVer", Some(text("TypeInfoVer").unwrap_or(PropertyValue::Whole(1)))),
        ("Visible", text("Visible")),
        ("WhatsThisButton", text("WhatsThisButton")),
        ("WhatsThisHelp", text("WhatsThisHelp")),
    ];
    for (name, value) in list {
        if let Some(value) = value.filter(|value| !values::is_usual(class, name, value) || name.starts_with("Client")) {
            let note = (name == "StartUpPosition").then(|| match value.number() {
                Some(2.0) => "CenterScreen",
                Some(3.0) => "Windows Default",
                Some(0.0) => "Manual",
                _ => "CenterOwner",
            });
            let property = Property::new(name, value);
            frame.properties.push(Property { note: note.map(str::to_owned).or(property.note.clone()), ..property });
        } else if name == "Caption" || name == "StartUpPosition" || name == "TypeInfoVer" {
            frame.properties.push(Property::new(name, text(name).unwrap_or(PropertyValue::Whole(1))));
        }
    }
    Ok(Designer { root: frame, objects: designer.objects.clone(), streams: out.streams, resources: Vec::new() })
}

/// Gives every control a number of its own.
fn number_all(node: &mut DesignerNode, known: &mut Vec<i32>, last: &mut i32) {
    fn collect(node: &DesignerNode, last: &mut i32) {
        for child in &node.children {
            *last = (*last).max(number_of(child, values::ID).map_or(0, |id| id as i32));
            collect(child, last);
        }
    }
    if known.is_empty() {
        collect(node, last);
    }
    for child in &mut node.children {
        let id = number_of(child, values::ID).map(|id| id as i32).filter(|id| *id > 0 && !known.contains(id));
        let id = id.unwrap_or_else(|| {
            *last += 1;
            *last
        });
        known.push(id);
        child.set(values::ID, Some(PropertyValue::Whole(id)));
        number_all(child, known, last);
    }
}

/// What a control of a surface has in the streams of the surface.
struct Written {
    site: Record,
    data: Vec<u8>,
}

impl Out<'_> {
    fn bytes_of(&self, node: &DesignerNode, name: &str) -> Option<Vec<u8>> {
        match node.property(name)? {
            PropertyValue::Resource { place, .. } => self.resources.picture(*place),
            _ => None,
        }
    }

    /// Writes a form, a frame or a page into the streams below a path.
    fn surface(&mut self, path: &str, class: &ItemClass, node: &DesignerNode, level: usize) -> Result<()> {
        if level > MOST_LEVELS {
            return Err(FormError::TooLong);
        }
        let mut classes: Vec<Vec<u8>> = Vec::new();
        let mut written = Vec::new();
        for child in &node.children {
            written.push(self.control(path, child, &mut classes, level)?);
        }
        let record = values::give(node, class, tables::FORM, &self.resources);
        self.form_stream(path, record, self.bytes_of(node, DESIGN), &classes, written)?;
        let (guid, title) = if class.name == "Frame" { (class.guid, "Frame") } else { (USER_FORM, "Form") };
        self.streams.push((format!("{path}\u{1}CompObj"), description(guid, title)));
        Ok(())
    }

    /// Writes the streams `f` and `o`.
    fn form_stream(
        &mut self,
        path: &str,
        mut record: Record,
        design: Option<Vec<u8>>,
        classes: &[Vec<u8>],
        controls: Vec<Written>,
    ) -> Result<()> {
        let mut flags = record.number("BooleanProperties").unwrap_or(4);
        if design.is_some() {
            flags |= HAS_DESIGN;
        }
        record.0.retain(|own| own.0 != "BooleanProperties");
        if flags != 4 {
            record.push("BooleanProperties", Raw::Number(flags));
        }
        if self.last > 0 {
            record.push("NextAvailableID", Raw::Number(self.last));
        }
        let mut writer = Writer(record.write(tables::FORM, [0, 4], false, 0)?);
        writer.word(u16::try_from(classes.len()).map_err(|_| FormError::TooLong)?);
        classes.iter().for_each(|class| writer.0.extend(class));
        let (mut sites, mut objects) = (Writer::default(), Vec::new());
        let mut count = controls.len();
        while count > 0 {
            // Controls behind each other, up to 127 at once.
            let many = count.min(0x7F);
            let kind: &[u8] = if many == 1 { &[0, 1] } else { &[0, 0x80 | many as u8, 1] };
            sites.0.extend(kind);
            count -= many;
        }
        sites.align(4);
        writer.long(controls.len() as u32);
        for control in controls {
            sites.0.extend(control.site.write(tables::SITE, [0, 0], false, 0)?);
            objects.extend(control.data);
        }
        writer.long(sites.0.len() as u32);
        writer.0.extend(sites.0);
        writer.0.extend(design.unwrap_or_default());
        self.streams.push((format!("{path}f"), writer.0));
        self.streams.push((format!("{path}o"), objects));
        Ok(())
    }

    fn control(&mut self, path: &str, node: &DesignerNode, classes: &mut Vec<Vec<u8>>, level: usize) -> Result<Written> {
        let id = number_of(node, values::ID).map_or(0, |id| id as i32);
        let inner = format!("{path}i{id:02}/");
        let (mut data, mut is_streamed) = (Vec::new(), true);
        let number = match class_of(node) {
            Some(class) if class.is_container() => {
                self.surface(&inner, class, node, level + 1)?;
                is_streamed = false;
                i32::from(if class.number == 0 { 7 } else { class.number })
            }
            Some(class) if class.name == "MultiPage" => {
                self.pages(&inner, class, node, level + 1)?;
                is_streamed = false;
                i32::from(class.number)
            }
            Some(class) => {
                let number = i32::from(class.number);
                data = self.record(node, class, number)?;
                number
            }
            None => {
                data = self.bytes_of(node, DATA).unwrap_or_default();
                for (name, content) in unpack(&self.bytes_of(node, PARTS).unwrap_or_default()) {
                    self.streams.push((format!("{inner}{name}"), content));
                    is_streamed = false;
                }
                match self.bytes_of(node, CLASS_INFO) {
                    Some(info) => {
                        let at = classes.iter().position(|own| *own == info).unwrap_or_else(|| {
                            classes.push(info);
                            classes.len() - 1
                        });
                        OWN_CLASSES + at as i32
                    }
                    None => 0x7FFF,
                }
            }
        };
        let site = values::give_site(node, number, data.len(), is_streamed);
        Ok(Written { site, data })
    }

    /// The record of a control that no others are in.
    fn record(&self, node: &DesignerNode, class: &ItemClass, number: i32) -> Result<Vec<u8>> {
        let record = values::give(node, class, table_of(number), &self.resources);
        let always = if is_wide(number) { tables::MORPH_DATA_ALWAYS } else { 0 };
        let mut bytes = record.write(table_of(number), [0, 2], is_wide(number), always)?;
        bytes.extend(values::give_behind(node, class)?);
        Ok(bytes)
    }

    /// Writes a control with pages: the tabs are a control, and each page is a form.
    fn pages(&mut self, path: &str, class: &ItemClass, node: &DesignerNode, level: usize) -> Result<()> {
        self.last += 1;
        let tabs_id = self.last;
        let mut tabs = DesignerNode { name: "TabStrip1".to_owned(), ..node.clone() };
        tabs.set("Left", None);
        tabs.set("Top", None);
        tabs.set(values::ID, Some(PropertyValue::Whole(tabs_id)));
        tabs.set("TabIndex", Some(PropertyValue::Whole(0)));
        for name in ["Tag", "ControlTipText", "HelpContextID", "ControlSource", "Visible", "TabStop"] {
            tabs.set(name, None);
        }
        let strip = Schema::office().class("TabStrip").ok_or(FormError::Damaged("the classes"))?;
        let data = self.record(&tabs, strip, 18)?;
        let mut written = vec![Written { site: values::give_site(&tabs, 18, data.len(), true), data }];
        let mut classes = Vec::new();
        let (width, height) = (number_of(node, "Width").unwrap_or(0.0), number_of(node, "Height").unwrap_or(0.0));
        let mut extended = Record::default().write(tables::PAGE, [0, 2], false, 0)?;
        let mut order = Writer::default();
        for (at, page) in node.children.iter().enumerate() {
            let mut page = page.clone();
            // The place of a page is that of the control without the tabs.
            for (name, size) in [("Width", width), ("Height", height)] {
                if number_of(&page, name).is_none() {
                    page.set(name, Some(values::real(size)));
                }
            }
            page.set("TabIndex", Some(PropertyValue::Whole(at as i32 + 1)));
            page.set("Visible", None);
            written.push(self.control(path, &page, &mut classes, level)?);
            let mut look = Record::default();
            for name in ["TransitionEffect", "TransitionPeriod"] {
                if let Some(number) = number_of(&page, name).filter(|number| *number != 0.0) {
                    look.push(name, Raw::Number(number as i32));
                }
            }
            extended.extend(look.write(tables::PAGE, [0, 2], false, 0)?);
            order.long(number_of(&page, values::ID).unwrap_or_default() as u32);
        }
        let mut own = Record::default();
        own.push("PageCount", Raw::Number(node.children.len() as i32));
        own.push("ID", Raw::Number(tabs_id));
        if node.property("Enabled").and_then(PropertyValue::number) == Some(0.0) {
            own.push("Flags", Raw::Flag);
        }
        extended.extend(own.write(tables::MULTI_PAGE, [0, 2], false, 0)?);
        extended.extend(order.0);
        let mut record = Record::default();
        for name in ["BackColor", "ForeColor", "DisplayedSize", "LogicalSize", "ShapeCookie", "DrawBuffer"] {
            if let Some(raw) = values::raw_of(node, class, name, &self.resources) {
                record.push(name, raw);
            }
        }
        self.form_stream(path, record, None, &classes, written)?;
        self.streams.push((format!("{path}x"), extended));
        self.streams.push((format!("{path}\u{1}CompObj"), description(class.guid, class.name)));
        Ok(())
    }
}

/// The stream that names the class of a folder ([MS-OLEDS] 2.3.8).
fn description(guid: &str, name: &str) -> Vec<u8> {
    let mut writer = Writer(vec![1, 0, 0xFE, 0xFF, 3, 0x0A, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
    writer.0.extend(guid_bytes(guid));
    for text in [&format!("Microsoft Forms 2.0 {name}"), "Embedded Object", &format!("Forms.{name}.1")] {
        writer.long(text.len() as u32 + 1);
        writer.0.extend(text.as_bytes());
        writer.0.push(0);
    }
    writer.long(0x71B2_39F4);
    writer.0.extend([0; 12]);
    writer.0
}

#[cfg(test)]
mod tests;
