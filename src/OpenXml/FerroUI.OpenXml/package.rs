use crate::xml::{Reader, Writer};
use crate::zip::{self, Archive, Entry, ZipWriter};
use crate::{ct, rel, xml, Element, Error, Ns, Result, SmallStr};
use std::collections::HashMap;
use std::io::Write;
use std::sync::{Arc, OnceLock};

#[path = "strict.rs"]
mod strict;

const CONTENT_TYPES: &str = "[Content_Types].xml";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

/// The limits [`Package::open_with`] keeps against files made to exhaust memory.
#[derive(Clone, Copy, Debug)]
pub struct OpenOptions {
    /// The largest part that is decompressed.
    pub max_part_size: u64,
    /// The number of parts.
    pub max_parts: usize,
}

impl Default for OpenOptions {
    fn default() -> Self {
        Self {
            max_part_size: 2 << 30,
            max_parts: 1 << 20,
        }
    }
}

/// A relationship of a part, or of the package itself, to another part or to a resource outside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relationship {
    pub id: SmallStr,
    pub rel_type: SmallStr,
    /// As it is written: relative to the source, absolute in the package, or a URI outside of it.
    pub target: SmallStr,
    /// The target is outside of the package: a hyperlink, a linked picture.
    pub external: bool,
}

/// The relationships of one source, in the order of the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Relationships {
    items: Vec<Relationship>,
}

impl Relationships {
    pub fn iter(&self) -> std::slice::Iter<'_, Relationship> {
        self.items.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<&Relationship> {
        self.items.iter().find(|item| item.id == id)
    }

    /// The first relationship of a type.
    pub fn of_type(&self, rel_type: &str) -> Option<&Relationship> {
        self.items.iter().find(|item| item.rel_type == rel_type)
    }

    /// Adds a relationship and returns its new id (`rId1`, `rId2`, ...).
    pub fn add(&mut self, rel_type: &str, target: &str, external: bool) -> SmallStr {
        let last = self
            .items
            .iter()
            .filter_map(|item| item.id.strip_prefix("rId")?.parse::<u32>().ok())
            .max();
        let id = SmallStr::from(format!("rId{}", last.unwrap_or(0).saturating_add(1)));
        self.insert(Relationship {
            id: id.clone(),
            rel_type: rel_type.into(),
            target: target.into(),
            external,
        });
        id
    }

    /// The id of the relationship of this type and target, which is added when there is none.
    pub fn get_or_add(&mut self, rel_type: &str, target: &str, external: bool) -> SmallStr {
        let same = |item: &&Relationship| {
            item.rel_type == rel_type && item.target == target && item.external == external
        };
        match self.items.iter().find(same) {
            Some(item) => item.id.clone(),
            None => self.add(rel_type, target, external),
        }
    }

    /// Adds a relationship with the id it has, replacing one of that id.
    pub fn insert(&mut self, relationship: Relationship) {
        match self
            .items
            .iter_mut()
            .find(|item| item.id == relationship.id)
        {
            Some(item) => *item = relationship,
            None => self.items.push(relationship),
        }
    }

    pub fn remove(&mut self, id: &str) -> Option<Relationship> {
        let index = self.items.iter().position(|item| item.id == id)?;
        Some(self.items.remove(index))
    }

    pub fn retain(&mut self, keep: impl FnMut(&Relationship) -> bool) {
        self.items.retain(keep);
    }

    /// The relationships, and whether they have the names of the Strict form.
    fn parse(bytes: &[u8]) -> Result<(Self, bool)> {
        let mut strict = false;
        let text = xml::decode(bytes)?;
        let mut reader = Reader::new(&text);
        reader.root()?;
        let mut items = Vec::new();
        while let Some(child) = reader.next_child()? {
            if child.local == "Relationship" {
                let rel_type = reader.attr("Type").unwrap_or_default();
                let known = strict::transitional_type(&rel_type);
                strict |= known.is_some();
                let rel_type = known.map_or_else(|| rel_type.into(), SmallStr::from);
                items.push(Relationship {
                    id: reader.attr("Id").unwrap_or_default().into(),
                    rel_type,
                    target: reader.attr("Target").unwrap_or_default().into(),
                    external: reader
                        .raw_attr("TargetMode")
                        .is_some_and(|mode| mode.eq_ignore_ascii_case("external")),
                });
            }
            reader.skip_element()?;
        }
        Ok((Self { items }, strict))
    }

