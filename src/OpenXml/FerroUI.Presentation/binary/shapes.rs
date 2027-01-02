//! The shapes of old slides as those of a presentation of today.

use super::art::{property, Anchor, ArtShape, Chain, Drawing, Properties};
use super::geometry::{form, geometry, warp};
use super::layouts::place_index;
use super::look::{
    effects, fill, has_fill, has_line, has_shadow, line, uses_background, Pictures, HAS_LINE, IS_FILLED,
};
use super::record::{i32_at, kind, u32_at};
use super::source::SheetWriter;
use super::styles::{text_kind, Levels, TextLooks};
use super::text::{OldField, OldHeaders, OldText};
use crate::model::{Connection, Placeholder, PlaceholderKind, PlaceholderSize, Shape, ShapeContent, SheetKind};
use ferroui_drawingml::fill::{Fill, RelativeInsets};
use ferroui_drawingml::picture::{Blip, PictureEffect};
use ferroui_drawingml::properties::{Geometry, ShapeProperties};
use ferroui_drawingml::text::{
    Autofit, BodyProperties, CharacterProperties, Paragraph, ParagraphProperties, Run, TextAlignment, TextAnchor,
    TextBody, TextFont, TextWrap, VerticalText,
};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_openxml::SmallStr;
use std::sync::Arc;
use PlaceholderKind as K;

/// A whole turn in 60,000ths of a degree.
const TURN: i32 = 21_600_000;
/// The places of a drawing are in units of 1/576 of an inch.
const EMU_PER_UNIT: f64 = 1_587.5;
const FARTHEST: f64 = 1e9;

/// The place of text on a layout, for the slides that have it.
#[derive(Clone, Debug)]
pub(super) struct LayoutPlace {
    pub placeholder: Placeholder,
    pub bounds: Option<EmuRect>,
    /// The kind of text that is in it.
    pub of: usize,
}

/// What the shapes of a sheet are based on.
pub(super) struct Base<'b> {
    pub kind: SheetKind,
    /// The drawing of the master.
    pub drawing: Option<&'b Drawing<'b>>,
    pub looks: &'b TextLooks,
    /// What text has that is in no placeholder.
    pub plain: &'b Levels,
    /// The text that is kept beside the slides.
    pub outline: &'b [OldText<'b>],
    pub places: &'b [LayoutPlace],
    /// The texts at the bottom of a page of notes.
    pub headers: Option<&'b OldHeaders>,
}

/// The names of the placeholders of a sheet, by the numbers of their kinds.
pub(super) fn placeholder_kind(number: u8) -> Option<(K, bool)> {
    Some(match number {
        1 | 13 => (K::Title, false),
        2 | 14 => (K::Body, false),
        3 | 15 => (K::CenteredTitle, false),
        4 | 16 => (K::Subtitle, false),
        5 | 11 => (K::SlideImage, false),
        6 | 12 => (K::Body, false),
        7 => (K::Date, false),
        8 => (K::SlideNumber, false),
        9 => (K::Footer, false),
        10 => (K::Header, false),
        17 => (K::Title, true),
        18 => (K::Body, true),
        19 => (K::Object, false),
        20 => (K::Chart, false),
        21 => (K::Table, false),
        22 => (K::ClipArt, false),
        23 => (K::Diagram, false),
        24 => (K::Media, false),
        25 => (K::Object, true),
        26 => (K::Picture, false),
        _ => return None,
    })
}

/// The index that a footer has on a sheet.
pub(super) fn footer_index(kind: K, sheet: SheetKind) -> u32 {
    if matches!(sheet, SheetKind::NotesMaster | SheetKind::HandoutMaster) {
        return match kind {
            K::Header => 0,
            K::Date => 1,
            K::Footer => 4,
            _ => 5,
        };
    }
    let index = match kind {
        K::Date => 2,
        K::Footer => 3,
        K::SlideNumber => 4,
        _ => 5,
    };
    // The footers of slides and layouts follow every other place that there can be.
    if sheet == SheetKind::Master {
        index
    } else {
        index + 8
    }
}

