//! What a window shows depends on its state alone, whatever happened before: a window that went through a random history of sizes,
//! scales and changes shows the picture of a new window made in the state it ended in. The window has all that is kept from frame to
//! frame (docs/porting/desktop-performance.md, section 8.6): a wallpaper and a plate with a `BitmapCache` each, content the compositor keeps in
//! surfaces of its own, a sheet of acrylic over it, a scrolled part, and texts.
//!
//! The check for any target of Skia: the tests of this crate have it for a window in memory, and the GPU backends include this file
//! by its path.

use ferroui_base::media::text_formatting::GlyphInfo;
use ferroui_base::media::{
    AcrylicBrush, BitmapCache, BoxShadows, CacheMode, Color, DrawingContext, GlyphInfoList, GlyphRun, IBrush, ImmutableBlurEffect,
    MediaContext, SolidColorBrush, TextOptions, TextRenderingMode, Typeface,
};
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{IAssetLoader, IFontManagerImpl, IPlatformGraphics, IPlatformRenderInterface, StandardAssetLoader};
use ferroui_base::rendering::composition::{
    CompositingRenderer, Compositor, ElementComposition, ICompositionObjectAnimations, RenderSurfaces,
};
use ferroui_base::rendering::{IHitTester, IPresentationSource, IRenderLoop, IRenderLoopTask, IRenderer};
use ferroui_base::threading::Dispatcher;
use ferroui_base::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How many random histories are tried, and how many steps each has. 60 of them show each fault that was found so; for a change of what
/// is kept from frame to frame, try 300.
const HISTORIES: u64 = 60;
const STEPS: u32 = 10;

/// The sizes and scales of the window. The first two sizes have the same pixels at the first two scales.
const SIZES: [(f64, f64); 4] = [(320.0, 240.0), (256.0, 192.0), (192.0, 256.0), (300.0, 200.0)];
const SCALES: [f64; 3] = [1.0, 1.25, 2.0];
const SCROLLS: [f64; 4] = [0.0, 24.0, 61.0, 150.0];
const SLIDES: [(f64, f64); 3] = [(0.0, 0.0), (-3.5, 0.25), (-1.3, 6.0)];
const NOTES: usize = 3;

/// The time of a frame, and how long something fades in.
const FRAME: Duration = Duration::from_millis(16);
const FADE: Duration = Duration::from_millis(155);
const SHEET_BEGINS_WITH: f32 = 0.75;

/// The part of the wallpaper that changes its color.
const CHANGING: u32 = 13;

/// What the root of the wallpaper paints.
const GROUNDS: [u32; 2] = [0xff30_4060, 0xff58_3850];

fn hill_color(at: u32) -> u32 {
    0xff30_4060 + at * 0x0009_0d05
}

/// How far a picture may be from the one of the new window: by how many steps of a channel any pixel, and how many pixels by more,
/// up to how many steps.
#[derive(Clone, Copy)]
pub(crate) struct Tolerance {
    pub(crate) unseen: u8,
    pub(crate) pixels: usize,
    pub(crate) steps: u8,
}

/// What a window is drawn to. It keeps the pixels of the last frame.
pub(crate) trait Screen {
    fn surface(&self) -> Arc<dyn IPlatformRenderSurface>;
    /// The size and the scale of the frames from now on.
    fn resize(&self, size: PixelSize, scaling: f64);
    /// The size and the bytes of the last frame, four for a pixel.
    fn picture(&self) -> (PixelSize, Vec<u8>);
}

/// What draws the windows.
pub(crate) struct Backend {
    pub(crate) render_interface: Rc<dyn IPlatformRenderInterface>,
    pub(crate) fonts: Rc<dyn IFontManagerImpl>,
    pub(crate) graphics: Option<Arc<dyn IPlatformGraphics>>,
    pub(crate) screen: fn() -> Rc<dyn Screen>,
    /// How round the corners of the tiles are. In memory a curved edge is rounded by the clip around the shape, which is another one
    /// where a part of the window is drawn again (`held_drawing_tests`): there they are square, and every other pixel counts.
    pub(crate) corner_radius: f32,
    pub(crate) tolerance: Tolerance,
    /// How many pixels of one row are lost after each history of [`at_the_edge`].
    pub(crate) lost_at_the_edge: [usize; AT_THE_EDGE],
}

/// How many histories there are for rows that begin at the edge of a clip which is between two pixels.
pub(crate) const AT_THE_EDGE: usize = 5;

/// Ganesh asks each shape whether a clip cuts it, and draws the row of pixels at such an edge only with a shape that is not cut, here a tile
/// that is drawn whole.
fn at_the_edge() -> [(&'static str, Vec<Step>); AT_THE_EDGE] {
    let mut scrolled = vec![Step::Sheet(false), Step::Scale(1)];
    scrolled.extend((0..60).map(|at| Step::Scroll((at + 1) % 2)));
    scrolled.push(Step::Under(3));
    [
        // The notes and the sheet are over the end of the first tile, and a part of the window is drawn again: the tile is cut.
        ("notes come", vec![Step::ScaleThenSize(3, 1), Step::Notes(2, 0)]),
        ("the sheet opens", vec![Step::SizeAndScale(3, 1), Step::Open]),
        ("the sheet fades in", vec![Step::HideAndShow(3, 1), Step::Fade(Fading::Sheet, 0.0)]),
        // The viewport is drawn from a kept picture, in which it is clipped as it is in the window.
        ("the viewport is kept", vec![Step::Sheet(false), Step::Scale(1), Step::Under(20)]),
        // The list is, below the clip of the viewport: that cuts the picture.
        ("the list is kept", scrolled),
    ]
}

/// A sequence of numbers that looks random and is the same in every run.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 24) as usize) % limit
    }
}

