//! The presentation as a whole: its slides and masters, and the package they are saved in.

use super::sheet::{Sheet, SheetKind};
use super::{CustomShow, Guide, Section, SheetContext, Zoom, ZoomTarget};
use ferroui_drawingml::table::TableStyleList;
use ferroui_drawingml::text::ListStyle;
use ferroui_drawingml::theme::Theme;
use ferroui_drawingml::xml::{set_child, ElementExt};
use ferroui_openxml::properties::{CoreProperties, CustomProperties, ExtendedProperties};
use ferroui_openxml::{ct, rel, resolve_target, Element, Error, Ns, Package, Relationships, Result, SmallStr};
use rustc_hash::FxHashSet;
use std::hash::Hash;
use std::sync::{Arc, OnceLock};

/// A sheet of the document. A file is read one slide at a time, when each one is first needed.
#[derive(Debug)]
pub(super) struct SheetEntry {
    /// The identifier in the list of the presentation or of the master.
    pub id: u32,
    pub uri: Arc<str>,
    pub kind: SheetKind,
    sheet: OnceLock<Arc<Sheet>>,
    /// Whether the sheet is not the one in the package.
    is_changed: bool,
}

impl SheetEntry {
    fn saved(id: u32, uri: &str, kind: SheetKind) -> Arc<Self> {
        Arc::new(Self { id, uri: uri.into(), kind, sheet: OnceLock::new(), is_changed: false })
    }

    pub fn changed(id: u32, sheet: Arc<Sheet>) -> Arc<Self> {
        let (uri, kind) = (Arc::clone(&sheet.uri), sheet.kind);
        Arc::new(Self { id, uri, kind, sheet: OnceLock::from(sheet), is_changed: true })
    }

    pub fn get(&self, package: &Package) -> Arc<Sheet> {
        let read = || {
            // A part that is missing or broken is an empty slide: the others are still there.
            let sheet = Sheet::read(package, &self.uri, self.kind);
            Arc::new(sheet.unwrap_or_else(|_| Sheet::new(self.kind, &self.uri)))
        };
        Arc::clone(self.sheet.get_or_init(read))
    }
}

/// A master with its theme and its layouts.
#[derive(Clone, Debug)]
pub(super) struct Master {
    pub entry: Arc<SheetEntry>,
    pub layouts: Vec<Arc<SheetEntry>>,
    pub theme_uri: Arc<str>,
    theme: OnceLock<Arc<Theme>>,
    is_theme_changed: bool,
}

impl Master {
    /// A master that is not in the package yet, with no layouts.
    pub fn new(id: u32, sheet: Sheet, theme_uri: &str, theme: Arc<Theme>) -> Self {
        Self {
            entry: SheetEntry::changed(id, Arc::new(sheet)),
            layouts: Vec::new(),
            theme_uri: theme_uri.into(),
            theme: OnceLock::from(theme),
            is_theme_changed: false,
        }
    }

    pub fn theme(&self, package: &Package) -> Arc<Theme> {
        let read = || {
            let theme = package.part(&self.theme_uri).and_then(|part| part.element().ok()).map(Theme::read);
            Arc::new(theme.unwrap_or_default())
        };
        Arc::clone(self.theme.get_or_init(read))
    }
}

/// Everything that a slide looks like because of: itself, the masters and the size. Two of them
/// are compared without a look at their contents.
#[derive(Clone, Debug)]
pub(crate) struct SlideLook {
    slide: Arc<SheetEntry>,
    masters: Vec<Arc<Master>>,
    size: (i64, i64),
}

impl PartialEq for SlideLook {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.slide, &other.slide)
            && self.size == other.size
            && self.masters.len() == other.masters.len()
            && self.masters.iter().zip(&other.masters).all(|(one, two)| Arc::ptr_eq(one, two))
    }
}

/// A sheet of a presentation by its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SheetRef {
    Slide(usize),
    /// The page of notes of a slide.
    Notes(usize),
    Master(usize),
    /// A layout by its master and its place in it.
    Layout(usize, usize),
    NotesMaster,
    HandoutMaster,
}

/// A presentation.
///
/// A clone shares everything with the original, so the states of an undo history cost next to
/// nothing, and a clone can be saved or drawn on another thread.
#[derive(Clone, Debug)]
pub struct Presentation {
    /// The same one for all states of a document.
    pub(super) identity: Arc<()>,
    pub(super) package: Arc<Package>,
    pub(super) uri: Arc<str>,
    /// The root without the lists of slides and masters.
    root: Arc<Element>,
    is_root_changed: bool,
    pub(super) slides: Vec<Arc<SheetEntry>>,
    pub(super) masters: Vec<Arc<Master>>,
    notes_master: Option<Arc<Master>>,
    pub(super) handout_master: Option<Arc<Master>>,
    pub(super) table_styles: Arc<TableStyleList>,
    pub(super) are_table_styles_changed: bool,
    default_text: Arc<ListStyle>,
    /// The properties of the document: the title, the author and so on.
    pub properties: Arc<CoreProperties>,
    are_properties_changed: bool,
    /// Whether its author said that it is finished.
    pub(super) is_final: bool,
    /// Whether it is written in the Strict form of the format.
    pub(super) is_strict: bool,
    /// What the file is encrypted with.
    pub(super) password: Option<super::protection::Password>,
    /// The parts that were added since the file was opened.
    added: Vec<Arc<str>>,
}

/// The lists of `p:presentation` that are not kept in its element.
const LISTS: [&str; 4] = ["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst"];
const ORDER: [&str; 15] = [
    "sldMasterIdLst",
    "notesMasterIdLst",
    "handoutMasterIdLst",
    "sldIdLst",
    "sldSz",
    "notesSz",
    "smartTags",
    "embeddedFontLst",
    "custShowLst",
    "photoAlbum",
    "custDataLst",
    "kinsoku",
    "defaultTextStyle",
    "modifyVerifier",
    "extLst",
];
const GUIDES: &str = "{EFAFB233-063F-42B5-8137-9DF3F51BA10A}";
const SECTIONS: &str = "{521415D9-36F7-43E2-AB2F-B90AF26B5E84}";
/// The lowest identifiers of slides, and of masters and layouts.
const FIRST_SLIDE_ID: u32 = 256;
const FIRST_MASTER_ID: u32 = 0x8000_0000;

impl Presentation {
    /// Opens a presentation, a show or a template. Slides are read when they are first asked for.
    /// A file of PowerPoint 97 to 2003 becomes a presentation of today.
    pub fn open(bytes: impl Into<Arc<[u8]>>) -> Result<Self> {
        let bytes = bytes.into();
        if crate::binary::is_binary(&bytes) {
            return crate::binary::open(&bytes, None).map_err(|error| Error::Package(error.to_string()));
        }
        Self::from_package(Package::open(bytes)?)
    }

    /// Whether a file is one of PowerPoint 97 to 2003. It is saved in the format of today.
    pub fn is_old_file(bytes: &[u8]) -> bool {
        crate::binary::is_binary(bytes)
    }

    pub fn from_package(package: Package) -> Result<Self> {
        let uri = package.main_document().ok_or_else(|| Error::MissingPart("ppt/presentation.xml".into()))?;
        Self::from_part(package, &uri)
    }

