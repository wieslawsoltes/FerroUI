//! A new presentation: a master with the usual layouts, and the pages for notes.

use super::presentation::free_name;
use super::sheet::{Background, Sheet, SheetKind};
use super::{Placeholder, PlaceholderKind, PlaceholderSize, Presentation, Shape, TextStyles};
use ferroui_drawingml::color::{DrawingColor, SchemeColor};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::{Geometry, StyleReference};
use ferroui_drawingml::table::TableStyleList;
use ferroui_drawingml::text::{
    Autofit, BodyProperties, Bullet, CharacterProperties, Field, ListStyle, Paragraph, ParagraphProperties, Run,
    RunContent, TextAlignment, TextAnchor, TextBody, TextFont, TextSpacing, VerticalText,
};
use ferroui_drawingml::theme::Theme;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_openxml::properties::CoreProperties;
use ferroui_openxml::{ct, rel, Element, Ns, Package, Relationships, SmallStr};
use std::sync::Arc;
use PlaceholderKind as K;

/// The size the places of the layouts are given for.
const WIDTH: i64 = 12_192_000;
const HEIGHT: i64 = 6_858_000;

/// The title of a presentation that nobody gave one.
pub(crate) const NEW_TITLE: &str = "PowerPoint Presentation";

const LEVELS: &str = "Click to edit Master text styles\nSecond level\nThird level\nFourth level\nFifth level";

/// A place on a layout.
struct Place {
    kind: PlaceholderKind,
    index: u32,
    bounds: Option<[i64; 4]>,
    size: PlaceholderSize,
    is_vertical: bool,
    /// The size of its text in points, for a place whose text is not the one of the master.
    points: Option<f64>,
    anchor: Option<TextAnchor>,
}

impl Place {
    const fn new(kind: PlaceholderKind, index: u32, bounds: Option<[i64; 4]>) -> Self {
        let size = PlaceholderSize::Full;
        Self { kind, index, bounds, size, is_vertical: false, points: None, anchor: None }
    }

    const fn half(self) -> Self {
        Self { size: PlaceholderSize::Half, ..self }
    }

    const fn vertical(self) -> Self {
        Self { is_vertical: true, ..self }
    }

    const fn text(self, points: f64, anchor: TextAnchor) -> Self {
        Self { points: Some(points), anchor: Some(anchor), ..self }
    }
}

const TITLE: Place = Place::new(K::Title, 0, None);

/// Where a master has its title and its text.
const MASTER_TITLE: Place = Place::new(K::Title, 0, Some([838_200, 365_125, 10_515_600, 1_325_563]));
const MASTER_BODY: Place = Place::new(K::Body, 1, Some([838_200, 1_825_625, 10_515_600, 4_351_338]));

/// What is at the bottom of a slide.
const FOOTERS: [PlaceholderKind; 3] = [K::Date, K::Footer, K::SlideNumber];

