//! The sheets of an old file as those of a new package: masters with their themes and layouts,
//! slides, and the pages of notes.

use super::art::{Chain, Drawing};
use super::file::{part_record, BinaryFile};
use super::layouts::{footer_of, Arrangement, MasterPlaces, OldLayout};
use super::look::fill;
use super::record::{kind, u16_at, u32_at, Record};
use super::shapes::{footer_index, placeholder, Base, LayoutPlace};
use super::source::{OldColors, Parts, SheetWriter, SlidePlace, Source};
use super::styles::{text_kind, TextLooks};
use super::text::{OldHeaders, OldText};
use super::timing::{has_timing, timing};
use super::transition::{is_hidden, transition};
use super::OpenError;
use crate::model::{Background, Placeholder, PlaceholderKind, Presentation, Shape, Sheet, SheetKind, TextStyles};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::table::{BuiltInStyle, TableStyleList};
use ferroui_drawingml::text::ListStyle;
use ferroui_drawingml::theme::{FontCollection, FontScheme, Theme};
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml::{ct, rel, Element, Ns, Package, Relationships, SmallStr};
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use std::sync::Arc;
use PlaceholderKind as K;

const PRESENTATION: &str = "/ppt/presentation.xml";
/// The identifiers of slides, and those of masters and layouts.
const FIRST_SLIDE: u32 = 256;
const FIRST_MASTER: u32 = 0x8000_0000;

/// An entry in one of the lists of sheets.
struct Entry<'a> {
    part: u32,
    id: u32,
    /// The text that is kept beside the slide.
    outline: Vec<OldText<'a>>,
}

mod list {
    pub const SLIDES: u16 = 0;
    pub const MASTERS: u16 = 1;
    pub const NOTES: u16 = 2;
}

fn entries(document: Record<'_>, of: u16) -> Vec<Entry<'_>> {
    let mut entries: Vec<(Record<'_>, Vec<Record<'_>>)> = Vec::new();
    for record in document.child_with(kind::SLIDE_LIST, of).into_iter().flat_map(Record::children) {
        if record.kind == kind::SLIDE_PERSIST {
            entries.push((record, Vec::new()));
        } else if let Some((_, texts)) = entries.last_mut() {
            texts.push(record);
        }
    }
    let entries = entries.into_iter().map(|(atom, texts)| Entry {
        part: u32_at(atom.data, 0),
        id: u32_at(atom.data, 12),
        outline: OldText::read_all(texts.into_iter()),
    });
    let mut entries: Vec<Entry<'_>> = entries.collect();
    // What later versions know of these texts is apart from them, each after a record that says whose
    // it is.
    let extension = document.child(kind::LIST).and_then(|list| list.extension("___PPT9"));
    let styles = extension.and_then(|mut records| records.find(|record| record.kind == kind::OUTLINE_STYLES_9));
    let mut text = None;
    for record in styles.into_iter().flat_map(Record::children).filter(|_| of == list::SLIDES) {
        match record.kind {
            kind::OUTLINE_HEADER_9 => text = Some((u32_at(record.data, 0), usize::from(record.instance))),
            kind::TEXT_STYLES_9 => {
                let Some((slide, number)) = text.take() else { continue };
                let entry = entries.iter_mut().find(|entry| entry.id == slide);
                if let Some(text) = entry.and_then(|entry| entry.outline.get_mut(number)) {
                    text.later = Some(record);
                }
            }
            _ => {}
        }
    }
    entries
}

/// What the atom of a slide says.
#[derive(Clone, Copy, Debug, Default)]
struct SlideAtom {
    arrangement: Arrangement,
    master: u32,
    notes: u32,
    flags: u16,
}

impl SlideAtom {
    fn read(slide: Record<'_>) -> Self {
        let Some(atom) = slide.child(kind::SLIDE_ATOM) else { return Self { flags: 7, ..Self::default() } };
        let kinds = atom.data.get(4..12).and_then(|kinds| kinds.try_into().ok()).unwrap_or_default();
        Self {
            arrangement: Arrangement { number: u32_at(atom.data, 0), kinds },
            master: u32_at(atom.data, 12),
            notes: u32_at(atom.data, 16),
            flags: u16_at(atom.data, 20),
        }
    }

    fn shows_master(self) -> bool {
        self.flags & 1 != 0
    }

    fn has_own_colors(self) -> bool {
        self.flags & 2 == 0
    }

    fn has_own_background(self) -> bool {
        self.flags & 4 == 0
    }
}

/// A master with its layouts.
struct OldMaster<'a> {
    id: u32,
    drawing: Drawing<'a>,
    looks: TextLooks,
    colors: OldColors,
    sheet: Sheet,
    theme: Theme,
    theme_uri: String,
    places: MasterPlaces,
    layouts: Vec<OldLayout>,
}

