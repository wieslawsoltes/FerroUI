//! The scenes. Each does one kind of per-frame work, so that a change of the cost of that work
//! shows in its own numbers. What each guards is listed in [`SCENES`] and in the performance
//! notes (`docs/porting/desktop-performance.md`, section 8.1).

use crate::clock::Clock;
use crate::fonts::Roboto;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{HorizontalAlignment, LayoutableImpl, Orientation, VerticalAlignment};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{
    BoxShadow, BoxShadows, Color, FontFamily, FontWeight, IBrush, RotateTransform, TextWrapping, Transform,
    TransformGroup, Transforms, TranslateTransform,
};
use ferroui_base::media::Points;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_overrides, instantiate, BoxedValue, CornerRadius, FerroObjectImpl,
    ObjectType, Point, Ref, StyledElementImpl, Thickness, TypeInfo, Upcast, Vector, VisualImpl,
};
use ferroui_controls::documents::TextElement;
use ferroui_controls::generators::RecycleKey;
use ferroui_controls::primitives::{ScrollBarVisibility, TemplatedControlImpl};
use ferroui_controls::shapes::Polyline;
use ferroui_controls::templates::{FuncDataTemplate, FuncTemplate};
use ferroui_controls::{
    Border, Button, Canvas, CheckBox, Control, ControlImpl, Grid, ItemsControl, ItemsControlImpl, ItemsSource, Panel,
    ScrollViewer, Slider, StackPanel, TextBlock, TextBox, ThemeVariantScope, VirtualizingStackPanel, WrapPanel,
};
use ferroui_base::styling::ThemeVariant;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

/// A scene of the frame benchmarks.
pub struct Scene {
    /// The name the gate reports it under (`frames/<name>`) and `FRAMES_SCENE` selects.
    pub name: &'static str,
    /// Builds the scene; its per-frame work follows the [`Clock`].
    pub build: fn() -> Ref<Control>,
    /// Whether the harness moves a pointer into the window after the warm-up.
    pub pointer: bool,
    /// What the scene guards.
    pub guards: &'static str,
}

/// Every scene, in the order the harness runs them.
pub const SCENES: &[Scene] = &[
    Scene {
        name: "text",
        build: text,
        pointer: false,
        guards: "text that changes every frame: text layout, shaping and line breaking, run \
                 properties, glyph runs and their drawing; dirty rectangles that fill their union \
                 are drawn as one (sections 9.7, 9.8, 9.12, 9.16, 9.22, 9.54)",
    },
    Scene {
        name: "paragraph",
        build: paragraph,
        pointer: false,
        guards: "one long wrapped paragraph of which one word changes every frame, as in the paragraph patch \
                 of the benchmark's patchwork: the text layout of a long text that is set again whole",
    },
    Scene {
        name: "list",
        build: list,
        pointer: false,
        guards: "a list of shadowed cards scrolling every frame: virtualization, recycling, creating \
                 and disposing content and composition visuals, box shadows; a dirty rectangle that \
                 is all but the surface is drawn as the surface (sections 9.1, 9.11, 9.54)",
    },
    Scene {
        name: "transforms",
        build: transforms,
        pointer: false,
        guards: "panels that turn, move and fade by their render transform and opacity alone: no \
                 layout and no recording (sections 9.5, 9.13)",
    },
    Scene {
        name: "width",
        build: width,
        pointer: false,
        guards: "a layout whose width changes every frame: measure holds, text block layouts kept \
                 over their width hold, copies of sizes and margins; a frame in which no card moves \
                 draws nothing (sections 9.7, 9.9, 9.12, 9.15, 9.53)",
    },
    Scene {
        name: "wall",
        build: wall,
        pointer: false,
        guards: "a still wall of tiles under a clock and a moving cursor: dirty regions, unchanged \
                 drawings not recorded or sent again (sections 9.10, 9.13, 9.14)",
    },
    Scene {
        name: "wall+clock",
        build: wall_clock,
        pointer: false,
        guards: "the still wall with only its clock changing, a small element in the top rows: a frame \
                 that changes one band of a pipelined layer draws that band only (#1361)",
    },
    Scene {
        name: "wall+pointer",
        build: wall,
        pointer: true,
        guards: "the still wall with the pointer in the window: hit testing and pointer-over \
                 (sections 9.2, 9.6)",
    },
    Scene {
        name: "moves",
        build: moves,
        pointer: false,
        guards: "tiles of a canvas that move every frame: arrange only, moves without recording \
                 (section 9.13)",
    },
    Scene {
        name: "lines",
        build: lines,
        pointer: false,
        guards: "charts whose lines change every frame: new geometries, their stroke bounds and \
                 their drawing, the render walk over plain visuals (section 9.24)",
    },
    Scene {
        name: "items",
        build: items,
        pointer: false,
        guards: "boxes that draw without a composition visual, thousands in the one above them, \
                 around a visual that has one: every frame some are drawn anew, some move and \
                 some leave the tree and come back (section 9.42)",
    },
    Scene {
        name: "recolor",
        build: recolor,
        pointer: false,
        guards: "a wall of tiles of which a row gets another fill every frame: the recording and \
                 the drawing of the boxes that changed and of nothing under or beside them \
                 (sections 9.10, 9.13, 9.14)",
    },
    Scene {
        name: "cards",
        build: cards,
        pointer: false,
        guards: "cards of hundreds of tiles that move by their render transform every frame; when \
                 a move begins one leaves the tree, shows another card and comes back, and every \
                 card gets another z-index: detaching and attaching a subtree, text and fills set \
                 on a whole card, the order of the children (sections 9.5, 9.13)",
    },
    Scene {
        name: "reorder",
        build: reorder,
        pointer: false,
        guards: "a wrapping panel of thousands of tiles of several widths, two neighbours of which \
                 change places every frame: a child moved in its panel, the measure and the \
                 arrange of a panel none of whose children changed, the moves of the tiles after \
                 the two (section 9.13)",
    },
    Scene {
        name: "deep",
        build: deep,
        pointer: false,
        guards: "numbers twelve boxes deep, a row of which changes every frame: a measure and an \
                 arrange invalidated through a chain of parents, the layout pass over deep chains \
                 (sections 9.7, 9.9)",
    },
    Scene {
        name: "rows",
        build: rows,
        pointer: false,
        guards: "a list of rows of 150 tiles that scrolls by a row every frame and recycles none: \
                 a row of 900 elements made, attached, styled, laid out and recorded and one \
                 detached and dropped every frame (sections 9.1, 9.11, 9.40)",
    },
    Scene {
        name: "pile",
        build: pile,
        pointer: false,
        guards: "translucent tiles lying over one another, one of which is opaque, another one \
                 every frame: the dirty region of a change under and over other drawings and what \
                 is drawn again for it (sections 9.10, 9.14)",
    },
    Scene {
        name: "grow",
        build: grow,
        pointer: false,
        guards: "a still wall of tiles beside a label whose size changes every frame, which invalidates \
                 the layout up to the root: what is laid out again and draws what it drew is not drawn \
                 again, and the frame draws the label (sections 9.53, 9.54)",
    },
    Scene {
        name: "theme_switch",
        build: theme_switch,
        pointer: false,
        guards: "a dense form of themed controls switching Light and Dark theme variants every frame: \
                 theme propagation, DynamicResource lookup and casting, TemplateBinding dispatch, \
                 shared brush handler churn, zero-layout color repaint, and single-pass rendering",
    },
    Scene {
        name: "composition_splitter",
        build: composition_splitter,
        pointer: false,
        guards: "a NavigationView-style outer rounded border (CornerRadius 8,0,0,0; BorderThickness 1,1,0,0) \
                 wrapping 48 colored tiles reflowed by an animated splitter every frame: multi-rect dirty \
                 regions over non-uniform rounded borders must stay analytic with zero PathAtlas churn",
    },
];

