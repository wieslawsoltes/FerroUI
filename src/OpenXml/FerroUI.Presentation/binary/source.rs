//! What the slides of a file share: its fonts, pictures, links, sounds and objects; and the sheet of
//! the new presentation that is written, with what it needs of them.

use super::file::BinaryFile;
use super::look::{rgb, text_color, Pictures, SCHEME};
use super::pictures::{picture_file, PictureFile, PictureList};
use super::record::{kind, u32_at, Record};
use super::styles::{fonts, StyleSource};
use super::text::TextHost;
use crate::model::{storage_part, Shape, Sheet};
use crate::show::LinkAction;
use ferroui_drawingml::color::{ColorContext, ColorMap, ColorScheme, DrawingColor, Rgba, SchemeColor, SchemeSlot};
use ferroui_drawingml::effect::{Effects, OuterShadow};
use ferroui_drawingml::picture::Blip;
use ferroui_drawingml::text::{Hyperlink, TextFont};
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml::{rel, Element, Ns, Package, SmallStr};
use rustc_hash::FxHashMap;
use std::io::Read;

/// As large as an object may get that is unpacked.
const LARGEST_OBJECT: u64 = 1 << 30;

/// A slide of the presentation, for the links to it.
#[derive(Clone, Debug)]
pub(super) struct SlidePlace {
    pub id: u32,
    pub uri: String,
}

pub(super) struct Source<'a> {
    pub file: &'a BinaryFile<'a>,
    pub document: Record<'a>,
    pictures: PictureList<'a>,
    fonts: Vec<(u16, TextFont)>,
    bullets: Vec<Record<'a>>,
    /// The objects and the media by their numbers.
    objects: FxHashMap<u32, Record<'a>>,
    links: FxHashMap<u32, Record<'a>>,
    tips: FxHashMap<u32, String>,
    sounds: FxHashMap<u32, Record<'a>>,
    pub shows: Vec<(String, Vec<u32>)>,
    pub slides: Vec<SlidePlace>,
}

/// The record of a kind somewhere in another one.
fn inside(record: Record<'_>, kind: u16, depth: u32) -> Option<Record<'_>> {
    let containers = [kind::VIDEO, kind::AVI_MOVIE, kind::MCI_MOVIE];
    record.child(kind).or_else(|| {
        let mut children = record.children().filter(|child| depth < 4 && containers.contains(&child.kind));
        children.find_map(|child| inside(child, kind, depth + 1))
    })
}

impl<'a> Source<'a> {
    pub fn new(file: &'a BinaryFile<'a>, document: Record<'a>) -> Self {
        let drawings = document.child(kind::DRAWING_GROUP).and_then(|group| group.child(kind::ART_GROUP));
        let (mut objects, mut links) = (FxHashMap::default(), FxHashMap::default());
        for object in document.child(kind::OBJECT_LIST).into_iter().flat_map(Record::children) {
            if object.kind == kind::HYPERLINK {
                if let Some(atom) = object.child(kind::HYPERLINK_ATOM) {
                    links.insert(u32_at(atom.data, 0), object);
                }
            } else if let Some(atom) = object.child(kind::OLE_OBJECT) {
                objects.insert(u32_at(atom.data, 8), object);
            } else if let Some(atom) = inside(object, kind::MEDIA_ATOM, 0) {
                objects.insert(u32_at(atom.data, 0), object);
            }
        }
        let mut tips = FxHashMap::default();
        let mut bullets = Vec::new();
        for record in document.child(kind::LIST).and_then(|list| list.extension("___PPT9")).into_iter().flatten() {
            match record.kind {
                kind::PICTURE_BULLETS => bullets = record.all(kind::PICTURE_BULLET).collect(),
                kind::HYPERLINK_9 => {
                    let atom = record.child(kind::HYPERLINK_ATOM);
                    if let (Some(atom), Some(tip)) = (atom, record.child(kind::STRING)) {
                        tips.insert(u32_at(atom.data, 0), super::text::plain_text(tip));
                    }
                }
                _ => {}
            }
        }
        let sounds = document.child(kind::SOUNDS).into_iter().flat_map(|sounds| sounds.all(kind::SOUND));
        let sounds = sounds.filter_map(|sound| Some((sound.string(2)?.trim().parse().ok()?, sound)));
        let show = |show: Record<'a>| {
            let slides = show.child(kind::NAMED_SHOW_SLIDES)?;
            Some((show.string(0)?, slides.data.as_chunks::<4>().0.iter().map(|id| u32::from_le_bytes(*id)).collect()))
        };
        let shows = document.child(kind::NAMED_SHOWS).into_iter().flat_map(|shows| shows.all(kind::NAMED_SHOW));
        Self {
            pictures: PictureList::new(file, drawings),
            fonts: fonts(document),
            bullets,
            objects,
            links,
            tips,
            sounds: sounds.collect(),
            shows: shows.filter_map(show).collect(),
            slides: Vec::new(),
            file,
            document,
        }
    }

    /// The macros of the file, as a presentation of today has them.
    pub fn macros(&self) -> Option<Vec<u8>> {
        let inside_list = || self.document.child(kind::LIST)?.child(kind::MACROS);
        let atom = self.document.child(kind::MACROS).or_else(inside_list)?.child(kind::MACROS_ATOM)?;
        let part = u32_at(atom.data, 0);
        let data = self.object_file(part).filter(|_| part != 0 && u32_at(atom.data, 4) != 0)?;
        ferroui_openxml_encryption::compound::CompoundFile::is_compound(&data).then_some(data)
    }

    /// The file of an object that is a part.
    fn object_file(&self, part: u32) -> Option<Vec<u8>> {
        storage(super::file::part_record(&self.file.part(part)?)?)
    }

    pub fn slide(&self, id: u32) -> Option<usize> {
        self.slides.iter().position(|slide| slide.id == id)
    }

    pub fn font(&self, number: u16) -> Option<&TextFont> {
        self.fonts.iter().find(|(known, _)| *known == number).map(|(_, font)| font)
    }
}