    fn to_part(&self, strict: bool) -> Vec<u8> {
        let mut writer = Writer::part();
        writer.start_with(Ns::RELS, "Relationships", &[(SmallStr::EMPTY, Ns::RELS)]);
        for item in &self.items {
            let other = strict.then(|| strict::strict_type(&item.rel_type));
            writer.start(Ns::RELS, "Relationship");
            writer
                .attr("Id", &item.id)
                .attr("Type", other.flatten().as_deref().unwrap_or(&item.rel_type))
                .attr("Target", &item.target);
            if item.external {
                writer.attr("TargetMode", "External");
            }
            writer.end();
        }
        writer.finish()
    }
}

impl<'a> IntoIterator for &'a Relationships {
    type Item = &'a Relationship;
    type IntoIter = std::slice::Iter<'a, Relationship>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// A part of a [`Package`]. It is decompressed when its data is first asked for.
#[derive(Clone, Debug)]
pub struct Part {
    uri: String,
    content_type: SmallStr,
    data: OnceLock<Arc<[u8]>>,
    /// Where the part comes from, until its data is replaced.
    source: Option<(Arc<Archive>, Entry, u64)>,
}

impl Part {
    /// The name of the part, from the root of the package: `/word/document.xml`.
    pub fn uri(&self) -> &str {
        &self.uri
    }

    pub fn content_type(&self) -> &str {
        &self.content_type
    }

    pub fn set_content_type(&mut self, content_type: &str) {
        self.content_type = content_type.into();
    }

    pub fn data(&self) -> Result<Arc<[u8]>> {
        if let Some(data) = self.data.get() {
            return Ok(data.clone());
        }
        let Some((archive, entry, limit)) = &self.source else {
            return Ok(Arc::from([]));
        };
        let data: Arc<[u8]> = archive.read(entry, *limit)?.into();
        Ok(self.data.get_or_init(|| data).clone())
    }

    /// The size of the data, without decompressing it.
    pub fn size(&self) -> u64 {
        match (self.data.get(), &self.source) {
            (Some(data), _) => data.len() as u64,
            (None, Some((_, entry, _))) => entry.size,
            (None, None) => 0,
        }
    }

    pub fn set_data(&mut self, data: impl Into<Arc<[u8]>>) {
        self.data = OnceLock::from(data.into());
        self.source = None;
    }

    /// The part as an element tree.
    pub fn element(&self) -> Result<Element> {
        Element::parse_bytes(&self.data()?)
    }
}

/// An Open Packaging Conventions package: parts with content types, connected by relationships.
///
/// The names of parts are compared without regard to case, as the conventions say. The source of
/// the relationships of the package itself is `/`.
#[derive(Clone, Debug, Default)]
pub struct Package {
    parts: Vec<Part>,
    index: HashMap<String, usize>,
    relationships: HashMap<String, Relationships>,
    /// The content types by file extension, as the file declares them.
    defaults: Vec<(SmallStr, SmallStr)>,
    /// Whether the package is written in the Strict form.
    strict: bool,
}

fn key(uri: &str) -> String {
    uri.to_ascii_lowercase()
}

/// The part name that holds the relationships of `source`.
fn relationships_name(source: &str) -> String {
    let (directory, name) = source.rsplit_once('/').unwrap_or(("", source));
    format!("{directory}/_rels/{name}.rels")
}

/// The source of a relationships part; `None` for any other part.
fn relationships_source(uri: &str) -> Option<String> {
    let (directory, name) = uri.rsplit_once('/')?;
    let directory = directory
        .strip_suffix("/_rels")
        .or_else(|| directory.strip_suffix("/_RELS"))?;
    let source = name
        .strip_suffix(".rels")
        .or_else(|| name.strip_suffix(".RELS"))?;
    Some(format!("{directory}/{source}"))
}

/// The part name a target of a relationship of `source` stands for. A fragment is left out.
pub fn resolve_target(source: &str, target: &str) -> String {
    let target = target
        .split('#')
        .next()
        .unwrap_or_default()
        .replace('\\', "/");
    let mut segments: Vec<&str> = Vec::new();
    if !target.starts_with('/') {
        segments.extend(source.split('/').filter(|segment| !segment.is_empty()));
        // The name of the source itself is not a directory.
        if !source.ends_with('/') {
            segments.pop();
        }
    }
    for segment in target.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            _ => segments.push(segment),
        }
    }
    let mut uri = String::with_capacity(target.len() + 8);
    for segment in segments {
        uri.push('/');
        uri.push_str(&percent_decode(segment));
    }
    uri
}