/// The layouts: their names, their types and their places.
fn layouts() -> Vec<(&'static str, &'static str, Vec<Place>)> {
    let caption = |kind| {
        vec![
            Place::new(K::Title, 0, Some([839_788, 457_200, 3_932_237, 1_600_200])).text(32.0, TextAnchor::Bottom),
            Place::new(kind, 1, Some([5_183_188, 987_425, 6_172_200, 4_873_625])),
            Place::new(K::Body, 2, Some([839_788, 2_057_400, 3_932_237, 3_811_588])).half().text(16.0, TextAnchor::Top),
        ]
    };
    let heading = |index, x, width| {
        Place::new(K::Body, index, Some([x, 1_681_163, width, 823_912])).text(24.0, TextAnchor::Bottom)
    };
    vec![
        (
            "Title Slide",
            "title",
            vec![
                Place::new(K::CenteredTitle, 0, Some([1_524_000, 1_122_363, 9_144_000, 2_387_600]))
                    .text(60.0, TextAnchor::Bottom),
                Place::new(K::Subtitle, 1, Some([1_524_000, 3_602_038, 9_144_000, 1_655_762]))
                    .text(24.0, TextAnchor::Top),
            ],
        ),
        ("Title and Content", "obj", vec![TITLE, Place::new(K::Object, 1, None)]),
        (
            "Section Header",
            "secHead",
            vec![
                Place::new(K::Title, 0, Some([831_850, 1_709_738, 10_515_600, 2_852_737]))
                    .text(60.0, TextAnchor::Bottom),
                Place::new(K::Body, 1, Some([831_850, 4_589_463, 10_515_600, 1_500_187])).text(24.0, TextAnchor::Top),
            ],
        ),
        (
            "Two Content",
            "twoObj",
            vec![
                TITLE,
                Place::new(K::Object, 1, Some([838_200, 1_825_625, 5_181_600, 4_351_338])).half(),
                Place::new(K::Object, 2, Some([6_172_200, 1_825_625, 5_181_600, 4_351_338])).half(),
            ],
        ),
        (
            "Comparison",
            "twoTxTwoObj",
            vec![
                Place::new(K::Title, 0, Some([839_788, 365_125, 10_515_600, 1_325_563])),
                heading(1, 839_788, 5_157_787),
                Place::new(K::Object, 2, Some([839_788, 2_505_075, 5_157_787, 3_684_588])).half(),
                heading(3, 6_172_200, 5_183_188),
                Place::new(K::Object, 4, Some([6_172_200, 2_505_075, 5_183_188, 3_684_588])).half(),
            ],
        ),
        ("Title Only", "titleOnly", vec![TITLE]),
        ("Blank", "blank", Vec::new()),
        ("Content with Caption", "objTx", caption(K::Object)),
        ("Picture with Caption", "picTx", caption(K::Picture)),
        ("Title and Vertical Text", "vertTx", vec![TITLE, Place::new(K::Body, 1, None).vertical()]),
        (
            "Vertical Title and Text",
            "vertTitleAndTx",
            vec![
                Place::new(K::Title, 0, Some([8_724_900, 365_125, 2_628_900, 5_811_838])).vertical(),
                Place::new(K::Body, 1, Some([838_200, 365_125, 7_734_300, 5_811_838])).vertical(),
            ],
        ),
    ]
}

fn scheme(color: SchemeColor) -> DrawingColor {
    DrawingColor::scheme(color)
}

fn characters(points: f64, font: &str) -> CharacterProperties {
    CharacterProperties {
        size: Some((points * 100.0) as i32),
        kerning: Some(1_200),
        fill: Some(Fill::Solid(scheme(SchemeColor::Text1))),
        latin: Some(TextFont::new(&format!("+{font}-lt"))),
        east_asian: Some(TextFont::new(&format!("+{font}-ea"))),
        complex: Some(TextFont::new(&format!("+{font}-cs"))),
        ..CharacterProperties::default()
    }
}

/// Text at every level, with the left margins of a list that has no bullets.
fn plain_styles(points: f64, step: i64) -> ListStyle {
    let mut styles = ListStyle::default();
    for (level, style) in styles.levels.iter_mut().enumerate() {
        *style = Some(Arc::new(ParagraphProperties {
            margin_start: Some(step * level as i64),
            alignment: Some(TextAlignment::Left),
            characters: Some(Arc::new(characters(points, "mn"))),
            ..ParagraphProperties::default()
        }));
    }
    styles
}

fn text_styles() -> TextStyles {
    let title = ParagraphProperties {
        alignment: Some(TextAlignment::Left),
        line_spacing: Some(TextSpacing::Percent(90_000)),
        space_before: Some(TextSpacing::Percent(0)),
        bullet: Some(Bullet::None),
        characters: Some(Arc::new(characters(44.0, "mj"))),
        ..ParagraphProperties::default()
    };
    let mut titles = ListStyle::default();
    titles.levels[0] = Some(Arc::new(title));
    let mut body = ListStyle::default();
    for (level, points) in [28.0, 24.0, 20.0, 18.0, 18.0, 18.0, 18.0, 18.0, 18.0].into_iter().enumerate() {
        body.levels[level] = Some(Arc::new(ParagraphProperties {
            margin_start: Some(228_600 + 457_200 * level as i64),
            indent: Some(-228_600),
            alignment: Some(TextAlignment::Left),
            line_spacing: Some(TextSpacing::Percent(90_000)),
            space_before: Some(TextSpacing::Points(if level == 0 { 1_000 } else { 500 })),
            bullet_font: Some(ferroui_drawingml::text::BulletFont::Own(TextFont::new("Arial"))),
            bullet: Some(Bullet::Character("•".into())),
            characters: Some(Arc::new(characters(points, "mn"))),
            ..ParagraphProperties::default()
        }));
    }
    TextStyles { title: Arc::new(titles), body: Arc::new(body), other: Arc::new(plain_styles(18.0, 457_200)) }
}