/// The scenes whose start is measured phase by phase (`tests/frames.rs`, `startup/<name>`): the
/// build of the scene, its first layout, the recording and the commit of its first frame and the
/// drawing of that frame. They do no per-frame work.
pub const STARTUP_SCENES: &[Scene] = &[
    Scene {
        name: "tiles",
        build: start_of_tiles,
        pointer: false,
        guards: "the start of a wall of 58,696 small tiles, six elements each: construction, the \
                 attachment to the tree, the first measure and arrange, the first recording and \
                 commit of every visual and the first frame (section 9.40)",
    },
    Scene {
        name: "controls",
        build: start_of_controls,
        pointer: false,
        guards: "the start of a form of 1,600 templated controls of the Fluent theme (text boxes, \
                 check boxes, buttons, sliders): control themes, templates, the styles of their \
                 parts and their first layout and frame (section 9.40)",
    },
];

/// What the harness shows once in a process before the first scene of the frames it measures
/// (`tests/frames.rs`): a little of what the scenes are made of. What a process does once (the
/// pages of its code read from the disk, its threads, the fonts, the first layout, recording and
/// drawing of each kind) is then in no scene's numbers, whichever scene the process runs first.
pub const WARM_UP: Scene = Scene {
    name: "warm-up",
    build: warm_up,
    pointer: false,
    guards: "nothing: it is not measured",
};

/// The scene named `name`: a scene of the frames, or `startup/<name>` for a scene of the start;
/// with the features `pdf`, `presentation` and `document`, a scene of those controls as well.
pub fn scene(name: &str) -> Option<&'static Scene> {
    match name.strip_prefix("startup/") {
        Some(name) => STARTUP_SCENES.iter().find(|scene| scene.name == name),
        None => SCENES.iter().find(|scene| scene.name == name).or_else(|| pdf_scene(name)).or_else(|| presentation_scene(name)).or_else(|| document_scene(name)),
    }
}

#[cfg(feature = "pdf")]
fn pdf_scene(name: &str) -> Option<&'static Scene> {
    crate::pdf_scenes::PDF_SCENES.iter().find(|scene| scene.name == name)
}

#[cfg(feature = "presentation")]
fn presentation_scene(name: &str) -> Option<&'static Scene> {
    presentation_scenes().iter().find(|scene| scene.name == name)
}

#[cfg(feature = "document")]
fn document_scene(name: &str) -> Option<&'static Scene> {
    document_scenes().iter().find(|scene| scene.name == name)
}

/// The scenes of the Word editor, with the feature `document`.
#[cfg(feature = "document")]
pub fn document_scenes() -> &'static [Scene] {
    crate::document_scenes::DOCUMENT_SCENES
}

/// The start with a document, whose file is made here, before the time is taken.
#[cfg(feature = "document")]
pub fn opening_document_scene() -> &'static Scene {
    crate::document_scenes::file();
    &crate::document_scenes::OPENING
}

#[cfg(not(feature = "document"))]
fn document_scene(_name: &str) -> Option<&'static Scene> {
    None
}

/// The scenes of slides, with the feature `presentation`.
#[cfg(feature = "presentation")]
pub fn presentation_scenes() -> &'static [Scene] {
    crate::presentation_scenes::PRESENTATION_SCENES
}

/// The start with a presentation, whose file is made here, before the time is taken.
#[cfg(feature = "presentation")]
pub fn opening_scene() -> &'static Scene {
    crate::presentation_scenes::file();
    &crate::presentation_scenes::OPENING
}

#[cfg(not(feature = "presentation"))]
fn presentation_scene(_name: &str) -> Option<&'static Scene> {
    None
}

#[cfg(not(feature = "pdf"))]
fn pdf_scene(_name: &str) -> Option<&'static Scene> {
    None
}

fn brush(argb: u32) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(Color::from_uint32(argb)))
}

const PALETTE: [u32; 6] = [0xFF2563EB, 0xFF16A34A, 0xFFDC2626, 0xFF9333EA, 0xFFEA580C, 0xFF0891B2];

fn label(size: f64, color: &Rc<dyn IBrush>, bold: bool) -> Ref<TextBlock> {
    let text = TextBlock::new();
    text.set_font_size(size);
    text.set_foreground(Some(color.clone()));
    if bold {
        text.set_font_weight(FontWeight::Bold);
    }
    text
}

fn rounded(background: Rc<dyn IBrush>, radius: f64, padding: Thickness, child: &Ref<impl ObjectType + Upcast<Control>>) -> Ref<Border> {
    let border = Border::new();
    border.set_background(Some(background));
    border.set_corner_radius(CornerRadius::uniform(radius));
    border.set_padding(padding);
    border.set_child(child);
    border
}

/// The root of a scene: Roboto, a light background, the content.
fn root(content: &Ref<impl ObjectType + Upcast<Control>>) -> Ref<Control> {
    let grid = Grid::new();
    TextElement::set_font_family_on(&grid, FontFamily::new(Roboto::FAMILY));
    grid.set_background(Some(brush(0xFFEEF0F5)));
    grid.children().add(content);
    grid.upcast()
}

/// A triangle wave over `period` frames, from 0 to 1 and back.
fn wave(frame: i32, period: i32) -> f64 {
    let phase = frame.rem_euclid(period) as f64 / f64::from(period);
    1.0 - (2.0 * phase - 1.0).abs()
}

// --- text ----------------------------------------------------------------------------------------

const TEXT_TILES: usize = 480;

fn text() -> Ref<Control> {
    let ink = brush(0xFF111827);
    let body = brush(0xFF374151);
    let up = brush(0xFF16A34A);
    let down = brush(0xFFDC2626);
    let tiles = WrapPanel::new();
    tiles.set_item_spacing(4.0);
    tiles.set_line_spacing(4.0);
    for index in 0..TEXT_TILES {
        let symbol = label(10.0, &ink, true);
        symbol.set_text(Some(&format!("T{index:03}")));
        let price = label(10.0, &body, false);
        let change = label(10.0, &up, false);
        let bar = Border::new();
        bar.set_height(4.0);
        bar.set_background(Some(brush(PALETTE[index % PALETTE.len()])));
        bar.set_corner_radius(CornerRadius::uniform(2.0));
        let row = StackPanel::new();
        row.set_orientation(Orientation::Horizontal);
        row.set_spacing(4.0);
        for control in [symbol.upcast::<Control>(), price.clone().upcast(), change.clone().upcast(), bar.clone().upcast()] {
            control.set_vertical_alignment(VerticalAlignment::Center);
            row.children().add(control);
        }
        let tile = rounded(brush(0xFFFFFFFF), 6.0, Thickness::symmetric(6.0, 3.0), &row);
        tiles.children().add(&tile);
        let (up, down) = (up.clone(), down.clone());
        let base = 1_000 + (index as i32 * 37) % 9_000;
        let update = move |frame: i32| {
            let cents = base + ((frame + index as i32 * 7) % 200) - 100;
            price.set_text(Some(&format!("{}.{:02}", cents / 100, cents % 100)));
            let delta = cents - base;
            change.set_text(Some(&format!("{}{}.{:02}", if delta >= 0 { "+" } else { "-" }, delta.abs() / 100, delta.abs() % 100)));
            change.set_foreground(Some(if delta >= 0 { up.clone() } else { down.clone() }));
            bar.set_width(4.0 + f64::from((delta + 100) / 10));
        };
        update(0);
        Clock::follow(update);
    }
    let panel = Border::new();
    panel.set_padding(Thickness::uniform(6.0));
    panel.set_child(&tiles);
    root(&panel)
}