/// What a window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct State {
    size: usize,
    scale: usize,
    scroll: usize,
    /// How far the card is from its place.
    slide: usize,
    /// Whether the sheet is in the window, and whether it is visible there.
    sheet: bool,
    is_sheet_visible: bool,
    is_card_visible: bool,
    /// How many notes the sheet has.
    notes: usize,
    changed: bool,
    /// The color that the root of the wallpaper paints itself.
    ground: bool,
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Size(usize),
    Scale(usize),
    /// Both in one batch.
    SizeAndScale(usize, usize),
    /// Each in a batch and a frame of its own.
    SizeThenScale(usize, usize),
    ScaleThenSize(usize, usize),
    /// Hidden, and shown again in another size and scale.
    HideAndShow(usize, usize),
    Sheet(bool),
    /// The sheet is opened and fades in.
    Open,
    /// The part fades in, from nothing or from what a sheet begins with.
    Fade(Fading, f32),
    /// This many notes in the sheet, which come and go one by one, with some frames between them.
    Notes(usize, usize),
    ShowSheet(bool),
    ShowCard(bool),
    /// The card slides to another place and rests between two pixels.
    Slide(usize),
    Scroll(usize),
    Change(bool),
    /// The root of the wallpaper paints another color, and nothing below it changes.
    Ground(bool),
    /// Frames in which nothing changes.
    Still(usize),
    /// Frames in which a pane of glass over the window moves, so that all below it is drawn again unchanged.
    Under(usize),
}

#[derive(Clone, Copy, Debug)]
enum Fading {
    List,
    Card,
    Sheet,
    /// The notes, below the sheet.
    Notes,
}

impl Step {
    fn random(numbers: &mut Numbers) -> Step {
        let (size, scale) = (numbers.below(SIZES.len()), numbers.below(SCALES.len()));
        match numbers.below(25) {
            0 => Step::Size(size),
            1 => Step::Scale(scale),
            2 => Step::SizeAndScale(size, scale),
            3 => Step::SizeThenScale(size, scale),
            4 => Step::ScaleThenSize(size, scale),
            5 => Step::HideAndShow(size, scale),
            6 | 7 => Step::Sheet(numbers.below(3) != 0),
            8 => Step::Scroll(numbers.below(SCROLLS.len())),
            9 => Step::Change(numbers.below(2) == 0),
            10 => Step::Still(1 + numbers.below(3)),
            11 | 12 => Step::Open,
            13 | 14 => {
                let part = [Fading::List, Fading::Card, Fading::Sheet, Fading::Notes][numbers.below(4)];
                Step::Fade(part, [0.0, SHEET_BEGINS_WITH][numbers.below(2)])
            }
            15..=17 => Step::Notes(numbers.below(NOTES + 1), numbers.below(4)),
            18 => Step::ShowSheet(numbers.below(3) != 0),
            19 => Step::ShowCard(numbers.below(3) != 0),
            20 => Step::Slide(numbers.below(SLIDES.len())),
            21 => Step::Ground(numbers.below(2) == 0),
            _ => Step::Under(1 + numbers.below(12)),
        }
    }
}

type Drawing = Box<dyn Fn(&mut DrawingContext, Size)>;

/// A visual that draws what it was given.
#[repr(C)]
struct Part {
    base: Visual,
    drawing: RefCell<Option<Drawing>>,
    /// Whether it has a composition visual of its own whatever it draws.
    is_apart: Cell<bool>,
}

ferro_class!(Part: Visual);
ferro_impl_classes!(Part: FerroObjectImpl, StyledElementImpl);

impl VisualImpl for Part {
    fn render(this: &Self, context: &mut DrawingContext) {
        if let Some(drawing) = &*this.drawing.borrow() {
            drawing(context, this.bounds().size());
        }
    }

    fn requires_composition_visual(this: &Self) -> bool {
        this.is_apart.get()
    }
}

impl Part {
    fn new(is_apart: bool, drawing: Option<Drawing>) -> Ref<Self> {
        instantiate!(Self { base: Visual::construct(), drawing: RefCell::new(drawing), is_apart: Cell::new(is_apart) })
    }

    fn filled(brush: Rc<dyn IBrush>, corner_radius: f32) -> Ref<Self> {
        Self::new(false, Some(fill(brush, corner_radius)))
    }

    fn text(run: &Rc<GlyphRun>) -> Ref<Self> {
        let (run, brush) = (run.clone(), solid(0xff10_1828));
        Self::new(false, Some(Box::new(move |context, _| context.draw_glyph_run(Some(&brush), &run))))
    }

    fn add(&self, child: &Ref<Part>) {
        self.visual_children().add(child.clone().upcast());
        self.children_changed();
    }

    fn remove(&self, child: &Ref<Part>) {
        self.visual_children().remove(&child.clone().upcast());
        self.children_changed();
    }

