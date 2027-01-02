//! The parts of a file: which ones a document is read from, and which ones are written again.

use super::read::Context;
use super::write::{Names, PartWriter};
use super::W;
use crate::content::*;
use crate::props::*;
use crate::{Comment, Document, Note, Numbering, Settings, Styles, Theme};
use ferroui_openxml::properties::{CoreProperties, CustomProperties, ExtendedProperties};
use ferroui_openxml::xml::{decode, Reader, Writer};
use ferroui_openxml::{ct, rel, Element, Error, Ns, Package, Relationship, Relationships, Result};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

/// What a document was read from. A part whose content still has the same address is written back
/// byte for byte.
#[derive(Debug)]
pub struct Source {
    main: String,
    /// The stories as they were read, with the part each is in.
    stories: Vec<(Arc<Story>, String)>,
    section: Arc<SectionProps>,
    background: Option<Arc<Element>>,
    headers: FxHashMap<StoryId, String>,
    styles: Arc<Styles>,
    numbering: Arc<Numbering>,
    settings: Arc<Settings>,
    theme: Arc<Theme>,
    footnotes: Arc<Vec<Note>>,
    endnotes: Arc<Vec<Note>>,
    comments: Arc<Vec<Comment>>,
    core: CoreProperties,
    extended: ExtendedProperties,
    custom: CustomProperties,
    data: Arc<Vec<crate::DataPart>>,
    /// The parts of a file that somebody signed.
    signed: Option<Arc<Package>>,
}

/// What a Word file is for. The ends of the names of the files say the same: Word opens none
/// where the two differ.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DocumentKind {
    #[default]
    Document,
    /// With macros, which the other kinds cannot have.
    MacroDocument,
    Template,
    MacroTemplate,
}

impl DocumentKind {
    fn content_type(self) -> &'static str {
        match self {
            Self::Document => ct::WORD_DOCUMENT,
            Self::MacroDocument => ct::WORD_MACRO_DOCUMENT,
            Self::Template => ct::WORD_TEMPLATE,
            Self::MacroTemplate => ct::WORD_MACRO_TEMPLATE,
        }
    }

    pub fn has_macros(self) -> bool {
        matches!(self, Self::MacroDocument | Self::MacroTemplate)
    }
}

/// How a document is written.
#[derive(Clone, Copy, Debug, Default)]
pub struct SaveOptions {
    /// Writes every part anew, also those nobody changed.
    pub rewrite: bool,
    /// Without one the file is a document, with macros when it has some.
    pub kind: Option<DocumentKind>,
    /// Whether the file gets the Strict form of ISO/IEC 29500. Without a word about it the file
    /// has the form of the document.
    pub strict: Option<bool>,
}

/// Opens a Word file.
pub fn read_bytes(bytes: impl Into<Arc<[u8]>>) -> Result<Document> {
    let bytes = bytes.into();
    // A file of one XML text holds the same parts.
    if !bytes.starts_with(b"PK") && ferroui_openxml::flat::is_flat(&bytes) {
        return read(ferroui_openxml::flat::read(&bytes)?);
    }
    read(Package::open(bytes)?)
}

/// Reads the document of a package.
pub fn read(package: Package) -> Result<Document> {
    read_at(package, 0)
}