// --- paragraph -----------------------------------------------------------------------------------

/// The words of the paragraph: the paragraph patch of the benchmark's patchwork holds three words a
/// tile, about ten thousand at its tier 17.
const PARAGRAPH_WORDS: usize = 6_000;
/// How far apart the words that change in turn are (the step of the benchmark's patchwork).
const PARAGRAPH_STEP: usize = 37;

/// The paragraph in frame `frame`: `words` words a space apart, each its index in five digits, but
/// for one that shows the frame instead, another one every frame. Digits are as wide as one another,
/// so no line of the paragraph breaks at another word for it.
fn paragraph_text(frame: i32, words: usize) -> String {
    let frame = frame.max(0) as usize;
    let changed = frame.wrapping_mul(PARAGRAPH_STEP) % words.max(1);
    let mut text = String::with_capacity(words * 6);
    for word in 0..words {
        if word > 0 {
            text.push(' ');
        }
        let value = if word == changed { frame % 100_000 } else { word };
        text.push_str(&format!("{value:05}"));
    }
    text
}

fn paragraph() -> Ref<Control> {
    let ink = brush(0xFF111827);
    let text = label(10.0, &ink, false);
    text.set_text_wrapping(TextWrapping::Wrap);
    text.set_text(Some(&paragraph_text(0, PARAGRAPH_WORDS)));
    let followed = text.clone();
    Clock::follow(move |frame| followed.set_text(Some(&paragraph_text(frame, PARAGRAPH_WORDS))));
    let panel = Border::new();
    panel.set_padding(Thickness::uniform(6.0));
    panel.set_child(&text);
    root(&panel)
}

// --- list ----------------------------------------------------------------------------------------

const LIST_ITEMS: i32 = 20_000;
const SCROLL_PER_FRAME: f64 = 3.0;

fn card(index: i32) -> Ref<Control> {
    let ink = brush(0xFF111827);
    let body = brush(0xFF4B5563);
    let title = label(14.0, &ink, true);
    title.set_text_wrapping(TextWrapping::Wrap);
    title.set_max_lines(2);
    title.set_text(Some(&format!("Card {index}: a title long enough to wrap onto a second line of the card")));
    let subtitle = label(12.0, &body, false);
    subtitle.set_text(Some(&format!("Posted by author {} \u{2022} {} comments", index % 97, index % 41)));
    let fill = Border::new();
    fill.set_height(6.0);
    fill.set_width(f64::from(index % 100) * 2.0);
    fill.set_horizontal_alignment(HorizontalAlignment::Left);
    fill.set_background(Some(brush(PALETTE[index as usize % PALETTE.len()])));
    fill.set_corner_radius(CornerRadius::uniform(3.0));
    let track = rounded(brush(0xFFE5E7EB), 3.0, Thickness::uniform(0.0), &fill);
    let chips = WrapPanel::new();
    chips.set_item_spacing(4.0);
    chips.set_line_spacing(4.0);
    for chip in 0..4 {
        let text = label(10.0, &ink, false);
        text.set_text(Some(&format!("tag {}", (index + chip) % 23)));
        chips.children().add(rounded(brush(0xFFF3F4F6), 8.0, Thickness::symmetric(6.0, 2.0), &text));
    }
    let column = StackPanel::new();
    column.set_spacing(6.0);
    column.children().add(&title);
    column.children().add(&subtitle);
    column.children().add(&track);
    column.children().add(&chips);
    let frame = rounded(brush(0xFFFFFFFF), 12.0, Thickness::uniform(10.0), &column);
    frame.set_margin(Thickness::new(8.0, 4.0, 8.0, 4.0));
    frame.set_box_shadow(BoxShadows::new(BoxShadow {
        offset_y: 1.0,
        blur: 3.0,
        color: Color::from_argb(0x3D, 0, 0, 0),
        ..BoxShadow::default()
    }));
    frame.upcast()
}

fn list() -> Ref<Control> {
    let items = ItemsControl::new();
    items.set_items_source(Some(ItemsSource::from_values(0..LIST_ITEMS)));
    items.set_items_panel(FuncTemplate::new(|| Some(VirtualizingStackPanel::new().upcast::<Panel>())));
    items.set_item_template(Some(FuncDataTemplate::for_type::<i32>(|index, _| Some(card(*index)), false)));
    let scroller = ScrollViewer::new();
    scroller.set_content(Some(Control::boxed(&items)));
    scroller.set_vertical_scroll_bar_visibility(ScrollBarVisibility::Hidden);
    scroller.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled);
    let follower = scroller.clone();
    Clock::follow(move |frame| follower.set_offset(Vector::new(0.0, f64::from(frame) * SCROLL_PER_FRAME)));
    root(&scroller)
}

// --- transforms ----------------------------------------------------------------------------------

const PANELS: i32 = 12;

fn transforms() -> Ref<Control> {
    let white = brush(0xFFFFFFFF);
    let area = Grid::new();
    area.set_clip_to_bounds(true);
    for panel in 0..PANELS {
        let cells = StackPanel::new();
        cells.set_spacing(3.0);
        for row in 0..6 {
            let line = StackPanel::new();
            line.set_orientation(Orientation::Horizontal);
            line.set_spacing(3.0);
            for column in 0..8 {
                let text = label(9.0, &white, false);
                text.set_text(Some(&format!("{}", row * 8 + column + 1)));
                text.set_horizontal_alignment(HorizontalAlignment::Center);
                text.set_vertical_alignment(VerticalAlignment::Center);
                let cell = rounded(brush(PALETTE[((panel + row + column) % 6) as usize]), 4.0, Thickness::uniform(0.0), &text);
                cell.set_width(22.0);
                cell.set_height(22.0);
                line.children().add(&cell);
            }
            cells.children().add(&line);
        }
        let title = label(13.0, &white, true);
        title.set_text(Some(&format!("Panel {}", panel + 1)));
        let column = StackPanel::new();
        column.set_spacing(8.0);
        column.children().add(&title);
        column.children().add(&cells);
        let card = rounded(brush(0xC01E293B), 12.0, Thickness::uniform(10.0), &column);
        card.set_horizontal_alignment(HorizontalAlignment::Left);
        card.set_vertical_alignment(VerticalAlignment::Top);
        card.set_margin(Thickness::new(f64::from(panel % 4) * 300.0 + 20.0, f64::from(panel / 4) * 250.0 + 20.0, 0.0, 0.0));
        let tilt = RotateTransform::new();
        let shift = TranslateTransform::new();
        let group = TransformGroup::new();
        group.set_children(Transforms::from_items([tilt.clone().upcast::<Transform>(), shift.clone().upcast::<Transform>()]));
        card.set_render_transform(Some((&group).into()));
        area.children().add(&card);
        let target = card.clone();
        Clock::follow(move |frame| {
            let w = wave(frame + panel * 13, 180);
            tilt.set_angle((w - 0.5) * 16.0);
            shift.set_x((w - 0.5) * 60.0);
            shift.set_y((wave(frame + panel * 29, 240) - 0.5) * 40.0);
            target.set_opacity(0.6 + 0.4 * w);
        });
    }
    root(&area)
}

