//! What the pages have behind their text, and the pictures that dialogs ask for.

use super::form::{above, column, grid, heading, nothing, pile, row, text, Form, Line, View};
use super::preview::{filled_page, Preview};
use super::DialogButtons;
use crate::flyouts::{Frame, Samples};
use crate::panes::solid;
use ferroui_base::media;
use ferroui_base::{Rect, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls_office::{Tile, TileGallery};
use ferroui_drawingml::fill::PatternKind;
use ferroui_drawingml::xml::Named;
use ferroui_word_model::edit::{
    Editor, GradientDirection, GradientOrder, PageFill, PageGradient, PagePattern, PagePicture,
    SectionScope,
};
use ferroui_word_model::Color;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// A picture from a file: its data and its name.
type Picked = (Arc<[u8]>, String);

/// A field for a picture from a file.
#[derive(Clone)]
pub(super) struct PictureField {
    name: Line,
    picked: Rc<RefCell<Option<Picked>>>,
}

impl PictureField {
    pub fn new(form: &Rc<Form>, name: &str) -> Self {
        let line = form.line(Some(name)).hint("Choose a file");
        line.text_box().set_is_read_only(true);
        Self {
            name: line,
            picked: Rc::default(),
        }
    }

    /// The name with a button that asks for the file.
    pub fn view(&self, form: &Rc<Form>) -> View {
        let (own, editor) = (self.clone(), form.editor.clone());
        let browse = form.button("Select Picture\u{2026}", move || {
            let Some(editor) = editor.upgrade() else {
                return;
            };
            let field = own.clone();
            editor.pick_picture("Select Picture", move |session, data, name| {
                if session.picture_size(&data).is_none() {
                    return false;
                }
                *field.picked.borrow_mut() = Some((data, name.to_owned()));
                // The form is told of the change of the name.
                field.name.set("");
                field.name.set(name);
                true
            });
        });
        AutomationProperties::set_name(&browse, Some("Select Picture"));
        above(
            "Picture",
            grid("*,Auto", [self.name.view(), browse.upcast()]),
        )
    }

    pub fn picked(&self) -> Option<Picked> {
        self.picked.borrow().clone()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Nothing,
    Color,
    Gradient,
    Pattern,
    Picture,
}

/// Colors that go well into each other.
const SHADES: [(&str, &[u32]); 10] = [
    ("Dawn", &[0xF6_D3_65, 0xFD_A0_85]),
    ("Sky", &[0x66_A6_FF, 0xC2_F3_FF]),
    ("Ocean", &[0x1B_4F_8A, 0x3C_A6_C9, 0xC8_F0_EC]),
    ("Meadow", &[0xE4_F7_A8, 0x8F_D9_94]),
    ("Desert", &[0xFF_E8_BE, 0xD9_94_5F]),
    ("Dusk", &[0x3B_45_72, 0xA0_6A_9C, 0xFB_C0_9A]),
    ("Steel", &[0xE3_E8_F0, 0x8A_93_AB]),
    ("Night", &[0x0F_1C_2E, 0x24_40_5C, 0x3A_65_80]),
    (
        "Rainbow",
        &[
            0xFF_B3_B3, 0xFF_DD_A8, 0xFB_F7_A4, 0xB4_EC_B8, 0xA9_D6_FA, 0xCF_BB_F5,
        ],
    ),
    ("Gold", &[0xB8_8A_2C, 0xFB_F2_C0, 0xB8_8A_2C]),
];

fn stops(colors: &[u32]) -> Vec<(f64, [u8; 3])> {
    let last = (colors.len() - 1).max(1) as f64;
    let color = |(index, color): (usize, &u32)| {
        let [_, red, green, blue] = color.to_be_bytes();
        let place = (index as f64 / last * 65_536.0).round() / 65_536.0;
        (place, [red, green, blue])
    };
    colors.iter().enumerate().map(color).collect()
}

const ORDERS: [(GradientOrder, &str); 4] = [
    (GradientOrder::Forward, "First color first"),
    (GradientOrder::Backward, "Last color first"),
    (GradientOrder::Inward, "Last color in the middle"),
    (GradientOrder::Outward, "First color in the middle"),
];

const CORNERS: [(GradientOrder, &str); 4] = [
    (GradientOrder::Forward, "From the top left"),
    (GradientOrder::Backward, "From the top right"),
    (GradientOrder::Inward, "From the bottom left"),
    (GradientOrder::Outward, "From the bottom right"),
];

/// The words of a name such as `WideUpwardDiagonal`.
fn words(name: &str) -> String {
    let mut words = String::new();
    for char in name.chars() {
        if !words.is_empty()
            && (char.is_uppercase() || char.is_ascii_digit() && !words.ends_with(char::is_numeric))
        {
            words.push(' ');
        }
        words.push(char);
    }
    words
}

/// A tile with the dots of a pattern in two colors.
fn pattern_tile(kind: PatternKind, front: [u8; 3], back: [u8; 3]) -> Tile {
    let rows = kind.rows();
    Tile::new(words(&format!("{kind:?}")), move |context, area| {
        let paint = |[red, green, blue]: [u8; 3]| solid(media::Color::from_rgb(red, green, blue));
        let (front, back, area) = (paint(front), paint(back), area.inflate(-3.0));
        let none = Default::default();
        context.draw_rectangle(Some(&back), None, area, 0.0, 0.0, &none);
        for y in 0..area.height as usize {
            let row = rows[y % 8];
            let is_set = |x: usize| row & (0x80 >> (x % 8)) != 0;
            let (mut x, width) = (0, area.width as usize);
            while x < width {
                let from = x;
                while x < width && is_set(x) {
                    x += 1;
                }
                if x > from {
                    let (left, top) = (area.x + from as f64, area.y + y as f64);
                    let dots = Rect::new(left, top, (x - from) as f64, 1.0);
                    context.draw_rectangle(Some(&front), None, dots, 0.0, 0.0, &none);
                }
                x += 1;
            }
        }
    })
}

/// The colors of a gradient: two of them that are chosen, or some that are known.
#[derive(Clone, PartialEq)]
enum Shades {
    Own,
    Known(Vec<(f64, [u8; 3])>),
}

/// Asks what the pages have behind their text.
pub(super) fn open(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let (now, has_any) = session.read(|editor| {
        let document = editor.document();
        (document.page_fill(), document.background.is_some())
    });
    let start = match &now {
        Some(PageFill::Color(_)) => Some(Kind::Color),
        Some(PageFill::Gradient(_)) => Some(Kind::Gradient),
        Some(PageFill::Pattern(_)) => Some(Kind::Pattern),
        Some(PageFill::Picture(_)) => Some(Kind::Picture),
        // What another program made stays as long as nothing is chosen.
        None if has_any => None,
        None => Some(Kind::Nothing),
    };
    let kind = form.choice(
        &[
            (Kind::Nothing, "No fill"),
            (Kind::Color, "One color"),
            (Kind::Gradient, "Gradient"),
            (Kind::Pattern, "Pattern"),
            (Kind::Picture, "Picture"),
        ],
        start.as_ref(),
    );
    let swatch = |color: [u8; 3]| form.color(Some(Color::Rgb(color)), None, None);
    let color = swatch(match &now {
        Some(PageFill::Color(color)) => *color,
        _ => [0xFF, 0xF8, 0xE7],
    });

    // The gradient.
    let gradient = match &now {
        Some(PageFill::Gradient(gradient)) => gradient.clone(),
        _ => PageGradient {
            colors: vec![(0.0, [0xDE, 0xEB, 0xF7]), (1.0, [0xFF, 0xFF, 0xFF])],
            direction: GradientDirection::Horizontal,
            order: GradientOrder::Forward,
        },
    };
    let mut shades = vec![(Shades::Own, "Two colors")];
    let known = SHADES.map(|(name, colors)| (Shades::Known(stops(colors)), name));
    shades.extend(known);
    let is_known = |(shades, _): &&(Shades, &str)| matches!(shades, Shades::Known(colors) if *colors == gradient.colors);
    let chosen = match shades.iter().find(is_known) {
        Some((shades, _)) => shades.clone(),
        None if gradient.colors.len() == 2 => Shades::Own,
        None => {
            let own = Shades::Known(gradient.colors.clone());
            shades.push((own.clone(), "As it is"));
            own
        }
    };
    let shades = form.choice(&shades, Some(&chosen));
    let ends = [gradient.colors.first(), gradient.colors.last()];
    let [first, second] = ends.map(|end| swatch(end.map_or([0xFF; 3], |(_, color)| *color)));
    let direction = form.choice(
        &[
            (GradientDirection::Horizontal, "Horizontal"),
            (GradientDirection::Vertical, "Vertical"),
            (GradientDirection::DiagonalUp, "Diagonal up"),
            (GradientDirection::DiagonalDown, "Diagonal down"),
            (GradientDirection::Corner, "From corner"),
            (GradientDirection::Center, "From center"),
        ],
        Some(&gradient.direction),
    );
    let order = Rc::new(Cell::new(gradient.order));
    let orders = TileGallery::new();
    orders.set_tile_size(70.0, 84.0);
    orders.set_columns(4);

    // The pattern.
    let (pattern, front, back) = match &now {
        Some(PageFill::Pattern(own)) => {
            let kinds = PatternKind::NAMES.iter();
            let kind = kinds
                .map(|(kind, _)| *kind)
                .find(|kind| kind.rows() == own.rows);
            (kind, own.front, own.back)
        }
        _ => (
            Some(PatternKind::LightUpwardDiagonal),
            [0xBF, 0xD0, 0xE4],
            [0xFF; 3],
        ),
    };
    let pattern = Rc::new(Cell::new(pattern));
    let (front, back) = (swatch(front), swatch(back));
    let patterns = TileGallery::new();
    patterns.set_tile_size(38.0, 34.0);
    patterns.set_columns(8);
    patterns.set_margin(Thickness::new(0.0, 0.0, 14.0, 0.0));

    // The picture.
    let known = match &now {
        Some(PageFill::Picture(picture)) => Some(picture.clone()),
        _ => None,
    };
    let picture = PictureField::new(form, known.as_ref().map_or("", |picture| &picture.name));
    let tiled = form.radio(
        &[(false, "As large as the page"), (true, "As tiles")],
        Some(&known.as_ref().is_some_and(|picture| picture.is_tiled)),
    );

    let pages: [(Kind, View); 5] = [
        (Kind::Nothing, nothing()),
        (Kind::Color, above("Color", color.view())),
        (
            Kind::Gradient,
            column([
                above("Colors", shades.view()),
                row([
                    above("Color 1", first.view()),
                    above("Color 2", second.view()),
                ]),
                above("Shading style", direction.view()),
                above("Variant", orders.clone().upcast()),
            ]),
        ),
        (
            Kind::Pattern,
            column([
                row([
                    above("Foreground", front.view()),
                    above("Background", back.view()),
                ]),
                super::form::scrolled(patterns.clone().upcast(), 210.0),
            ]),
        ),
        (
            Kind::Picture,
            column([picture.view(form), row(tiled.views())]),
        ),
    ];
    let preview = Preview::sized(&session, 180.0, 230.0);
    let parts = pile(pages.iter().map(|(_, view)| view.clone()));
    parts.set_height(300.0);
    let side = column([heading("Preview"), preview.clone().upcast()]);
    let view = column([
        grid(
            "330,190",
            [column([above("Fill", kind.view()), parts]), side],
        ),
        text("The fill is for the screen. It is printed when the options for printing say so."),
    ]);

    let weak = Rc::downgrade(form);
    let (order_now, pattern_now) = (Rc::clone(&order), Rc::clone(&pattern));
    let (own, fields) = (
        kind.clone(),
        (first.clone(), second.clone(), shades.clone()),
    );
    let rgb = move |color: Option<Color>| {
        let form = weak.upgrade()?;
        form.session.ask(|editor| editor.resolver().rgb(&color?))
    };
    let rgb = Rc::new(rgb);
    let (turned, tiles) = (direction.clone(), tiled.clone());
    let (ground, dots, paper) = (color.clone(), front.clone(), back.clone());
    let source = picture.clone();
    // Gives an editor the fill; it says whether there is one.
    let apply = Rc::new(move |editor: &mut Editor| -> bool {
        let white = [0xFF; 3];
        let mut resolve = |color: Option<Color>| editor.resolver().rgb(&color?);
        let fill = match own.get() {
            None => return false,
            Some(Kind::Nothing) => None,
            Some(Kind::Color) => resolve(ground.color()).map(PageFill::Color),
            Some(Kind::Gradient) => {
                let (first, second, shades) = &fields;
                let colors = match shades.get() {
                    Some(Shades::Known(colors)) => colors,
                    _ => vec![
                        (0.0, resolve(first.color()).unwrap_or(white)),
                        (1.0, resolve(second.color()).unwrap_or(white)),
                    ],
                };
                let direction = turned.get().unwrap_or(GradientDirection::Horizontal);
                Some(PageFill::Gradient(PageGradient {
                    colors,
                    direction,
                    order: order_now.get(),
                }))
            }
            Some(Kind::Pattern) => {
                let Some(kind) = pattern_now.get() else {
                    return false;
                };
                Some(PageFill::Pattern(PagePattern {
                    name: words(&format!("{kind:?}")),
                    rows: kind.rows(),
                    front: resolve(dots.color()).unwrap_or([0; 3]),
                    back: resolve(paper.color()).unwrap_or(white),
                }))
            }
            Some(Kind::Picture) => {
                let is_tiled = tiles.is(&true);
                let picked = source.picked().and_then(|(data, name)| {
                    let resource = session.add_picture(editor, data, &name)?.resource;
                    Some(PagePicture {
                        resource,
                        name,
                        is_tiled,
                    })
                });
                let Some(picture) = picked.or(known.clone()) else {
                    return false;
                };
                Some(PageFill::Picture(PagePicture {
                    is_tiled,
                    ..picture
                }))
            }
        };
        let document = editor.document();
        let is_other =
            document.page_fill() != fill || fill.is_none() != document.background.is_none();
        if is_other {
            editor.set_page_fill(fill.as_ref());
        }
        true
    });

    let samples = Samples::new(&form.session);
    let weak = Rc::downgrade(form);
    let (own, shown) = (Rc::clone(&apply), Rc::new(pages));
    let (all_orders, all_patterns) = (orders.clone(), patterns.clone());
    let (order_now, pattern_now) = (Rc::clone(&order), Rc::clone(&pattern));
    let (orders_known, patterns_known) = (RefCell::new(None), Cell::new(None));
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        for (one, view) in &*shown {
            view.set_is_visible(kind.get() == Some(*one));
        }
        let is_own = shades.get() == Some(Shades::Own);
        first.enable(is_own);
        second.enable(is_own);
        // The variants in the colors that are chosen.
        let colors = match shades.get() {
            Some(Shades::Known(colors)) => colors,
            _ => vec![
                (0.0, rgb(first.color()).unwrap_or([0xFF; 3])),
                (1.0, rgb(second.color()).unwrap_or([0xFF; 3])),
            ],
        };
        let direction = direction.get().unwrap_or(GradientDirection::Horizontal);
        let names = match direction {
            GradientDirection::Corner => &CORNERS[..],
            GradientDirection::Center => &ORDERS[..2],
            _ => &ORDERS[..],
        };
        if !names.iter().any(|(order, _)| *order == order_now.get()) {
            order_now.set(names[0].0);
        }
        let now = Some((colors.clone(), direction));
        if *orders_known.borrow() != now {
            let tile = |(order, name): &(GradientOrder, &str)| Tile {
                name: (*name).to_owned(),
                draw: {
                    let fill = PageFill::Gradient(PageGradient {
                        colors: colors.clone(),
                        direction,
                        order: *order,
                    });
                    samples.tile(Frame::paper(85.0, 110.0), move |editor| {
                        editor.set_page_fill(Some(&fill));
                    })
                },
            };
            all_orders.set_tiles(names.iter().map(tile).collect());
            *orders_known.borrow_mut() = now;
        }
        all_orders.set_selected(
            names
                .iter()
                .position(|(order, _)| *order == order_now.get()),
        );
        let dots = (
            rgb(front.color()).unwrap_or([0; 3]),
            rgb(back.color()).unwrap_or([0xFF; 3]),
        );
        if patterns_known.replace(Some(dots)) != Some(dots) {
            let kinds = PatternKind::NAMES.iter();
            let tiles = kinds.map(|(kind, _)| pattern_tile(*kind, dots.0, dots.1));
            all_patterns.set_tiles(tiles.collect());
        }
        let place = |(kind, _): &(PatternKind, &str)| Some(*kind) == pattern_now.get();
        all_patterns.set_selected(PatternKind::NAMES.iter().position(place));

        let (document, size) = form.session.read(|editor| {
            let size = editor.section_format();
            (editor.document().empty_like(), size)
        });
        let mut editor = Editor::new(document);
        editor.change_page(SectionScope::Document, &mut |section| {
            section.page_size = Some(size.size());
            section.margins = Some(size.page_margins());
        });
        filled_page(&mut editor);
        let is_known = own(&mut editor);
        form.allow(is_known || kind.get().is_none());
        if kind.get().is_none() {
            let now = form.session.read(|editor| editor.document().clone());
            return preview.show_page(&now);
        }
        preview.show_page(editor.document());
    });
    let weak = Rc::downgrade(form);
    orders
        .picked(move |index| {
            let order_of = |all: &[(GradientOrder, &str)]| all.get(index).map(|(order, _)| *order);
            if let Some(chosen) = order_of(&ORDERS) {
                order.set(chosen);
            }
            if let Some(form) = weak.upgrade() {
                form.quietly(|| {});
            }
        })
        .detach();
    let weak = Rc::downgrade(form);
    patterns
        .picked(move |index| {
            pattern.set(PatternKind::NAMES.get(index).map(|(kind, _)| *kind));
            if let Some(form) = weak.upgrade() {
                form.quietly(|| {});
            }
        })
        .detach();
    let session = form.session.clone();
    form.show("Fill Effects", view, DialogButtons::default(), move || {
        session.edit(|editor: &mut Editor| apply(editor));
        true
    })
}