fn percent_decode(segment: &str) -> String {
    if !segment.contains('%') {
        return segment.to_owned();
    }
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = (bytes[at] == b'%')
            .then(|| segment.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| segment.to_owned())
}

/// The target to write for a relationship from `source` to the part `uri`.
pub fn relative_target(source: &str, uri: &str) -> String {
    let directory = |uri: &str| uri[..uri.rfind('/').map_or(0, |at| at + 1)].to_owned();
    let source = directory(source);
    let mut common = 0;
    for (at, (one, two)) in source.bytes().zip(uri.bytes()).enumerate() {
        if one != two {
            break;
        }
        if one == b'/' {
            common = at + 1;
        }
    }
    if common <= 1 && source.len() > 1 {
        return uri.to_owned();
    }
    let up = source[common..].matches('/').count();
    format!("{}{}", "../".repeat(up), &uri[common..])
}

impl Package {
    pub fn new() -> Self {
        Self {
            defaults: vec![
                ("rels".into(), ct::RELATIONSHIPS.into()),
                ("xml".into(), ct::XML.into()),
            ],
            ..Self::default()
        }
    }

    pub fn open(bytes: impl Into<Arc<[u8]>>) -> Result<Self> {
        Self::open_with(bytes, OpenOptions::default())
    }

    pub fn open_with(bytes: impl Into<Arc<[u8]>>, options: OpenOptions) -> Result<Self> {
        let archive = Arc::new(Archive::open(bytes.into())?);
        if archive.entries().len() > options.max_parts {
            return Err(Error::Limit("the number of parts"));
        }
        let limit = options.max_part_size;
        let types = archive
            .entries()
            .iter()
            .find(|entry| {
                entry
                    .name
                    .trim_start_matches('/')
                    .eq_ignore_ascii_case(CONTENT_TYPES)
            })
            .ok_or_else(|| {
                Error::Package(
                    "the archive has no content types: it is not an Office document".into(),
                )
            })?;
        let (defaults, overrides) = parse_content_types(&archive.read(types, limit)?)?;
        let mut package = Self {
            defaults,
            ..Self::default()
        };
        for entry in archive.entries() {
            let name = entry.name.replace('\\', "/");
            let name = name.trim_start_matches('/');
            if name.is_empty() || name.ends_with('/') || name.eq_ignore_ascii_case(CONTENT_TYPES) {
                continue;
            }
            let uri = format!("/{}", percent_decode(name));
            if let Some(source) = relationships_source(&uri) {
                let (items, strict) = Relationships::parse(&archive.read(entry, limit)?)?;
                // The relationships of the package itself say which form the file has.
                package.strict |= strict && source == "/";
                package.relationships.insert(key(&source), items);
                continue;
            }
            let content_type = overrides
                .get(&key(&uri))
                .cloned()
                .or_else(|| package.default_type(&uri));
            package.insert(Part {
                uri,
                content_type: content_type.unwrap_or_default(),
                data: OnceLock::new(),
                source: Some((archive.clone(), entry.clone(), limit)),
            });
        }
        Ok(package)
    }