/// The colors of a sheet, and what they are for.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct OldColors {
    pub scheme: ColorScheme,
    pub map: ColorMap,
}

impl Default for OldColors {
    /// Black on white, with the colors that a new presentation had.
    fn default() -> Self {
        let colors = [0xFF_FFFF, 0, 0x80_8080, 0, 0xBB_E0E3, 0x33_3399, 0x00_9999, 0x99_CC00];
        Self::new(colors)
    }
}

impl OldColors {
    /// The colors that a sheet says itself.
    pub fn of_sheet(sheet: Record<'_>) -> Option<Self> {
        let atom = sheet.child_with(kind::COLOR_SCHEME, 1)?;
        let colors = atom.data.get(..32)?;
        Some(Self::new(std::array::from_fn(|index| rgb(u32_at(colors, 4 * index)))))
    }

    /// Those of a theme are more; the ones that are not there are made of others. Its first color is
    /// dark and its second one is light, whatever they are for.
    fn new([background, text, shadow, title, fill, accent, link, followed]: [u32; 8]) -> Self {
        let mix = |color: u32, with: u32, part: u32| {
            let channel = |shift: u32| ((color >> shift & 0xFF) * (100 - part) + (with >> shift & 0xFF) * part) / 100;
            channel(16) << 16 | channel(8) << 8 | channel(0)
        };
        let light = |color: u32| (color >> 16 & 0xFF) * 3 + (color >> 8 & 0xFF) * 6 + (color & 0xFF);
        let accents = [fill, accent, mix(fill, text, 40), mix(accent, background, 40), mix(fill, accent, 50)];
        let (first, map) = if light(background) < light(text) {
            let map = ColorMap {
                background1: SchemeSlot::Dark2,
                text1: SchemeSlot::Light1,
                background2: SchemeSlot::Dark1,
                text2: SchemeSlot::Light2,
                ..ColorMap::default()
            };
            ([shadow, text, background, title], map)
        } else {
            ([text, background, title, shadow], ColorMap::default())
        };
        let others = [mix(accent, text, 40), link, followed];
        let mut all = first.into_iter().chain(accents).chain(others).map(Rgba::from_rgb);
        let scheme = ColorScheme::new("Default Design", std::array::from_fn(|_| all.next().unwrap_or_default()));
        Self { scheme, map }
    }
}

/// The parts that were written for what the file has.
#[derive(Default)]
pub(super) struct Parts {
    pub package: Package,
    pictures: FxHashMap<u32, Option<String>>,
    objects: FxHashMap<u32, Option<String>>,
    sounds: FxHashMap<u32, Option<String>>,
    fields: u32,
    layouts: usize,
}

impl Parts {
    /// The number of a new layout.
    pub fn next_layout(&mut self) -> usize {
        self.layouts += 1;
        self.layouts
    }

    pub fn add(&mut self, stem: &str, extension: &str, content_type: &str, data: Vec<u8>) -> String {
        let uri = self.package.free_uri(stem, extension);
        self.package.add_part(&uri, content_type, data);
        uri
    }