/// A master for titles: it is the layout of a master, and has footers of its own.
struct TitleMaster<'a> {
    id: u32,
    /// The master it belongs to, and which of its layouts it is.
    master: usize,
    layout: usize,
    drawing: Drawing<'a>,
    colors: OldColors,
}

/// The names of new parts of a kind.
fn uri(kind: SheetKind, number: usize) -> String {
    format!("{}{number}.xml", kind.stem())
}

/// The drawings and styles in EMU for the size of a sheet.
fn size_at(atom: &[u8], at: usize, usual: (i64, i64)) -> (i64, i64) {
    let side = |at: usize, usual: i64| match i64::from(u32_at(atom, at) as i32) {
        length @ 1..=32_255 => super::styles::emu(length),
        _ => usual,
    };
    (side(at, usual.0), side(at + 4, usual.1))
}

struct SheetConversion<'w, 'a> {
    source: &'w Source<'a>,
    parts: Parts,
    plain: TextLooks,
    size: (i64, i64),
}

impl<'w, 'a> SheetConversion<'w, 'a> {
    fn writer(&mut self, kind: SheetKind, uri: &str, colors: &OldColors) -> SheetWriter<'_, 'a> {
        SheetWriter {
            source: self.source,
            parts: &mut self.parts,
            sheet: Sheet::new(kind, uri),
            colors: colors.clone(),
            theme_font: None,
        }
    }

    /// A master without its layouts.
    fn master(&mut self, index: usize, id: u32, record: Record<'a>) -> OldMaster<'a> {
        let plain = self.plain.clone();
        let looks = plain.of_master(record);
        let drawing = Drawing::read(record);
        let colors = OldColors::of_sheet(record).unwrap_or_default();
        let mut theme = Theme::office();
        let name = record.string(2).filter(|name| !name.trim().is_empty());
        theme.set_name(&name.unwrap_or_else(|| "Default Design".into()));
        theme.set_colors(colors.scheme.clone());
        let fonts = [text_kind::TITLE, text_kind::BODY].map(|of| looks.0[of][0].characters.font());
        let font = |number: Option<u16>| FontCollection {
            latin: number
                .and_then(|number| self.source.font(number))
                .map_or("Arial".into(), |font| font.typeface.to_string()),
            ..FontCollection::default()
        };
        theme.set_fonts(FontScheme { name: theme.name().to_owned(), major: font(fonts[0]), minor: font(fonts[1]) });
        let size = self.size;
        let mut writer = self.writer(SheetKind::Master, &uri(SheetKind::Master, index + 1), &colors);
        writer.sheet.colors = Some(colors.map.clone());
        writer.background(&drawing);
        let mut style = |of: usize, font: Option<u16>, name: &'static str| {
            writer.theme_font = font.map(|font| (font, name));
            Arc::new(looks.style(of, &mut writer))
        };
        let styles = TextStyles {
            title: style(text_kind::TITLE, fonts[0], "+mj-lt"),
            body: style(text_kind::BODY, fonts[1], "+mn-lt"),
            other: style(text_kind::OTHER, None, ""),
        };
        writer.sheet.text_styles = Some(Arc::new(styles));
        writer.theme_font = None;
        let base = Base {
            kind: SheetKind::Master,
            drawing: None,
            looks: &looks,
            plain: &plain.0[text_kind::OTHER],
            outline: &[],
            places: &[],
            headers: None,
        };
        writer.add_shapes(&drawing, &base);
        writer.sheet.timing = timing(record, &mut writer).map(Arc::new);
        let sheet = writer.sheet;
        let bounds = |kind: K| {
            let shape =
                sheet.shapes.iter().find(|shape| shape.placeholder.as_ref().is_some_and(|own| own.kind == kind));
            shape.and_then(|shape| shape.transform()).map(|place| place.bounds)
        };
        let usual = |[x, y, width, height]: [i64; 4]| {
            EmuRect::new(size.0 * x / 100, size.1 * y / 100, size.0 * width / 100, size.1 * height / 100)
        };
        let places = MasterPlaces {
            title: bounds(K::Title).unwrap_or_else(|| usual([5, 4, 90, 17])),
            body: bounds(K::Body).unwrap_or_else(|| usual([5, 23, 90, 66])),
            size,
        };
        let theme_uri = format!("/ppt/theme/theme{}.xml", index + 1);
        OldMaster { id, drawing, looks, colors, sheet, theme, theme_uri, places, layouts: Vec::new() }
    }