    fn default_type(&self, uri: &str) -> Option<SmallStr> {
        let extension = extension(uri)?;
        self.defaults
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(extension))
            .map(|(_, kind)| kind.clone())
    }

    fn insert(&mut self, part: Part) {
        match self.index.get(&key(&part.uri)) {
            Some(&index) => self.parts[index] = part,
            None => {
                self.index.insert(key(&part.uri), self.parts.len());
                self.parts.push(part);
            }
        }
    }

    /// The parts, in the order of the file. Relationships are not among them.
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    pub fn part(&self, uri: &str) -> Option<&Part> {
        self.index.get(&key(uri)).map(|&index| &self.parts[index])
    }

    pub fn part_mut(&mut self, uri: &str) -> Option<&mut Part> {
        self.index
            .get(&key(uri))
            .map(|&index| &mut self.parts[index])
    }

    /// The data of a part the caller cannot do without.
    pub fn required(&self, uri: &str) -> Result<Arc<[u8]>> {
        self.part(uri)
            .ok_or_else(|| Error::MissingPart(uri.to_owned()))?
            .data()
    }

    /// Adds a part, replacing one of that name.
    pub fn add_part(&mut self, uri: &str, content_type: &str, data: impl Into<Arc<[u8]>>) {
        self.insert(Part {
            uri: uri.to_owned(),
            content_type: content_type.into(),
            data: OnceLock::from(data.into()),
            source: None,
        });
    }

    /// Removes a part with its relationships. Relationships to it stay.
    pub fn remove_part(&mut self, uri: &str) -> Option<Part> {
        let index = self.index.remove(&key(uri))?;
        self.relationships.remove(&key(uri));
        for other in self.index.values_mut() {
            if *other > index {
                *other -= 1;
            }
        }
        Some(self.parts.remove(index))
    }

    /// A name for a new part that no part has: `/word/media/image` and `png` give
    /// `/word/media/image1.png`.
    pub fn free_uri(&self, stem: &str, extension: &str) -> String {
        (1u32..)
            .map(|number| format!("{stem}{number}.{extension}"))
            .find(|uri| !self.index.contains_key(&key(uri)))
            .unwrap_or_default()
    }

    /// The relationships of a part, or of the package (`/`).
    pub fn rels(&self, source: &str) -> &Relationships {
        static NONE: Relationships = Relationships { items: Vec::new() };
        self.relationships.get(&key(source)).unwrap_or(&NONE)
    }

    pub fn rels_mut(&mut self, source: &str) -> &mut Relationships {
        self.relationships.entry(key(source)).or_default()
    }

    /// The part the relationship `id` of `source` leads to.
    pub fn resolve(&self, source: &str, id: &str) -> Option<String> {
        let relationship = self.rels(source).get(id)?;
        (!relationship.external).then(|| resolve_target(source, &relationship.target))
    }

    /// The part the first relationship of a type leads to.
    pub fn related(&self, source: &str, rel_type: &str) -> Option<String> {
        let relationship = self
            .rels(source)
            .of_type(rel_type)
            .filter(|item| !item.external)?;
        Some(resolve_target(source, &relationship.target))
    }

    /// The part the package is about: the document, the workbook or the presentation.
    pub fn main_document(&self) -> Option<String> {
        self.related("/", rel::OFFICE_DOCUMENT)
    }

    /// Adds a part and a relationship of `source` to it, and returns the id of that relationship.
    pub fn add_related(
        &mut self,
        source: &str,
        rel_type: &str,
        uri: &str,
        content_type: &str,
        data: impl Into<Arc<[u8]>>,
    ) -> SmallStr {
        self.add_part(uri, content_type, data);
        let target = relative_target(source, uri);
        self.rels_mut(source).get_or_add(rel_type, &target, false)
    }

    pub fn save(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.save_to(&mut out)?;
        Ok(out)
    }

    pub fn save_to(&self, out: &mut impl Write) -> Result<()> {
        let mut writer = ZipWriter::new(out);
        writer.add(CONTENT_TYPES, &self.content_types())?;
        // Readers that stream look for the relationships first.
        let write_rels =
            |writer: &mut ZipWriter<_>, source: &str| match self.relationships.get(&key(source)) {
                Some(items) if !items.is_empty() => writer.add(
                    relationships_name(source).trim_start_matches('/'),
                    &items.to_part(self.strict),
                ),
                _ => Ok(()),
            };
        write_rels(&mut writer, "/")?;
        let new = self.parts.iter().filter(|part| part.source.is_none()).map(Part::data);
        let new = new.collect::<Result<Vec<_>>>()?;
        let packed = zip::pack(&new.iter().map(|data| &**data).collect::<Vec<_>>());
        let mut packed = new.iter().zip(packed);
        for part in &self.parts {
            let name = part.uri.trim_start_matches('/');
            if let Some((archive, entry, _)) = &part.source {
                writer.copy(name, archive, entry)?;
            } else if let Some((data, packed)) = packed.next() {
                writer.add_packed(name, data, &packed)?;
            }
            write_rels(&mut writer, &part.uri)?;
        }
        writer.finish()?;
        Ok(())
    }

    fn content_types(&self) -> Vec<u8> {
        let mut defaults = self.defaults.clone();
        for (extension, kind) in [("rels", ct::RELATIONSHIPS), ("xml", ct::XML)] {
            if !defaults
                .iter()
                .any(|(known, _)| known.eq_ignore_ascii_case(extension))
            {
                defaults.push((extension.into(), kind.into()));
            }
        }
        // A type that is not XML is declared once for its extension where that is free.
        for part in &self.parts {
            let Some(extension) = extension(&part.uri) else {
                continue;
            };
            if part.content_type.is_empty()
                || part.content_type.ends_with("xml") && extension == "xml"
            {
                continue;
            }
            if !defaults
                .iter()
                .any(|(known, _)| known.eq_ignore_ascii_case(extension))
            {
                defaults.push((
                    extension.to_ascii_lowercase().into(),
                    part.content_type.clone(),
                ));
            }
        }
        let mut writer = Writer::part();
        writer.start_with(Ns::TYPES, "Types", &[(SmallStr::EMPTY, Ns::TYPES)]);
        for (extension, kind) in &defaults {
            writer
                .start(Ns::TYPES, "Default")
                .attr("Extension", extension)
                .attr("ContentType", kind)
                .end();
        }
        for part in &self.parts {
            let default = extension(&part.uri).and_then(|extension| {
                defaults
                    .iter()
                    .find(|(known, _)| known.eq_ignore_ascii_case(extension))
            });
            if part.content_type.is_empty()
                || default.is_some_and(|(_, kind)| *kind == part.content_type)
            {
                continue;
            }
            writer.start(Ns::TYPES, "Override");
            writer
                .attr("PartName", &part.uri)
                .attr("ContentType", &part.content_type)
                .end();
        }
        writer.finish()
    }
}