    fn add_picture(&mut self, file: PictureFile) -> String {
        self.add("/ppt/media/image", file.extension, file.content_type, file.data)
    }

    fn sound(&mut self, source: &Source<'_>, number: u32) -> Option<String> {
        if let Some(known) = self.sounds.get(&number) {
            return known.clone();
        }
        let data = source.sounds.get(&number).and_then(|sound| sound.child(kind::SOUND_DATA));
        let data = data.map(|record| record.data.to_vec()).filter(|data| !data.is_empty());
        let uri = data.map(|data| {
            let (extension, kind) =
                if data.starts_with(b"RIFF") { ("wav", "audio/wav") } else { ("aiff", "audio/aiff") };
            self.add("/ppt/media/audio", extension, kind, data)
        });
        self.sounds.insert(number, uri.clone());
        uri
    }
}

/// A sheet that is written, with what its shapes need.
pub(super) struct SheetWriter<'w, 'a> {
    pub source: &'w Source<'a>,
    pub parts: &'w mut Parts,
    pub sheet: Sheet,
    pub colors: OldColors,
    /// The font that is the one of the theme while the styles of a master are written.
    pub theme_font: Option<(u16, &'static str)>,
}

impl SheetWriter<'_, '_> {
    /// Whether a color can hardly be told from black.
    fn is_dark(&self, color: &DrawingColor) -> bool {
        let context = ColorContext { scheme: &self.colors.scheme, map: &self.colors.map, placeholder: None };
        let color = color.resolve(&context).to_color();
        u32::from(color.r) * 3 + u32::from(color.g) * 6 + u32::from(color.b) < 1_280
    }

    /// The relationship of a sound, and its name.
    pub fn sound(&mut self, number: u32, kind: &str) -> Option<(SmallStr, String)> {
        if number == 0 {
            return None;
        }
        let uri = self.parts.sound(self.source, number)?;
        let name = self.source.sounds.get(&number).and_then(|sound| sound.string(0)).unwrap_or_default();
        Some((self.sheet.relate(kind, &uri), name))
    }

    /// What a shape or a text does when it is clicked or the pointer is over it.
    pub fn action(&mut self, interaction: Record<'_>) -> Option<Hyperlink> {
        let atom = interaction.child(kind::INTERACTION_ATOM)?.data;
        let (sound, link) = (u32_at(atom, 0), u32_at(atom, 4));
        let [action, verb, jump, flags, to] = [8, 9, 10, 11, 12].map(|at| atom.get(at).copied().unwrap_or(0));
        let name = interaction.child(kind::STRING).map(super::text::plain_text).unwrap_or_default();
        let record = self.source.links.get(&link).copied();
        let location = record.and_then(|link| link.string(3)).unwrap_or_default();
        let mut target = record.and_then(|link| link.string(1)).unwrap_or_default();
        if target.is_empty() && location.is_empty() {
            // The first version only wrote what is shown, which is the address as someone typed it.
            target = record.and_then(|link| link.string(0)).map(|name| typed_address(&name)).unwrap_or_default();
        }
        let tip = self.source.tips.get(&link).cloned();
        let mut own = None;
        let action = match action {
            1 => LinkAction::Macro(name),
            2 if !name.is_empty() => LinkAction::Program(address(&name)),
            3 if jump > 0 => match jump {
                1 => LinkAction::Next,
                2 => LinkAction::Previous,
                3 => LinkAction::First,
                4 => LinkAction::Last,
                5 => LinkAction::LastViewed,
                _ => LinkAction::End,
            },
            3 | 4 => match to {
                0 => LinkAction::Next,
                1 => LinkAction::Previous,
                2 => LinkAction::First,
                3 => LinkAction::Last,
                6 => self.show(&location, false),
                7 => {
                    // The identifier of the slide, its number and its title. Some files only have a name
                    // such as `Slide 3`.
                    let id = location.split(',').next().and_then(|id| id.trim().parse().ok());
                    let by_id = id.and_then(|id| self.source.slide(id));
                    let named = || {
                        let name = record.filter(|_| location.is_empty())?.string(0)?;
                        let number: usize = name.rsplit(' ').next()?.parse().ok()?;
                        number.checked_sub(1).filter(|index| *index < self.source.slides.len())
                    };
                    by_id.or_else(named).map_or(LinkAction::None, LinkAction::Slide)
                }
                _ if target.is_empty() && location.is_empty() => LinkAction::None,
                _ if location.is_empty() => LinkAction::Open(address(&target)),
                _ => LinkAction::Open(format!("{}#{}", address(&target), location.replace(' ', "%20"))),
            },
            5 => {
                own = Some(format!("ppaction://ole?verb={verb}"));
                LinkAction::None
            }
            6 => LinkAction::Media,
            7 => {
                let name = if name.is_empty() { &location } else { &name };
                self.show(name, flags & 4 != 0)
            }
            _ => LinkAction::None,
        };
        let sound = self.sound(sound, rel::AUDIO);
        if action == LinkAction::None && own.is_none() && sound.is_none() {
            return None;
        }
        let id = match &action {
            LinkAction::Open(target) | LinkAction::Program(target) => {
                self.sheet.relate_external(rel::HYPERLINK, target)
            }
            LinkAction::Slide(index) => {
                let uri = self.source.slides.get(*index)?.uri.clone();
                self.sheet.relate(rel::SLIDE, &uri)
            }
            _ => SmallStr::default(),
        };
        let action = own.or_else(|| action.action());
        let link = Hyperlink::new(&id, action.as_deref(), tip.as_deref().filter(|tip| !tip.is_empty()));
        let Some((id, name)) = sound else { return Some(link) };
        let sound = Element::new(Ns::A, "snd").with_attr_ns(Ns::R, "embed", id).with_attr("name", name);
        Some(Hyperlink::read(&link.write("hlinkClick").with_child(sound)))
    }