/// Reads a document that is inside of `depth` others.
pub(crate) fn read_at(package: Package, depth: usize) -> Result<Document> {
    let main = package
        .main_document()
        .ok_or_else(|| Error::MissingPart("/word/document.xml".into()))?;
    let mut context = Context::new(&package);

    let theme = match package
        .related(&main, rel::THEME)
        .and_then(|uri| package.part(&uri))
    {
        Some(part) => part.element().map(Theme::read).unwrap_or_default(),
        None => Theme::default(),
    };
    let settings = match package
        .related(&main, rel::DOCUMENT_SETTINGS)
        .and_then(|uri| package.part(&uri))
    {
        Some(part) => {
            let mut element = part.element()?;
            crate::merge::read_targets(&mut element, package.rels(part.uri()));
            Settings { element }
        }
        None => Settings {
            element: Element::new(W, "settings"),
        },
    };
    let styles = part_of(
        &mut context,
        &main,
        rel::STYLE_DEFINITIONS,
        |context, reader| context.styles(reader),
    )?
    .unwrap_or_default();
    let numbering = part_of(
        &mut context,
        &main,
        rel::NUMBERING_DEFINITIONS,
        |context, reader| context.numbering(reader),
    )?
    .unwrap_or_default();
    let footnotes = part_of(&mut context, &main, rel::FOOTNOTES, |context, reader| {
        context.notes(reader, false)
    })?
    .unwrap_or_default();
    let endnotes = part_of(&mut context, &main, rel::ENDNOTES, |context, reader| {
        context.notes(reader, true)
    })?
    .unwrap_or_default();
    let mut comments = part_of(
        &mut context,
        &main,
        rel::WORDPROCESSING_COMMENTS,
        |context, reader| context.comments(reader),
    )?
    .unwrap_or_default();
    comment_threads(&package, &main, &context, &mut comments);

    context.part.clone_from(&main);
    let data = package.required(&main)?;
    let text = decode(&data)?;
    let mut reader = Reader::new(&text);
    let root = reader.root()?;
    if !root.is(W, "document") {
        return Err(Error::MissingPart("w:document".into()));
    }
    let mut background = None;
    while let Some(start) = reader.next_child()? {
        match start.local {
            "body" => context.story(&mut reader, StoryId::BODY, StoryKind::Body)?,
            "background" => background = Some(Arc::new(context.read_element(&mut reader)?)),
            _ => reader.skip_element()?,
        }
    }

    let core = CoreProperties::read(&package).unwrap_or_default();
    let extended = ExtendedProperties::read(&package).unwrap_or_default();
    let custom = CustomProperties::read(&package).unwrap_or_default();
    let section = Arc::new(context.final_section.take().unwrap_or_default());
    let Context {
        stories,
        story_parts,
        resources,
        headers,
        has_bindings,
        ..
    } = context;
    let mut document = Document {
        stories,
        section,
        styles: Arc::new(styles),
        numbering: Arc::new(numbering),
        settings: Arc::new(settings),
        theme: Arc::new(theme),
        footnotes: Arc::new(footnotes),
        endnotes: Arc::new(endnotes),
        comments: Arc::new(comments),
        resources: Arc::new(resources),
        background,
        core,
        extended,
        custom,
        strict: package.is_strict(),
        data: Arc::new(crate::data_parts::read(&package, &main)),
        package: Arc::new(package),
        source: None,
    };
    document.source = Some(Arc::new(Source {
        main,
        stories: document.stories.iter().cloned().zip(story_parts).collect(),
        section: document.section.clone(),
        background: document.background.clone(),
        headers: headers
            .into_iter()
            .map(|(uri, story)| (story, uri))
            .collect(),
        styles: document.styles.clone(),
        numbering: document.numbering.clone(),
        settings: document.settings.clone(),
        theme: document.theme.clone(),
        footnotes: document.footnotes.clone(),
        endnotes: document.endnotes.clone(),
        comments: document.comments.clone(),
        core: document.core.clone(),
        extended: document.extended.clone(),
        custom: document.custom.clone(),
        data: document.data.clone(),
        signed: is_signed(&document.package).then(|| document.package.clone()),
    }));
    if has_bindings {
        document.show_data();
    }
    document.take_in_files(depth);
    Ok(document)
}

/// Reads the part a relationship of the main part leads to, where there is one.
fn part_of<T>(
    context: &mut Context<'_>,
    main: &str,
    relationship: &str,
    read: impl FnOnce(&mut Context<'_>, &mut Reader<'_>) -> Result<T>,
) -> Result<Option<T>> {
    let package = context.package;
    let Some(uri) = package.related(main, relationship) else {
        return Ok(None);
    };
    let Some(part) = package.part(&uri) else {
        return Ok(None);
    };
    let data = part.data()?;
    let text = decode(&data)?;
    context.part = uri;
    read(context, &mut Reader::new(&text)).map(Some)
}