    /// The presentation of a part that need not be the main one of its file.
    pub(super) fn from_part(package: Package, uri: &str) -> Result<Self> {
        let uri = uri.to_owned();
        let (package, is_strict) = usual_form(package);
        let part = package.part(&uri).ok_or_else(|| Error::MissingPart(uri.clone()))?;
        let mut root = part.element()?;
        if root.local != "presentation" {
            return Err(Error::Package(format!("{uri} is no presentation")));
        }
        let list = |root: &Element, name: &str| -> Vec<(u32, String)> {
            let items = root.child_local(name).into_iter().flat_map(Element::elements);
            let read = |item: &Element| {
                let id = item.attr("id").and_then(|id| id.trim().parse().ok()).unwrap_or(0);
                Some((id, package.resolve(&uri, item.attr_ns(Ns::R, "id")?)?))
            };
            items.filter_map(read).collect()
        };
        let slides = list(&root, "sldIdLst");
        let slides = slides.iter().map(|(id, uri)| SheetEntry::saved(*id, uri, SheetKind::Slide)).collect();
        let master = |id: u32, uri: &str, kind: SheetKind| {
            let entry = SheetEntry::saved(id, uri, kind);
            let sheet = entry.get(&package);
            let layouts = sheet.child("sldLayoutIdLst").into_iter().flat_map(Element::elements);
            let layouts = layouts.filter_map(|layout| {
                let id = layout.attr("id").and_then(|id| id.trim().parse().ok()).unwrap_or(0);
                let uri = sheet.resolve(layout.attr_ns(Ns::R, "id")?)?;
                Some(SheetEntry::saved(id, &uri, SheetKind::Layout))
            });
            Arc::new(Master {
                layouts: layouts.collect(),
                theme_uri: sheet.related(rel::THEME).unwrap_or_default().into(),
                theme: OnceLock::new(),
                is_theme_changed: false,
                entry,
            })
        };
        let masters: Vec<Arc<Master>> =
            list(&root, "sldMasterIdLst").iter().map(|(id, uri)| master(*id, uri, SheetKind::Master)).collect();
        let single = |name, kind| list(&root, name).first().map(|(id, uri)| master(*id, uri, kind));
        let notes_master = single("notesMasterIdLst", SheetKind::NotesMaster);
        let handout_master = single("handoutMasterIdLst", SheetKind::HandoutMaster);
        set_child(&mut root, &ORDER, &LISTS, None);
        let styles = package.related(&uri, rel::TABLE_STYLES).and_then(|uri| package.part(&uri)?.element().ok());
        let default_text = root.child_local("defaultTextStyle").map(ListStyle::read).unwrap_or_default();
        Ok(Self {
            identity: Arc::default(),
            uri: uri.as_str().into(),
            slides,
            masters,
            notes_master,
            handout_master,
            table_styles: Arc::new(styles.as_ref().map(TableStyleList::read).unwrap_or_default()),
            are_table_styles_changed: false,
            default_text: Arc::new(default_text),
            properties: Arc::new(CoreProperties::read(&package).unwrap_or_default()),
            are_properties_changed: false,
            is_final: super::protection::is_final(&package),
            is_strict,
            password: None,
            added: Vec::new(),
            root: Arc::new(root),
            is_root_changed: false,
            package: Arc::new(package),
        })
    }

    /// The part of the file that the presentation itself is in.
    pub fn uri(&self) -> &str {
        &self.uri
    }

    /// The file as it was opened, with the parts that were added since.
    pub fn package(&self) -> &Package {
        &self.package
    }

    /// The size of the slides in EMU.
    pub fn slide_size(&self) -> (i64, i64) {
        self.size_of("sldSz", (9_144_000, 6_858_000))
    }

    /// The size of a page of notes in EMU.
    pub fn notes_size(&self) -> (i64, i64) {
        self.size_of("notesSz", (6_858_000, 9_144_000))
    }

    fn size_of(&self, name: &str, otherwise: (i64, i64)) -> (i64, i64) {
        let size = self.root.child_local(name);
        let length = |name, otherwise: i64| {
            size.and_then(|size| size.emu(name)).filter(|length| *length > 0).unwrap_or(otherwise)
        };
        (length("cx", otherwise.0), length("cy", otherwise.1))
    }

    fn root_mut(&mut self) -> &mut Element {
        self.is_root_changed = true;
        Arc::make_mut(&mut self.root)
    }

    pub(super) fn root(&self) -> &Element {
        &self.root
    }

    /// Puts an element of the presentation itself in its place, or takes it away.
    pub(super) fn set_root_child(&mut self, name: &str, element: Option<Element>) {
        set_child(self.root_mut(), &ORDER, &[name], element);
    }

    /// Sets the size of the slides. What is on them stays where it is; see
    /// [`resize_slides`](Self::resize_slides).
    pub fn set_slide_size(&mut self, width: i64, height: i64) {
        // The type is the one of a paper, which the new size is not.
        let size = Element::new(Ns::P, "sldSz").with_attr("cx", width.to_string()).with_attr("cy", height.to_string());
        set_child(self.root_mut(), &ORDER, &["sldSz"], Some(size));
    }

    /// The number of the first slide.
    pub fn first_number(&self) -> i32 {
        self.root.int("firstSlideNum").unwrap_or(1)
    }

    pub fn set_first_number(&mut self, number: i32) {
        self.root_mut().put("firstSlideNum", (number != 1).then_some(number));
    }

    /// What text inherits that is in no placeholder.
    pub fn default_text(&self) -> &Arc<ListStyle> {
        &self.default_text
    }

    pub fn table_styles(&self) -> &Arc<TableStyleList> {
        &self.table_styles
    }

    /// Makes sure that the document has the definition of a table style that it uses.
    pub fn ensure_table_style(&mut self, id: &str) {
        self.are_table_styles_changed |= Arc::make_mut(&mut self.table_styles).ensure(id);
    }

    pub fn set_properties(&mut self, properties: CoreProperties) {
        self.properties = Arc::new(properties);
        self.are_properties_changed = true;
    }

    pub fn slide_count(&self) -> usize {
        self.slides.len()
    }

    /// A slide. An index that is not there gives an empty one.
    pub fn slide(&self, index: usize) -> Arc<Sheet> {
        match self.slides.get(index) {
            Some(entry) => entry.get(&self.package),
            None => Arc::new(Sheet::new(SheetKind::Slide, "")),
        }
    }