fn extension(uri: &str) -> Option<&str> {
    let name = &uri[uri.rfind('/')? + 1..];
    name.rsplit_once('.').map(|(_, extension)| extension)
}

type ContentTypes = (Vec<(SmallStr, SmallStr)>, HashMap<String, SmallStr>);

fn parse_content_types(bytes: &[u8]) -> Result<ContentTypes> {
    let text = xml::decode(bytes)?;
    let mut reader = Reader::new(&text);
    reader.root()?;
    let mut defaults = Vec::new();
    let mut overrides = HashMap::new();
    while let Some(child) = reader.next_child()? {
        let kind = reader.attr("ContentType").unwrap_or_default().into();
        match child.local {
            "Default" => defaults.push((reader.attr("Extension").unwrap_or_default().into(), kind)),
            "Override" => {
                let name = reader.attr("PartName").unwrap_or_default();
                overrides.insert(key(&resolve_target("/", &name)), kind);
            }
            _ => {}
        }
        reader.skip_element()?;
    }
    Ok((defaults, overrides))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Package {
        let mut package = Package::new();
        package.add_related(
            "/",
            rel::OFFICE_DOCUMENT,
            "/word/document.xml",
            ct::WORD_DOCUMENT,
            *b"<w/>",
        );
        package.add_related(
            "/word/document.xml",
            rel::IMAGE,
            "/word/media/image1.png",
            ct::PNG,
            *b"\x89PNG1",
        );
        package.add_related(
            "/word/document.xml",
            rel::IMAGE,
            "/media/image2.png",
            ct::PNG,
            *b"\x89PNG2",
        );
        package.rels_mut("/word/document.xml").add(
            rel::HYPERLINK,
            "https://example.com/?a=1&b=2",
            true,
        );
        package
    }

    #[test]
    fn a_package_reads_back_with_its_relationships() {
        let bytes = sample().save().unwrap();
        let package = Package::open(bytes.clone()).unwrap();
        let main = package.main_document().unwrap();
        assert_eq!(main, "/word/document.xml");
        assert_eq!(
            package.part(&main).unwrap().content_type(),
            ct::WORD_DOCUMENT
        );
        assert_eq!(
            package.resolve(&main, "rId1").unwrap(),
            "/word/media/image1.png"
        );
        assert_eq!(package.resolve(&main, "rId2").unwrap(), "/media/image2.png");
        assert_eq!(
            package.rels(&main).get("rId1").unwrap().target,
            *"media/image1.png"
        );
        assert_eq!(package.resolve(&main, "rId3"), None);
        assert_eq!(
            package.rels(&main).get("rId3").unwrap().target,
            *"https://example.com/?a=1&b=2"
        );
        assert_eq!(
            &*package
                .part("/WORD/Media/image1.PNG")
                .unwrap()
                .data()
                .unwrap(),
            b"\x89PNG1"
        );
        assert_eq!(
            package.save().unwrap(),
            bytes,
            "an unchanged package is written as it was"
        );
    }

    #[test]
    fn parts_are_replaced_and_removed() {
        let mut package = Package::open(sample().save().unwrap()).unwrap();
        package
            .part_mut("/word/document.xml")
            .unwrap()
            .set_data(*b"<changed/>");
        assert!(package.remove_part("/word/media/image1.png").is_some());
        assert_eq!(
            package.free_uri("/word/media/image", "png"),
            "/word/media/image1.png"
        );
        let package = Package::open(package.save().unwrap()).unwrap();
        assert_eq!(
            &*package.required("/word/document.xml").unwrap(),
            b"<changed/>"
        );
        assert!(package.part("/word/media/image1.png").is_none());
        assert_eq!(
            &*package.required("/media/image2.png").unwrap(),
            b"\x89PNG2"
        );
        assert!(matches!(
            package.required("/none"),
            Err(Error::MissingPart(_))
        ));
    }

    #[test]
    fn targets_resolve_and_are_made_relative() {
        for (source, target, uri) in [
            ("/word/document.xml", "media/a.png", "/word/media/a.png"),
            (
                "/word/document.xml",
                "../customXml/item1.xml",
                "/customXml/item1.xml",
            ),
            (
                "/word/document.xml",
                "/docProps/app.xml",
                "/docProps/app.xml",
            ),
            ("/", "word/document.xml", "/word/document.xml"),
            (
                "/xl/worksheets/sheet1.xml",
                "../drawings/d.xml",
                "/xl/drawings/d.xml",
            ),
            ("/a.xml", "../../b%20c.xml#x", "/b c.xml"),
            ("/a.xml", ".\\b.xml", "/b.xml"),
        ] {
            assert_eq!(resolve_target(source, target), uri);
            assert_eq!(resolve_target(source, &relative_target(source, uri)), uri);
        }
        assert_eq!(
            relative_target("/xl/worksheets/sheet1.xml", "/xl/drawings/d.xml"),
            "../drawings/d.xml"
        );
        assert_eq!(
            relative_target("/", "/word/document.xml"),
            "word/document.xml"
        );
    }

    #[test]
    fn an_archive_without_content_types_is_refused() {
        let mut writer = ZipWriter::new(Vec::new());
        writer.add("a.txt", b"text").unwrap();
        assert!(matches!(
            Package::open(writer.finish().unwrap()),
            Err(Error::Package(_))
        ));
    }
}