/// Adds what newer programs write about comments: which one answers which, and which are done.
fn comment_threads(package: &Package, main: &str, context: &Context<'_>, comments: &mut [Comment]) {
    let part = |relationship: &str| {
        package
            .part(&package.related(main, relationship)?)?
            .element()
            .ok()
    };
    let hex = |element: &Element, name: &str| u32::from_str_radix(element.attr(name)?, 16).ok();
    // A comment goes by the identifier of its last paragraph.
    let keys: FxHashMap<u32, usize> = comments
        .iter()
        .enumerate()
        .filter_map(|(index, comment)| {
            let story = &context.stories[comment.story.0 as usize];
            Some((story.blocks.last()?.paragraph()?.id?, index))
        })
        .collect();
    if let Some(extended) = part(rel::WORDPROCESSING_COMMENTS_EX) {
        for element in extended.elements() {
            let Some(&index) = hex(element, "paraId").and_then(|id| keys.get(&id)) else {
                continue;
            };
            comments[index].done = element.attr("done") == Some("1");
            let parent = hex(element, "paraIdParent").and_then(|id| keys.get(&id));
            comments[index].parent = parent.map(|&parent| comments[parent].id);
        }
    }
    if let Some(ids) = part(rel::WORDPROCESSING_COMMENTS_IDS) {
        for element in ids.elements() {
            if let Some(&index) = hex(element, "paraId").and_then(|id| keys.get(&id)) {
                comments[index].durable_id = hex(element, "durableId");
            }
        }
    }
}

/// Writes a document as a Word file.
pub fn write_bytes(document: &Document, options: SaveOptions) -> Result<Vec<u8>> {
    write(document, options)?.save()
}

/// Whether the relationships of this type follow from the text, so they are made again with it.
fn follows_text(relationship: &str) -> bool {
    let name = relationship.rsplit('/').next().unwrap_or_default();
    !matches!(
        name,
        "styles"
            | "stylesWithEffects"
            | "numbering"
            | "settings"
            | "webSettings"
            | "theme"
            | "fontTable"
            | "footnotes"
            | "endnotes"
            | "comments"
            | "commentsExtended"
            | "commentsIds"
            | "commentsExtensible"
            | "people"
            | "customXml"
            | "glossaryDocument"
            | "keyMapCustomizations"
            | "attachedToolbars"
            | "vbaProject"
            | "documenttasks"
            | "recipientData"
            | "printerSettings"
            // The data of a diagram refers to the drawing of it by this relationship.
            | "diagramDrawing"
    )
}