    pub fn slides(&self) -> impl ExactSizeIterator<Item = Arc<Sheet>> + '_ {
        self.slides.iter().map(|entry| entry.get(&self.package))
    }

    /// The identifier of a slide, which stays the same when slides are moved.
    pub fn slide_id(&self, index: usize) -> Option<u32> {
        self.slides.get(index).map(|entry| entry.id)
    }

    pub fn index_of(&self, id: u32) -> Option<usize> {
        self.slides.iter().position(|entry| entry.id == id)
    }

    /// The index of the slide in a part, for links between slides.
    pub fn index_of_part(&self, uri: &str) -> Option<usize> {
        self.slides.iter().position(|entry| entry.uri.eq_ignore_ascii_case(uri))
    }

    /// Whether two states of a document have the same slide. This compares no contents.
    pub fn is_same_slide(&self, index: usize, other: &Self, other_index: usize) -> bool {
        match (self.slides.get(index), other.slides.get(other_index)) {
            (Some(one), Some(two)) => Arc::ptr_eq(one, two),
            _ => false,
        }
    }

    /// Replaces a slide.
    pub fn set_slide(&mut self, index: usize, sheet: Arc<Sheet>) {
        if let Some(entry) = self.slides.get_mut(index) {
            *entry = SheetEntry::changed(entry.id, sheet);
        }
    }

    /// Changes a slide.
    pub fn change_slide<T>(&mut self, index: usize, change: impl FnOnce(&mut Sheet) -> T) -> Option<T> {
        let mut sheet = self.slides.get(index)?.get(&self.package);
        let result = change(Arc::make_mut(&mut sheet));
        self.set_slide(index, sheet);
        Some(result)
    }

    /// The name of a new part that no part and no sheet has.
    pub(super) fn free_uri(&self, kind: SheetKind) -> String {
        let (stem, known) = (kind.stem(), self.entries().map(|entry| entry.uri.to_ascii_lowercase()));
        let known: FxHashSet<String> = known.collect();
        (1u32..)
            .map(|number| format!("{stem}{number}.xml"))
            .find(|uri| self.package.part(uri).is_none() && !known.contains(&uri.to_ascii_lowercase()))
            .unwrap_or_default()
    }

    /// All sheets that the document holds itself.
    pub(super) fn entries(&self) -> impl Iterator<Item = &Arc<SheetEntry>> {
        let masters = self.masters.iter().chain(&self.notes_master).chain(&self.handout_master);
        self.slides.iter().chain(masters.flat_map(|master| std::iter::once(&master.entry).chain(&master.layouts)))
    }

    /// The slides that are others than those at the same places of another state of the document.
    pub(crate) fn changed_slides(&self, before: &Self) -> Vec<SheetRef> {
        let both = self.slides.iter().zip(&before.slides).enumerate();
        both.filter(|(_, (own, other))| !Arc::ptr_eq(own, other)).map(|(index, _)| SheetRef::Slide(index)).collect()
    }

    /// Inserts a slide with the placeholders of a layout. Returns whether the layout is there.
    pub fn insert_slide(&mut self, index: usize, master: usize, layout: usize) -> bool {
        let Some(based_on) = self.layout(master, layout) else { return false };
        let mut sheet = Sheet::new(SheetKind::Slide, &self.free_uri(SheetKind::Slide));
        sheet.relate(rel::SLIDE_LAYOUT, &based_on.uri);
        for shape in &based_on.shapes {
            let Some(placeholder) = shape.placeholder.as_ref().filter(|placeholder| !placeholder.kind.is_footer())
            else {
                continue;
            };
            let mut own = placeholder.clone();
            own.has_custom_prompt = false;
            let empty = ferroui_drawingml::text::TextBody::new("");
            // The names of a layout have numbers; those of a slide follow its own shapes.
            let stem = shape.name.trim_end_matches(|character: char| character.is_ascii_digit() || character == ' ');
            sheet.add_shape(super::Shape::placeholder(own, empty), stem);
        }
        self.insert_sheet(index, sheet);
        true
    }

    /// Inserts a slide that has its part and its relationships already.
    pub(super) fn insert_sheet(&mut self, index: usize, sheet: Sheet) -> u32 {
        let id = free_id(self.slides.iter().map(|entry| entry.id), FIRST_SLIDE_ID..FIRST_MASTER_ID);
        let index = index.min(self.slides.len());
        self.slides.insert(index, SheetEntry::changed(id, Arc::new(sheet)));
        id
    }

    /// Gives a slide another identifier, when no slide has it.
    pub(super) fn set_slide_id(&mut self, index: usize, id: u32) {
        let Some(old) = self.slide_id(index).filter(|_| self.index_of(id).is_none()) else { return };
        let sheet = self.slide(index);
        self.slides[index] = SheetEntry::changed(id, sheet);
        let mut sections = self.sections();
        if !sections.is_empty() {
            let all = sections.iter_mut().flat_map(|section| &mut section.slides);
            all.filter(|slide| **slide == old).for_each(|slide| *slide = id);
            self.set_sections(&sections);
        }
    }

    /// Inserts a copy of a slide behind it, and returns its index.
    pub fn duplicate_slide(&mut self, index: usize) -> Option<usize> {
        self.copy_of_slide(index)
    }

    /// Removes slides.
    pub fn delete_slides(&mut self, slides: &[usize]) {
        let mut index = 0;
        let (mut removed, mut gone) = (Vec::new(), Vec::new());
        self.slides.retain(|entry| {
            let is_kept = !slides.contains(&index);
            index += 1;
            if !is_kept {
                removed.push(entry.id);
                gone.push(Arc::clone(&entry.uri));
            }
            is_kept
        });
        if removed.is_empty() {
            return;
        }
        let mut sections = self.sections();
        if !sections.is_empty() {
            sections.iter_mut().for_each(|section| section.slides.retain(|id| !removed.contains(id)));
            self.set_sections(&sections);
        }
        let uris: Vec<Arc<str>> = self.slides.iter().map(|entry| Arc::clone(&entry.uri)).collect();
        let mut shows = self.custom_shows();
        if !shows.is_empty() {
            shows.iter_mut().for_each(|show| show.slides.retain(|uri| uris.iter().any(|known| **known == **uri)));
            self.set_custom_shows(&shows);
        }
        self.forget_dead_zooms();
        self.forget_links_to(&gone);
    }

    /// Makes links to slides that are gone do nothing, on slides, layouts and masters.
    fn forget_links_to(&mut self, gone: &[Arc<str>]) {
        let mut sheets: Vec<SheetRef> = (0..self.slides.len()).map(SheetRef::Slide).collect();
        for (index, master) in self.masters.iter().enumerate() {
            sheets.push(SheetRef::Master(index));
            sheets.extend((0..master.layouts.len()).map(|layout| SheetRef::Layout(index, layout)));
        }
        for view in sheets {
            let entry = match view {
                SheetRef::Master(index) => &self.masters[index].entry,
                SheetRef::Layout(index, layout) => &self.masters[index].layouts[layout],
                SheetRef::Slide(index) => &self.slides[index],
                _ => continue,
            };
            let known = entry.sheet.get().map(|sheet| Arc::clone(&sheet.relationships));
            let dead: Vec<SmallStr> = known
                .as_deref()
                .unwrap_or_else(|| self.package.rels(&entry.uri))
                .iter()
                .filter(|relationship| &*relationship.rel_type == rel::SLIDE)
                .filter(|relationship| {
                    let target = resolve_target(&entry.uri, &relationship.target);
                    gone.iter().any(|gone| gone.eq_ignore_ascii_case(&target))
                })
                .map(|relationship| relationship.id.clone())
                .collect();
            if dead.is_empty() {
                continue;
            }
            self.change_sheet(view, |sheet| {
                super::import::forget_links(sheet, &|id| dead.iter().any(|dead| *dead == *id));
                Arc::make_mut(&mut sheet.relationships).retain(|relationship| !dead.contains(&relationship.id));
            });
        }
    }

    /// The looks of a slide, to see later whether they are still the same.
    pub(crate) fn look_of(&self, slide: usize) -> Option<SlideLook> {
        let slide = Arc::clone(self.slides.get(slide)?);
        Some(SlideLook { slide, masters: self.masters.clone(), size: self.slide_size() })
    }

    /// Whether a slide looks as it does in the file.
    pub(crate) fn is_as_in_file(&self, slide: usize) -> bool {
        let is_master_changed = |master: &Arc<Master>| {
            master.is_theme_changed || master.entry.is_changed || master.layouts.iter().any(|layout| layout.is_changed)
        };
        self.slides.get(slide).is_some_and(|entry| !entry.is_changed) && !self.masters.iter().any(is_master_changed)
    }

    /// The slides that lead to others by links or zooms. Those that nobody asked for yet are not read
    /// for it.
    pub(crate) fn slides_with_links(&self) -> Vec<usize> {
        let is_link = |relationship: &ferroui_openxml::Relationship| &*relationship.rel_type == rel::SLIDE;
        let has_links = |entry: &Arc<SheetEntry>| match entry.sheet.get() {
            Some(sheet) => sheet.relationships.iter().any(is_link),
            None => self.package.rels(&entry.uri).iter().any(is_link),
        };
        (0..self.slides.len()).filter(|index| has_links(&self.slides[*index])).collect()
    }

    /// The slides that a zoom leads to, in their order. Hidden ones of a section are left out, unless
    /// there are no others.
    pub fn slides_of_zoom(&self, target: &ZoomTarget) -> Vec<usize> {
        let id = match target {
            ZoomTarget::Slide(id) => return self.index_of(*id).into_iter().collect(),
            ZoomTarget::Section(id) => id,
        };
        let section = self.sections().into_iter().find(|section| section.id.eq_ignore_ascii_case(id));
        let ids = section.map(|section| section.slides).unwrap_or_default();
        let mut slides: Vec<usize> = ids.iter().filter_map(|id| self.index_of(*id)).collect();
        let is_seen = |index: &usize| !self.slide(*index).is_hidden();
        if slides.iter().any(is_seen) {
            slides.retain(is_seen);
        }
        slides
    }

    /// Makes zooms of slides and sections that are gone pictures.
    pub(crate) fn forget_dead_zooms(&mut self) {
        let sections = self.sections();
        let ids: FxHashSet<u32> = self.slides.iter().map(|entry| entry.id).collect();
        let is_dead = |zoom: &Zoom| match &zoom.target {
            ZoomTarget::Slide(id) => !ids.contains(id),
            ZoomTarget::Section(id) => !sections.iter().any(|section| section.id.eq_ignore_ascii_case(id)),
        };
        for index in self.slides_with_links() {
            let mut dead = Vec::new();
            self.slide(index).visit(&mut |shape| {
                if shape.zoom.as_deref().is_some_and(is_dead) {
                    dead.push(shape.id);
                }
            });
            if !dead.is_empty() {
                self.change_slide(index, |sheet| {
                    for id in dead {
                        sheet.change_shape(id, super::Shape::forget_zooms);
                    }
                });
            }
        }
    }

    /// Moves slides, in the order they have, in front of the one that is at `to` now. Returns their
    /// new indices.
    pub fn move_slides(&mut self, slides: &[usize], to: usize) -> std::ops::Range<usize> {
        let to = to.min(self.slides.len());
        let is_moved = |index: usize| slides.contains(&index);
        let before = (0..to).filter(|index| !is_moved(*index)).count();
        let (mut moved, mut rest) = (Vec::new(), Vec::new());
        for (index, entry) in std::mem::take(&mut self.slides).into_iter().enumerate() {
            if is_moved(index) { &mut moved } else { &mut rest }.push(entry);
        }
        let range = before..before + moved.len();
        rest.splice(before..before, moved.iter().cloned());
        self.slides = rest;
        // They get into the section of the slide in front of them.
        let neighbor = range.start.checked_sub(1).or(Some(range.end).filter(|index| *index < self.slides.len()));
        if let Some((neighbor, section)) = neighbor.and_then(|index| Some((index, self.section_of(index)?))) {
            let mut after = self.slide_id(neighbor).filter(|_| neighbor < range.start);
            for entry in &moved {
                self.put_in_section(entry.id, section, after);
                after = Some(entry.id);
            }
        }
        range
    }

    pub fn master_count(&self) -> usize {
        self.masters.len()
    }

    pub fn master(&self, index: usize) -> Option<Arc<Sheet>> {
        Some(self.masters.get(index)?.entry.get(&self.package))
    }

    pub fn layout_count(&self, master: usize) -> usize {
        self.masters.get(master).map_or(0, |master| master.layouts.len())
    }

    /// The masters, each with its layouts after it.
    pub fn master_views(&self) -> Vec<SheetRef> {
        let layouts = |master| (0..self.layout_count(master)).map(move |index| SheetRef::Layout(master, index));
        (0..self.master_count())
            .flat_map(|master| std::iter::once(SheetRef::Master(master)).chain(layouts(master)))
            .collect()
    }

    pub fn layout(&self, master: usize, index: usize) -> Option<Arc<Sheet>> {
        Some(self.masters.get(master)?.layouts.get(index)?.get(&self.package))
    }

    /// The theme of a master.
    pub fn theme(&self, master: usize) -> Arc<Theme> {
        self.masters.get(master).map(|master| master.theme(&self.package)).unwrap_or_default()
    }

    pub fn change_master(&mut self, index: usize, change: impl FnOnce(&mut Sheet)) {
        let Some(master) = self.masters.get_mut(index) else { return };
        let mut sheet = master.entry.get(&self.package);
        change(Arc::make_mut(&mut sheet));
        let master = Arc::make_mut(master);
        master.entry = SheetEntry::changed(master.entry.id, sheet);
    }

    pub fn change_layout(&mut self, master: usize, index: usize, change: impl FnOnce(&mut Sheet)) {
        let Some(master) = self.masters.get_mut(master) else { return };
        let Some(mut sheet) = master.layouts.get(index).map(|entry| entry.get(&self.package)) else { return };
        change(Arc::make_mut(&mut sheet));
        let entry = &mut Arc::make_mut(master).layouts[index];
        *entry = SheetEntry::changed(entry.id, sheet);
    }

    pub fn change_theme(&mut self, master: usize, change: impl FnOnce(&mut Theme)) {
        let Some(master) = self.masters.get_mut(master) else { return };
        let mut theme = master.theme(&self.package);
        change(Arc::make_mut(&mut theme));
        let master = Arc::make_mut(master);
        (master.theme, master.is_theme_changed) = (OnceLock::from(theme), true);
    }

    /// Adds a layout to a master, as a copy of another one. Returns its index.
    pub fn duplicate_layout(&mut self, master: usize, index: usize) -> Option<usize> {
        let mut sheet = Sheet::clone(&*self.layout(master, index)?);
        rebase(&mut sheet, &self.free_uri(SheetKind::Layout));
        sheet.name = free_name(&sheet.name, &self.layout_names(master));
        self.add_layout(master, index + 1, sheet).then_some(index + 1)
    }

    /// Puts a layout among those of a master, which its relationships name already.
    pub(super) fn add_layout(&mut self, master: usize, index: usize, sheet: Sheet) -> bool {
        let id = self.free_master_id();
        let Some(master) = self.masters.get_mut(master) else { return false };
        let layouts = &mut Arc::make_mut(master).layouts;
        layouts.insert(index.min(layouts.len()), SheetEntry::changed(id, Arc::new(sheet)));
        true
    }

    pub(super) fn layout_names(&self, master: usize) -> Vec<String> {
        (0..self.layout_count(master)).filter_map(|index| Some(self.layout(master, index)?.name.clone())).collect()
    }

    /// Removes a master with its layouts that no slide uses. The last one stays. Returns whether it
    /// was removed.
    pub fn delete_master(&mut self, index: usize) -> bool {
        let is_used = || self.slides().any(|slide| self.layout_of(&slide).is_some_and(|(master, _)| master == index));
        if self.masters.len() < 2 || index >= self.masters.len() || is_used() {
            return false;
        }
        self.masters.remove(index);
        true
    }

    /// Whether the slides of a presentation use a master or a layout.
    pub fn is_used(&self, view: SheetRef) -> bool {
        self.slides().any(|slide| match (self.layout_of(&slide), view) {
            (Some((master, _)), SheetRef::Master(index)) => master == index,
            (Some(used), SheetRef::Layout(master, layout)) => used == (master, layout),
            _ => false,
        })
    }

    /// Removes a layout that no slide uses. Returns whether it was removed.
    pub fn delete_layout(&mut self, master: usize, index: usize) -> bool {
        let Some(layout) = self.masters.get(master).and_then(|master| master.layouts.get(index)).cloned() else {
            return false;
        };
        let is_used = |sheet: Arc<Sheet>| {
            sheet.related(rel::SLIDE_LAYOUT).is_some_and(|uri| uri.eq_ignore_ascii_case(&layout.uri))
        };
        if self.slides().any(is_used) {
            return false;
        }
        Arc::make_mut(&mut self.masters[master]).layouts.remove(index);
        true
    }

    /// Moves a layout to another place among those of its master. Returns whether both places exist.
    pub fn move_layout(&mut self, master: usize, from: usize, to: usize) -> bool {
        let count = self.layout_count(master);
        if from >= count || to >= count {
            return false;
        }
        if from != to {
            let layouts = &mut Arc::make_mut(&mut self.masters[master]).layouts;
            let layout = layouts.remove(from);
            layouts.insert(to, layout);
        }
        true
    }

    pub(super) fn free_master_id(&self) -> u32 {
        free_id(self.entries().map(|entry| entry.id), FIRST_MASTER_ID..u32::MAX)
    }

    /// The master and the layout of a slide.
    pub fn layout_of(&self, slide: &Sheet) -> Option<(usize, usize)> {
        let uri = slide.related(rel::SLIDE_LAYOUT)?;
        self.masters.iter().enumerate().find_map(|(master, entry)| {
            let layout = entry.layouts.iter().position(|layout| layout.uri.eq_ignore_ascii_case(&uri))?;
            Some((master, layout))
        })
    }

    /// Gives a slide another layout. Its placeholders move to those of the new layout that are for
    /// the same; empty ones without such a place are removed, and missing ones are added.
    pub fn set_layout(&mut self, slide: usize, master: usize, layout: usize) {
        let Some(based_on) = self.layout(master, layout) else { return };
        self.change_slide(slide, |sheet| {
            Arc::make_mut(&mut sheet.relationships).retain(|relationship| &*relationship.rel_type != rel::SLIDE_LAYOUT);
            sheet.relate(rel::SLIDE_LAYOUT, &based_on.uri);
            super::placeholder::change_layout(sheet, &based_on, true);
        });
    }

    /// Everything a sheet takes from others: its layout, its master, its theme and its colors.
    pub fn context(&self, sheet: &Arc<Sheet>) -> SheetContext {
        let (master, layout) = match sheet.kind {
            SheetKind::Slide => {
                let found = self.layout_of(sheet);
                let master = found.and_then(|(master, _)| self.masters.get(master)).or_else(|| self.masters.first());
                let layout = found.and_then(|(_, layout)| master?.layouts.get(layout));
                (master, layout.map(|layout| layout.get(&self.package)))
            }
            SheetKind::Layout => {
                let of = |master: &&Arc<Master>| master.layouts.iter().any(|layout| layout.uri == sheet.uri);
                (self.masters.iter().find(of).or_else(|| self.masters.first()), None)
            }
            SheetKind::Master => (self.masters.iter().find(|master| master.entry.uri == sheet.uri), None),
            SheetKind::Notes | SheetKind::NotesMaster => (self.notes_master.as_ref(), None),
            SheetKind::HandoutMaster => (self.handout_master.as_ref(), None),
        };
        // A page of notes without a master looks as it does with the one that it gets.
        let without = sheet.kind == SheetKind::Notes && master.is_none();
        let of_theme = master.or_else(|| self.masters.first().filter(|_| without));
        let mut theme = of_theme.map(|master| master.theme(&self.package)).unwrap_or_default();
        let theme_uri = of_theme.map(|master| Arc::clone(&master.theme_uri)).unwrap_or_default();
        for sheet in [layout.as_ref(), Some(sheet)].into_iter().flatten() {
            let over = sheet.related(rel::THEME_OVERRIDE).and_then(|uri| self.package.part(&uri)?.element().ok());
            if let Some(over) = over {
                theme = Arc::new(theme.with_override(&over));
            }
        }
        let master = master
            .filter(|_| !matches!(sheet.kind, SheetKind::Master | SheetKind::NotesMaster | SheetKind::HandoutMaster));
        let master = master.map(|master| master.entry.get(&self.package));
        let master = master.or_else(|| without.then(|| self.usual_notes_master()));
        let colors = sheet
            .colors
            .clone()
            .or_else(|| layout.as_ref()?.colors.clone())
            .or_else(|| master.as_ref()?.colors.clone())
            .unwrap_or_default();
        SheetContext {
            sheet: Arc::clone(sheet),
            layout,
            master,
            theme,
            theme_uri,
            colors,
            table_styles: Arc::clone(&self.table_styles),
            package: Arc::clone(&self.package),
            default_text: Arc::clone(&self.default_text),
            sizes: [self.notes_size(), self.slide_size()],
        }
    }

    /// A sheet of the document. A slide without a page of notes gives an empty one.
    pub fn sheet(&self, sheet: SheetRef) -> Option<Arc<Sheet>> {
        match sheet {
            SheetRef::Slide(index) => Some(self.slides.get(index)?.get(&self.package)),
            SheetRef::Notes(index) => self.notes_sheet(index).or_else(|| {
                let slide = self.slides.get(index)?.get(&self.package);
                Some(Arc::new(self.new_notes(&slide)))
            }),
            SheetRef::Master(index) => self.master(index),
            SheetRef::Layout(master, index) => self.layout(master, index),
            SheetRef::NotesMaster => self.notes_master(),
            SheetRef::HandoutMaster => self.handout_master.as_ref().map(|master| master.entry.get(&self.package)),
        }
    }

    /// Changes a sheet of the document.
    pub fn change_sheet<T>(&mut self, sheet: SheetRef, change: impl FnOnce(&mut Sheet) -> T) -> Option<T> {
        let master = match sheet {
            SheetRef::Slide(index) => return self.change_slide(index, change),
            SheetRef::Notes(index) => return self.change_notes(index, change),
            SheetRef::Layout(master, index) => {
                let mut result = None;
                self.change_layout(master, index, |sheet| result = Some(change(sheet)));
                return result;
            }
            SheetRef::Master(index) => self.masters.get_mut(index),
            SheetRef::NotesMaster => self.notes_master.as_mut(),
            SheetRef::HandoutMaster => self.handout_master.as_mut(),
        };
        let entry = &mut Arc::make_mut(master?).entry;
        let mut sheet = Sheet::clone(&entry.get(&self.package));
        let result = change(&mut sheet);
        *entry = SheetEntry::changed(entry.id, Arc::new(sheet));
        Some(result)
    }

    /// The size of a sheet in EMU: pages of notes and handouts have another one than slides.
    pub fn sheet_size(&self, sheet: SheetRef) -> (i64, i64) {
        match sheet {
            SheetRef::Notes(_) | SheetRef::NotesMaster | SheetRef::HandoutMaster => self.notes_size(),
            _ => self.slide_size(),
        }
    }

    /// The page of notes of a slide.
    pub fn notes_sheet(&self, index: usize) -> Option<Arc<Sheet>> {
        let uri = self.slides.get(index)?.get(&self.package).related(rel::NOTES_SLIDE)?;
        Sheet::read(&self.package, &uri, SheetKind::Notes).ok().map(Arc::new)
    }

    pub fn notes_master(&self) -> Option<Arc<Sheet>> {
        self.notes_master.as_ref().map(|master| master.entry.get(&self.package))
    }

    /// The master that pages of notes get in a document without one.
    fn usual_notes_master(&self) -> Arc<Sheet> {
        Arc::new(super::template::notes_master("", self.notes_size(), self.slide_size()))
    }

    /// The notes of a slide.
    pub fn notes(&self, index: usize) -> Option<ferroui_drawingml::text::TextBody> {
        let sheet = self.notes_sheet(index)?;
        let body = sheet.shapes.iter().find(|shape| is_notes_body(shape))?.text.clone()?;
        Some(ferroui_drawingml::text::TextBody::clone(&body))
    }

    fn new_notes(&self, slide: &Sheet) -> Sheet {
        let mut sheet = super::template::notes_page(&self.free_uri(SheetKind::Notes));
        sheet.relate(rel::SLIDE, &slide.uri);
        if let Some(master) = &self.notes_master {
            sheet.relate(rel::NOTES_MASTER, &master.entry.uri);
        }
        sheet.take_corners(&self.notes_master().unwrap_or_else(|| self.usual_notes_master()));
        sheet
    }

    /// Changes the page of notes of a slide, which gets one when it has none.
    fn change_notes<T>(&mut self, index: usize, change: impl FnOnce(&mut Sheet) -> T) -> Option<T> {
        let slide = self.slides.get(index)?.get(&self.package);
        let mut sheet = match self.notes_sheet(index) {
            Some(sheet) => Sheet::clone(&sheet),
            None => {
                self.ensure_notes_master();
                let sheet = self.new_notes(&slide);
                self.change_slide(index, |slide| slide.relate(rel::NOTES_SLIDE, &sheet.uri));
                sheet
            }
        };
        let result = change(&mut sheet);
        self.put_part(&sheet);
        Some(result)
    }

    /// Sets the notes of a slide, which gets a page for them when it has none.
    pub fn set_notes(&mut self, index: usize, text: &ferroui_drawingml::text::TextBody) {
        self.change_notes(index, |sheet| {
            let id = sheet.shapes.iter().find(|shape| is_notes_body(shape)).map(|shape| shape.id);
            match id {
                Some(id) => {
                    sheet.change_shape(id, |shape| shape.text = Some(Arc::new(text.clone())));
                }
                None => {
                    let place = super::Placeholder::new(super::PlaceholderKind::Body, 1);
                    sheet.add_shape(super::Shape::placeholder(place, text.clone()), "Notes Placeholder");
                }
            }
        });
    }

    /// Gives a slide a page of notes when it has none.
    pub fn ensure_notes(&mut self, index: usize) {
        if self.notes_sheet(index).is_none() {
            self.change_notes(index, |_| {});
        }
    }

    /// Adds a master for pages of notes when the document has none.
    pub fn ensure_notes_master(&mut self) {
        if self.notes_master.is_some() {
            return;
        }
        let uri = self.free_uri(SheetKind::NotesMaster);
        let (theme_uri, theme) = self.add_theme();
        let mut sheet = super::template::notes_master(&uri, self.notes_size(), self.slide_size());
        sheet.relate(rel::THEME, &theme_uri);
        self.notes_master = Some(Arc::new(Master::new(0, sheet, &theme_uri, theme)));
    }

    /// Writes a sheet that the document does not hold, such as a page of notes, to the package.
    fn put_part(&mut self, sheet: &Sheet) {
        let package = Arc::make_mut(&mut self.package);
        package.add_part(&sheet.uri, sheet.kind.content_type(), sheet.write().to_part());
        *package.rels_mut(&sheet.uri) = Relationships::clone(&sheet.relationships);
    }

    /// Adds a file to the document, such as a picture, and returns the name of its part. A file that
    /// is there already is not added again.
    pub fn add_media(&mut self, data: impl Into<Arc<[u8]>>, extension: &str, content_type: &str) -> String {
        let data = data.into();
        let same = self.package.parts().iter().find(|part| {
            part.uri().starts_with("/ppt/media/")
                && part.size() == data.len() as u64
                && part.data().is_ok_and(|known| *known == *data)
        });
        if let Some(part) = same {
            return part.uri().to_owned();
        }
        let stem = if content_type.starts_with("image/") { "/ppt/media/image" } else { "/ppt/media/media" };
        let uri = self.package.free_uri(stem, extension);
        Arc::make_mut(&mut self.package).add_part(&uri, content_type, data);
        self.added.push(uri.as_str().into());
        uri
    }

    /// Adds a part with an embedded file. Returns its URI.
    pub(super) fn add_embedding(&mut self, stem: &str, extension: &str, content_type: &str, data: Arc<[u8]>) -> String {
        let uri = self.package.free_uri(&format!("/ppt/embeddings/{stem}"), extension);
        Arc::make_mut(&mut self.package).add_part(&uri, content_type, data);
        self.added.push(uri.as_str().into());
        uri
    }

    /// Replaces what is in a part with a content type. Returns whether there is one.
    pub(crate) fn replace_part(&mut self, uri: &str, content_type: &str, data: &Arc<[u8]>) -> bool {
        let is_it = self.package.part(uri).is_some_and(|part| part.content_type() == content_type);
        if is_it {
            Arc::make_mut(&mut self.package).add_part(uri, content_type, Arc::clone(data));
        }
        is_it
    }

    /// How many relationships of sheets and of other parts lead to a part.
    pub fn uses_of_part(&self, uri: &str) -> usize {
        let count = |source: &str, relationships: &Relationships| {
            let leads = |known: &&ferroui_openxml::Relationship| {
                !known.external && resolve_target(source, &known.target).eq_ignore_ascii_case(uri)
            };
            relationships.iter().filter(leads).count()
        };
        let changed: Vec<&Arc<SheetEntry>> = self.entries().filter(|entry| entry.is_changed).collect();
        let is_changed = |uri: &str| changed.iter().any(|entry| entry.uri.eq_ignore_ascii_case(uri));
        let others = self.package.parts().iter().map(|part| part.uri()).filter(|uri| !is_changed(uri));
        others.map(|source| count(source, self.package.rels(source))).sum::<usize>()
            + changed.iter().map(|entry| count(&entry.uri, &entry.get(&self.package).relationships)).sum::<usize>()
    }

    /// Adds a part with its relationships, or replaces one.
    pub fn add_part(&mut self, uri: &str, content_type: &str, data: Vec<u8>, relationships: Option<Relationships>) {
        let package = Arc::make_mut(&mut self.package);
        if package.part(uri).is_none() {
            self.added.push(uri.into());
        }
        package.add_part(uri, content_type, data);
        if let Some(relationships) = relationships {
            *package.rels_mut(uri) = relationships;
        }
    }

    /// The sections, which are the chapters of the presentation.
    pub fn sections(&self) -> Vec<Section> {
        let extensions = self.root.child_local("extLst");
        let list = extensions.and_then(|extensions| ferroui_drawingml::xml::extension(extensions, SECTIONS));
        list.into_iter()
            .flat_map(Element::elements)
            .filter(|section| section.local == "section")
            .map(Section::read)
            .collect()
    }

    pub fn set_sections(&mut self, sections: &[Section]) {
        let list = Element::new(Ns::P14, "sectionLst").with_children(sections.iter().map(Section::write));
        self.set_extension(SECTIONS, (!sections.is_empty()).then_some(list));
    }

    /// The guides of the slides.
    pub fn guides(&self) -> Vec<Guide> {
        let extensions = self.root.child_local("extLst");
        let list = extensions.and_then(|extensions| ferroui_drawingml::xml::extension(extensions, GUIDES));
        list.into_iter().flat_map(Element::elements).filter_map(Guide::read).collect()
    }

    pub fn set_guides(&mut self, guides: &[Guide]) {
        let items = guides.iter().enumerate().map(|(index, guide)| guide.write(index + 1));
        let list = Element::new(Ns::P15, "sldGuideLst").with_children(items);
        self.set_extension(GUIDES, (!guides.is_empty()).then_some(list));
    }

    fn set_extension(&mut self, uri: &str, content: Option<Element>) {
        let root = self.root_mut();
        let mut extensions = root.child_local("extLst").cloned().unwrap_or_else(|| Element::new(Ns::P, "extLst"));
        extensions.children.retain(|node| {
            !matches!(node, ferroui_openxml::xml::Node::Element(extension) if extension.attr("uri") == Some(uri))
        });
        if let Some(content) = content {
            extensions.push(Element::new(Ns::P, "ext").with_attr("uri", uri).with_child(content));
        }
        let is_empty = extensions.elements().next().is_none();
        set_child(root, &ORDER, &["extLst"], (!is_empty).then_some(extensions));
    }

    /// The index of the section a slide is in.
    pub fn section_of(&self, slide: usize) -> Option<usize> {
        let id = self.slide_id(slide)?;
        self.sections().iter().position(|section| section.slides.contains(&id))
    }

    /// Begins a section with a slide. What is in front of it when there were no sections gets one too.
    /// Returns the identifier of the section.
    pub(crate) fn add_section(&mut self, slide: usize, name: &str, salt: impl Hash) -> Option<SmallStr> {
        let all: Vec<u32> = self.slides.iter().map(|entry| entry.id).collect();
        let at = self.slide_id(slide)?;
        let guid = |number: u32| SmallStr::new(&super::new_guid((&salt, number)));
        let mut sections = self.sections();
        if sections.is_empty() {
            sections.push(Section { name: "Default Section".into(), id: guid(2), slides: all });
        }
        let index = sections.iter().position(|section| section.slides.contains(&at))?;
        let place = sections[index].slides.iter().position(|id| *id == at).unwrap_or(0);
        let rest = sections[index].slides.split_off(place);
        let id = guid(1);
        sections.insert(index + 1, Section { name: name.to_owned(), id: id.clone(), slides: rest });
        if sections[index].slides.is_empty() && sections[index].name == "Default Section" {
            sections.remove(index);
        }
        self.set_sections(&sections);
        Some(id)
    }

    /// Adds a section without slides at a place in the list of sections. The first section of all gets
    /// all slides.
    pub fn insert_section(&mut self, at: usize, name: &str) {
        let mut sections = self.sections();
        let slides = match sections.is_empty() {
            true => self.slides.iter().map(|entry| entry.id).collect(),
            false => Vec::new(),
        };
        let id = SmallStr::new(&super::new_guid((name, sections.len(), at)));
        sections.insert(at.min(sections.len()), Section { name: name.to_owned(), id, slides });
        self.set_sections(&sections);
    }

    /// Inserts a slide, which comes into the section of the slide before it.
    pub fn add_slide(&mut self, at: usize, master: usize, layout: usize) -> bool {
        let has_sections = !self.sections().is_empty();
        let section = at.checked_sub(1).and_then(|index| self.section_of(index));
        if !self.insert_slide(at, master, layout) {
            return false;
        }
        if let Some(id) = self.slide_id(at).filter(|_| has_sections) {
            let before = at.checked_sub(1).and_then(|index| self.slide_id(index));
            self.put_in_section(id, section.unwrap_or(0), before);
        }
        true
    }

    /// Puts slides at the start of a section. They must be where the section begins.
    pub fn move_to_section(&mut self, slides: &[u32], section: usize) {
        for id in slides.iter().rev() {
            self.put_in_section(*id, section, None);
        }
    }

    /// Puts a slide into a section, behind another one of it or at its start.
    pub(crate) fn put_in_section(&mut self, id: u32, section: usize, after: Option<u32>) {
        let mut sections = self.sections();
        sections.iter_mut().for_each(|section| section.slides.retain(|slide| *slide != id));
        let Some(section) = sections.get_mut(section) else { return };
        let index = after.and_then(|after| section.slides.iter().position(|slide| *slide == after));
        section.slides.insert(index.map_or(0, |index| index + 1), id);
        self.set_sections(&sections);
    }

    /// The shows with a choice of the slides.
    pub fn custom_shows(&self) -> Vec<CustomShow> {
        let shows = self.root.child_local("custShowLst").into_iter().flat_map(Element::elements);
        let resolve = |id: &str| self.package.resolve(&self.uri, id);
        shows.map(|show| CustomShow::read(show, &resolve)).collect()
    }

    pub fn set_custom_shows(&mut self, shows: &[CustomShow]) {
        let uri = Arc::clone(&self.uri);
        let relationships = Arc::make_mut(&mut self.package).rels_mut(&uri);
        let mut relate = |target: &str| {
            let known = relationships.iter().find(|item| {
                &*item.rel_type == rel::SLIDE && resolve_target(&uri, &item.target).eq_ignore_ascii_case(target)
            });
            match known.map(|item| item.id.clone()) {
                Some(id) => id,
                None => relationships.add(rel::SLIDE, &ferroui_openxml::relative_target(&uri, target), false),
            }
        };
        let list = Element::new(Ns::P, "custShowLst").with_children(shows.iter().map(|show| show.write(&mut relate)));
        set_child(self.root_mut(), &ORDER, &["custShowLst"], (!shows.is_empty()).then_some(list));
    }

    /// How the show runs (`p:showPr`): in a loop, with narration and so on.
    pub fn show_properties(&self) -> Option<Element> {
        let uri = self.package.related(&self.uri, rel::PRESENTATION_PROPERTIES)?;
        self.package.part(&uri)?.element().ok()?.child_local("showPr").cloned()
    }

    /// Changes how the show runs.
    pub fn set_show_properties(&mut self, properties: Option<Element>) {
        let package = Arc::make_mut(&mut self.package);
        let known = package.related(&self.uri, rel::PRESENTATION_PROPERTIES);
        let uri = known.unwrap_or_else(|| {
            let uri = package.free_uri("/ppt/presProps", "xml");
            let empty = Element::new(Ns::P, "presentationPr").with_declaration(Ns::A).with_declaration(Ns::R);
            package.add_related(
                &self.uri,
                rel::PRESENTATION_PROPERTIES,
                &uri,
                ct::PRESENTATION_PROPERTIES,
                empty.to_part(),
            );
            uri
        });
        let Some(mut root) = package.part(&uri).and_then(|part| part.element().ok()) else { return };
        set_child(&mut root, &["prnPr", "showPr", "clrMru", "extLst"], &["showPr"], properties);
        package.add_part(&uri, ct::PRESENTATION_PROPERTIES, root.to_part());
    }

    /// The document as a package, with every change in it. Parts that nothing leads to any more are
    /// left out.
    pub fn to_package(&self) -> Package {
        let mut package = Package::clone(&self.package);
        let before = reachable(&package);
        for entry in self.entries().filter(|entry| entry.is_changed) {
            write_sheet(&mut package, &entry.get(&self.package));
        }
        for master in self.masters.iter().chain(&self.notes_master).chain(&self.handout_master) {
            if master.is_theme_changed {
                package.add_part(&master.theme_uri, ct::THEME, master.theme(&self.package).element().to_part());
            }
        }
        for master in &self.masters {
            write_layout_list(&mut package, master);
        }
        // The properties hold the count of slides, which viewers of files show.
        if let Ok(mut properties) = ExtendedProperties::read(&package) {
            let slides = self.slides.len().to_string();
            if properties.get("Slides").is_some_and(|count| count != slides) {
                properties.set("Slides", slides);
                properties.write(&mut package);
            }
        }
        if self.are_properties_changed {
            self.properties.write(&mut package);
        }
        if self.are_table_styles_changed {
            let uri = package.related(&self.uri, rel::TABLE_STYLES).unwrap_or_else(|| "/ppt/tableStyles.xml".into());
            let data = self.table_styles.write().to_part();
            package.add_related(&self.uri, rel::TABLE_STYLES, &uri, ct::TABLE_STYLES, data);
        }
        self.write_root(&mut package);
        let after = reachable(&package);
        let added = self.added.iter().map(|uri| uri.to_ascii_lowercase());
        let gone: Vec<String> = before.into_iter().chain(added).filter(|uri| !after.contains(uri)).collect();
        for uri in gone {
            package.remove_part(&uri);
        }
        package
    }

    fn write_root(&self, package: &mut Package) {
        let mut root = Element::clone(&self.root);
        let relationships = package.rels_mut(&self.uri);
        let old = Relationships::clone(relationships);
        let target = |relationship: &ferroui_openxml::Relationship| resolve_target(&self.uri, &relationship.target);
        let has = |kind: &str, uri: &str| match kind {
            rel::SLIDE => self.slides.iter().any(|entry| entry.uri.eq_ignore_ascii_case(uri)),
            rel::SLIDE_MASTER => self.masters.iter().any(|master| master.entry.uri.eq_ignore_ascii_case(uri)),
            _ => true,
        };
        relationships.retain(|relationship| has(&relationship.rel_type, &target(relationship)));
        let mut list = |name: &str, item: &str, entries: Vec<&Arc<SheetEntry>>, has_id: bool| {
            let mut element = Element::new(Ns::P, name);
            for entry in entries {
                let kind = entry.kind.relationship();
                let known = relationships
                    .iter()
                    .find(|relationship| {
                        relationship.rel_type == kind && target(relationship).eq_ignore_ascii_case(&entry.uri)
                    })
                    .map(|relationship| relationship.id.clone());
                let id = known.unwrap_or_else(|| {
                    relationships.add(kind, &ferroui_openxml::relative_target(&self.uri, &entry.uri), false)
                });
                let mut child = Element::new(Ns::P, item);
                child.put("id", (has_id && entry.id != 0).then_some(entry.id));
                element.push(child.with_attr_ns(Ns::R, "id", id));
            }
            let is_empty = element.elements().next().is_none();
            let element = (!is_empty).then_some(element);
            set_child(&mut root, &ORDER, &[name], element);
        };
        let masters = |master: &'_ Option<Arc<Master>>| master.as_ref().map(|master| Arc::clone(&master.entry));
        let (notes, handout) = (masters(&self.notes_master), masters(&self.handout_master));
        list("sldMasterIdLst", "sldMasterId", self.masters.iter().map(|master| &master.entry).collect(), true);
        list("notesMasterIdLst", "notesMasterId", notes.iter().collect(), false);
        list("handoutMasterIdLst", "handoutMasterId", handout.iter().collect(), false);
        list("sldIdLst", "sldId", self.slides.iter().collect(), true);
        let is_same = !self.is_root_changed
            && *relationships == old
            && self.package.part(&self.uri).and_then(|part| part.element().ok()).is_some_and(|saved| saved == root);
        if is_same {
            return;
        }
        if let Some(part) = package.part_mut(&self.uri) {
            part.set_data(root.to_part());
        }
    }

    /// Whether the presentation is written in the Strict form of ISO/IEC 29500, which the file that
    /// was opened decides.
    pub fn is_strict(&self) -> bool {
        self.is_strict
    }

    /// Chooses between the Strict form of the format and the usual one, which more programs can read.
    pub fn set_strict(&mut self, is_strict: bool) {
        self.is_strict = is_strict;
    }

    /// The file, encrypted when it has a [password](Self::password).
    pub fn save(&self) -> Result<Vec<u8>> {
        self.file_of(self.to_package())
    }

    /// Lets the presentation have the tags of a part, or none.
    pub(super) fn set_presentation_tags(&mut self, uri: Option<&str>) {
        let target = uri.map(|uri| ferroui_openxml::relative_target(&self.uri, uri));
        let relationships = Arc::make_mut(&mut self.package).rels_mut(&self.uri);
        let id = target.map(|target| relationships.get_or_add(rel::USER_DEFINED_TAGS, &target, false));
        super::tags::set_tags_in(self.root_mut(), &ORDER, id.as_deref());
    }

    /// Replaces the custom properties of the document.
    pub fn set_custom_properties(&mut self, properties: &CustomProperties) {
        properties.write(Arc::make_mut(&mut self.package));
    }

    /// The properties of the document that its application sets, such as the company.
    pub fn extended_properties(&self) -> ExtendedProperties {
        ExtendedProperties::read(&self.package).unwrap_or_default()
    }

    /// Replaces the properties that [`Self::extended_properties`] gives.
    pub fn set_extended_properties(&mut self, properties: &ExtendedProperties) {
        properties.write(Arc::make_mut(&mut self.package));
    }

    /// The custom properties of the document.
    pub fn custom_properties(&self) -> CustomProperties {
        CustomProperties::read(&self.package).unwrap_or_default()
    }

    /// Calls `change` for every slide, and for the layouts and masters when `with_masters` is set.
    /// Only the sheets that are changed are written again.
    pub fn change_all(&mut self, with_masters: bool, mut change: impl FnMut(&mut Sheet) -> bool) {
        let package = Arc::clone(&self.package);
        let mut entry = |entry: &mut Arc<SheetEntry>| {
            let mut sheet = Sheet::clone(&entry.get(&package));
            if change(&mut sheet) {
                *entry = SheetEntry::changed(entry.id, Arc::new(sheet));
            }
        };
        self.slides.iter_mut().for_each(&mut entry);
        if with_masters {
            for master in &mut self.masters {
                let master = Arc::make_mut(master);
                entry(&mut master.entry);
                master.layouts.iter_mut().for_each(&mut entry);
            }
        }
    }
}