/// The placeholder that a shape is.
pub(super) fn placeholder(art: &ArtShape<'_>, sheet: SheetKind) -> Option<Placeholder> {
    let atom = art.client.child(kind::PLACEHOLDER)?.data;
    let position = i32_at(atom, 0);
    let (kind, is_vertical) = placeholder_kind(*atom.get(4)?)?;
    if position == -1 && sheet == SheetKind::Slide && !kind.is_footer() {
        return None;
    }
    let index = match kind {
        kind if kind.is_title() => 0,
        kind if kind.is_footer() => footer_index(kind, sheet),
        _ => match sheet {
            SheetKind::Slide => place_index(kind, position),
            SheetKind::NotesMaster if kind == K::SlideImage => 2,
            SheetKind::NotesMaster => 3,
            SheetKind::Notes if kind == K::SlideImage => 0,
            _ => 1,
        },
    };
    let mut placeholder = Placeholder::new(kind, index);
    placeholder.is_vertical = is_vertical;
    placeholder.size = match atom.get(5) {
        Some(1) => PlaceholderSize::Half,
        Some(2) => PlaceholderSize::Quarter,
        _ => PlaceholderSize::Full,
    };
    Some(placeholder)
}

/// Where the units of a drawing or of a group are on the slide.
#[derive(Clone, Copy, Debug)]
pub(super) struct Space {
    /// The start of each axis in EMU, and the length of a unit.
    x: (f64, f64),
    y: (f64, f64),
}

impl Space {
    pub const SLIDE: Self = Self { x: (0.0, EMU_PER_UNIT), y: (0.0, EMU_PER_UNIT) };

    /// The units of a group with a place.
    pub fn of_group(inner: Option<Anchor>, bounds: EmuRect) -> Self {
        let Some([left, top, right, bottom]) = inner else { return Self::SLIDE };
        let axis = |start: i32, end: i32, place: i64, length: i64| {
            let units = f64::from(end) - f64::from(start);
            let unit = if units > 0.0 { length as f64 / units } else { EMU_PER_UNIT };
            (place as f64 - f64::from(start) * unit, unit)
        };
        Self { x: axis(left, right, bounds.x, bounds.width), y: axis(top, bottom, bounds.y, bounds.height) }
    }

    pub fn rectangle(self, [left, top, right, bottom]: Anchor) -> EmuRect {
        // Nothing can be farther away than this, and no slide is as large.
        let at = |(start, unit): (f64, f64), place: i32| {
            (start + f64::from(place) * unit).round().clamp(-FARTHEST, FARTHEST) as i64
        };
        let (left, top, right, bottom) = (at(self.x, left), at(self.y, top), at(self.x, right), at(self.y, bottom));
        EmuRect::new(left.min(right), top.min(bottom), (right - left).abs(), (bottom - top).abs())
    }
}

/// Where a shape is, and how it is turned.
fn transform(art: &ArtShape<'_>, space: Space) -> Option<Transform2D> {
    let mut bounds = space.rectangle(art.anchor?);
    let angle = f64::from(art.properties.get(property::ROTATION).unwrap_or(0) as i32) / 65_536.0;
    let rotation = ((angle * 60_000.0).round() as i64).rem_euclid(TURN.into()) as i32;
    // The place of a shape that lies on its side is the one that is seen.
    if matches!(rotation / 60_000, 45..135 | 225..315) {
        let (width, height) = (bounds.height, bounds.width);
        bounds =
            EmuRect::new(bounds.x + (bounds.width - width) / 2, bounds.y + (bounds.height - height) / 2, width, height);
    }
    let (flips_horizontally, flips_vertically) = art.flips();
    // Old shapes were turned first and then seen in the mirror, those of today the other way round.
    let rotation = if flips_horizontally != flips_vertically { (TURN - rotation) % TURN } else { rotation };
    // The shapes of a group are placed on the slide as well.
    let children = art.is_group().then_some(bounds);
    Some(Transform2D { bounds, rotation, flips_horizontally, flips_vertically, children })
}

fn name(art: &ArtShape<'_>, shape: &Shape) -> SmallStr {
    if let Some(name) = art.properties.text(property::NAME) {
        return SmallStr::new(&name);
    }
    let stem = match (&shape.content, art.form) {
        (ShapeContent::Picture(_), _) => "Picture",
        (ShapeContent::Group(_), _) => "Group",
        (ShapeContent::Table(_), _) => "Table",
        (ShapeContent::Object { .. }, _) => "Object",
        (_, form::LINE) => "Line",
        (ShapeContent::Connector, _) => "Connector",
        (_, form::TEXT_BOX) => "Text Box",
        (_, form) if form::WORD_ART.contains(&form) => "WordArt",
        (_, form::NOT_PRIMITIVE) => "Freeform",
        (_, 1) => "Rectangle",
        (_, 3) => "Oval",
        _ => "AutoShape",
    };
    SmallStr::new(&format!("{stem} {}", art.id % 1_024))
}