    fn children_changed(&self) {
        self.invalidate_visual();
        if let Some(source) = self.presentation_source() {
            source.renderer().recalculate_children(self);
        }
    }
}

fn fill(brush: Rc<dyn IBrush>, corner_radius: f32) -> Drawing {
    Box::new(move |context, size| context.fill_rectangle(&brush, Rect::from_size(size), corner_radius))
}

fn solid(color: u32) -> Rc<dyn IBrush> {
    SolidColorBrush::with_color(Color::from_uint32(color)).into()
}

fn text(text: &str, size: f64) -> Rc<GlyphRun> {
    let typeface = Typeface::default_typeface().glyph_typeface();
    let scale = size / f64::from(typeface.metrics().design_em_height);
    let glyphs = text.chars().enumerate().map(|(at, character)| {
        let glyph = typeface.character_to_glyph_map().get_glyph(character as i32);
        let advance = typeface.try_get_horizontal_glyph_advance(glyph).unwrap_or_default();
        GlyphInfo::new(glyph, at as i32, f64::from(advance) * scale)
    });
    let glyphs = GlyphInfoList::from(glyphs.collect::<Vec<_>>());
    GlyphRun::new(typeface.clone(), size, text.into(), glyphs, None, 0)
}

struct Source {
    root: Ref<Part>,
    size: Cell<Size>,
    scaling: Cell<f64>,
    renderer: RefCell<Option<Rc<CompositingRenderer>>>,
}

impl IPresentationSource for Source {
    fn root_visual(&self) -> Option<Ref<Visual>> {
        Some(self.root.clone().upcast())
    }

    fn render_scaling(&self) -> f64 {
        self.scaling.get()
    }

    fn renderer(&self) -> Rc<dyn IRenderer> {
        self.renderer.borrow().clone().expect("the window has a renderer")
    }

    fn layout_root(&self) -> Rc<dyn layout::ILayoutRoot> {
        unimplemented!("the parts are placed without a layout")
    }

    fn layout_root_scaling(&self) -> f64 {
        self.scaling.get()
    }

    fn client_size(&self) -> Size {
        self.size.get()
    }

    fn hit_tester(&self) -> Rc<dyn IHitTester> {
        self.renderer.borrow().clone().expect("the window has a renderer")
    }

    fn input_root(&self) -> Rc<dyn input::IInputRoot> {
        unimplemented!("the window has no input")
    }
}

/// A render loop that ticks when it is told to, and only while somebody wants a tick: after a frame that asks for no other one it
/// sleeps until it is woken, as the loop of a window does.
#[derive(Default)]
struct SleepyLoop {
    tasks: Mutex<Vec<Arc<dyn IRenderLoopTask>>>,
    is_awake: AtomicBool,
}

impl IRenderLoop for SleepyLoop {
    fn add(&self, task: Arc<dyn IRenderLoopTask>) {
        self.tasks.lock().unwrap().push(task);
        self.wakeup();
    }

    fn remove(&self, task: &Arc<dyn IRenderLoopTask>) {
        self.tasks.lock().unwrap().retain(|other| !Arc::ptr_eq(other, task));
    }

    fn runs_in_background(&self) -> bool {
        false
    }

    fn wakeup(&self) {
        self.is_awake.store(true, Ordering::SeqCst);
    }
}

impl SleepyLoop {
    fn tick(&self) {
        if self.is_awake.swap(false, Ordering::SeqCst) {
            let tasks = self.tasks.lock().unwrap().clone();
            if tasks.iter().fold(false, |wants_another, task| task.render() | wants_another) {
                self.wakeup();
            }
        }
    }
}

/// The compositor of some windows.
struct Desk {
    compositor: Rc<Compositor>,
    render_loop: Arc<SleepyLoop>,
    time: Rc<Cell<Duration>>,
    screen: fn() -> Rc<dyn Screen>,
    corner_radius: f32,
    /// Where the rows of the lists begin.
    rows_at: f64,
}

impl Desk {
    fn new(backend: &Backend, rows_at: f64) -> Self {
        let graphics = backend.graphics.clone();
        let render_loop = Arc::new(SleepyLoop::default());
        let time = Rc::new(Cell::new(Duration::ZERO));
        let clock = time.clone();
        let scheduler = MediaContext::instance().scheduler();
        let compositor = Compositor::with_scheduler(
            render_loop.clone(),
            graphics,
            true,
            &scheduler,
            Dispatcher::ui_thread(),
            None,
            Some(Rc::new(move || clock.get())),
        );
        Self { compositor, render_loop, time, screen: backend.screen, corner_radius: backend.corner_radius, rows_at }
    }

    fn frame(&self) {
        self.time.set(self.time.get() + FRAME);
        Dispatcher::ui_thread().run_jobs(None);
        self.render_loop.tick();
        Dispatcher::ui_thread().run_jobs(None);
    }
}

struct Window<'a> {
    desk: &'a Desk,
    state: State,
    renderer: Rc<CompositingRenderer>,
    source: Rc<Source>,
    screen: Rc<dyn Screen>,
    root: Ref<Part>,
    wallpaper: Ref<Part>,
    /// The parts of the wallpaper, with their places in it.
    hills: Vec<(Ref<Part>, Rect)>,
    /// What has a `BitmapCache` as well, but fills nothing and stays where it is: one corner of what is in it goes with the size of the
    /// window, and the rest is where it was.
    plate: Ref<Part>,
    corner: Ref<Part>,
    viewport: Ref<Part>,
    list: Ref<Part>,
    card: Ref<Part>,
    sheet: Ref<Part>,
    /// What holds the notes of the sheet, and those there can be.
    notes: Ref<Part>,
    each_note: Vec<Ref<Part>>,
    pane: Ref<Part>,
}