/// A text with one of the levels on each line.
fn levels() -> TextBody {
    let mut text = TextBody::new(LEVELS);
    for (level, paragraph) in text.paragraphs.iter_mut().enumerate() {
        Arc::make_mut(&mut Arc::make_mut(paragraph).properties).level = Some(level as u8).filter(|level| *level > 0);
    }
    text
}

fn field(kind: &str, id: &str, text: &str) -> TextBody {
    let content =
        RunContent::Field(Arc::new(Field { id: SmallStr::new(id), kind: Some(SmallStr::new(kind)), paragraph: None }));
    let run = Run { content, text: text.into(), properties: Arc::default() };
    let mut body = TextBody::new("");
    body.paragraphs = vec![Arc::new(Paragraph { runs: vec![run], ..Paragraph::default() })];
    body
}

struct Builder {
    width: i64,
    height: i64,
}

impl Builder {
    fn bounds(&self, [x, y, width, height]: [i64; 4]) -> EmuRect {
        let scale = |value: i64, size: i64, full: i64| value * size / full;
        EmuRect::new(
            scale(x, self.width, WIDTH),
            scale(y, self.height, HEIGHT),
            scale(width, self.width, WIDTH),
            scale(height, self.height, HEIGHT),
        )
    }

    fn add(&self, sheet: &mut Sheet, place: &Place, text: TextBody, name: &str) {
        let mut placeholder = Placeholder::new(place.kind, place.index);
        (placeholder.size, placeholder.is_vertical) = (place.size, place.is_vertical);
        let mut shape = Shape::placeholder(placeholder, text);
        if let Some(bounds) = place.bounds {
            shape.set_transform(Some(ferroui_drawingml::transform::Transform2D::new(self.bounds(bounds))));
            shape.properties_mut().geometry = Some(Geometry::rectangle());
        }
        let text = shape.text_mut();
        let properties = Arc::make_mut(&mut text.properties);
        properties.anchor = place.anchor;
        properties.vertical = place.is_vertical.then_some(VerticalText::EastAsian);
        if let Some(points) = place.points {
            let is_title = place.kind.is_title();
            let style = Arc::make_mut(&mut text.list_style);
            let count = if is_title { 1 } else { 9 };
            for (level, own) in style.levels.iter_mut().take(count).enumerate() {
                let smaller = if is_title { points } else { (points - 4.0 * level as f64).max(points.min(16.0)) };
                *own = Some(Arc::new(ParagraphProperties {
                    margin_start: (!is_title).then_some(457_200 * level as i64),
                    indent: (!is_title).then_some(0),
                    alignment: matches!(place.kind, K::CenteredTitle | K::Subtitle).then_some(TextAlignment::Center),
                    bullet: (!is_title).then_some(Bullet::None),
                    characters: Some(Arc::new(CharacterProperties {
                        size: Some((smaller * 100.0) as i32),
                        ..CharacterProperties::default()
                    })),
                    ..ParagraphProperties::default()
                }));
            }
        }
        sheet.add_shape(shape, name);
    }

    /// The date, the footer and the number of the slide at the bottom.
    fn add_footers(&self, sheet: &mut Sheet, with_bounds: bool) {
        for kind in FOOTERS {
            self.add_footer(sheet, kind, with_bounds);
        }
    }