    fn show(&self, name: &str, returns: bool) -> LinkAction {
        let index = self.source.shows.iter().position(|(known, _)| known == name);
        index.map_or(LinkAction::None, |index| LinkAction::CustomShow { id: index as u32, returns })
    }

    /// Makes a picture what it stands for: the object, the sound or the video with a number.
    pub fn object(&mut self, number: u32, picture: Shape, bounds: EmuRect) -> Shape {
        let Some(object) = self.source.objects.get(&number).copied() else { return picture };
        if object.kind == kind::OLE_EMBED {
            return self.embedded(number, object, picture, bounds);
        }
        let mut picture = picture;
        if object.kind == kind::EMBEDDED_SOUND {
            let sound = object.child(kind::EMBEDDED_SOUND_ATOM).map_or(0, |atom| u32_at(atom.data, 0));
            if let (Some((link, _)), Some((embedded, _))) =
                (self.sound(sound, rel::AUDIO), self.sound(sound, rel::MEDIA))
            {
                picture.set_media(false, &link, &embedded);
            }
            return picture;
        }
        let is_video = matches!(object.kind, kind::AVI_MOVIE | kind::MCI_MOVIE | kind::VIDEO);
        if !is_video && !matches!(object.kind, kind::MIDI_SOUND | kind::LINKED_SOUND) {
            return picture;
        }
        if let Some(path) = inside(object, kind::STRING, 0).map(super::text::plain_text) {
            let kind = if is_video { rel::VIDEO } else { rel::AUDIO };
            let id = self.sheet.relate_external(kind, &address(&path));
            picture.set_media_link(is_video, &id);
        }
        picture
    }