impl<'a> Window<'a> {
    fn new(desk: &'a Desk, state: State) -> Self {
        let corner = desk.corner_radius;
        let root = Part::new(true, None);
        TextOptions::set_text_rendering_mode(&root, TextRenderingMode::Antialias);

        let wallpaper = Part::new(true, None);
        wallpaper.set_cache_mode(BitmapCache::new().upcast::<CacheMode>());
        wallpaper.set_clip_to_bounds(true);
        let hills: Vec<_> = (1..14u32)
            .map(|at| {
                let (part, x, y) = (f64::from(at) / 14.0, f64::from(at * 5 % 14) / 14.0, f64::from(at * 3 % 7) / 7.0);
                let place = match at {
                    // Behind the sheet.
                    CHANGING => Rect::new(0.66, 0.62, 0.2, 0.25),
                    _ => Rect::new(x, y, 0.11 + part * 0.2, 0.17),
                };
                (Part::filled(solid(hill_color(at)), corner), place)
            })
            .collect();
        for (hill, _) in &hills {
            wallpaper.add(hill);
        }
        *wallpaper.drawing.borrow_mut() = Some(fill(solid(GROUNDS[0]), 0.0));

        let (label, small) = (text("Quick settings", 11.0), text("Network 42", 8.0));
        let plate = Part::new(true, None);
        plate.set_cache_mode(BitmapCache::new().upcast::<CacheMode>());
        for place in [Rect::new(0.0, 0.0, 6.0, 6.0), Rect::new(8.0, 14.0, 22.0, 10.0)] {
            let tile = Part::filled(solid(0xffe8_d8a0), corner);
            tile.set_bounds(place);
            plate.add(&tile);
        }
        let name = Part::text(&small);
        name.set_bounds(Rect::new(8.0, 1.0, 50.0, 10.0));
        plate.add(&name);
        let of_the_plate = Part::filled(solid(0xffe8_d8a0), corner);
        plate.add(&of_the_plate);

        let viewport = Part::new(true, None);
        viewport.set_clip_to_bounds(true);
        let list = Part::new(true, None);
        for row in 0..40u32 {
            let (tile, name) = (Part::filled(solid(0xffc0_d0e0 - row * 0x0003_0201), corner), Part::text(&small));
            let y = desk.rows_at + f64::from(row) * 11.0;
            tile.set_bounds(Rect::new(2.0, y, 90.0, 10.0));
            name.set_bounds(Rect::new(6.0, y, 80.0, 10.0));
            list.add(&tile);
            list.add(&name);
        }
        viewport.add(&list);

        let tiles = |part: &Ref<Part>, color: u32| {
            for at in 0..40u32 {
                let tile = Part::filled(solid(color.wrapping_add(at * 0x0004_0201)), corner);
                tile.set_bounds(Rect::new(4.0 + f64::from(at % 8) * 12.0, 20.0 + f64::from(at / 8) * 12.0, 10.0, 10.0));
                part.add(&tile);
            }
            let name = Part::text(&label);
            name.set_bounds(Rect::new(6.0, 3.0, 90.0, 14.0));
            part.add(&name);
        };
        let card = Part::new(true, None);
        card.set_clip_to_bounds(true);
        tiles(&card, 0xff70_8040);

        let sheet = Part::new(true, None);
        sheet.set_clip_to_bounds(true);
        let acrylic = AcrylicBrush::new();
        acrylic.set_tint_color(Color::from_uint32(0xffe0_e4f0));
        acrylic.set_tint_opacity(0.3);
        let ground = Part::filled(acrylic.into(), corner);
        ground.set_bounds(Rect::new(0.0, 0.0, 110.0, 90.0));
        sheet.add(&ground);
        tiles(&sheet, 0x8080_90c0);
        let notes = Part::new(true, None);
        let each_note: Vec<_> = (0..NOTES)
            .map(|at| {
                let (note, icon, name) = (Part::new(at == 1, None), Part::filled(solid(0xffb8_3f69), corner), Part::text(&small));
                let ground = Part::filled(solid(0xfff0_f4ff), corner);
                ground.set_bounds(Rect::new(0.0, 0.0, 90.0, 14.0));
                icon.set_bounds(Rect::new(2.0, 2.0, 10.0, 10.0));
                name.set_bounds(Rect::new(16.0, 2.0, 70.0, 10.0));
                [&ground, &icon, &name].into_iter().for_each(|part| note.add(part));
                note
            })
            .collect();
        notes.set_bounds(Rect::new(4.0, 24.0, 96.0, 50.0));
        sheet.add(&notes);

        let pane = Part::new(true, None);
        let glass = Part::filled(solid(0x0800_0000), 0.0);
        pane.add(&glass);
        glass.set_bounds(Rect::new(0.0, 0.0, 320.0, 256.0));

        for part in [&wallpaper, &plate, &viewport, &card, &pane] {
            root.add(part);
        }

        let source = Rc::new(Source {
            root: root.clone(),
            size: Cell::default(),
            scaling: Cell::new(1.0),
            renderer: RefCell::new(None),
        });
        let as_source: Rc<dyn IPresentationSource> = source.clone();
        let weak: Weak<dyn IPresentationSource> = Rc::downgrade(&as_source);
        let screen = (desk.screen)();
        let surface = screen.surface();
        let surfaces: RenderSurfaces = Arc::new(move || vec![surface.clone()]);
        let renderer = CompositingRenderer::with_weak_root(weak, &desk.compositor, surfaces);
        *source.renderer.borrow_mut() = Some(renderer.clone());
        root.set_presentation_source_for_root_visual(Some(as_source));
        renderer.set_root(Some(root.clone().upcast()));

        let first = State { sheet: false, notes: 0, changed: false, ground: false, ..state };
        let mut window = Self {
            desk,
            state: first,
            renderer,
            source,
            screen,
            root,
            wallpaper,
            hills,
            plate,
            corner: of_the_plate,
            viewport,
            list,
            card,
            sheet,
            notes,
            each_note,
            pane,
        };
        window.show(state);
        window.renderer.start();
        window.settle();
        window
    }