    fn add_footer(&self, sheet: &mut Sheet, wanted: PlaceholderKind, with_bounds: bool) {
        let places = [
            (K::Date, [838_200, 6_356_350, 2_743_200, 365_125], TextAlignment::Left, "Date Placeholder"),
            (K::Footer, [4_038_600, 6_356_350, 4_114_800, 365_125], TextAlignment::Center, "Footer Placeholder"),
            (
                K::SlideNumber,
                [8_610_600, 6_356_350, 2_743_200, 365_125],
                TextAlignment::Right,
                "Slide Number Placeholder",
            ),
        ];
        for (number, (kind, bounds, alignment, name)) in places.into_iter().enumerate() {
            if kind != wanted {
                continue;
            }
            let mut text = match kind {
                K::Date => field("datetimeFigureOut", "{6E1A0B4C-5E5A-4B52-9E63-2F0B5C9F1A01}", "‹date›"),
                K::SlideNumber => field("slidenum", "{6E1A0B4C-5E5A-4B52-9E63-2F0B5C9F1A02}", "‹#›"),
                _ => TextBody::new(""),
            };
            if with_bounds {
                let gray = scheme(SchemeColor::Text1).with(ferroui_drawingml::color::TransformKind::Tint, 75_000);
                let look = ParagraphProperties {
                    alignment: Some(alignment),
                    characters: Some(Arc::new(CharacterProperties {
                        size: Some(1_200),
                        fill: Some(Fill::Solid(gray)),
                        ..CharacterProperties::default()
                    })),
                    ..ParagraphProperties::default()
                };
                Arc::make_mut(&mut text.list_style).levels[0] = Some(Arc::new(look));
            }
            let first = if with_bounds { 2 } else { 10 };
            let size = if kind == K::Date { PlaceholderSize::Half } else { PlaceholderSize::Quarter };
            let mut place = Place { size, ..Place::new(kind, number as u32 + first, with_bounds.then_some(bounds)) };
            place.anchor = with_bounds.then_some(TextAnchor::Center);
            self.add(sheet, &place, text, name);
        }
    }

    fn master(&self, uri: &str) -> Sheet {
        let mut sheet = Sheet::new(SheetKind::Master, uri);
        sheet.background = Some(Background::Theme(StyleReference::new(1_001, scheme(SchemeColor::Background1))));
        sheet.text_styles = Some(Arc::new(text_styles()));
        self.add_master_place(&mut sheet, K::Title);
        self.add_master_place(&mut sheet, K::Body);
        self.add_footers(&mut sheet, true);
        sheet
    }

    /// The title, the text or a footer of a master, which its layouts are based on.
    fn add_master_place(&self, sheet: &mut Sheet, kind: PlaceholderKind) {
        let (place, text, name) = match kind {
            K::Title => {
                let place = Place { anchor: Some(TextAnchor::Center), ..MASTER_TITLE };
                (place, TextBody::new("Click to edit Master title style"), "Title Placeholder")
            }
            K::Body => (MASTER_BODY, levels(), "Text Placeholder"),
            kind => return self.add_footer(sheet, kind, true),
        };
        self.add(sheet, &place, text, name);
        if let Some(shape) = sheet.shapes.last_mut() {
            let properties = &mut Arc::make_mut(shape).text_mut().properties;
            let shrinks = BodyProperties { autofit: Some(Autofit::SHRINK), ..BodyProperties::clone(properties) };
            *properties = Arc::new(shrinks);
        }
    }

    fn layout(&self, uri: &str, name: &str, kind: &str, places: &[Place]) -> Sheet {
        let mut sheet = self.layout_without_footers(uri, name, kind, places);
        self.add_footers(&mut sheet, false);
        sheet
    }

    fn layout_without_footers(&self, uri: &str, name: &str, kind: &str, places: &[Place]) -> Sheet {
        let mut sheet = Sheet::new(SheetKind::Layout, uri);
        sheet.name = name.to_owned();
        sheet.set_attribute("type", Some(kind));
        sheet.set_attribute("preserve", Some("1"));
        for place in places {
            let (mut text, name) = prompt(place.kind);
            if place.kind == K::Body && place.points.is_some() {
                text = TextBody::new("Click to edit Master text styles");
            }
            self.add(&mut sheet, place, text, name);
        }
        sheet
    }
}

/// The text of a placeholder on a layout, and what it is called.
pub(crate) fn prompt(kind: K) -> (TextBody, &'static str) {
    match kind {
        K::Title | K::CenteredTitle => (TextBody::new("Click to edit Master title style"), "Title"),
        K::Subtitle => (TextBody::new("Click to edit Master subtitle style"), "Subtitle"),
        K::Object => (levels(), "Content Placeholder"),
        K::Picture => (TextBody::new(""), "Picture Placeholder"),
        K::Chart => (TextBody::new(""), "Chart Placeholder"),
        K::Table => (TextBody::new(""), "Table Placeholder"),
        K::Diagram => (TextBody::new(""), "SmartArt Placeholder"),
        K::Media => (TextBody::new(""), "Media Placeholder"),
        K::ClipArt => (TextBody::new(""), "Online Image Placeholder"),
        _ => (levels(), "Text Placeholder"),
    }
}