fn is_notes_body(shape: &Arc<super::Shape>) -> bool {
    shape.placeholder.as_ref().is_some_and(|place| place.kind == super::PlaceholderKind::Body)
}

/// Gives a sheet another part. Its relationships are relative to the part, and written anew.
pub(super) fn rebase(sheet: &mut Sheet, uri: &str) {
    let old = Arc::clone(&sheet.uri);
    let mut relationships = Relationships::default();
    for relationship in &*sheet.relationships {
        let mut relationship = relationship.clone();
        if !relationship.external {
            let target = resolve_target(&old, &relationship.target);
            relationship.target = ferroui_openxml::relative_target(uri, &target).as_str().into();
        }
        relationships.insert(relationship);
    }
    (sheet.relationships, sheet.uri) = (Arc::new(relationships), uri.into());
}

/// The relationships that an element of the sheet names.
const NAMED: [&str; 13] = [
    rel::IMAGE,
    rel::CHART,
    rel::EXTENDED_CHART,
    rel::HYPERLINK,
    rel::VIDEO,
    rel::AUDIO,
    rel::MEDIA,
    rel::EMBEDDED_OBJECT,
    rel::EMBEDDED_PACKAGE,
    rel::DIAGRAM_DATA,
    rel::DIAGRAM_LAYOUT_DEFINITION,
    rel::DIAGRAM_STYLE,
    rel::DIAGRAM_COLORS,
];