    /// Gives all parts the places and colors of `state`; a frame draws them.
    fn show(&mut self, state: State) {
        let (width, height) = SIZES[state.size];
        self.source.size.set(Size::new(width, height));
        self.source.scaling.set(SCALES[state.scale]);
        self.screen.resize(PixelSize::from_size(Size::new(width, height), SCALES[state.scale]), SCALES[state.scale]);
        self.root.set_bounds(Rect::new(0.0, 0.0, width, height));
        self.wallpaper.set_bounds(Rect::new(0.0, 0.0, width, height));
        for (hill, place) in &self.hills {
            hill.set_bounds(Rect::new(place.x * width, place.y * height, place.width * width, place.height * height));
        }
        // What is in the plate takes a quarter of the window: as many pixels wherever the window has as many. The plate itself has one place.
        let (across, down) = (width / 4.0, height / 4.0);
        self.plate.set_bounds(Rect::new(104.0, 6.0, 80.0, 64.0));
        self.corner.set_bounds(Rect::new(across - 6.0, down - 6.0, 6.0, 6.0));
        let [list, card, sheet] = places(state);
        self.viewport.set_bounds(list);
        self.list.set_bounds(Rect::new(0.0, -SCROLLS[state.scroll], 96.0, 440.0));
        self.card.set_bounds(card);
        self.sheet.set_bounds(sheet);
        self.pane.set_bounds(Rect::new(0.0, 0.0, width, height));
        if state.changed != self.state.changed {
            let brush = solid(if state.changed { 0xffe0_4020 } else { hill_color(CHANGING) });
            let hill = &self.hills[CHANGING as usize - 1].0;
            *hill.drawing.borrow_mut() = Some(fill(brush, self.desk.corner_radius));
            hill.invalidate_visual();
        }
        if state.ground != self.state.ground {
            *self.wallpaper.drawing.borrow_mut() = Some(fill(solid(GROUNDS[usize::from(state.ground)]), 0.0));
            self.wallpaper.invalidate_visual();
        }
        if state.sheet != self.state.sheet {
            if state.sheet {
                self.root.remove(&self.pane);
                self.root.add(&self.sheet);
                self.root.add(&self.pane);
            } else {
                self.root.remove(&self.sheet);
            }
        }
        for note in &self.each_note[state.notes.min(self.state.notes)..self.state.notes] {
            self.notes.remove(note);
        }
        for note in &self.each_note[self.state.notes.min(state.notes)..state.notes] {
            self.notes.add(note);
        }
        // The newest is on top, and the others move down for it.
        for (at, note) in self.each_note[..state.notes].iter().rev().enumerate() {
            note.set_bounds(Rect::new(2.0, at as f64 * 16.0, 90.0, 14.0));
        }
        self.sheet.set_is_visible(state.is_sheet_visible);
        self.card.set_is_visible(state.is_card_visible);
        // As the root of a window does for another scale.
        self.root.invalidate_visual();
        self.state = state;
    }

    /// Draws frames until nothing is on its way and the render loop sleeps.
    fn settle(&self) {
        for _ in 0..64 {
            self.desk.frame();
            let is_on_its_way = MediaContext::instance().has_composition_batches_in_flight();
            if !is_on_its_way && !self.desk.render_loop.is_awake.load(Ordering::SeqCst) {
                return;
            }
        }
        panic!("the render loop does not sleep, in {:?}", self.state);
    }

    /// Plays what a sheet that opens plays: the part fades in from an opacity, and comes from below.
    fn fade(&self, part: &Ref<Part>, opacity: f32) {
        let Some(visual) = ElementComposition::get_element_visual(part) else { return };
        for (property, start, end) in [("Opacity", opacity, 1.0), ("Translation.Y", 14.0, 0.0)] {
            let animation = visual.compositor().create_scalar_key_frame_animation();
            animation.insert_key_frame(0.0, start);
            animation.insert_key_frame(1.0, end);
            animation.set_duration(FADE);
            visual.start_animation(property, &*animation);
        }
    }