/// Makes the package of a document.
pub fn write(document: &Document, options: SaveOptions) -> Result<Package> {
    let mut package = Package::clone(&document.package);
    let source = document.source.as_deref();
    let main = source
        .map_or("/word/document.xml", |source| &source.main)
        .to_owned();
    let mut saver = Saver {
        document,
        source,
        main,
        rewrite: options.rewrite || source.is_none(),
        names: Names::default(),
    };
    saver.name_notes();
    saver.names.annotation = last_annotation(document);
    saver.headers(&mut package);

    // The stories first: they decide which relationships there are.
    for (notes, endnotes) in [(&document.footnotes, false), (&document.endnotes, true)] {
        let known = source.map(|source| {
            if endnotes {
                &source.endnotes
            } else {
                &source.footnotes
            }
        });
        let same = known.is_some_and(|known| Arc::ptr_eq(known, notes));
        let changed = notes.iter().any(|note| saver.story_changed(note.story));
        let (relationship, content_type, name) = match endnotes {
            false => (rel::FOOTNOTES, ct::FOOTNOTES, "/word/footnotes.xml"),
            true => (rel::ENDNOTES, ct::ENDNOTES, "/word/endnotes.xml"),
        };
        if !notes.is_empty() && (saver.rewrite || !same || changed) {
            saver.part(&mut package, relationship, content_type, name, |writer| {
                writer.notes(notes, endnotes)
            });
        }
    }
    saver.comments(&mut package);
    saver.body(&mut package, options)?;
    saver.headers_content(&mut package);

    if saver.rewrite || source.is_none_or(|source| !Arc::ptr_eq(&source.styles, &document.styles)) {
        saver.part(
            &mut package,
            rel::STYLE_DEFINITIONS,
            ct::STYLE_DEFINITIONS,
            "/word/styles.xml",
            |writer| writer.styles(&document.styles),
        );
    }
    let numbering_changed =
        source.is_none_or(|source| !Arc::ptr_eq(&source.numbering, &document.numbering));
    if !document.numbering.is_empty() && (saver.rewrite || numbering_changed) {
        saver.part(
            &mut package,
            rel::NUMBERING_DEFINITIONS,
            ct::NUMBERING_DEFINITIONS,
            "/word/numbering.xml",
            |writer| {
                writer.numbering(&document.numbering);
            },
        );
    }
    if source.is_none_or(|source| !Arc::ptr_eq(&source.settings, &document.settings)) {
        let known = package.related(&saver.main, rel::DOCUMENT_SETTINGS);
        let uri = known.unwrap_or_else(|| "/word/settings.xml".to_owned());
        let mut element = document.settings.element.clone();
        crate::merge::write_targets(&mut element, package.rels_mut(&uri));
        saver.raw_part(
            &mut package,
            rel::DOCUMENT_SETTINGS,
            ct::DOCUMENT_SETTINGS,
            "/word/settings.xml",
            element.to_part(),
        );
    }
    let theme_changed = source.is_none_or(|source| !Arc::ptr_eq(&source.theme, &document.theme));
    if theme_changed && !document.theme.element.children.is_empty() {
        let data = document.theme.element.to_part();
        saver.raw_part(
            &mut package,
            rel::THEME,
            ct::THEME,
            "/word/theme/theme1.xml",
            data,
        );
    }
    if source.is_none_or(|source| source.core != document.core) {
        document.core.write(&mut package);
    }
    if source.is_none_or(|source| source.extended != document.extended) {
        document.extended.write(&mut package);
    }
    if source.is_none_or(|source| source.custom != document.custom) {
        document.custom.write(&mut package);
    }
    let known = source.map_or(&[][..], |source| source.data.as_slice());
    if known != document.data.as_slice() {
        crate::data_parts::write(&mut package, &saver.main, &document.data, known);
    }
    for (data, id) in std::mem::take(&mut saver.names.diagrams) {
        name_diagram_drawing(&mut package, &data, &id);
    }
    if options.kind.is_some_and(|kind| !kind.has_macros()) {
        remove_macros(&mut package, &saver.main);
    }
    remove_orphans(&mut package);
    package.set_strict(options.strict.unwrap_or(document.strict))?;
    let signed = source.and_then(|source| source.signed.as_deref());
    if signed.is_none_or(|signed| !is_same(&package, signed)) && is_signed(&package) {
        // The signatures are of another text.
        let relationships = package.rels_mut("/");
        relationships.retain(|one| one.rel_type != rel::DIGITAL_SIGNATURE_ORIGIN);
        remove_orphans(&mut package);
    }
    Ok(package)
}

fn is_signed(package: &Package) -> bool {
    let origin = package.rels("/").of_type(rel::DIGITAL_SIGNATURE_ORIGIN);
    origin.is_some()
}

/// Whether two packages have the same parts with the same data.
fn is_same(one: &Package, other: &Package) -> bool {
    one.parts().len() == other.parts().len()
        && one.parts().iter().all(|part| {
            other.part(part.uri()).is_some_and(|known| {
                known.size() == part.size()
                    && known.content_type() == part.content_type()
                    && matches!((known.data(), part.data()), (Ok(known), Ok(part)) if known == part)
            })
        })
}

impl Document {
    /// Whether the file of the document was signed. The signatures go when it is saved after a
    /// change.
    pub fn is_signed(&self) -> bool {
        is_signed(&self.package)
    }
}

/// The highest number a bookmark or another annotation has.
fn last_annotation(document: &Document) -> i64 {
    let mut last = 0;
    for story in &document.stories {
        story.visit_paragraphs(&mut |paragraph| {
            for point in &paragraph.points {
                if let PointKind::BookmarkStart { id, .. } | PointKind::MoveStart { id, .. } =
                    &point.kind
                {
                    last = last.max(i64::from(*id as i32));
                }
            }
        });
    }
    last
}