impl SheetWriter<'_, '_> {
    /// Adds the shapes of a drawing.
    pub fn add_shapes(&mut self, drawing: &Drawing<'_>, base: &Base<'_>) {
        for art in &drawing.shapes {
            if let Some(shape) = self.shape(art, drawing, base, Space::SLIDE) {
                self.sheet.shapes.push(Arc::new(shape));
            }
        }
        self.make_unique();
    }

    /// No two shapes of a sheet have the same identifier.
    fn make_unique(&mut self) {
        fn visit(shape: &mut Arc<Shape>, known: &mut rustc_hash::FxHashSet<u32>, next: &mut u32) {
            if shape.id < 2 || !known.insert(shape.id) {
                while !known.insert(*next) {
                    *next += 1;
                }
                Arc::make_mut(shape).id = *next;
            }
            if shape.is_group() {
                for child in Arc::make_mut(shape).children_mut().into_iter().flatten() {
                    visit(child, known, next);
                }
            }
        }
        let (mut known, mut next) = (rustc_hash::FxHashSet::default(), 2);
        for shape in &mut self.sheet.shapes {
            visit(shape, &mut known, &mut next);
        }
    }

    /// A shape, or nothing for one that is not seen, such as the group of a drawing without a place.
    fn shape(&mut self, art: &ArtShape<'_>, drawing: &Drawing<'_>, base: &Base<'_>, space: Space) -> Option<Shape> {
        let place = transform(art, space);
        let bounds = place.unwrap_or_default().bounds;
        let master = art.properties.get(property::MASTER_SHAPE).and_then(|id| base.drawing?.find(id));
        let chain = Chain { own: &art.properties, master: master.map(|shape| &shape.properties) };
        let placeholder = placeholder(art, base.kind);
        let mut shape = if art.is_group() {
            let inner = Space::of_group(art.inner, bounds);
            if art.properties.get(property::TABLE).unwrap_or(0) & 1 != 0 {
                self.table(art, inner, base)?
            } else {
                let children = art.children.iter().filter_map(|child| self.shape(child, drawing, base, inner));
                let children: Vec<Arc<Shape>> = children.map(Arc::new).collect();
                if children.is_empty() {
                    return None;
                }
                Shape::group(children, EmuRect::default())
            }
        } else if form::WORD_ART.contains(&art.form) && placeholder.is_none() {
            self.word_art(art, bounds, chain)
        } else if let Some(picture) = self.picture(art, bounds, chain, placeholder.as_ref()) {
            picture
        } else if let Some(placeholder) = placeholder {
            self.placeholder(art, bounds, placeholder, chain, base)
        } else {
            self.plain(art, bounds, chain, drawing, base)
        };
        shape.id = art.id;
        if let (Some(mut place), false) = (place, matches!(shape.content, ShapeContent::Table(_))) {
            if art.form == form::TRAPEZOID && !matches!(shape.properties.geometry, Some(Geometry::Custom(_))) {
                // The narrow side of this form is now at the top.
                place.flips_vertically = !place.flips_vertically;
                turn_text(&mut shape);
            }
            shape.set_transform(Some(place));
        }
        if let Some(picture) = shape.picture_bounds() {
            shape = self.with_object(art, shape, picture);
        }
        if shape.name.is_empty() {
            shape.name = name(art, &shape);
        }
        shape.description = art.properties.text(property::DESCRIPTION).map(|text| SmallStr::new(&text));
        shape.is_hidden = art.properties.flag(property::GROUP_FLAGS, 1).unwrap_or(false);
        for interaction in art.client.all(kind::INTERACTION) {
            let link = self.action(interaction);
            if interaction.instance == 1 {
                shape.hover = link;
            } else {
                shape.click = link;
            }
        }
        Some(shape)
    }

    fn with_object(&mut self, art: &ArtShape<'_>, mut shape: Shape, bounds: EmuRect) -> Shape {
        let Some(reference) = art.client.child(kind::OBJECT_REFERENCE) else { return shape };
        shape.name = name(art, &shape);
        self.object(u32_at(reference.data, 0), shape, bounds)
    }