    fn go(&mut self, step: Step) {
        let state = self.state;
        match step {
            Step::Size(size) => self.show(State { size, ..state }),
            Step::Scale(scale) => self.show(State { scale, ..state }),
            Step::SizeAndScale(size, scale) => self.show(State { size, scale, ..state }),
            Step::SizeThenScale(size, scale) => {
                self.show(State { size, ..state });
                self.desk.frame();
                self.show(State { size, scale, ..state });
            }
            Step::ScaleThenSize(size, scale) => {
                self.show(State { scale, ..state });
                self.desk.frame();
                self.show(State { size, scale, ..state });
            }
            Step::HideAndShow(size, scale) => {
                self.renderer.stop();
                self.settle();
                self.show(State { size, scale, ..state });
                self.renderer.start();
            }
            Step::Sheet(sheet) => self.show(State { sheet, ..state }),
            Step::Open => {
                self.show(State { sheet: true, is_sheet_visible: true, ..state });
                self.fade(&self.sheet, SHEET_BEGINS_WITH);
            }
            Step::Fade(part, opacity) => {
                let part = match part {
                    Fading::List => &self.viewport,
                    Fading::Card => &self.card,
                    Fading::Sheet => &self.sheet,
                    Fading::Notes => &self.notes,
                };
                self.fade(part, opacity);
            }
            Step::Notes(notes, frames) => {
                while self.state.notes != notes {
                    let next = if self.state.notes < notes { self.state.notes + 1 } else { self.state.notes - 1 };
                    self.show(State { notes: next, ..self.state });
                    (0..frames).for_each(|_| self.desk.frame());
                }
            }
            Step::ShowSheet(is_sheet_visible) => self.show(State { is_sheet_visible, ..state }),
            Step::ShowCard(is_card_visible) => self.show(State { is_card_visible, ..state }),
            Step::Slide(to) => {
                // On the way there it is somewhere else in each frame.
                for _ in 0..2 {
                    self.show(State { slide: (self.state.slide + 1) % SLIDES.len(), ..self.state });
                    self.desk.frame();
                }
                self.show(State { slide: to, ..state });
            }
            Step::Scroll(scroll) => self.show(State { scroll, ..state }),
            Step::Change(changed) => self.show(State { changed, ..state }),
            Step::Ground(ground) => self.show(State { ground, ..state }),
            Step::Still(frames) => {
                for _ in 0..frames {
                    self.desk.frame();
                }
            }
            Step::Under(frames) => {
                let place = self.pane.bounds();
                for frame in 0..frames {
                    self.pane.set_bounds(Rect::new((frame % 2) as f64 + 1.0, 0.0, place.width, place.height));
                    self.desk.frame();
                }
                self.pane.set_bounds(place);
            }
        }
        self.settle();
    }

    fn picture(&self) -> (PixelSize, Vec<u8>) {
        self.screen.picture()
    }
}

impl Drop for Window<'_> {
    fn drop(&mut self) {
        self.renderer.dispose();
        self.root.set_presentation_source_for_root_visual(None);
        self.source.renderer.borrow_mut().take();
        self.desk.frame();
    }
}

/// What is different in two pictures of a window in `state`, if it is more than `tolerance` allows.
fn difference(
    shown: &(PixelSize, Vec<u8>),
    expected: &(PixelSize, Vec<u8>),
    tolerance: Tolerance,
    state: State,
) -> Option<String> {
    if shown.0 != expected.0 {
        return Some(format!("{:?} pixels instead of {:?}", shown.0, expected.0));
    }
    let width = shown.0.width.max(1) as usize;
    let scale = SCALES[state.scale];
    let (mut pixels, mut steps, mut found) = (0, 0, String::new());
    // Where they are: in the list, the card, the sheet, or beside them.
    let mut parts = [0; 4];
    for (at, (shown, expected)) in shown.1.chunks_exact(4).zip(expected.1.chunks_exact(4)).enumerate() {
        let by = shown.iter().zip(expected).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or_default();
        if by > tolerance.unseen {
            let at = ((at % width) as f64 + 0.5, (at / width) as f64 + 0.5);
            let part = places(state).iter().position(|place| place.contains(Point::new(at.0 / scale, at.1 / scale))).unwrap_or(3);
            pixels += 1;
            parts[part] += 1;
            if by > steps {
                (steps, found) = (by, format!("{shown:?} instead of {expected:?} at {at:?}"));
            }
        }
    }
    let [list, card, sheet, other] = parts;
    (pixels > tolerance.pixels || steps > tolerance.steps).then(|| {
        format!("{pixels} pixels ({list} in the list, {card} in the card, {sheet} in the sheet, {other} beside them), {found}")
    })
}

/// The places of the list, the card and the sheet.
fn places(state: State) -> [Rect; 3] {
    let (width, height) = SIZES[state.size];
    let slide = SLIDES[state.slide];
    [
        Rect::new(6.0, 6.0, 96.0, height * 0.6),
        Rect::new(width - 116.0 + slide.0, 8.0 + slide.1, 104.0, 84.0),
        Rect::new(width - 122.0, height - 100.0, 110.0, 90.0),
    ]
}

struct Check<'a> {
    desk: &'a Desk,
    /// Where the new windows are made.
    apart: &'a Desk,
    pictures: RefCell<HashMap<State, (PixelSize, Vec<u8>)>>,
    tolerance: Tolerance,
}