    /// Makes the layout for titles of a master what the file says.
    fn title_layout(
        &mut self,
        master: &mut OldMaster<'a>,
        index: usize,
        id: u32,
        record: Record<'a>,
    ) -> TitleMaster<'a> {
        let atom = SlideAtom::read(record);
        let drawing = Drawing::read(record);
        let colors = if atom.has_own_colors() { OldColors::of_sheet(record) } else { None };
        let colors = colors.unwrap_or_else(|| master.colors.clone());
        let plain = self.plain.0[text_kind::OTHER].clone();
        // The first one is the title layout that every master has.
        let layout = match master.layouts.iter().position(|layout| layout.kind == Ok("title") && !layout.is_own) {
            Some(known) => known,
            None => {
                let sheet = Sheet::new(SheetKind::Layout, &uri(SheetKind::Layout, self.parts.next_layout()));
                master.layouts.push(OldLayout { kind: Ok("title"), sheet, places: Vec::new(), is_own: true });
                master.layouts.len() - 1
            }
        };
        let known = &mut master.layouts[layout];
        let uri = known.sheet.uri.to_string();
        let mut writer = self.writer(SheetKind::Layout, &uri, &colors);
        writer.sheet.name = match index {
            0 => "Title Slide".to_owned(),
            index => format!("{} Title Slide", index + 1),
        };
        writer.sheet.set_attribute("type", Some("title"));
        writer.sheet.set_attribute("preserve", Some("1"));
        if atom.has_own_background() {
            writer.background(&drawing);
        }
        writer.sheet.set_shows_master_shapes(atom.shows_master());
        writer.override_colors(&master.colors);
        let base = Base {
            kind: SheetKind::Layout,
            drawing: Some(&master.drawing),
            looks: &master.looks,
            plain: &plain,
            outline: &[],
            places: &[],
            headers: None,
        };
        writer.add_shapes(&drawing, &base);
        writer.sheet.timing = timing(record, &mut writer).map(Arc::new);
        let sheet = writer.sheet;
        let place = |shape: &Arc<Shape>| {
            let placeholder = shape.placeholder.clone().filter(|placeholder| !placeholder.kind.is_footer())?;
            let of = if placeholder.kind.is_title() { text_kind::CENTER_TITLE } else { text_kind::CENTER_BODY };
            let bounds = shape.transform().map(|place| place.bounds);
            Some(LayoutPlace { placeholder, bounds, of })
        };
        known.places = sheet.shapes.iter().filter_map(place).collect();
        (known.sheet, known.is_own) = (sheet, true);
        TitleMaster { id, master: 0, layout, drawing, colors }
    }
}

impl SheetWriter<'_, '_> {
    /// The background that a sheet has itself.
    fn background(&mut self, drawing: &Drawing<'_>) {
        let shape = drawing.background.as_ref();
        let fill = shape.map(|shape| fill(Chain { own: &shape.properties, master: None }, self));
        let fill = fill.filter(|fill| *fill != Fill::None);
        let fill = fill.unwrap_or_else(|| Fill::Solid(super::source::plain_background()));
        self.sheet.background = Some(Background::Own { fill, effects: Some(Arc::default()), shades_to_title: false });
    }