// --- width ---------------------------------------------------------------------------------------

const WIDTH_CARDS: i32 = 300;
const CONTENT_WIDTH: f64 = 1240.0;

fn width() -> Ref<Control> {
    let ink = brush(0xFF111827);
    let body = brush(0xFF4B5563);
    let cards = WrapPanel::new();
    cards.set_item_spacing(6.0);
    cards.set_line_spacing(6.0);
    for index in 0..WIDTH_CARDS {
        let title = label(12.0, &ink, true);
        title.set_text(Some(&format!("Item {index}")));
        let text = label(11.0, &body, false);
        text.set_text_wrapping(TextWrapping::Wrap);
        text.set_max_lines(3);
        text.set_text(Some("A paragraph that wraps over a few lines and keeps its layout while its width holds."));
        let column = StackPanel::new();
        column.set_spacing(2.0);
        column.children().add(&title);
        column.children().add(&text);
        let card = rounded(brush(0xFFFFFFFF), 8.0, Thickness::uniform(6.0), &column);
        card.set_width(150.0 + f64::from(index % 5) * 10.0);
        cards.children().add(&card);
    }
    let content = Grid::new();
    content.set_horizontal_alignment(HorizontalAlignment::Left);
    content.children().add(&cards);
    let follower = content.clone();
    let resize = move |frame: i32| follower.set_width((CONTENT_WIDTH * (0.92 + 0.08 * wave(frame, 120))).round());
    resize(0);
    Clock::follow(resize);
    root(&content)
}

// --- wall ----------------------------------------------------------------------------------------

const WALL_TILES: usize = 20_000;
const WALL_COLUMNS: usize = 200;

/// A tile of a wall: a bordered box around a label and a line of a dot and a value, seven elements.
fn tile(index: usize, label_brush: &Rc<dyn IBrush>, tile_brush: &Rc<dyn IBrush>, dot_brush: &Rc<dyn IBrush>) -> Ref<Border> {
    tile_of(index, WALL_COLUMNS, (5.0, 4.0), 24.0, label_brush, tile_brush, dot_brush)
}

/// A tile `size` points wide and high, at its place on a wall `columns` tiles across that begins
/// `top` points down.
fn tile_of(
    index: usize,
    columns: usize,
    size: (f64, f64),
    top: f64,
    label_brush: &Rc<dyn IBrush>,
    tile_brush: &Rc<dyn IBrush>,
    dot_brush: &Rc<dyn IBrush>,
) -> Ref<Border> {
    let (width, height) = size;
    let dot = height * 0.22;
    let name = label(height * 0.30, label_brush, false);
    name.set_text(Some(&format!("{index:05}")));
    let value = label(height * 0.26, label_brush, false);
    value.set_text(Some(&format!("{:03}", index % 1000)));
    let spot = Border::new();
    spot.set_width(dot);
    spot.set_height(dot);
    spot.set_corner_radius(CornerRadius::uniform(dot / 2.0));
    spot.set_background(Some(dot_brush.clone()));
    spot.set_vertical_alignment(VerticalAlignment::Center);
    let line = StackPanel::new();
    line.set_orientation(Orientation::Horizontal);
    line.set_spacing(dot * 0.5);
    line.children().add(&spot);
    line.children().add(&value);
    let content = StackPanel::new();
    content.children().add(&name);
    content.children().add(&line);
    let tile = Border::new();
    tile.set_width(width);
    tile.set_height(height);
    tile.set_corner_radius(CornerRadius::uniform(1.0));
    tile.set_padding(Thickness::uniform(height * 0.06));
    tile.set_background(Some(tile_brush.clone()));
    tile.set_clip_to_bounds(true);
    tile.set_child(&content);
    Canvas::set_left(&tile, (index % columns) as f64 * (width + 1.0));
    Canvas::set_top(&tile, (index / columns) as f64 * (height + 1.0) + top);
    tile
}

fn wall() -> Ref<Control> {
    wall_with(true)
}

/// The still wall with its clock and without the cursor: the only change of a frame is a few
/// rows at the top.
fn wall_clock() -> Ref<Control> {
    wall_with(false)
}

fn wall_with(cursor_moves: bool) -> Ref<Control> {
    let white = brush(0xFFFFFFFF);
    let blue = brush(0xFF1E40AF);
    let red = brush(0xFFDC2626);
    let canvas = Canvas::new();
    for index in 0..WALL_TILES {
        canvas.children().add(tile(index, &white, &blue, &red));
    }
    let clock = label(14.0, &brush(0xFF111827), true);
    let cursor = Border::new();
    cursor.set_width(24.0);
    cursor.set_height(24.0);
    cursor.set_border_brush(Some(red.clone()));
    cursor.set_border_thickness(Thickness::uniform(2.0));
    let shift = TranslateTransform::new();
    cursor.set_render_transform(Some((&shift).into()));
    canvas.children().add(&clock);
    if cursor_moves {
        canvas.children().add(&cursor);
    }
    let update = move |frame: i32| {
        clock.set_text(Some(&format!("frame {frame:06}")));
        if cursor_moves {
            shift.set_x(200.0 + 400.0 * wave(frame, 300));
            shift.set_y(100.0 + 300.0 * wave(frame, 220));
        }
    };
    update(0);
    Clock::follow(update);
    root(&canvas)
}

// --- moves ---------------------------------------------------------------------------------------

const MOVING_TILES: usize = 4_000;

fn moves() -> Ref<Control> {
    let white = brush(0xFFFFFFFF);
    let blue = brush(0xFF0F766E);
    let red = brush(0xFFEA580C);
    let canvas = Canvas::new();
    let tiles: Rc<Vec<Ref<Border>>> = Rc::new((0..MOVING_TILES).map(|index| tile(index, &white, &blue, &red)).collect());
    for tile in tiles.iter() {
        canvas.children().add(tile);
    }
    Clock::follow(move |frame| {
        // An eighth of the tiles moves each frame.
        let phase = frame.rem_euclid(8) as usize;
        for (index, tile) in tiles.iter().enumerate().skip(phase).step_by(8) {
            let offset = 3.0 * wave(frame + index as i32, 60);
            Canvas::set_left(tile, (index % WALL_COLUMNS) as f64 * 6.0 + offset);
        }
    });
    root(&canvas)
}

// --- lines ---------------------------------------------------------------------------------------

const CHARTS: usize = 600;
const CHART_POINTS: usize = 32;
const CHART_WIDTH: f64 = 96.0;
const CHART_HEIGHT: f64 = 32.0;

fn lines() -> Ref<Control> {
    let ink = brush(0xFF0F766E);
    let panel = WrapPanel::new();
    panel.set_item_spacing(4.0);
    panel.set_line_spacing(4.0);
    let charts: Rc<Vec<Ref<Polyline>>> = Rc::new(
        (0..CHARTS)
            .map(|_| {
                let chart = Polyline::new();
                chart.set_stroke(Some(ink.clone()));
                chart.set_stroke_thickness(1.5);
                chart.set_width(CHART_WIDTH);
                chart.set_height(CHART_HEIGHT);
                panel.children().add(&chart);
                chart
            })
            .collect(),
    );
    let draw = move |frame: i32| {
        let step = CHART_WIDTH / (CHART_POINTS - 1) as f64;
        for (index, chart) in charts.iter().enumerate() {
            let points = (0..CHART_POINTS).map(|point| {
                let angle = 0.11 * f64::from(frame) + 0.37 * index as f64 + 0.53 * point as f64;
                Point::new(point as f64 * step, CHART_HEIGHT * (0.5 + 0.45 * angle.sin()))
            });
            chart.set_points(Some(Points::from_items(points)));
        }
    };
    draw(0);
    Clock::follow(draw);
    root(&panel)
}