/// What a placeholder of a kind is called.
pub(crate) fn prompt_name(kind: K) -> &'static str {
    match kind {
        K::Date => "Date Placeholder",
        K::Footer => "Footer Placeholder",
        K::SlideNumber => "Slide Number Placeholder",
        K::Header => "Header Placeholder",
        K::SlideImage => "Slide Image Placeholder",
        kind => prompt(kind).1,
    }
}

/// One of the layouts for text beside content or above it. Their places are not those of the master.
pub(crate) fn caption_layout(kind: &str, uri: &str, name: &str, (width, height): (i64, i64)) -> Option<Sheet> {
    if !matches!(kind, "secHead" | "twoTxTwoObj" | "objTx" | "picTx") {
        return None;
    }
    let (_, _, places) = layouts().into_iter().find(|(_, known, _)| *known == kind)?;
    let builder = Builder { width: width.max(1), height: height.max(1) };
    Some(builder.layout_without_footers(uri, name, kind, &places))
}

/// A page for the notes of a slide, without the relationships.
pub(super) fn notes_page(uri: &str) -> Sheet {
    let mut sheet = Sheet::new(SheetKind::Notes, uri);
    let mut image = Shape::placeholder(Placeholder::new(K::SlideImage, 0), TextBody::new(""));
    image.text = None;
    sheet.add_shape(image, "Slide Image Placeholder");
    sheet.add_shape(Shape::placeholder(Placeholder::new(K::Body, 1), TextBody::new("")), "Notes Placeholder");
    sheet
}

/// Where a page of notes has the slide and the notes.
pub(super) fn notes_place(kind: K, (width, height): (i64, i64), slide: (i64, i64)) -> Option<Transform2D> {
    let bounds = match kind {
        K::SlideImage => {
            // The slide is as large as the room above the middle allows.
            let room = (width * 4 / 5, height * 3 / 8);
            let image = if slide.0 * room.1 > slide.1 * room.0 {
                (room.0, room.0 * slide.1 / slide.0.max(1))
            } else {
                (room.1 * slide.0 / slide.1.max(1), room.1)
            };
            EmuRect::new((width - image.0) / 2, height / 8, image.0, image.1)
        }
        K::Body => EmuRect::new(width / 10, height * 21 / 40, width * 4 / 5, height * 3 / 8),
        _ => return super::paper::corner_place(kind, (width, height)),
    };
    Some(Transform2D::new(bounds))
}

/// The master of the notes: the slide at the top, and the text under it.
pub(super) fn notes_master(uri: &str, (width, height): (i64, i64), slide: (i64, i64)) -> Sheet {
    let mut sheet = Sheet::new(SheetKind::NotesMaster, uri);
    sheet.background = Some(Background::Theme(StyleReference::new(1_001, scheme(SchemeColor::Background1))));
    let mut styles = plain_styles(12.0, 457_200);
    styles.default = None;
    sheet.text_styles = Some(Arc::new(TextStyles { body: Arc::new(styles), ..TextStyles::default() }));
    sheet.add_corner(K::Header, 0, (width, height));
    sheet.add_corner(K::Date, 1, (width, height));
    let mut shape = Shape::placeholder(Placeholder::new(K::SlideImage, 2), TextBody::new(""));
    shape.text = None;
    shape.set_transform(notes_place(K::SlideImage, (width, height), slide));
    let properties = shape.properties_mut();
    properties.geometry = Some(Geometry::rectangle());
    properties.fill = Some(Fill::None);
    properties.line = Some(Arc::new(ferroui_drawingml::line::Line::solid(DrawingColor::rgb(0), 12_700)));
    sheet.add_shape(shape, "Slide Image Placeholder");
    let mut shape = Shape::placeholder(Placeholder::new(K::Body, 3), levels());
    shape.set_transform(notes_place(K::Body, (width, height), slide));
    shape.properties_mut().geometry = Some(Geometry::rectangle());
    sheet.add_shape(shape, "Notes Placeholder");
    sheet.add_corner(K::Footer, 4, (width, height));
    sheet.add_corner(K::SlideNumber, 5, (width, height));
    sheet
}