    /// The fill, the line and the shadow. Those of a placeholder are only what it says itself.
    fn appearance(&mut self, chain: Chain<'_, '_>, is_based: bool, is_line: bool) -> ShapeProperties {
        let own = |has: fn(&Properties<'_>) -> bool| !is_based || has(chain.own);
        let mut properties = ShapeProperties::default();
        if own(has_fill) {
            let is_filled = !is_line && chain.flag(property::FILL_FLAGS, IS_FILLED).unwrap_or(!is_based);
            properties.fill = Some(if is_filled { fill(chain, self) } else { Fill::None });
        }
        if own(has_line) && (!is_based || chain.own.flag(property::LINE_FLAGS, HAS_LINE).is_some()) {
            properties.line = Some(Arc::new(line(chain)));
        }
        if own(has_shadow) {
            properties.effects = effects(chain).map(Arc::new);
        }
        properties
    }

    fn plain(
        &mut self,
        art: &ArtShape<'_>,
        bounds: EmuRect,
        chain: Chain<'_, '_>,
        drawing: &Drawing<'_>,
        base: &Base<'_>,
    ) -> Shape {
        let text = self.text(art, None, base);
        let is_connector =
            art.is_connector() || art.form == form::LINE && text.is_none() || form::CONNECTORS.contains(&art.form);
        let form = geometry(art.form, chain, bounds.width as f64, bounds.height as f64);
        let mut shape = if is_connector {
            Shape::connector(form, Transform2D::new(bounds))
        } else if art.form == form::TEXT_BOX {
            Shape::text_box(TextBody::default(), bounds)
        } else {
            Shape::new(form, bounds)
        };
        let appearance = self.appearance(chain, false, is_connector || art.form == form::LINE);
        let properties = shape.properties_mut();
        (properties.fill, properties.line, properties.effects) = (appearance.fill, appearance.line, appearance.effects);
        if is_connector {
            if let Some(rule) = drawing.connectors.iter().find(|rule| rule.connector == art.id) {
                let end = |(shape, site): (u32, u32)| {
                    (shape != 0 && drawing.find(shape).is_some()).then_some(Connection { shape, site })
                };
                shape.set_connections(rule.ends.map(end));
            }
            return shape;
        }
        shape.uses_background = uses_background(chain);
        let mut text = text.unwrap_or_default();
        text.properties = Arc::new(body_properties(chain, false));
        shape.text = Some(Arc::new(text));
        shape
    }

    fn placeholder(
        &mut self,
        art: &ArtShape<'_>,
        bounds: EmuRect,
        placeholder: Placeholder,
        chain: Chain<'_, '_>,
        base: &Base<'_>,
    ) -> Shape {
        let is_image = placeholder.kind == K::SlideImage;
        let mut text = self.text(art, Some(&placeholder), base).unwrap_or_default();
        text.properties = Arc::new(body_properties(chain, true));
        if placeholder.is_vertical {
            let properties = Arc::make_mut(&mut text.properties);
            properties.vertical.get_or_insert(VerticalText::EastAsian);
        }
        let is_first = !matches!(base.kind, SheetKind::Slide | SheetKind::Notes);
        let mut shape = Shape::placeholder(placeholder, text);
        // What a master says is there even when it is what is usual.
        let appearance = self.appearance(chain, true, false);
        let properties = shape.properties_mut();
        *properties = appearance;
        if is_first || art.form != 1 {
            properties.geometry = Some(geometry(art.form, chain, bounds.width as f64, bounds.height as f64));
        }
        if is_image {
            shape.text = None;
        }
        shape
    }

    /// The text of a shape.
    pub fn text(&mut self, art: &ArtShape<'_>, place: Option<&Placeholder>, base: &Base<'_>) -> Option<TextBody> {
        let record = art.text?;
        let own = OldText::read_all(record.children()).into_iter().next();
        let outline = record.child(kind::OUTLINE_REFERENCE);
        let outline = outline.and_then(|atom| base.outline.get(u32_at(atom.data, 0) as usize)).cloned();
        let outline = outline.map(|text| text.with(record.children()));
        let mut text = own.or(outline)?;
        let later = art.client.extension("___PPT9");
        if let Some(later) = later.and_then(|mut records| records.find(|record| record.kind == kind::TEXT_STYLES_9)) {
            text.later = Some(later);
        }
        if text.is_empty() && place.is_none() {
            return None;
        }
        let is_master = matches!(base.kind, SheetKind::Master | SheetKind::Layout | SheetKind::NotesMaster);
        let gives = is_master && place.is_some_and(|place| place.kind.is_footer());
        if let Some(headers) = base.headers {
            headers.fill_date(&mut text);
            text.replace_field(OldField::Header, &headers.header);
            text.replace_field(OldField::Footer, &headers.footer);
        }
        let looks = &base.looks.0[text.of];
        let inherited = match place {
            None => base.plain,
            Some(place) => inherited(place, base),
        };
        Some(text.body(looks, inherited, gives, self))
    }

    fn picture(
        &mut self,
        art: &ArtShape<'_>,
        bounds: EmuRect,
        chain: Chain<'_, '_>,
        placeholder: Option<&Placeholder>,
    ) -> Option<Shape> {
        let number = chain.own.get(property::PICTURE).filter(|number| *number != 0)?;
        let id = self.embed(number)?;
        let mut blip = Blip::embedded(id);
        blip.effects = picture_effects(chain);
        let mut shape = Shape::picture(blip, bounds);
        if let ShapeContent::Picture(picture) = &mut shape.content {
            let side = |id| (chain.fixed(id).unwrap_or(0.0) * 100_000.0).round() as i32;
            Arc::make_mut(picture).crop = RelativeInsets {
                left: side(property::CROP_LEFT),
                top: side(property::CROP_TOP),
                right: side(property::CROP_RIGHT),
                bottom: side(property::CROP_BOTTOM),
            };
        }
        if !matches!(art.form, form::PICTURE | 0 | 1) {
            shape.properties_mut().geometry =
                Some(geometry(art.form, chain, bounds.width as f64, bounds.height as f64));
        }
        // A picture has a fill, a line and a shadow only when it says so itself.
        let own = Chain { master: None, ..chain };
        if own.flag(property::FILL_FLAGS, IS_FILLED) == Some(true) {
            shape.properties_mut().fill = Some(fill(chain, self));
        }
        if own.flag(property::LINE_FLAGS, HAS_LINE) == Some(true) {
            shape.properties_mut().line = Some(Arc::new(line(chain)));
        }
        shape.properties_mut().effects = effects(own).map(Arc::new);
        shape.placeholder = placeholder.cloned();
        Some(shape)
    }

    /// Text that is a shape itself: its fill and its line are those of the letters.
    fn word_art(&mut self, art: &ArtShape<'_>, bounds: EmuRect, chain: Chain<'_, '_>) -> Shape {
        let text = chain.own.text(property::WORD_ART_TEXT).unwrap_or_default();
        let look = self.appearance(chain, false, false);
        let font = chain.own.text(property::WORD_ART_FONT).map(|font| TextFont::new(&font));
        let size = chain.fixed(property::WORD_ART_SIZE).unwrap_or(36.0);
        let characters = Arc::new(CharacterProperties {
            size: Some((size * 100.0).round().clamp(100.0, 400_000.0) as i32),
            bold: chain.flag(property::WORD_ART_FLAGS, 5),
            italic: chain.flag(property::WORD_ART_FLAGS, 4),
            line: look.line,
            fill: look.fill,
            effects: look.effects,
            latin: font.clone(),
            east_asian: font.clone(),
            complex: font,
            ..CharacterProperties::default()
        });
        let paragraph = Arc::new(ParagraphProperties {
            alignment: Some(match chain.get(property::WORD_ART_ALIGNMENT) {
                Some(2) => TextAlignment::Left,
                Some(3) => TextAlignment::Right,
                _ => TextAlignment::Center,
            }),
            ..ParagraphProperties::default()
        });
        let lines = text.split(['\r', '\n', '\u{B}']).filter(|line| !line.is_empty()).map(|line| {
            let runs = vec![Run::text(line, Arc::clone(&characters))];
            Arc::new(Paragraph { properties: Arc::clone(&paragraph), runs, end: None })
        });
        let mut body = TextBody { paragraphs: lines.collect(), ..TextBody::default() };
        if body.paragraphs.is_empty() {
            body.paragraphs.push(Arc::default());
        }
        body.properties = Arc::new(BodyProperties {
            wrap: Some(TextWrap::None),
            from_word_art: Some(true),
            warp: Some(Arc::new(warp(art.form, chain))),
            autofit: Some(Autofit::None),
            ..BodyProperties::default()
        });
        let mut shape = Shape::new(Geometry::rectangle(), bounds);
        shape.text = Some(Arc::new(body));
        shape
    }
}

/// The levels that the text of a placeholder has when it says nothing.
fn inherited<'b>(place: &Placeholder, base: &Base<'b>) -> &'b Levels {
    let known = match base.kind {
        SheetKind::Slide => {
            let same = |other: &&LayoutPlace| {
                other.placeholder.index == place.index && place.kind.is_same(other.placeholder.kind)
            };
            base.places.iter().find(same).map(|place| place.of)
        }
        _ => None,
    };
    let of = known.unwrap_or(match place.kind {
        kind if kind.is_title() => text_kind::TITLE,
        kind if kind.is_footer() => text_kind::OTHER,
        _ if matches!(base.kind, SheetKind::Notes | SheetKind::NotesMaster) => text_kind::NOTES,
        _ => text_kind::BODY,
    });
    &base.looks.0[of]
}