// --- items ---------------------------------------------------------------------------------------

const ITEM_BOXES: usize = 6_000;
const ITEM_COLUMNS: usize = 120;
/// One box in this many is drawn anew in a frame, one moves and one leaves and comes back.
const ITEM_STRIDE: usize = 64;

fn items() -> Ref<Control> {
    let colors: Rc<Vec<Rc<dyn IBrush>>> = Rc::new(PALETTE.iter().map(|argb| brush(*argb)).collect());
    let left = |index: usize| (index % ITEM_COLUMNS) as f64 * 8.0;
    let canvas = Canvas::new();
    let boxes: Rc<Vec<Ref<Border>>> = Rc::new(
        (0..ITEM_BOXES)
            .map(|index| {
                // Nothing under it, no clip and nothing the compositor applies: what it draws is
                // an item of the composition visual above the canvas.
                let item = Border::new();
                item.set_width(7.0);
                item.set_height(7.0);
                item.set_corner_radius(CornerRadius::uniform(1.5));
                item.set_background(Some(colors[index % colors.len()].clone()));
                Canvas::set_left(&item, left(index));
                Canvas::set_top(&item, (index / ITEM_COLUMNS) as f64 * 8.0);
                item
            })
            .collect(),
    );
    for (index, item) in boxes.iter().enumerate() {
        if index == ITEM_BOXES / 2 {
            // A composition visual among the items: half of them are painted under it, half over.
            let band = Border::new();
            band.set_width(ITEM_COLUMNS as f64 * 8.0);
            band.set_height(120.0);
            band.set_background(Some(brush(0xFF111827)));
            band.set_opacity(0.5);
            Canvas::set_top(&band, 140.0);
            canvas.children().add(&band);
        }
        canvas.children().add(item);
    }
    let panel = canvas.clone();
    Clock::follow(move |frame| {
        let phase = frame.rem_euclid(ITEM_STRIDE as i32) as usize;
        let turn = frame.rem_euclid(i32::MAX) as usize;
        for (index, item) in boxes.iter().enumerate().skip(phase).step_by(ITEM_STRIDE) {
            item.set_background(Some(colors[(index + turn) % colors.len()].clone()));
        }
        for (index, item) in boxes.iter().enumerate().skip((phase + 21) % ITEM_STRIDE).step_by(ITEM_STRIDE) {
            Canvas::set_left(item, left(index) + 3.0 * wave(frame + index as i32, 60));
        }
        // Out of the tree and back in, over the others.
        for item in boxes.iter().skip((phase + 42) % ITEM_STRIDE).step_by(ITEM_STRIDE) {
            panel.children().remove(item);
            panel.children().add(item);
        }
    });
    root(&canvas)
}

// --- the patches of a patchwork -------------------------------------------------------------------
//
// The scenes that follow each do the per-frame work of one patch of a patchwork screen (a screen
// of patches that each change in their own way), on a whole window: `recolor`, `cards`, `reorder`,
// `deep`, `rows` and `pile`. A paragraph, charts and a still wall are `paragraph`, `lines` and
// `wall`.

/// The size of a tile of these scenes: 150 of them across the window.
const PATCH_TILE: (f64, f64) = (7.5, 7.5);

/// A tile made without its texts and its fill: the elements of [`tile_of`], shown by `bind` and
/// placed by the scene.
struct BoundTile {
    view: Ref<Border>,
    name: Ref<TextBlock>,
    value: Ref<TextBlock>,
}

impl BoundTile {
    fn new(size: (f64, f64), label_brush: &Rc<dyn IBrush>, dot_brush: &Rc<dyn IBrush>) -> Self {
        let (width, height) = size;
        let dot = height * 0.22;
        let name = label(height * 0.30, label_brush, false);
        let value = label(height * 0.26, label_brush, false);
        let spot = Border::new();
        spot.set_width(dot);
        spot.set_height(dot);
        spot.set_corner_radius(CornerRadius::uniform(dot / 2.0));
        spot.set_background(Some(dot_brush.clone()));
        spot.set_vertical_alignment(VerticalAlignment::Center);
        let line = StackPanel::new();
        line.set_orientation(Orientation::Horizontal);
        line.set_spacing(dot * 0.5);
        line.children().add(&spot);
        line.children().add(&value);
        let content = StackPanel::new();
        content.children().add(&name);
        content.children().add(&line);
        let view = Border::new();
        view.set_width(width);
        view.set_height(height);
        view.set_corner_radius(CornerRadius::uniform(1.0));
        view.set_padding(Thickness::uniform(height * 0.06));
        view.set_clip_to_bounds(true);
        view.set_child(&content);
        Self { view, name, value }
    }

    /// Shows tile `index`: its texts and its fill, the colour of `colors` in its turn.
    fn bind(&self, index: usize, colors: &[Rc<dyn IBrush>]) {
        self.name.set_text(Some(&format!("{index:05}")));
        self.value.set_text(Some(&format!("{:03}", index % 1000)));
        self.view.set_background(Some(colors[index % colors.len()].clone()));
    }
}

fn palette() -> Rc<Vec<Rc<dyn IBrush>>> {
    Rc::new(PALETTE.iter().map(|argb| brush(*argb)).collect())
}

/// The frame as an index.
fn turn(frame: i32) -> usize {
    frame.max(0) as usize
}

// --- recolor -------------------------------------------------------------------------------------

const RECOLOR_COLUMNS: usize = 150;
const RECOLOR_ROWS: usize = 96;

fn recolor() -> Ref<Control> {
    let white = brush(0xFFFFFFFF);
    let ink = brush(0xFF111827);
    let colors = palette();
    let canvas = Canvas::new();
    let tiles: Rc<Vec<Ref<Border>>> = Rc::new(
        (0..RECOLOR_COLUMNS * RECOLOR_ROWS)
            .map(|index| tile_of(index, RECOLOR_COLUMNS, PATCH_TILE, 0.0, &white, &colors[index % colors.len()], &ink))
            .collect(),
    );
    for tile in tiles.iter() {
        canvas.children().add(tile);
    }
    Clock::follow(move |frame| {
        // A row a frame, down the wall; every time round each tile takes the next colour.
        let (row, round) = (turn(frame) % RECOLOR_ROWS, turn(frame) / RECOLOR_ROWS + 1);
        for (index, tile) in tiles.iter().enumerate().skip(row * RECOLOR_COLUMNS).take(RECOLOR_COLUMNS) {
            tile.set_background(Some(colors[(index + round) % colors.len()].clone()));
        }
    });
    root(&canvas)
}

// --- grow ----------------------------------------------------------------------------------------

/// The longest text of the label of the `grow` scene, in digits.
const GROW_DIGITS: usize = 24;