impl Presentation {
    fn builder(&self) -> Builder {
        let (width, height) = self.slide_size();
        Builder { width: width.max(1), height: height.max(1) }
    }

    /// Adds a layout to a master, with the title and the footers that the master has. Returns its
    /// index.
    pub fn insert_layout(&mut self, master: usize, index: usize) -> Option<usize> {
        let index = index.min(self.layout_count(master));
        let (uri, based_on) = (self.free_uri(SheetKind::Layout), self.master(master)?);
        let mut sheet = Sheet::new(SheetKind::Layout, &uri);
        sheet.name = free_name("Custom Layout", &self.layout_names(master));
        sheet.set_attribute("preserve", Some("1"));
        sheet.set_attribute("userDrawn", Some("1"));
        sheet.relate(rel::SLIDE_MASTER, &based_on.uri);
        for kind in std::iter::once(K::Title).chain(FOOTERS) {
            if based_on.has_placeholder(kind) {
                self.add_place(&mut sheet, kind);
            }
        }
        self.add_layout(master, index, sheet).then_some(index)
    }

    /// Adds a master with the usual layouts, which looks like one of a new presentation. Returns its
    /// index.
    pub fn insert_master(&mut self) -> Option<usize> {
        let known: Vec<String> = (0..self.master_count()).map(|master| self.theme(master).name().to_owned()).collect();
        let index = self.add_design(&Self::with_size(self.slide_size()), 0)?;
        self.change_theme(index, |theme| theme.set_name(&free_name("Custom Design", &known)));
        // No slide uses it yet, and it stays all the same.
        self.change_master(index, |sheet| sheet.set_attribute("preserve", Some("1")));
        Some(index)
    }

    /// Gives a master or a layout the title, the text or a footer that it lacks, where a new
    /// presentation has it, or takes it away. Returns whether the sheet changed.
    pub fn set_placeholder(&self, sheet: &mut Sheet, kind: PlaceholderKind, has: bool) -> bool {
        if sheet.has_placeholder(kind) == has {
            return false;
        }
        if has {
            self.add_place(sheet, kind);
        } else {
            let is_same = |shape: &Shape| shape.placeholder.as_ref().is_some_and(|place| place.kind.is_same(kind));
            sheet.shapes.retain(|shape| !is_same(shape));
        }
        true
    }

    fn add_place(&self, sheet: &mut Sheet, kind: PlaceholderKind) {
        let builder = self.builder();
        match kind {
            kind if sheet.kind == SheetKind::Master => builder.add_master_place(sheet, kind),
            K::Title => {
                let (text, name) = prompt(kind);
                builder.add(sheet, &TITLE, text, name);
            }
            kind => builder.add_footer(sheet, kind, false),
        }
    }

    /// A placeholder for a layout, which slides with it get.
    pub fn new_placeholder(
        layout: &Sheet,
        kind: PlaceholderKind,
        is_vertical: bool,
        bounds: EmuRect,
    ) -> (Shape, &'static str) {
        let used = layout.shapes.iter().filter_map(|shape| shape.placeholder.as_ref()).map(|place| place.index);
        // The numbers up to 12 are those of the layouts every presentation has, with the footers.
        let mut place = Placeholder::new(kind, used.max().unwrap_or(0).max(12) + 1);
        (place.size, place.is_vertical) = (PlaceholderSize::Quarter, is_vertical);
        let (text, name) = prompt(kind);
        let mut shape = Shape::placeholder(place, text);
        shape.set_transform(Some(Transform2D::new(bounds)));
        shape.properties_mut().geometry = Some(Geometry::rectangle());
        if is_vertical {
            Arc::make_mut(&mut shape.text_mut().properties).vertical = Some(VerticalText::EastAsian);
        }
        (shape, name)
    }

    /// The sizes of wide and of old slides, in EMU.
    pub const WIDE: (i64, i64) = (WIDTH, HEIGHT);
    pub const STANDARD: (i64, i64) = (9_144_000, 6_858_000);