impl Check<'_> {
    /// The first step of a history after which the window shows something else than a new one, and what.
    fn first_difference(&self, start: State, steps: &[Step]) -> Option<(usize, String)> {
        let mut window = Window::new(self.desk, start);
        steps.iter().enumerate().find_map(|(at, step)| {
            window.go(*step);
            let mut pictures = self.pictures.borrow_mut();
            let expected = pictures.entry(window.state).or_insert_with(|| Window::new(self.apart, window.state).picture());
            difference(&window.picture(), expected, self.tolerance, window.state)
                .map(|what| (at, format!("{what}, in {:?}", window.state)))
        })
    }

    /// The history without the steps it does not need for a difference.
    fn shortest(&self, start: State, mut steps: Vec<Step>) -> (Vec<Step>, String) {
        let mut what = String::new();
        let mut at = 0;
        if let Some((last, found)) = self.first_difference(start, &steps) {
            steps.truncate(last + 1);
            what = found;
        }
        while at < steps.len() {
            let mut fewer = steps.clone();
            fewer.remove(at);
            match self.first_difference(start, &fewer) {
                Some((last, found)) => {
                    fewer.truncate(last + 1);
                    (steps, what) = (fewer, found);
                }
                None => at += 1,
            }
        }
        (steps, what)
    }
}