fn grow() -> Ref<Control> {
    let white = brush(0xFFFFFFFF);
    let ink = brush(0xFF111827);
    let colors = palette();
    let canvas = Canvas::new();
    for index in 0..RECOLOR_COLUMNS * RECOLOR_ROWS {
        let fill = &colors[index % colors.len()];
        canvas.children().add(&tile_of(index, RECOLOR_COLUMNS, PATCH_TILE, 0.0, &white, fill, &ink));
    }
    // The label takes the size of its text, so every frame changes the desired size of each
    // element from it to the root.
    let text = label(14.0, &white, true);
    let badge = rounded(ink.clone(), 6.0, Thickness::uniform(8.0), &text);
    badge.set_horizontal_alignment(HorizontalAlignment::Left);
    badge.set_vertical_alignment(VerticalAlignment::Top);
    let content = Grid::new();
    content.children().add(&canvas);
    content.children().add(&badge);
    let grow = move |frame: i32| {
        // A digit more or a digit less in every frame, from one digit to the longest text and back.
        let step = turn(frame) % (2 * (GROW_DIGITS - 1));
        let digits = 1 + step.min(2 * (GROW_DIGITS - 1) - step);
        text.set_text(Some(&"0123456789".repeat(3)[..digits]));
    };
    grow(0);
    Clock::follow(grow);
    root(&content)
}

// --- cards ---------------------------------------------------------------------------------------

/// The cards: four fill the window and one is on its way in.
const CARDS: usize = 5;
const CARD_COLUMNS: usize = 60;
const CARD_ROWS: usize = 12;
const CARD_TILE: (f64, f64) = (20.3, 14.5);
/// The frames of a move: the cards move down by a card.
const CARD_FRAMES: i32 = 8;

/// A card: a header over rows of tiles, moved by a render transform.
struct Card {
    panel: Ref<StackPanel>,
    header: Ref<Border>,
    title: Ref<TextBlock>,
    tiles: Vec<BoundTile>,
    shift: Ref<TranslateTransform>,
}

impl Card {
    fn new(label_brush: &Rc<dyn IBrush>, dot_brush: &Rc<dyn IBrush>) -> Self {
        let title = label(CARD_TILE.1 * 0.30, label_brush, true);
        let header = Border::new();
        header.set_width(CARD_COLUMNS as f64 * (CARD_TILE.0 + 1.0) - 1.0);
        header.set_height(CARD_TILE.1);
        header.set_corner_radius(CornerRadius::uniform(1.0));
        header.set_padding(Thickness::uniform(CARD_TILE.1 * 0.06));
        header.set_clip_to_bounds(true);
        header.set_child(&title);
        let shift = TranslateTransform::new();
        let panel = StackPanel::new();
        panel.set_spacing(1.0);
        panel.set_render_transform(Some((&shift).into()));
        panel.children().add(&header);
        let mut tiles = Vec::with_capacity(CARD_COLUMNS * CARD_ROWS);
        for _ in 0..CARD_ROWS {
            let line = StackPanel::new();
            line.set_orientation(Orientation::Horizontal);
            line.set_spacing(1.0);
            for _ in 0..CARD_COLUMNS {
                let tile = BoundTile::new(CARD_TILE, label_brush, dot_brush);
                line.children().add(&tile.view);
                tiles.push(tile);
            }
            panel.children().add(&line);
        }
        Self { panel, header, title, tiles, shift }
    }

    /// Shows card `id`: its title, the fill of its header and every tile.
    fn bind(&self, id: usize, colors: &[Rc<dyn IBrush>]) {
        self.header.set_background(Some(colors[id % colors.len()].clone()));
        self.title.set_text(Some(&format!("Card {id:04}")));
        for (tile, view) in self.tiles.iter().enumerate() {
            view.bind(id * 131 + tile, colors);
        }
    }
}

fn cards() -> Ref<Control> {
    let white = brush(0xFFFFFFFF);
    let ink = brush(0xFF111827);
    let colors = palette();
    // A header and the rows, a point apart, and a point to the next card.
    let pitch = (CARD_ROWS + 1) as f64 * (CARD_TILE.1 + 1.0);
    let canvas = Canvas::new();
    canvas.set_clip_to_bounds(true);
    // The cards in the order of their places, the one on its way in first: in move `m` the card
    // at place `p` shows card `m + CARDS - 1 - p`.
    let placed: VecDeque<Card> = (0..CARDS)
        .map(|place| {
            let card = Card::new(&white, &ink);
            card.bind(CARDS - 1 - place, &colors);
            card.panel.set_z_index(place as i32);
            canvas.children().add(&card.panel);
            card
        })
        .collect();
    let placed = RefCell::new(placed);
    let panel = canvas.clone();
    let moved = Cell::new(0);
    let show = move |frame: i32| {
        let mut placed = placed.borrow_mut();
        let moves = frame / CARD_FRAMES;
        if moves != moved.get() {
            moved.set(moves);
            // The card that went out comes in as another one: out of the tree, bound, back in.
            if let Some(card) = placed.pop_back() {
                panel.children().remove(&card.panel);
                card.bind(turn(moves) + CARDS - 1, &colors);
                panel.children().add(&card.panel);
                placed.push_front(card);
            }
            // A later place lies over an earlier one.
            for (place, card) in placed.iter().enumerate() {
                card.panel.set_z_index(place as i32);
            }
        }
        let along = f64::from(frame % CARD_FRAMES) / f64::from(CARD_FRAMES);
        for (place, card) in placed.iter().enumerate() {
            card.shift.set_y((place as f64 - 1.0 + along) * pitch);
        }
    };
    show(0);
    Clock::follow(show);
    root(&canvas)
}

// --- reorder -------------------------------------------------------------------------------------

const REORDER_ITEMS: usize = 6_000;
/// How far apart the pairs that change places in turn are.
const REORDER_STEP: usize = 37;

fn reorder() -> Ref<Control> {
    let white = brush(0xFFFFFFFF);
    let ink = brush(0xFF111827);
    let colors = palette();
    let items = WrapPanel::new();
    items.set_item_spacing(1.0);
    items.set_line_spacing(1.0);
    for item in 0..REORDER_ITEMS {
        // One to three tiles wide: two that change places move the items after them in their row.
        let units = f64::from(((item as u32).wrapping_mul(2_654_435_761) >> 22) % 3 + 1);
        let tile = BoundTile::new((units * PATCH_TILE.0 + units - 1.0, PATCH_TILE.1), &white, &ink);
        tile.bind(item, &colors);
        items.children().add(&tile.view);
    }
    let panel = items.clone();
    let swapped = Cell::new(None::<usize>);
    Clock::follow(move |frame| {
        // Two neighbours change places, and the two of the frame before change back.
        let children = panel.children();
        if let Some(was) = swapped.get() {
            children.move_item(was, was + 1);
        }
        let swap = turn(frame).wrapping_mul(REORDER_STEP) % (REORDER_ITEMS - 1);
        children.move_item(swap, swap + 1);
        swapped.set(Some(swap));
    });
    root(&items)
}

// --- deep ----------------------------------------------------------------------------------------

const DEEP_COLUMNS: usize = 48;
const DEEP_ROWS: usize = 40;
/// The boxes around a number.
const DEPTH: usize = 12;