    /// A new presentation with a title slide, as an editor starts with it.
    pub fn new() -> Self {
        Self::with_size(Self::WIDE)
    }

    /// A new presentation whose slides have a size in EMU.
    pub fn with_size((width, height): (i64, i64)) -> Self {
        let builder = Builder { width: width.max(1), height: height.max(1) };
        let mut package = Package::new();
        const PRESENTATION: &str = "/ppt/presentation.xml";
        const MASTER: &str = "/ppt/slideMasters/slideMaster1.xml";
        const THEME: &str = "/ppt/theme/theme1.xml";
        let mut master = builder.master(MASTER);
        let mut layout_ids = Element::new(Ns::P, "sldLayoutIdLst");
        for (index, (name, kind, places)) in layouts().iter().enumerate() {
            let uri = format!("/ppt/slideLayouts/slideLayout{}.xml", index + 1);
            let mut layout = builder.layout(&uri, name, kind, places);
            layout.relate(rel::SLIDE_MASTER, MASTER);
            package.add_part(&uri, ct::SLIDE_LAYOUT, layout.write().to_part());
            *package.rels_mut(&uri) = Relationships::clone(&layout.relationships);
            let id = master.relate(rel::SLIDE_LAYOUT, &uri);
            let item = Element::new(Ns::P, "sldLayoutId").with_attr("id", (0x8000_0001 + index as u32).to_string());
            layout_ids.push(item.with_attr_ns(Ns::R, "id", id));
        }
        master.set_child("sldLayoutIdLst", Some(layout_ids));
        master.relate(rel::THEME, THEME);
        package.add_part(MASTER, ct::SLIDE_MASTER, master.write().to_part());
        *package.rels_mut(MASTER) = Relationships::clone(&master.relationships);
        package.add_part(THEME, ct::THEME, Theme::office().element().to_part());

        let size = |name: &str, width: i64, height: i64| {
            Element::new(Ns::P, name).with_attr("cx", width.to_string()).with_attr("cy", height.to_string())
        };
        let mut relationships = Relationships::default();
        let id = relationships.add(rel::SLIDE_MASTER, "slideMasters/slideMaster1.xml", false);
        let master_id = Element::new(Ns::P, "sldMasterId").with_attr("id", 0x8000_0000_u32.to_string());
        let mut root = Element::new(Ns::P, "presentation").with_attr("saveSubsetFonts", "1").with_children([
            Element::new(Ns::P, "sldMasterIdLst").with_child(master_id.with_attr_ns(Ns::R, "id", id)),
            size("sldSz", builder.width, builder.height),
            size("notesSz", 6_858_000, 9_144_000),
            plain_styles(18.0, 457_200).write(Ns::P, "defaultTextStyle"),
        ]);
        for ns in [Ns::A, Ns::R, Ns::P] {
            root = root.with_declaration(ns);
        }
        let properties = Element::new(Ns::P, "presentationPr").with_declaration(Ns::A).with_declaration(Ns::R);
        package.add_related("/", rel::OFFICE_DOCUMENT, PRESENTATION, ct::PRESENTATION, root.to_part());
        *package.rels_mut(PRESENTATION) = relationships;
        let uri = "/ppt/presProps.xml";
        let data = properties.to_part();
        package.add_related(PRESENTATION, rel::PRESENTATION_PROPERTIES, uri, ct::PRESENTATION_PROPERTIES, data);
        let mut styles = TableStyleList::default();
        styles.ensure(ferroui_drawingml::table::BuiltInStyle::DEFAULT);
        let uri = "/ppt/tableStyles.xml";
        package.add_related(PRESENTATION, rel::TABLE_STYLES, uri, ct::TABLE_STYLES, styles.write().to_part());
        package.add_related(PRESENTATION, rel::THEME, THEME, ct::THEME, Theme::office().element().to_part());
        CoreProperties { title: Some(NEW_TITLE.into()), ..CoreProperties::default() }.write(&mut package);
        // The package was just built, and has all that is read from it.
        let mut presentation = match Self::from_package(package) {
            Ok(presentation) => presentation,
            Err(error) => unreachable!("a new presentation is valid: {error}"),
        };
        presentation.insert_slide(0, 0, 0);
        presentation
    }
}

impl Default for Presentation {
    fn default() -> Self {
        Self::new()
    }
}