    /// Writes down the colors when they are others than those of the master.
    fn override_colors(&mut self, master: &OldColors) {
        if self.colors == *master {
            return;
        }
        let over = Element::new(Ns::A, "themeOverride").with_declaration(Ns::A).with_child(self.colors.scheme.write());
        let uri = self.parts.add("/ppt/theme/themeOverride", "xml", ct::THEME_OVERRIDE, over.to_part());
        self.sheet.relate(rel::THEME_OVERRIDE, &uri);
        self.sheet.colors = Some(self.colors.map.clone());
    }

    /// Gives a slide or a page of notes the footers that are turned on for it.
    fn footers(&mut self, drawing: &Drawing<'_>, headers: &OldHeaders, base: &Base<'_>, master: SheetKind) {
        for art in &drawing.shapes {
            let Some(kind) = placeholder(art, master).map(|placeholder| placeholder.kind) else { continue };
            let is_shown = match kind {
                K::Date => headers.has_date(),
                K::SlideNumber => headers.has_number(),
                K::Footer => headers.has_footer(),
                K::Header => headers.has_header(),
                _ => false,
            };
            if !is_shown || self.sheet.has_placeholder(kind) {
                continue;
            }
            let own = Placeholder::new(kind, footer_index(kind, self.sheet.kind));
            let base = Base { headers: Some(headers), ..*base };
            let text = self.text(art, Some(&own), &base).unwrap_or_default();
            let shape = footer_of(&Shape::placeholder(own, text), kind, self.sheet.kind);
            let name = crate::model::prompt_name(kind);
            self.sheet.add_shape(shape, name);
        }
    }
}

/// The headers and footers that a sheet has, or else those of all sheets of its kind.
fn headers(sheet: Record<'_>, document: Record<'_>, instance: u16) -> Option<OldHeaders> {
    let own = sheet.child(kind::HEADERS).and_then(OldHeaders::read);
    own.or_else(|| document.child_with(kind::HEADERS, instance).and_then(OldHeaders::read))
}

fn add_sheet(package: &mut Package, sheet: &Sheet) {
    package.add_part(&sheet.uri, sheet.kind.content_type(), sheet.write().to_part());
    *package.rels_mut(&sheet.uri) = Relationships::clone(&sheet.relationships);
}