/// Has a window go through random histories, and compares what it shows after each step with a new window.
pub(crate) fn check_window_histories(backend: Backend) {
    let _dispatcher = Dispatcher::unit_test_scope();
    let _services = FerroLocator::enter_scope();
    FerroLocator::current_mutable()
        .bind::<dyn IAssetLoader>()
        .to_constant(Rc::new(StandardAssetLoader::new(None)))
        .bind::<dyn IPlatformRenderInterface>()
        .to_constant(backend.render_interface.clone())
        .bind::<dyn IFontManagerImpl>()
        .to_constant(backend.fonts.clone());
    let tolerance = backend.tolerance;
    // No tile begins in the row of pixels where the clip does ([`at_the_edge`]).
    let (desk, apart) = (Desk::new(&backend, 0.5), Desk::new(&backend, 0.5));
    let check = Check { desk: &desk, apart: &apart, pictures: RefCell::default(), tolerance };
    let start = State {
        size: 0,
        scale: 0,
        scroll: 0,
        slide: 0,
        sheet: true,
        is_sheet_visible: true,
        is_card_visible: true,
        notes: 0,
        changed: false,
        ground: false,
    };

    // The scene has what it is there for: the part of the wallpaper that changes is seen through the sheet that covers it.
    let shown = |state: State| Window::new(&apart, state).picture();
    let (first, second) = (shown(start), shown(State { changed: true, ..start }));
    assert!(difference(&first, &second, tolerance, start).is_some(), "the wallpaper is seen through the sheet");

    check_a_card_in_parts(&backend, start);

    // What had gone wrong, and the random ones.
    let known = [
        vec![Step::Under(20)],
        vec![Step::Sheet(false), Step::Under(20), Step::Sheet(true), Step::SizeThenScale(1, 1), Step::Under(20)],
        vec![Step::SizeAndScale(1, 1), Step::Change(true), Step::SizeAndScale(0, 0)],
        vec![Step::Ground(true), Step::Scroll(1), Step::Ground(false)],
        // A card that is kept slides half a pixel, and rests there.
        vec![Step::Under(20), Step::Slide(1), Step::Under(3), Step::Slide(2)],
        vec![Step::Sheet(false), Step::Open, Step::Notes(3, 3), Step::Under(20), Step::Notes(0, 1), Step::Notes(2, 0)],
    ];
    let random = (1..=HISTORIES).map(|history| {
        let mut numbers = Numbers(history.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        (0..STEPS).map(|_| Step::random(&mut numbers)).collect::<Vec<_>>()
    });
    let mut found = Vec::new();
    let mut failed = 0;
    for (history, steps) in known.into_iter().chain(random).enumerate() {
        if check.first_difference(start, &steps).is_some() {
            failed += 1;
            if found.len() < 5 {
                let (steps, what) = check.shortest(start, steps);
                found.push(format!("history {history}: {steps:?}: {what}"));
            }
        }
    }
    assert!(failed == 0, "{failed} histories show something else than a new window:\n{}", found.join("\n"));

    // Here every pixel counts that is not the one of the new window.
    let exact = Tolerance { pixels: 0, steps: tolerance.unseen, ..tolerance };
    let (desk, apart) = (Desk::new(&backend, 0.0), Desk::new(&backend, 0.0));
    let lost = at_the_edge().map(|(name, steps)| {
        let mut window = Window::new(&desk, start);
        steps.iter().for_each(|step| window.go(*step));
        (name, lost_in_the_first_row(&window.picture(), &Window::new(&apart, window.state).picture(), exact, window.state))
    });
    let mut expected = backend.lost_at_the_edge.into_iter();
    let expected = lost.each_ref().map(|(name, _)| (*name, Ok::<_, String>(expected.next().unwrap_or_default())));
    assert_eq!(expected, lost, "the pixels of the row at the edge of the clip that are lost");
}

/// A card that comes into the window is drawn into its surface part by part (docs/porting/desktop-performance.md, section 9.219). It
/// shows the pixels of one that was drawn into its surface at once: at each scale, at whole pixels and between them, with a shadow, a
/// text and a blur that lie over the borders of the parts.
fn check_a_card_in_parts(backend: &Backend, start: State) {
    let desk = Desk::new(backend, 0.5);
    let without_a_sheet = State { sheet: false, ..start };
    let exact = Tolerance { pixels: 0, steps: backend.tolerance.unseen, ..backend.tolerance };
    let mut found = Vec::new();
    for scale in 0..SCALES.len() {
        let state = State { scale, ..without_a_sheet };
        // Four pixels of the window.
        let step = 4.0 / SCALES[scale];
        let cases = [(0.0, 0.0), (0.3, 0.45)].into_iter().flat_map(|by| [(by, false), (by, true)]);
        for ((by, is_blurred), side) in cases.flat_map(|case| [(case, (0.0, -step)), (case, (step, 0.0))]) {
            let picture = |raised_at: f64, frames: u32, is_kept: bool, drawn_again_from: Option<f64>| {
                let mut window = Window::new(&desk, state);
                let shadows = BoxShadows::parse("2 3 9 1 #90000000").expect("a shadow");
                let (ground, corner) = (solid(0xfff0_e0d0), f64::from(desk.corner_radius));
                let raised = Part::new(
                    false,
                    Some(Box::new(move |context, size| {
                        context.draw_rectangle(Some(&ground), None, Rect::from_size(size), corner, corner, &shadows)
                    })),
                );
                raised.set_bounds(Rect::new(raised_at, 26.0, 62.0, 40.0));
                window.card.add(&raised);
                if is_blurred {
                    let glow = Part::new(false, None);
                    for at in 0..5u32 {
                        let dot = Part::filled(solid(0xff30_60c0), 0.0);
                        dot.set_bounds(Rect::new(f64::from(at) * 18.0, f64::from(at) * 15.0, 9.0, 9.0));
                        glow.add(&dot);
                    }
                    glow.set_bounds(Rect::new(6.0, 4.0, 90.0, 74.0));
                    glow.set_effect(Some(Rc::new(ImmutableBlurEffect::new(5.0))));
                    window.card.add(&glow);
                }
                let place = places(state)[1].translate(Vector::new(by.0, by.1));
                for at in (0..=frames).rev() {
                    let away = Vector::new(side.0 * f64::from(at), side.1 * f64::from(at));
                    window.card.set_bounds(place.translate(away));
                    desk.frame();
                }
                if is_kept {
                    window.go(Step::Under(20));
                } else {
                    window.settle();
                }
                if let Some(from) = drawn_again_from {
                    let cover = Part::new(true, None);
                    let dark = Part::filled(solid(0xff00_0000), 0.0);
                    dark.set_bounds(Rect::new(0.0, 0.0, 20.0, 84.0));
                    cover.add(&dark);
                    cover.set_bounds(Rect::new(place.x + from, place.y, 20.0, 84.0));
                    window.root.add(&cover);
                    window.settle();
                    window.root.remove(&cover);
                    window.settle();
                }
                window.picture()
            };
            let raised_at = 15.0;
            let (in_parts, at_once, itself) =
                (picture(raised_at, 64, true, None), picture(raised_at, 0, true, None), picture(raised_at, 0, false, None));
            let case = format!("scale {}, at {by:?}, from {side:?}, blurred {is_blurred}", SCALES[scale]);
            found.extend(difference(&in_parts, &at_once, exact, state).map(|what| format!("{case}, against one drawn at once: {what}")));
            found.extend(difference(&in_parts, &itself, backend.tolerance, state).map(|what| format!("{case}, against no surface: {what}")));
            // The raised box ends where a part begins. The clip that keeps its shadow out of it takes a trace of the shadow from the pixel beside
            // the beginning of a round corner, and does not where all that is drawn begins with that pixel. A window does the same where
            // it is drawn again from there on, which is one pixel before what has changed.
            if state.scale == 2 && by == (0.0, 0.0) && !is_blurred && side.0 > 0.0 {
                let (in_parts, again) = (picture(14.0, 64, true, None), picture(14.0, 0, false, Some(14.0 + 62.0 + 0.5)));
                found.extend(difference(&in_parts, &again, exact, state).map(|what| format!("{case}, against a window drawn again: {what}")));
            }
        }
    }
    assert!(found.is_empty(), "a card that is drawn part by part shows something else:\n{}", found.join("\n"));
}

/// How many pixels are not drawn in the row where the clip of the list begins, or what else is different.
fn lost_in_the_first_row(
    shown: &(PixelSize, Vec<u8>),
    expected: &(PixelSize, Vec<u8>),
    tolerance: Tolerance,
    state: State,
) -> Result<usize, String> {
    let row = (places(state)[0].y * SCALES[state.scale]) as usize * shown.0.width.max(1) as usize * 4;
    let row = row..row + shown.0.width.max(1) as usize * 4;
    let mut rest = shown.clone();
    rest.1[row.clone()].copy_from_slice(&expected.1[row.clone()]);
    match difference(&rest, expected, tolerance, state) {
        Some(what) => Err(what),
        None => Ok(shown.1[row.clone()]
            .chunks_exact(4)
            .zip(expected.1[row].chunks_exact(4))
            .filter(|(shown, expected)| shown.iter().zip(*expected).any(|(a, b)| a.abs_diff(*b) > tolerance.steps))
            .count()),
    }
}