fn write_sheet(package: &mut Package, sheet: &Sheet) {
    let element = sheet.write();
    let mut used = FxHashSet::default();
    element.visit(&mut |element| {
        used.extend(element.attributes.iter().filter(|known| known.ns == Ns::R).map(|known| known.value.clone()));
    });
    let mut relationships = Relationships::clone(&sheet.relationships);
    // What was deleted does not stay in the file. Other relationships say something on their own.
    let mut drawings = Vec::new();
    sheet.visit(&mut |shape| drawings.extend(shape.diagram().and_then(|frame| frame.images.clone())));
    relationships.retain(|known| match &*known.rel_type {
        // The data of a diagram names its drawing, and not the sheet.
        rel::DIAGRAM_PERSIST_LAYOUT => {
            let uri = resolve_target(&sheet.uri, &known.target);
            drawings.iter().any(|drawing| drawing.eq_ignore_ascii_case(&uri))
        }
        kind => used.contains(&known.id) || !NAMED.contains(&kind),
    });
    package.add_part(&sheet.uri, sheet.kind.content_type(), element.to_part());
    *package.rels_mut(&sheet.uri) = relationships;
}

/// A number of a range that no sheet has: the one after the highest, when there is one.
fn free_id(used: impl Iterator<Item = u32>, range: std::ops::Range<u32>) -> u32 {
    let used: FxHashSet<u32> = used.filter(|id| range.contains(id)).collect();
    let next = used.iter().max().map_or(range.start, |id| id + 1);
    if range.contains(&next) {
        return next;
    }
    range.into_iter().find(|id| !used.contains(id)).unwrap_or(next)
}