fn deep() -> Ref<Control> {
    let white = brush(0xFFFFFFFF);
    let colors = palette();
    let canvas = Canvas::new();
    let numbers: Rc<Vec<Ref<TextBlock>>> = Rc::new(
        (0..DEEP_COLUMNS * DEEP_ROWS)
            .map(|index| {
                let number = label(5.5, &white, true);
                number.set_text(Some(&format!("{:03}", index % 1000)));
                let mut inner: Ref<Control> = number.clone().upcast();
                for level in (0..DEPTH).rev() {
                    let nest = Border::new();
                    nest.set_background(Some(colors[(index + level) % colors.len()].clone()));
                    nest.set_padding(Thickness::uniform(0.5));
                    nest.set_child(&inner);
                    inner = nest.upcast();
                }
                inner.set_width(25.6);
                inner.set_height(19.5);
                Canvas::set_left(&inner, (index % DEEP_COLUMNS) as f64 * 26.6);
                Canvas::set_top(&inner, (index / DEEP_COLUMNS) as f64 * 20.5);
                canvas.children().add(&inner);
                number
            })
            .collect(),
    );
    Clock::follow(move |frame| {
        // A row of numbers a frame.
        let frame = turn(frame);
        for (index, number) in numbers.iter().enumerate().skip(frame % DEEP_ROWS * DEEP_COLUMNS).take(DEEP_COLUMNS) {
            number.set_text(Some(&format!("{:03}", (index + frame) % 1000)));
        }
    });
    root(&canvas)
}

// --- rows ----------------------------------------------------------------------------------------

const ROWS: i32 = 2_000;
const ROW_TILES: usize = 150;
/// The rows the window shows.
const ROWS_SHOWN: i32 = 96;

/// A list whose containers are rows of tiles and have no recycle key: a row that leaves the
/// viewport is dropped and the one that comes in is made anew.
#[repr(C)]
struct UnrecycledRows {
    base: ItemsControl,
    label_brush: Rc<dyn IBrush>,
    dot_brush: Rc<dyn IBrush>,
    colors: Rc<Vec<Rc<dyn IBrush>>>,
}

ferro_class!(UnrecycledRows: ItemsControl);
ferro_impl_classes!(
    UnrecycledRows: FerroObjectImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl,
    TemplatedControlImpl
);

ferro_overrides! { impl StyledElementImpl for UnrecycledRows {
    fn style_key_override(_this: &Self) -> &'static TypeInfo {
        ItemsControl::TYPE
    }
} }

ferro_overrides! { impl ItemsControlImpl for UnrecycledRows {
    fn needs_container_override(_this: &Self, _item: &Option<BoxedValue>, _index: i32) -> (bool, Option<RecycleKey>) {
        (true, None)
    }

    fn create_container_for_item_override(
        this: &Self,
        _item: &Option<BoxedValue>,
        index: i32,
        _recycle_key: Option<RecycleKey>
    ) -> Ref<Control> {
        let row = StackPanel::new();
        row.set_orientation(Orientation::Horizontal);
        row.set_spacing(1.0);
        row.set_margin(Thickness::new(0.0, 0.0, 0.0, 1.0));
        for column in 0..ROW_TILES {
            let tile = BoundTile::new(PATCH_TILE, &this.label_brush, &this.dot_brush);
            tile.bind(turn(index) * ROW_TILES + column, &this.colors);
            row.children().add(&tile.view);
        }
        row.upcast()
    }
} }

fn rows() -> Ref<Control> {
    let rows = instantiate(UnrecycledRows {
        base: ItemsControl::construct(),
        label_brush: brush(0xFFFFFFFF),
        dot_brush: brush(0xFF111827),
        colors: palette(),
    });
    rows.set_items_source(Some(ItemsSource::from_values(0..ROWS)));
    rows.set_items_panel(FuncTemplate::new(|| Some(VirtualizingStackPanel::new().upcast::<Panel>())));
    let scroller = ScrollViewer::new();
    scroller.set_content(Some(Control::boxed(&rows)));
    scroller.set_vertical_scroll_bar_visibility(ScrollBarVisibility::Hidden);
    scroller.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled);
    let follower = scroller.clone();
    Clock::follow(move |frame| {
        // A row a frame.
        let first = frame.rem_euclid(ROWS - ROWS_SHOWN);
        follower.set_offset(Vector::new(0.0, f64::from(first) * (PATCH_TILE.1 + 1.0)));
    });
    root(&scroller)
}

// --- pile ----------------------------------------------------------------------------------------

const PILE_COLUMNS: usize = 100;
const PILE_ROWS: usize = 64;
/// The distance from a tile of the pile to the next; a tile is twice as wide and as high.
const PILE_PITCH: f64 = 12.8;
/// How far apart the tiles that are opaque in turn are.
const PILE_STEP: usize = 37;

fn pile() -> Ref<Control> {
    let white = brush(0xFFFFFFFF);
    let ink = brush(0xFF111827);
    let translucent: Rc<Vec<Rc<dyn IBrush>>> =
        Rc::new(PALETTE.iter().map(|argb| brush((argb & 0x00FF_FFFF) | 0x9900_0000)).collect());
    let opaque = brush(0xFF000000);
    let canvas = Canvas::new();
    let tiles: Vec<Ref<Border>> = (0..PILE_COLUMNS * PILE_ROWS)
        .map(|index| {
            let tile = BoundTile::new((2.0 * PILE_PITCH - 1.0, 2.0 * PILE_PITCH - 1.0), &white, &ink);
            tile.bind(index, &translucent);
            Canvas::set_left(&tile.view, (index % PILE_COLUMNS) as f64 * PILE_PITCH);
            Canvas::set_top(&tile.view, (index / PILE_COLUMNS) as f64 * PILE_PITCH);
            canvas.children().add(&tile.view);
            tile.view
        })
        .collect();
    tiles[0].set_background(Some(opaque.clone()));
    let was = Cell::new(0);
    Clock::follow(move |frame| {
        // The tile that was opaque takes its translucent fill again and another one is opaque.
        let (before, now) = (was.get(), turn(frame).wrapping_mul(PILE_STEP) % tiles.len());
        tiles[before].set_background(Some(translucent[before % translucent.len()].clone()));
        tiles[now].set_background(Some(opaque.clone()));
        was.set(now);
    });
    root(&canvas)
}

// --- theme switching ------------------------------------------------------------------------------

const THEME_SWITCH_ROWS: usize = 30;

fn theme_switch() -> Ref<Control> {
    let scope = ThemeVariantScope::new();
    scope.set_requested_theme_variant(Some(ThemeVariant::light()));
    let rows = StackPanel::new();
    rows.set_spacing(4.0);
    rows.set_margin(Thickness::uniform(8.0));
    for index in 0..THEME_SWITCH_ROWS {
        let row = StackPanel::new();
        row.set_orientation(Orientation::Horizontal);
        row.set_spacing(10.0);

        let title = TextBlock::new();
        title.set_text(Some(&format!("Control row {index:03}")));
        title.set_width(120.0);
        title.set_vertical_alignment(VerticalAlignment::Center);

        let button = Button::new();
        button.set_content(Some(Rc::new(format!("Action {index:02}")) as BoxedValue));

        let check = CheckBox::new();
        check.set_content(Some(Rc::new(String::from("Enabled")) as BoxedValue));
        check.set_is_checked(Some(index % 2 == 0));

        let input = TextBox::new();
        input.set_text(Some(&format!("Sample value {index:03}")));
        input.set_width(200.0);

        let slider = Slider::new();
        slider.set_minimum(0.0);
        slider.set_maximum(100.0);
        slider.set_range_value(((index * 7) % 100) as f64);
        slider.set_width(160.0);

        let badge = TextBlock::new();
        badge.set_text(Some(if index % 3 == 0 { "Active" } else { "Ready" }));
        badge.set_vertical_alignment(VerticalAlignment::Center);

        row.children().add(&title);
        row.children().add(&button);
        row.children().add(&check);
        row.children().add(&input);
        row.children().add(&slider);
        row.children().add(&badge);
        rows.children().add(&row);
    }
    let scroller = ScrollViewer::new();
    scroller.set_content(Some(Control::boxed(&rows)));
    scroller.set_vertical_scroll_bar_visibility(ScrollBarVisibility::Hidden);
    scroller.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled);
    scope.set_child(&scroller.upcast::<Control>());
    let scope_for_clock = scope.clone();
    Clock::follow(move |frame| {
        let variant = if frame % 2 == 0 { ThemeVariant::light() } else { ThemeVariant::dark() };
        scope_for_clock.set_requested_theme_variant(Some(variant));
    });
    root(&scope)
}