/// Reads a file of the binary format as a presentation of today.
pub(crate) fn open(bytes: &[u8], password: Option<&str>) -> Result<Presentation, OpenError> {
    let file = BinaryFile::open(bytes, password)?;
    let missing = if file.is_old() { OpenError::TooOld } else { OpenError::Damaged("there are no slides in it") };
    let Some(data) = file.document() else { return Err(missing) };
    let Some(document) = part_record(&data) else { return Err(missing) };
    let lists = [list::MASTERS, list::SLIDES, list::NOTES].map(|list| entries(document, list));
    let parts = lists.each_ref().map(|entries| {
        let part = |entry: &Entry<'_>| file.part(entry.part).unwrap_or_default();
        entries.iter().map(part).collect::<Vec<Cow<'_, [u8]>>>()
    });
    let atom = document.child(kind::DOCUMENT_ATOM).map_or(&[][..], |atom| atom.data);
    let others = [24, 28].map(|at| file.part(u32_at(atom, at)).unwrap_or_default());
    let mut source = Source::new(&file, document);
    let mut used = FxHashSet::default();
    for (index, entry) in lists[1].iter().enumerate() {
        let mut id = entry.id;
        while !(FIRST_SLIDE..FIRST_MASTER).contains(&id) || !used.insert(id) {
            id = FIRST_SLIDE.max(id.wrapping_add(1)) & (FIRST_MASTER - 1);
        }
        source.slides.push(SlidePlace { id, uri: uri(SheetKind::Slide, index + 1) });
    }
    let size = size_at(atom, 0, Presentation::STANDARD);
    let notes_size = size_at(atom, 8, (Presentation::STANDARD.1, Presentation::STANDARD.0));
    let mut converter =
        SheetConversion { source: &source, parts: Parts::default(), plain: TextLooks::of_document(document), size };
    let mut styles = converter.writer(SheetKind::Master, "", &OldColors::default());
    let default_text = TextLooks::of_document(document).style(text_kind::OTHER, &mut styles);

    // The masters, and then the masters for titles, which belong to one of them.
    let [masters, slides, notes] = &lists;
    let records = |index: usize| parts[index].iter().map(|part| part_record(part).unwrap_or_default());
    let mut made: Vec<OldMaster<'_>> = Vec::new();
    for (entry, record) in masters.iter().zip(records(0)) {
        if record.kind == kind::MAIN_MASTER {
            let master = converter.master(made.len(), entry.id, record);
            made.push(master);
        }
    }
    if made.is_empty() {
        made.push(converter.master(0, 0, Record::default()));
    }
    for master in &mut made {
        let mut numbers = Vec::new();
        for _ in 0..super::layouts::USUAL.len() {
            numbers.push(uri(SheetKind::Layout, converter.parts.next_layout()));
        }
        let mut numbers = numbers.into_iter();
        let writer = converter.writer(SheetKind::Layout, "", &master.colors);
        let next = || numbers.next().unwrap_or_default();
        master.layouts = writer.usual_layouts(&master.sheet, &master.places, &master.looks, next);
    }
    let mut titles: Vec<TitleMaster<'_>> = Vec::new();
    for (entry, record) in masters.iter().zip(records(0)) {
        if record.kind == kind::SLIDE {
            let of = SlideAtom::read(record).master;
            let master = made.iter().position(|master| master.id == of).unwrap_or(0);
            let index = titles.iter().filter(|title| title.master == master).count();
            let title = converter.title_layout(&mut made[master], index, entry.id, record);
            titles.push(TitleMaster { master, ..title });
        }
    }

    let notes_master = part_record(&others[0]).filter(|record| record.kind == kind::NOTES);
    let notes_master = notes_master.map(|record| converter.notes_master(record, made.len() + 1, &made[0]));
    let notes: FxHashMap<u32, (&Entry<'_>, Record<'_>)> =
        notes.iter().zip(records(2)).map(|(entry, record)| (entry.id, (entry, record))).collect();

    let (mut sheets, mut comments): (Vec<Sheet>, Vec<_>) = (Vec::new(), Vec::new());
    for (index, (entry, record)) in slides.iter().zip(records(1)).enumerate() {
        let atom = SlideAtom::read(record);
        let title = titles.iter().find(|title| title.id == atom.master);
        let master = title
            .map_or_else(|| made.iter().position(|master| master.id == atom.master).unwrap_or(0), |title| title.master);
        let drawing = Drawing::read(record);
        let layout = match title {
            Some(title) => title.layout,
            None => converter.layout_for(&mut made[master], atom.arrangement, &drawing),
        };
        let master = &made[master];
        let layout = &master.layouts[layout];
        let based_on = title.map_or(&master.colors, |title| &title.colors);
        let own_colors = if atom.has_own_colors() { OldColors::of_sheet(record) } else { None };
        let colors = own_colors.unwrap_or_else(|| based_on.clone());
        let plain = converter.plain.0[text_kind::OTHER].clone();
        let place = source.slides[index].uri.clone();
        let mut writer = converter.writer(SheetKind::Slide, &place, &colors);
        writer.sheet.relate(rel::SLIDE_LAYOUT, &layout.sheet.uri);
        if atom.has_own_background() {
            writer.background(&drawing);
        }
        writer.sheet.set_shows_master_shapes(atom.shows_master());
        writer.override_colors(based_on);
        let base = Base {
            kind: SheetKind::Slide,
            drawing: Some(title.map_or(&master.drawing, |title| &title.drawing)),
            looks: &master.looks,
            plain: &plain,
            outline: &entry.outline,
            places: &layout.places,
            headers: None,
        };
        writer.add_shapes(&drawing, &base);
        let is_title = atom.arrangement.number == 0;
        let omits =
            is_title && super::record::u8_at(atom_of(document), 37) != 0 && record.child(kind::HEADERS).is_none();
        if let Some(headers) = headers(record, document, 3).filter(|_| !omits) {
            let drawing = title.map_or(&master.drawing, |title| &title.drawing);
            writer.footers(drawing, &headers, &base, SheetKind::Master);
        }
        let of_master = Some(title.map_or(&master.drawing, |title| &title.drawing));
        let animations = match has_timing(record) {
            true => timing(record, &mut writer),
            false => super::effects::timing(&drawing, of_master, &mut writer),
        };
        writer.sheet.timing = animations.map(Arc::new);
        if let Some(info) = record.child(kind::SHOW_SLIDE_INFO) {
            if let Some(transition) = transition(info.data, &mut writer) {
                transition.set_on(&mut writer.sheet);
            }
            writer.sheet.set_hidden(is_hidden(info.data));
        }
        let mut sheet = writer.sheet;
        if let (Some((entry, record)), Some(notes_master)) = (notes.get(&atom.notes), &notes_master) {
            let page = converter.notes(index + 1, &sheet, entry, *record, notes_master, &made[0], document);
            sheet.relate(rel::NOTES_SLIDE, &page.uri);
            add_sheet(&mut converter.parts.package, &page);
        }
        sheets.push(sheet);
        comments.push(super::comments::read(record));
    }
    let handout = part_record(&others[1]).filter(|record| record.kind == kind::HANDOUT);
    let number = made.len() + 1 + usize::from(notes_master.is_some());
    let handout = handout.map(|record| converter.handout_master(record, number, &made[0]));

    let mut package = converter.parts.package;
    let builder = PackageWriter { size, notes_size, default_text, atom, source: &source };
    builder.write(&mut package, made, &sheets, notes_master.map(|master| master.sheet), handout);
    super::properties::write(&file, &mut package);
    let presentation = Presentation::from_package(package);
    let mut presentation = presentation.map_err(|_| OpenError::Damaged("its slides cannot be read"))?;
    super::properties::show(&mut presentation, &source);
    super::comments::add(&mut presentation, comments);
    if let Some(macros) = source.macros() {
        presentation.set_macros(Some(macros.into()));
    }
    Ok(presentation)
}