/// Writes the relationship of the shapes of a diagram into its data, when it is another one.
fn name_diagram_drawing(package: &mut Package, data: &str, id: &str) {
    let Some(part) = package.part_mut(data) else {
        return;
    };
    let Ok(mut element) = part.element() else {
        return;
    };
    let mut is_changed = false;
    element.visit_mut(&mut |element| {
        if element.is(Ns::DSP, "dataModelExt") && element.attr("relId") != Some(id) {
            element.set_attr(Ns::NONE, "relId", id);
            is_changed = true;
        }
    });
    if is_changed {
        part.set_data(element.to_part());
    }
}

/// Removes the macros, which a file that says it has none must not have.
fn remove_macros(package: &mut Package, main: &str) {
    let of_macros = [rel::VBA_PROJECT, rel::WORD_ATTACHED_TOOLBARS];
    let relationships = package.rels_mut(main);
    relationships.retain(|relationship| !of_macros.contains(&&*relationship.rel_type));
}

/// Removes the parts no relationship leads to any more.
fn remove_orphans(package: &mut Package) {
    let mut reached = FxHashSet::default();
    let mut next = vec!["/".to_owned()];
    while let Some(source) = next.pop() {
        for relationship in package.rels(&source) {
            if !relationship.external {
                let uri = ferroui_openxml::resolve_target(&source, &relationship.target);
                if reached.insert(uri.to_ascii_lowercase()) {
                    next.push(uri);
                }
            }
        }
    }
    let orphans: Vec<String> = package
        .parts()
        .iter()
        .map(|part| part.uri().to_owned())
        .filter(|uri| !reached.contains(&uri.to_ascii_lowercase()))
        .collect();
    for uri in orphans {
        package.remove_part(&uri);
    }
}

struct Saver<'d> {
    document: &'d Document,
    source: Option<&'d Source>,
    main: String,
    rewrite: bool,
    names: Names,
}