/// Writes the list of the layouts to a master, when it is not the same as in the file.
fn write_layout_list(package: &mut Package, master: &Master) {
    let Some(mut sheet) = Sheet::read(package, &master.entry.uri, SheetKind::Master).ok() else { return };
    let mut list = Element::new(Ns::P, "sldLayoutIdLst");
    for layout in &master.layouts {
        let id = sheet.relate(rel::SLIDE_LAYOUT, &layout.uri);
        let mut item = Element::new(Ns::P, "sldLayoutId");
        if layout.id != 0 {
            item = item.with_attr("id", layout.id.to_string());
        }
        list.push(item.with_attr_ns(Ns::R, "id", id));
    }
    let ids = |list: &Element| -> Vec<(String, String)> {
        let text = |value: Option<&str>| value.unwrap_or_default().to_owned();
        list.elements().map(|item| (text(item.attr("id")), text(item.attr_ns(Ns::R, "id")))).collect()
    };
    if sheet.child("sldLayoutIdLst").map(ids).unwrap_or_default() == ids(&list) {
        return;
    }
    let used: Vec<String> = ids(&list).into_iter().map(|(_, id)| id).collect();
    Arc::make_mut(&mut sheet.relationships).retain(|relationship| {
        &*relationship.rel_type != rel::SLIDE_LAYOUT || used.iter().any(|id| **id == *relationship.id)
    });
    sheet.set_child("sldLayoutIdLst", Some(list));
    write_sheet(package, &sheet);
}