// --- composition_splitter ------------------------------------------------------------------------

const SPLITTER_TILES: usize = 48;

fn composition_splitter() -> Ref<Control> {
    let ink = brush(0xFF111827);
    let tiles = WrapPanel::new();
    tiles.set_item_spacing(10.0);
    tiles.set_line_spacing(10.0);
    tiles.set_margin(Thickness::uniform(12.0));
    for index in 0..SPLITTER_TILES {
        let hex = PALETTE[index % PALETTE.len()];
        let caption = label(10.0, &ink, false);
        caption.set_text(Some(&format!("{:06X}", hex & 0x00FF_FFFF)));
        caption.set_margin(Thickness::new(6.0, 6.0, 0.0, 0.0));
        let card = rounded(brush(hex), 4.0, Thickness::uniform(0.0), &caption);
        card.set_width(84.0);
        card.set_height(84.0);
        tiles.children().add(&card);
    }

    let left_pane = Border::new();
    left_pane.set_horizontal_alignment(HorizontalAlignment::Left);
    left_pane.set_clip_to_bounds(true);
    left_pane.set_child(&tiles);

    let splitter_bar = Border::new();
    splitter_bar.set_width(4.0);
    splitter_bar.set_background(Some(brush(0xFFD1D5DB)));

    let hint = label(12.0, &brush(0xFF374151), false);
    hint.set_text(Some("Resize me"));
    hint.set_margin(Thickness::new(16.0, 16.0, 0.0, 0.0));

    let split_row = StackPanel::new();
    split_row.set_orientation(Orientation::Horizontal);
    split_row.children().add(&left_pane);
    split_row.children().add(&splitter_bar);
    split_row.children().add(&hint);

    // Mirrors NavigationViewContentGrid (`CornerRadius="8,0,0,0"`, `BorderThickness="1,1,0,0"`):
    // exercises BorderRenderHelper's non-uniform StreamGeometry background and CombinedGeometry
    // Exclude partial rounded border under multi-rect dirty regions generated by tile reflow.
    let content_frame = Border::new();
    content_frame.set_margin(Thickness::new(200.0, 40.0, 0.0, 0.0));
    content_frame.set_background(Some(brush(0xFFF9FAFB)));
    content_frame.set_border_brush(Some(brush(0xFFE5E7EB)));
    content_frame.set_border_thickness(Thickness::new(1.0, 1.0, 0.0, 0.0));
    content_frame.set_corner_radius(CornerRadius::new(8.0, 0.0, 0.0, 0.0));
    content_frame.set_child(&split_row);

    let follower = left_pane.clone();
    let resize = move |frame: i32| {
        follower.set_width((340.0 + 420.0 * wave(frame, 120)).round());
    };
    resize(0);
    Clock::follow(resize);
    root(&content_frame)
}

// --- the warm-up ----------------------------------------------------------------------------------

const WARM_UP_TILES: usize = 96;

fn warm_up() -> Ref<Control> {
    let ink = brush(0xFF111827);
    let stroke = brush(0xFF0F766E);
    let tiles = WrapPanel::new();
    tiles.set_item_spacing(4.0);
    tiles.set_line_spacing(4.0);
    let step = CHART_WIDTH / (CHART_POINTS - 1) as f64;
    for index in 0..WARM_UP_TILES {
        let name = label(10.0, &ink, index % 2 == 0);
        let chart = Polyline::new();
        chart.set_stroke(Some(stroke.clone()));
        chart.set_stroke_thickness(1.5);
        chart.set_width(CHART_WIDTH);
        chart.set_height(CHART_HEIGHT);
        let row = StackPanel::new();
        row.set_orientation(Orientation::Horizontal);
        row.set_spacing(4.0);
        row.children().add(&name);
        row.children().add(&chart);
        let tile = rounded(brush(PALETTE[index % PALETTE.len()]), 6.0, Thickness::symmetric(6.0, 3.0), &row);
        tiles.children().add(&tile);
        let update = move |frame: i32| {
            name.set_text(Some(&format!("W{:03}", (frame + index as i32) % 1_000)));
            let points = (0..CHART_POINTS).map(|point| {
                let angle = 0.11 * f64::from(frame) + 0.37 * index as f64 + 0.53 * point as f64;
                Point::new(point as f64 * step, CHART_HEIGHT * (0.5 + 0.45 * angle.sin()))
            });
            chart.set_points(Some(Points::from_items(points)));
        };
        update(0);
        Clock::follow(update);
    }
    root(&tiles)
}

// --- the start of a scene -------------------------------------------------------------------------

/// The tiles of the densest wall a window of 1280 by 820 points holds: 319 across and 184 down,
/// 3 points wide and high, a point apart.
const START_COLUMNS: usize = 319;
const START_ROWS: usize = 184;

fn start_of_tiles() -> Ref<Control> {
    let white = brush(0xFFFFFFFF);
    let blue = brush(0xFF1E40AF);
    let red = brush(0xFFDC2626);
    let canvas = Canvas::new();
    canvas.set_clip_to_bounds(true);
    for index in 0..START_COLUMNS * START_ROWS {
        canvas.children().add(tile_of(index, START_COLUMNS, (3.0, 3.0), 80.0, &white, &blue, &red));
    }
    root(&canvas)
}

/// The rows of the form: each a label, a text box, a check box, a button and a slider.
const START_ROWS_OF_CONTROLS: usize = 400;

fn start_of_controls() -> Ref<Control> {
    let ink = brush(0xFF111827);
    let rows = StackPanel::new();
    rows.set_spacing(4.0);
    for index in 0..START_ROWS_OF_CONTROLS {
        let name = label(13.0, &ink, false);
        name.set_text(Some(&format!("Record {index:04}")));
        name.set_width(110.0);
        name.set_vertical_alignment(VerticalAlignment::Center);
        let text = TextBox::new();
        text.set_text(Some(&format!("value {}", index * 37 % 1000)));
        text.set_width(220.0);
        let check = CheckBox::new();
        check.set_content(Some(Rc::new(String::from("Enabled")) as BoxedValue));
        check.set_is_checked(Some(index % 3 == 0));
        let button = Button::new();
        button.set_content(Some(Rc::new(String::from("Apply")) as BoxedValue));
        let slider = Slider::new();
        slider.set_minimum(0.0);
        slider.set_maximum(100.0);
        slider.set_range_value((index % 100) as f64);
        slider.set_width(200.0);
        let row = StackPanel::new();
        row.set_orientation(Orientation::Horizontal);
        row.set_spacing(12.0);
        row.children().add(&name);
        row.children().add(&text);
        row.children().add(&check);
        row.children().add(&button);
        row.children().add(&slider);
        rows.children().add(&row);
    }
    let scroller = ScrollViewer::new();
    scroller.set_content(Some(Control::boxed(&rows)));
    scroller.set_vertical_scroll_bar_visibility(ScrollBarVisibility::Hidden);
    scroller.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled);
    root(&scroller)
}