/// The changes of the colors of a picture.
fn picture_effects(chain: Chain<'_, '_>) -> Vec<PictureEffect> {
    let mut effects = Vec::new();
    let transparent = chain.get(property::PICTURE_TRANSPARENT).filter(|color| *color != u32::MAX);
    if let Some(color) = transparent {
        let from = super::look::color(color, chain);
        let to = from.clone().with(ferroui_drawingml::color::TransformKind::Alpha, 0);
        effects.push(PictureEffect::ColorChange { from, to, uses_alpha: true });
    }
    let contrast = chain.fixed(property::PICTURE_CONTRAST).unwrap_or(1.0).max(0.0);
    let brightness = chain.signed(property::PICTURE_BRIGHTNESS).unwrap_or(0).clamp(-32_768, 32_768);
    if contrast != 1.0 || brightness != 0 {
        let contrast = if contrast > 1.0 { 1.0 - 1.0 / contrast } else { contrast - 1.0 };
        effects.push(PictureEffect::Luminance {
            brightness: (brightness * 100_000 / 32_768) as i32,
            contrast: (contrast * 100_000.0).round() as i32,
        });
    }
    if chain.flag(property::PICTURE_FLAGS, 2) == Some(true) {
        effects.push(PictureEffect::Grayscale);
    }
    if chain.flag(property::PICTURE_FLAGS, 1) == Some(true) {
        effects.push(PictureEffect::BlackAndWhite(50_000));
    }
    effects
}