/// A name that is not known yet: the name itself, or with a number before it.
pub(super) fn free_name(name: &str, known: &[String]) -> String {
    let is_free = |name: &str| known.iter().all(|other| other != name);
    if is_free(name) {
        return name.to_owned();
    }
    // The copy of a copy has one number, and not two.
    let stem = match name.split_once('_') {
        Some((number, stem)) if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) => stem,
        _ => name,
    };
    (1u32..).map(|number| format!("{number}_{stem}")).find(|name| is_free(name)).unwrap_or_default()
}

/// A package in the usual form of the format, which everything here is written for, and whether it had
/// the Strict one. One with damaged parts is taken as it is: both forms can be read.
fn usual_form(package: Package) -> (Package, bool) {
    if !package.is_strict() {
        return (package, false);
    }
    let mut usual = package.clone();
    match usual.set_strict(false) {
        Ok(()) => (usual, true),
        Err(_) => (package, true),
    }
}

/// The parts that the package leads to, in lower case.
fn reachable(package: &Package) -> FxHashSet<String> {
    let mut found = FxHashSet::default();
    let mut open = vec!["/".to_owned()];
    while let Some(source) = open.pop() {
        for relationship in package.rels(&source).iter().filter(|relationship| !relationship.external) {
            let target = resolve_target(&source, &relationship.target).to_ascii_lowercase();
            if found.insert(target.clone()) {
                open.push(target);
            }
        }
    }
    found
}