impl Saver<'_> {
    /// Whether a story, or a story in it, is not the one that was read.
    fn story_changed(&self, id: StoryId) -> bool {
        let (Some(source), Some(story)) = (self.source, self.document.story(id)) else {
            return true;
        };
        let Some((known, _)) = source.stories.get(id.0 as usize) else {
            return true;
        };
        if !Arc::ptr_eq(known, story) {
            return true;
        }
        let mut changed = false;
        story.visit_paragraphs(&mut |paragraph| {
            let objects = paragraph.runs.iter().filter_map(|run| run.content.object());
            for object in objects {
                if let Object::Drawing(drawing) = &**object {
                    changed = changed
                        || drawing
                            .stories
                            .iter()
                            .any(|story| self.story_changed(*story));
                }
            }
        });
        changed
    }

    /// Writes a part with the relationships its text needs.
    fn part(
        &mut self,
        package: &mut Package,
        relationship: &str,
        content_type: &str,
        name: &str,
        write: impl FnOnce(&mut PartWriter<'_>),
    ) {
        let uri = package
            .related(&self.main, relationship)
            .unwrap_or_else(|| name.to_owned());
        let mut writer = PartWriter::new(
            self.document,
            &mut self.names,
            &uri,
            Relationships::default(),
        );
        write(&mut writer);
        let PartWriter {
            out, relationships, ..
        } = writer;
        self.raw_part(package, relationship, content_type, name, out.finish());
        *package.rels_mut(&uri) = relationships;
    }

    fn raw_part(
        &self,
        package: &mut Package,
        relationship: &str,
        content_type: &str,
        name: &str,
        data: Vec<u8>,
    ) {
        match package
            .related(&self.main, relationship)
            .filter(|uri| package.part(uri).is_some())
        {
            Some(uri) => {
                if let Some(part) = package.part_mut(&uri) {
                    part.set_data(data);
                }
            }
            None => {
                package.add_part(name, content_type, data);
                let target = ferroui_openxml::relative_target(&self.main, name);
                package
                    .rels_mut(&self.main)
                    .get_or_add(relationship, &target, false);
            }
        }
    }

    /// Gives the last paragraph of every comment an identifier.
    fn name_comments(&mut self) {
        let mut used = FxHashSet::default();
        for (_, story) in self.document.stories() {
            story.visit_paragraphs(&mut |paragraph| used.extend(paragraph.id));
        }
        let mut next = 0x1000_0001;
        for comment in self.document.comments.iter() {
            let last = self
                .document
                .story(comment.story)
                .and_then(|story| story.blocks.last()?.paragraph());
            if last.is_some_and(|last| last.id.is_none()) {
                while !used.insert(next) {
                    next += 1;
                }
                self.names.comments.insert(comment.story, next);
            }
        }
    }

    /// Every note keeps its number; new ones get numbers of their own.
    fn name_notes(&mut self) {
        for notes in [&self.document.footnotes, &self.document.endnotes] {
            let mut used = FxHashSet::default();
            let mut next = notes.iter().map(|note| note.id).max().unwrap_or(0).max(0) + 1;
            for note in notes.iter() {
                let id = if used.insert(note.id) {
                    note.id
                } else {
                    next += 1;
                    next - 1
                };
                self.names.notes.insert(note.story, id);
            }
        }
    }

    /// The stories of the headers and footers all sections refer to.
    fn header_stories(&self) -> Vec<(StoryId, bool)> {
        let mut stories: Vec<(StoryId, bool)> = Vec::new();
        for (_, section) in self.document.sections() {
            for header in section.headers.iter().flatten() {
                if !stories.iter().any(|(story, _)| *story == header.story) {
                    stories.push((header.story, header.footer));
                }
            }
        }
        stories
    }

    /// Gives every header and footer a part.
    fn headers(&mut self, package: &mut Package) {
        for (story, footer) in self.header_stories() {
            let known = self
                .source
                .and_then(|source| source.headers.get(&story))
                .cloned();
            let uri = known.unwrap_or_else(|| {
                let (stem, content_type) = if footer {
                    ("/word/footer", ct::FOOTER)
                } else {
                    ("/word/header", ct::HEADER)
                };
                let uri = package.free_uri(stem, "xml");
                package.add_part(&uri, content_type, Vec::new());
                uri
            });
            self.names.headers.insert(story, uri);
        }
    }

    fn headers_content(&mut self, package: &mut Package) {
        for (id, footer) in self.header_stories() {
            let Some(uri) = self.names.headers.get(&id).cloned() else {
                continue;
            };
            let Some(story) = self.document.story(id).cloned() else {
                continue;
            };
            if !self.rewrite && !self.story_changed(id) {
                continue;
            }
            let mut writer = PartWriter::new(
                self.document,
                &mut self.names,
                &uri,
                Relationships::default(),
            );
            writer.root(if footer { "ftr" } else { "hdr" });
            writer.blocks(&story.blocks);
            writer.out.end();
            let PartWriter {
                out, relationships, ..
            } = writer;
            if let Some(part) = package.part_mut(&uri) {
                part.set_data(out.finish());
            }
            *package.rels_mut(&uri) = relationships;
        }
    }

    fn body(&mut self, package: &mut Package, options: SaveOptions) -> Result<()> {
        let document = self.document;
        let same_background = |source: &Source| match (&source.background, &document.background) {
            (None, None) => true,
            (Some(one), Some(other)) => Arc::ptr_eq(one, other),
            _ => false,
        };
        let same = self.source.is_some_and(|source| {
            Arc::ptr_eq(&source.section, &document.section) && same_background(source)
        });
        let content_type = options.kind.unwrap_or_default().content_type();
        if let Some(part) = package.part_mut(&self.main) {
            let is_kept = options.kind.is_none() && part.content_type().contains("macroEnabled");
            if !is_kept && part.content_type() != content_type {
                part.set_content_type(content_type);
            }
        }
        if same && !self.rewrite && !self.story_changed(StoryId::BODY) {
            return Ok(());
        }
        let mut relationships = package.rels(&self.main).clone();
        // The data of other programs stays, but ink has the same relationship and is in the text.
        let is_ink = |relationship: &Relationship| {
            let uri = ferroui_openxml::resolve_target(&self.main, &relationship.target);
            let part = package.part(&uri).filter(|_| !relationship.external);
            part.is_some_and(|part| part.content_type() == ct::INK)
        };
        relationships
            .retain(|relationship| !follows_text(&relationship.rel_type) && !is_ink(relationship));
        let mut writer = PartWriter::new(document, &mut self.names, &self.main, relationships);
        writer.root("document");
        if let Some(background) = &document.background {
            writer.element(background);
        }
        writer.out.start(W, "body");
        writer.blocks(&document.body().blocks);
        writer.section_props(&document.section);
        writer.out.end().end();
        let PartWriter {
            out, relationships, ..
        } = writer;
        if package.part(&self.main).is_some() {
            if let Some(part) = package.part_mut(&self.main) {
                part.set_data(out.finish());
            }
        } else {
            package.add_part(&self.main, content_type, out.finish());
            let target = self.main.trim_start_matches('/').to_owned();
            package
                .rels_mut("/")
                .get_or_add(rel::OFFICE_DOCUMENT, &target, false);
        }
        *package.rels_mut(&self.main) = relationships;
        Ok(())
    }

    fn comments(&mut self, package: &mut Package) {
        let comments = &self.document.comments;
        let same = self
            .source
            .is_some_and(|source| Arc::ptr_eq(&source.comments, comments));
        let changed = comments
            .iter()
            .any(|comment| self.story_changed(comment.story));
        if same && !changed && !self.rewrite {
            return;
        }
        let parts = [
            rel::WORDPROCESSING_COMMENTS,
            rel::WORDPROCESSING_COMMENTS_EX,
            rel::WORDPROCESSING_COMMENTS_IDS,
            rel::WORD_COMMENTS_EXTENSIBLE,
        ];
        if comments.is_empty() {
            package
                .rels_mut(&self.main)
                .retain(|relationship| !parts.contains(&&*relationship.rel_type));
            return;
        }
        self.name_comments();
        self.part(
            package,
            parts[0],
            ct::WORDPROCESSING_COMMENTS,
            "/word/comments.xml",
            |writer| {
                writer.comments(comments);
            },
        );
        let key = |id: u32| {
            let comment = comments.iter().find(|comment| comment.id == id)?;
            self.document
                .story(comment.story)?
                .blocks
                .last()?
                .paragraph()?
                .id
                .or_else(|| self.names.comments.get(&comment.story).copied())
        };
        let threads = package.related(&self.main, parts[1]).is_some();
        if threads
            || comments
                .iter()
                .any(|comment| comment.done || comment.parent.is_some())
        {
            let mut out = Writer::part();
            out.start_with(Ns::W15, "commentsEx", &[("w15".into(), Ns::W15)]);
            for comment in comments.iter() {
                let Some(id) = key(comment.id) else { continue };
                out.start(Ns::W15, "commentEx")
                    .attr_ns(Ns::W15, "paraId", &format!("{id:08X}"));
                if let Some(parent) = comment.parent.and_then(key) {
                    out.attr_ns(Ns::W15, "paraIdParent", &format!("{parent:08X}"));
                }
                out.attr_ns(Ns::W15, "done", if comment.done { "1" } else { "0" })
                    .end();
            }
            out.end();
            self.raw_part(
                package,
                parts[1],
                ct::WORDPROCESSING_COMMENTS_EX,
                "/word/commentsExtended.xml",
                out.finish(),
            );
        }
        if comments.iter().any(|comment| comment.durable_id.is_some()) {
            let mut out = Writer::part();
            out.start_with(Ns::W16CID, "commentsIds", &[("w16cid".into(), Ns::W16CID)]);
            for comment in comments.iter() {
                if let (Some(id), Some(durable)) = (key(comment.id), comment.durable_id) {
                    out.start(Ns::W16CID, "commentId")
                        .attr_ns(Ns::W16CID, "paraId", &format!("{id:08X}"))
                        .attr_ns(Ns::W16CID, "durableId", &format!("{durable:08X}"))
                        .end();
                }
            }
            out.end();
            self.raw_part(
                package,
                parts[2],
                ct::WORDPROCESSING_COMMENTS_IDS,
                "/word/commentsIds.xml",
                out.finish(),
            );
        }
    }
}