/// The data of the atom of a document.
fn atom_of(document: Record<'_>) -> &[u8] {
    document.child(kind::DOCUMENT_ATOM).map_or(&[], |atom| atom.data)
}

/// The master of the pages of notes.
struct NotesMaster<'a> {
    sheet: Sheet,
    drawing: Drawing<'a>,
    colors: OldColors,
}

impl<'a> SheetConversion<'_, 'a> {
    /// The layout of a master for an arrangement, which is made when it is not there.
    fn layout_for(&mut self, master: &mut OldMaster<'a>, mut own: Arrangement, drawing: &Drawing<'_>) -> usize {
        if own.kinds == [0; 8] {
            for shape in &drawing.shapes {
                let Some(atom) = shape.client.child(kind::PLACEHOLDER) else { continue };
                let (position, kind) = (u32_at(atom.data, 0) as usize, super::record::u8_at(atom.data, 4));
                if let Some(slot) = own.kinds.get_mut(position) {
                    *slot = kind;
                }
            }
        }
        if let Some(known) = master.layouts.iter().position(|layout| own.is_of(layout)) {
            return known;
        }
        let uri = uri(SheetKind::Layout, self.parts.next_layout());
        let writer = self.writer(SheetKind::Layout, &uri, &master.colors);
        let layout = writer.arranged_layout(&master.sheet, &master.places, &master.looks, own, &uri);
        master.layouts.push(layout);
        master.layouts.len() - 1
    }

    fn special_master(
        &mut self,
        kind: SheetKind,
        record: Record<'a>,
        number: usize,
        master: &OldMaster<'_>,
    ) -> NotesMaster<'a> {
        let drawing = Drawing::read(record);
        let colors = OldColors::of_sheet(record).unwrap_or_else(|| master.colors.clone());
        let plain = self.plain.0[text_kind::OTHER].clone();
        let mut theme = master.theme.clone();
        theme.set_colors(colors.scheme.clone());
        let uri = uri(kind, 1);
        let theme_uri = format!("/ppt/theme/theme{number}.xml");
        self.parts.package.add_part(&theme_uri, ct::THEME, theme.element().to_part());
        let mut writer = self.writer(kind, &uri, &colors);
        writer.sheet.colors = Some(colors.map.clone());
        writer.background(&drawing);
        writer.sheet.relate(rel::THEME, &theme_uri);
        if kind == SheetKind::NotesMaster {
            let body = Arc::new(master.looks.style(text_kind::NOTES, &mut writer));
            writer.sheet.text_styles = Some(Arc::new(TextStyles { body, ..TextStyles::default() }));
        }
        let base =
            Base { kind, drawing: None, looks: &master.looks, plain: &plain, outline: &[], places: &[], headers: None };
        writer.add_shapes(&drawing, &base);
        NotesMaster { sheet: writer.sheet, drawing, colors }
    }

    fn notes_master(&mut self, record: Record<'a>, number: usize, master: &OldMaster<'_>) -> NotesMaster<'a> {
        self.special_master(SheetKind::NotesMaster, record, number, master)
    }

    fn handout_master(&mut self, record: Record<'a>, number: usize, master: &OldMaster<'_>) -> Sheet {
        self.special_master(SheetKind::HandoutMaster, record, number, master).sheet
    }

    #[allow(clippy::too_many_arguments)]
    fn notes(
        &mut self,
        number: usize,
        slide: &Sheet,
        entry: &Entry<'_>,
        record: Record<'_>,
        notes_master: &NotesMaster<'_>,
        master: &OldMaster<'_>,
        document: Record<'_>,
    ) -> Sheet {
        let drawing = Drawing::read(record);
        let flags = record.child(kind::NOTES_ATOM).map_or(7, |atom| u16_at(atom.data, 4));
        let own_colors = if flags & 2 == 0 { OldColors::of_sheet(record) } else { None };
        let colors = own_colors.unwrap_or_else(|| notes_master.colors.clone());
        let plain = self.plain.0[text_kind::OTHER].clone();
        let mut writer = self.writer(SheetKind::Notes, &uri(SheetKind::Notes, number), &colors);
        writer.sheet.relate(rel::NOTES_MASTER, &notes_master.sheet.uri);
        writer.sheet.relate(rel::SLIDE, &slide.uri);
        if flags & 4 == 0 {
            writer.background(&drawing);
        }
        writer.sheet.set_shows_master_shapes(flags & 1 != 0);
        writer.override_colors(&notes_master.colors);
        let base = Base {
            kind: SheetKind::Notes,
            drawing: Some(&notes_master.drawing),
            looks: &master.looks,
            plain: &plain,
            outline: &entry.outline,
            places: &[],
            headers: None,
        };
        writer.add_shapes(&drawing, &base);
        if let Some(headers) = headers(record, document, 4) {
            writer.footers(&notes_master.drawing, &headers, &base, SheetKind::NotesMaster);
        }
        writer.sheet
    }
}