/// How text is placed in a shape. A placeholder only says what differs from its master.
pub(super) fn body_properties(chain: Chain<'_, '_>, is_based: bool) -> BodyProperties {
    let chain = if is_based { Chain { master: None, ..chain } } else { chain };
    let mut properties = BodyProperties {
        left: chain.signed(property::TEXT_LEFT),
        top: chain.signed(property::TEXT_TOP),
        right: chain.signed(property::TEXT_RIGHT),
        bottom: chain.signed(property::TEXT_BOTTOM),
        wrap: chain.get(property::TEXT_WRAP).map(|wrap| if wrap == 2 { TextWrap::None } else { TextWrap::Square }),
        ..BodyProperties::default()
    };
    if let Some(anchor) = chain.get(property::TEXT_ANCHOR) {
        properties.anchor = Some(match anchor {
            1 | 4 => TextAnchor::Center,
            2 | 5 | 7 | 9 => TextAnchor::Bottom,
            _ => TextAnchor::Top,
        });
        properties.is_centered = matches!(anchor, 3 | 4 | 5 | 8 | 9).then_some(true);
    }
    let turn = chain.get(property::TEXT_TURN).unwrap_or(0);
    properties.vertical = match (chain.get(property::TEXT_FLOW).unwrap_or(0), turn) {
        (1, _) => Some(VerticalText::EastAsian),
        (2, _) | (0, 3) => Some(VerticalText::Rotated270),
        (3, _) | (0, 1) => Some(VerticalText::Rotated90),
        (5, _) => Some(VerticalText::Stacked),
        _ => None,
    };
    if turn == 2 {
        properties.rotation = Some(TURN / 2);
    }
    if let Some(fits) = chain.flag(property::TEXT_FLAGS, 1) {
        properties.autofit = Some(if fits { Autofit::Shape } else { Autofit::None });
    }
    properties
}

/// Turns the text of a shape that is upside down the other way round.
fn turn_text(shape: &mut Shape) {
    if let Some(text) = &mut shape.text {
        let properties = Arc::make_mut(&mut Arc::make_mut(text).properties);
        let turned = (properties.rotation.unwrap_or(0) + TURN / 2) % TURN;
        properties.rotation = Some(turned).filter(|rotation| *rotation != 0);
    }
}

impl Shape {
    /// The place of a picture.
    fn picture_bounds(&self) -> Option<EmuRect> {
        matches!(self.content, ShapeContent::Picture(_)).then(|| self.transform().unwrap_or_default().bounds)
    }
}