    fn embedded(&mut self, number: u32, object: Record<'_>, picture: Shape, bounds: EmuRect) -> Shape {
        let atom = object.child(kind::OLE_OBJECT).map_or(&[][..], |atom| atom.data);
        // 4 is the icon of an object.
        let (is_icon, part) = (u32_at(atom, 0) == 4, u32_at(atom, 16));
        let uri = match self.parts.objects.get(&number) {
            Some(known) => known.clone(),
            None => {
                let data = self.source.object_file(part);
                let uri = data.map(|data| {
                    let [stem, extension, content_type] = storage_part(&data);
                    self.parts.add(&format!("/ppt/embeddings/{stem}"), extension, content_type, data)
                });
                self.parts.objects.insert(number, uri.clone());
                uri
            }
        };
        let Some(uri) = uri else { return picture };
        let id = self.sheet.relate(rel::EMBEDDED_OBJECT, &uri);
        let mut shape = Shape::object_frame();
        (shape.id, shape.name, shape.description) = (picture.id, picture.name.clone(), picture.description.clone());
        (shape.is_hidden, shape.placeholder) = (picture.is_hidden, picture.placeholder.clone());
        (shape.click, shape.hover) = (picture.click.clone(), picture.hover.clone());
        shape.set_transform(Some(ferroui_drawingml::transform::Transform2D::new(bounds)));
        let mut seen = picture;
        (seen.placeholder, seen.click, seen.hover) = (None, None, None);
        let program = object.string(2).unwrap_or_else(|| "Package".into());
        let name = object.string(1).filter(|name| !name.is_empty()).unwrap_or_else(|| program.clone());
        shape.set_object_of(&program, &name, &id, seen, is_icon);
        shape
    }
}

/// The file in the record of an object, which may be packed.
fn storage(record: Record<'_>) -> Option<Vec<u8>> {
    if record.kind != kind::OLE_STORAGE {
        return None;
    }
    if record.instance == 0 {
        return Some(record.data.to_vec());
    }
    let mut data = Vec::new();
    let _ = flate2::read::ZlibDecoder::new(record.data.get(4..)?).take(LARGEST_OBJECT).read_to_end(&mut data);
    Some(data).filter(|data| !data.is_empty())
}

/// The address for what someone typed.
fn typed_address(name: &str) -> String {
    let name = name.trim();
    if name.contains("://") || name.starts_with("mailto:") {
        name.to_owned()
    } else if name.contains('@') && !name.contains(['/', ' ']) {
        format!("mailto:{name}")
    } else if name.starts_with("www.") {
        format!("http://{name}")
    } else {
        name.to_owned()
    }
}

/// The path of a file or the address of a page as the target of a relationship.
fn address(target: &str) -> String {
    let target = target.trim();
    let is_drive = target.as_bytes().get(1) == Some(&b':');
    let is_share = target.starts_with("\\\\");
    let text = if is_drive {
        format!("file:///{target}")
    } else if is_share {
        format!("file:{target}")
    } else {
        target.to_owned()
    };
    text.chars().fold(String::new(), |mut text, character| {
        match character {
            ' ' => text.push_str("%20"),
            '"' => text.push_str("%22"),
            '<' => text.push_str("%3C"),
            '>' => text.push_str("%3E"),
            character if character < ' ' => {}
            character => text.push(character),
        }
        text
    })
}

impl Pictures for SheetWriter<'_, '_> {
    fn embed(&mut self, number: u32) -> Option<SmallStr> {
        let uri = match self.parts.pictures.get(&number) {
            Some(known) => known.clone(),
            None => {
                let uri = self.source.pictures.file(number).map(|file| self.parts.add_picture(file));
                self.parts.pictures.insert(number, uri.clone());
                uri
            }
        };
        Some(self.sheet.relate(rel::IMAGE, &uri?))
    }

    fn pattern(&self, number: u32) -> Option<[u8; 8]> {
        self.source.pictures.pattern(number)
    }
}

impl StyleSource for SheetWriter<'_, '_> {
    fn font(&self, number: u16) -> Option<TextFont> {
        match self.theme_font {
            Some((own, name)) if own == number => Some(TextFont::new(name)),
            _ => self.source.font(number).cloned(),
        }
    }

    fn bullet_picture(&mut self, number: u16) -> Option<Blip> {
        // The numbers of these follow those of all others.
        let key = 0x8000_0000 | u32::from(number);
        let uri = match self.parts.pictures.get(&key) {
            Some(known) => known.clone(),
            None => {
                let entity = self.source.bullets.iter().find(|entity| entity.instance == number);
                let record = entity.and_then(|entity| Record::read(entity.data, 2));
                let uri = record.and_then(picture_file).map(|file| self.parts.add_picture(file));
                self.parts.pictures.insert(key, uri.clone());
                uri
            }
        };
        Some(Blip::embedded(self.sheet.relate(rel::IMAGE, &uri?)))
    }

    fn text_shadow(&self, color: u32) -> Effects {
        // Dark text has a gray shadow, and light text a black one.
        let color = text_color(color).unwrap_or_else(|| DrawingColor::scheme(SCHEME[1]));
        let shadow = DrawingColor::rgb(if self.is_dark(&color) { 0xC0_C0C0 } else { 0 });
        let shadow = OuterShadow::new(shadow, 38_100, 38_100, 2_700_000);
        Effects { outer_shadow: Some(Box::new(shadow)), ..Effects::default() }
    }
}

impl TextHost for SheetWriter<'_, '_> {
    fn link(&mut self, interaction: Record<'_>) -> Option<(Hyperlink, bool)> {
        Some((self.action(interaction)?, interaction.instance == 1))
    }

    fn field_id(&mut self) -> SmallStr {
        self.parts.fields += 1;
        SmallStr::new(&format!("{{0F1E7D6A-3C52-4B8E-9A47-{:012X}}}", self.parts.fields))
    }
}

/// The background of a sheet that has the color of its scheme.
pub(super) fn plain_background() -> DrawingColor {
    DrawingColor::scheme(SchemeColor::Background1)
}