/// Puts the sheets together.
struct PackageWriter<'s, 'a> {
    size: (i64, i64),
    notes_size: (i64, i64),
    default_text: ListStyle,
    atom: &'s [u8],
    source: &'s Source<'a>,
}

impl PackageWriter<'_, '_> {
    fn write(
        &self,
        package: &mut Package,
        masters: Vec<OldMaster<'_>>,
        slides: &[Sheet],
        notes: Option<Sheet>,
        handout: Option<Sheet>,
    ) {
        let p = |local: &str| Element::new(Ns::P, local);
        let mut relationships = Relationships::default();
        let mut relate = |kind: SheetKind, uri: &str| -> SmallStr {
            relationships.add(kind.relationship(), &ferroui_openxml::relative_target(PRESENTATION, uri), false)
        };
        let mut id = FIRST_MASTER;
        let mut master_list = p("sldMasterIdLst");
        let first_theme = masters[0].theme_uri.clone();
        for master in masters {
            let mut sheet = master.sheet;
            let item = p("sldMasterId").with_attr("id", id.to_string());
            master_list.push(item.with_attr_ns(Ns::R, "id", relate(SheetKind::Master, &sheet.uri)));
            let mut layouts = p("sldLayoutIdLst");
            for mut layout in master.layouts {
                id += 1;
                layout.sheet.relate(rel::SLIDE_MASTER, &sheet.uri);
                let item = p("sldLayoutId").with_attr("id", id.to_string());
                layouts.push(item.with_attr_ns(Ns::R, "id", sheet.relate(rel::SLIDE_LAYOUT, &layout.sheet.uri)));
                add_sheet(package, &layout.sheet);
            }
            id += 1;
            sheet.set_child("sldLayoutIdLst", Some(layouts));
            sheet.relate(rel::THEME, &master.theme_uri);
            package.add_part(&master.theme_uri, ct::THEME, master.theme.element().to_part());
            add_sheet(package, &sheet);
        }
        let mut lists = vec![master_list];
        let others =
            [(&notes, "notesMasterIdLst", "notesMasterId"), (&handout, "handoutMasterIdLst", "handoutMasterId")];
        for (sheet, list, item) in others {
            if let Some(sheet) = sheet {
                let id = relate(sheet.kind, &sheet.uri);
                lists.push(p(list).with_child(p(item).with_attr_ns(Ns::R, "id", id)));
                add_sheet(package, sheet);
            }
        }
        let mut list = p("sldIdLst");
        for (sheet, place) in slides.iter().zip(&self.source.slides) {
            let item = p("sldId").with_attr("id", place.id.to_string());
            list.push(item.with_attr_ns(Ns::R, "id", relate(SheetKind::Slide, &sheet.uri)));
            add_sheet(package, sheet);
        }
        lists.push(list);
        let size = |name: &str, (width, height): (i64, i64)| {
            p(name).with_attr("cx", width.to_string()).with_attr("cy", height.to_string())
        };
        let mut slide_size = size("sldSz", self.size);
        let kind = ["screen4x3", "letter", "A4", "35mm", "overhead", "banner"].get(usize::from(u16_at(self.atom, 34)));
        if let Some(kind) = kind {
            slide_size = slide_size.with_attr("type", *kind);
        }
        lists.push(slide_size);
        lists.push(size("notesSz", self.notes_size));
        lists.push(self.default_text.write(Ns::P, "defaultTextStyle"));
        let mut root = p("presentation");
        let first = u16_at(self.atom, 32);
        if first != 1 && first < 10_000 {
            root = root.with_attr("firstSlideNum", first.to_string());
        }
        if super::record::u8_at(self.atom, 37) != 0 {
            root = root.with_attr("showSpecialPlsOnTitleSld", "0");
        }
        if super::record::u8_at(self.atom, 38) != 0 {
            root = root.with_attr("rtl", "1");
        }
        root = root.with_attr("saveSubsetFonts", "1").with_children(lists);
        for ns in [Ns::A, Ns::R, Ns::P] {
            root = root.with_declaration(ns);
        }
        package.add_related("/", rel::OFFICE_DOCUMENT, PRESENTATION, ct::PRESENTATION, root.to_part());
        *package.rels_mut(PRESENTATION) = relationships;
        package.rels_mut(PRESENTATION).add(
            rel::THEME,
            &ferroui_openxml::relative_target(PRESENTATION, &first_theme),
            false,
        );
        let properties = p("presentationPr").with_declaration(Ns::A).with_declaration(Ns::R);
        let (uri, data) = ("/ppt/presProps.xml", properties.to_part());
        package.add_related(PRESENTATION, rel::PRESENTATION_PROPERTIES, uri, ct::PRESENTATION_PROPERTIES, data);
        let mut styles = TableStyleList::default();
        styles.ensure(BuiltInStyle::DEFAULT);
        let (uri, data) = ("/ppt/tableStyles.xml", styles.write().to_part());
        package.add_related(PRESENTATION, rel::TABLE_STYLES, uri, ct::TABLE_STYLES, data);
    }
}
