//! A worksheet on the compositor.
//!
//! Tiles of cells are recorded once and then only moved: scrolling changes the offset of a visual.
//! After an edit the scene compares the workbook with the state it knows, and records only the
//! tiles that look different. Each drawing is a visual of its own above the tiles.
//!
//! In Page Layout the rows and columns have gaps for the margins of pages. No tile goes over such a
//! gap, so they are the same tiles as in the normal view, only at other places.

use crate::cache::Cache;
use crate::canvas::{Canvas, RecordingCanvas};
use crate::changes::Changes;
use crate::controls::ControlView;
use crate::drawings::{margin, places, DrawingInput, DrawingLayer, DrawingPlace, Painted};
use crate::headings::{draw_headings, states, HeadingState};
use crate::layout::{SheetLayout, Track};
use crate::overlay::Overlay;
use crate::pages::{inner, PageBreaks, PageEdge, PageGrid, PageInput, PagePlanner};
use crate::paint::{PaintOptions, SheetPainter};
use crate::slicers::SlicerView;
use crate::view::{Band, Hit, ViewLayout, ViewOptions};
use ferroui_compositor::drawing::{CompositionRenderData, RenderDataDrawingContext};
use ferroui_compositor::{
    CompositionContainerVisual, CompositionDrawListVisual, CompositionSolidColorVisual, CompositionVisual, Compositor,
};
use ferroui_geometry::{Matrix, Point, Rect, Size, Vector, Vector3D};
use ferroui_graphics_contracts::color::Color;
use ferroui_openxml_charts::figure::FigureText;
use ferroui_spreadsheet_core::address::RangeRef;
use ferroui_spreadsheet_core::conditional::{Looks, Prepared};
use ferroui_spreadsheet_core::problems::{ProblemFinder, ProblemSet};
use ferroui_spreadsheet_core::worksheet::{Split, ViewMode, Worksheet};
use ferroui_spreadsheet_core::{CalculationEnvironment, CellRef, CellStyle, SheetId, SheetKind, Workbook};
use rustc_hash::FxHashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

type Data = Option<Rc<CompositionRenderData>>;

/// The longest side of a tile, in device-independent pixels.
const TILE: (f64, f64) = (540.0, 660.0);
/// Tiles that are kept although they are not seen.
const MOST_TILES: usize = 600;
const MOST_DRAWINGS: usize = 200;

/// The rows or columns of the tile that holds an index: as many as fit into a length, always the
/// same ones for all of them. Hidden ones cost nothing, so a filtered list has full tiles too.
/// Nothing is in one tile with what is behind a gap.
pub(crate) fn block(track: &Track, index: u32, most: i64) -> Range<u32> {
    let (count, whole) = (track.count(), track.without_gap(index));
    let cut = |start: u32, size: u32| start.max(whole.start)..(start + size).min(whole.end);
    let (mut start, mut size) = (index, 1);
    loop {
        let next = size * 2;
        let first = index & !(next - 1);
        let pixels = track.span(cut(first, next));
        if size >= count || pixels.end - pixels.start > most {
            return cut(start, size);
        }
        (start, size) = (first, next);
    }
}

/// The blocks between two positions.
fn blocks(track: &Track, pixels: Range<i64>, most: i64) -> impl Iterator<Item = Range<u32>> + '_ {
    let mut next = (pixels.start < pixels.end && pixels.start < track.end()).then(|| track.at(pixels.start));
    std::iter::from_fn(move || {
        let block = block(track, next?, most);
        let end = track.start(block.end);
        next = (end < pixels.end && end < track.end()).then(|| track.at(end));
        Some(block)
    })
}

/// A visual that holds others and is as large as they are.
fn container(compositor: &Rc<Compositor>) -> Rc<CompositionContainerVisual> {
    let visual = compositor.create_container_visual();
    visual.set_clip_to_bounds(false);
    visual
}

/// A visual that is as large as what it draws.
fn drawing(compositor: &Rc<Compositor>) -> CompositionDrawListVisual {
    let visual = CompositionDrawListVisual::new_standalone(compositor);
    visual.set_clip_to_bounds(false);
    visual
}

/// Takes a tree of visuals apart. A visual and the ones in it keep each other, so they would stay.
fn take_apart(visual: &Rc<CompositionVisual>) {
    let children = visual.children();
    children.items().iter().for_each(take_apart);
    children.clear();
}

/// Records what a drawing function draws.
fn record(compositor: &Rc<Compositor>, cache: &Cache, draw: impl FnOnce(&mut dyn Canvas)) -> Data {
    let mut context = RenderDataDrawingContext::new(Some(compositor.clone()));
    draw(&mut RecordingCanvas::new(&mut context, &*cache.render));
    context.get_render_results()
}

/// A visual that keeps its recording, also while it is not shown.
struct Card<T> {
    visual: CompositionDrawListVisual,
    place: (f64, f64),
    is_shown: bool,
    /// When it was last needed.
    used: u64,
    /// What the recording was made for.
    made_for: T,
}

/// Visuals that move together, each with the recording of a block.
struct Deck<K, T> {
    mover: Rc<CompositionContainerVisual>,
    cards: FxHashMap<K, Card<T>>,
    /// The cards that are shown one above the other.
    order: Vec<K>,
}

impl<K: Copy + Eq + std::hash::Hash, T: PartialEq> Deck<K, T> {
    fn new(compositor: &Rc<Compositor>) -> Self {
        Self { mover: container(compositor), cards: FxHashMap::default(), order: Vec::new() }
    }

    /// Keeps the cards that fulfil a condition.
    fn retain(&mut self, mut keep: impl FnMut(&K, &Card<T>) -> bool) {
        let children = self.mover.children();
        self.cards.retain(|key, card| {
            let is_kept = keep(key, card);
            if !is_kept && card.is_shown {
                children.remove(&card.visual);
            }
            is_kept
        });
    }

    /// Takes a recording, in place of the one that a key had.
    fn insert(&mut self, compositor: &Rc<Compositor>, key: K, data: Data, made_for: T, used: u64) {
        let card = self.cards.entry(key);
        match card {
            std::collections::hash_map::Entry::Occupied(mut card) => {
                let card = card.get_mut();
                card.visual.set_draw_list(data);
                (card.made_for, card.used) = (made_for, used);
            }
            std::collections::hash_map::Entry::Vacant(empty) => {
                let visual = drawing(compositor);
                visual.set_draw_list(data);
                empty.insert(Card { visual, place: (f64::NAN, f64::NAN), is_shown: false, used, made_for });
            }
        }
    }

    /// Shows the cards of these keys at their places, and no others.
    fn show(&mut self, wanted: &[(K, (f64, f64))], clock: u64) {
        let children = self.mover.children();
        for (key, place) in wanted {
            let Some(card) = self.cards.get_mut(key) else {
                continue;
            };
            card.used = clock;
            if card.place != *place {
                card.visual.set_offset(Vector3D::new(place.0, place.1, 0.0));
                card.place = *place;
            }
            if !card.is_shown {
                children.add((*card.visual).clone());
                card.is_shown = true;
            }
        }
        for card in self.cards.values_mut().filter(|card| card.is_shown && card.used != clock) {
            children.remove(&card.visual);
            card.is_shown = false;
        }
    }

    /// The same for cards that lie above each other, the last one in front.
    fn show_in_order(&mut self, wanted: &[(K, (f64, f64))], clock: u64) {
        if !self.order.iter().eq(wanted.iter().map(|(key, _)| key)) {
            self.mover.children().clear();
            self.cards.values_mut().for_each(|card| card.is_shown = false);
            self.order = wanted.iter().map(|(key, _)| *key).collect();
        }
        self.show(wanted, clock);
    }

    /// Forgets the cards that were not needed for the longest time.
    fn trim(&mut self, most: usize, clock: u64) {
        if self.cards.len() > most {
            let mut ages: Vec<u64> = self.cards.values().map(|card| card.used).collect();
            ages.sort_unstable();
            let limit = ages[ages.len() / 2];
            self.retain(|_, card| card.used > limit || card.used == clock);
        }
    }
}

/// What the recording of a drawing was made for: what it shows, and how it is turned and scaled.
struct Drawn(Rc<Painted>, Matrix);

impl PartialEq for Drawn {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0) && self.1 == other.1
    }
}

/// What a tile shows beside its cells.
#[derive(Clone, PartialEq)]
struct TileKind {
    /// The lines before its cells, where a page begins: at the left, and above.
    edges: (bool, bool),
    /// The cells with a corner for a mistake.
    problems: Vec<CellRef>,
    /// The state of the workbook for which the mistakes were looked for.
    checked: Checked,
}

/// The number of a state, which makes no difference between tiles.
#[derive(Clone, Copy)]
struct Checked(u64);

impl PartialEq for Checked {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// A part of the cells with its own scroll position.
struct Pane {
    clip: Rc<CompositionContainerVisual>,
    paper: CompositionSolidColorVisual,
    /// The pages of Page Layout, below the tiles.
    sheets: CompositionDrawListVisual,
    tiles: Deck<RangeRef, TileKind>,
    /// The drawings have a clip of their own, because the frame of the selection is below them.
    drawing_clip: Rc<CompositionContainerVisual>,
    drawings: Deck<u32, Drawn>,
    /// The notes that stay on the worksheet, above the drawings.
    notes: CompositionDrawListVisual,
    /// Scroll the tiles and the drawings.
    movers: [Rc<CompositionContainerVisual>; 2],
    /// Above all panes, so that a frame at the edge of a pane is whole.
    over_clip: Rc<CompositionContainerVisual>,
    over: CompositionDrawListVisual,
}

/// The headings along one band.
struct Strip {
    clip: Rc<CompositionContainerVisual>,
    blocks: Deck<(u32, u32), (Vec<HeadingState>, i64)>,
}

/// The state that the tiles show.
struct Shown {
    workbook: Workbook,
    sheet: SheetId,
    /// Where the cells are in the view.
    layout: Rc<SheetLayout>,
    /// The same without the margins of pages: the content of a tile does not depend on them.
    plain: Rc<SheetLayout>,
    pages: ShownPages,
    environment: CalculationEnvironment,
    rules: Arc<Prepared>,
    drawings: Rc<Vec<DrawingPlace>>,
}

/// The pages that a view shows.
#[derive(Clone)]
enum ShownPages {
    None,
    Breaks(Rc<PageBreaks>),
    Grid(Rc<PageGrid>),
}

impl ShownPages {
    fn grid(&self) -> Option<&Rc<PageGrid>> {
        if let Self::Grid(grid) = self {
            Some(grid)
        } else {
            None
        }
    }
}

impl Shown {
    fn worksheet(&self) -> Option<&Worksheet> {
        self.workbook.sheet(self.sheet)
    }
}

/// What the last update had to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    /// Tiles that were recorded.
    pub tiles: usize,
    /// Blocks of headings that were recorded.
    pub headings: usize,
    /// Pictures, shapes and charts that were recorded.
    pub drawings: usize,
}

/// How a worksheet is shown; the sizes come from the workbook.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneView {
    /// In device-independent pixels.
    pub size: Size,
    /// Device pixels for one device-independent pixel.
    pub density: f64,
    /// 1 for 100 %.
    pub zoom: f64,
    /// Device pixels from the corner of the worksheet to the one of the part that scrolls.
    pub scroll: (i64, i64),
    /// The same for the part at the left and above, where the window is split.
    pub second_scroll: (i64, i64),
    /// Which of the parts of a split window cells are looked for in; see [`ViewOptions`].
    pub in_first: (bool, bool),
}

/// Shows a worksheet with the visuals of a compositor.
pub struct SheetScene {
    compositor: Rc<Compositor>,
    cache: Rc<Cache>,
    root: Rc<CompositionContainerVisual>,
    back: CompositionSolidColorVisual,
    strips_root: Rc<CompositionContainerVisual>,
    panes_root: Rc<CompositionContainerVisual>,
    over_root: Rc<CompositionContainerVisual>,
    drawings_root: Rc<CompositionContainerVisual>,
    outline: CompositionDrawListVisual,
    corner: CompositionDrawListVisual,
    lines: CompositionDrawListVisual,
    strips: [Vec<Strip>; 2],
    panes: Vec<Pane>,
    drawings: DrawingLayer,
    shown: Option<Shown>,
    view: Option<ViewLayout>,
    settings: SceneView,
    overlay: Overlay,
    /// What the frame around the panes was drawn for.
    chrome: Option<ViewLayout>,
    drawn_overlay: Option<(Overlay, ViewLayout)>,
    /// What the pages below the tiles were drawn for.
    drawn_pages: Option<ViewLayout>,
    /// Whether there are notes in the recordings of the panes; `None` where these are not up to date.
    has_notes: Option<bool>,
    planner: std::cell::OnceCell<PagePlanner>,
    clock: u64,
    /// The mistakes that cells are marked for.
    problem_rules: ProblemSet,
    /// Counts the states of the workbook in which cells may have other mistakes.
    state: u64,
}

impl Drop for SheetScene {
    fn drop(&mut self) {
        take_apart(&self.root);
    }
}

impl SheetScene {
    pub fn new(compositor: &Rc<Compositor>, cache: Rc<Cache>) -> Self {
        let root = compositor.create_container_visual();
        let back = compositor.create_solid_color_visual();
        let [strips_root, panes_root, over_root, drawings_root] = [(); 4].map(|()| container(compositor));
        let [outline, corner, lines] = [(); 3].map(|()| drawing(compositor));
        root.children().add((*back).clone());
        for visual in [&strips_root, &panes_root] {
            root.children().add(visual.clone());
        }
        root.children().add((*outline).clone());
        root.children().add((*corner).clone());
        root.children().add((*lines).clone());
        root.children().add(over_root.clone());
        root.children().add(drawings_root.clone());
        Self {
            compositor: compositor.clone(),
            cache,
            root,
            back,
            strips_root,
            panes_root,
            over_root,
            drawings_root,
            outline,
            corner,
            lines,
            strips: [Vec::new(), Vec::new()],
            panes: Vec::new(),
            drawings: DrawingLayer::default(),
            shown: None,
            view: None,
            settings: SceneView {
                size: Size::default(),
                density: 1.0,
                zoom: 1.0,
                scroll: (0, 0),
                second_scroll: (0, 0),
                in_first: (false, false),
            },
            overlay: Overlay::default(),
            chrome: None,
            drawn_overlay: None,
            drawn_pages: None,
            has_notes: None,
            planner: std::cell::OnceCell::new(),
            clock: 0,
            problem_rules: ProblemSet::NONE,
            state: 0,
        }
    }

    /// The visual with everything in it, to add to a tree.
    pub fn root(&self) -> Rc<CompositionVisual> {
        self.root.clone()
    }

    pub fn cache(&self) -> &Rc<Cache> {
        &self.cache
    }

    /// Draws with other colors from now on.
    pub fn set_cache(&mut self, cache: Rc<Cache>) {
        self.cache = cache;
        self.forget_tiles(|_| false);
        self.forget_headings();
        self.chrome = None;
        self.drawn_overlay = None;
        self.drawn_pages = None;
        self.has_notes = None;
    }

    /// Draws the pictures, shapes and charts with what a file has for them, such as its theme.
    pub fn set_drawings(&mut self, drawings: DrawingLayer) {
        self.drawings = drawings;
        if let Some(shown) = &self.shown {
            self.drawings.follow(None, &shown.workbook);
        }
    }

    /// Marks the cells that have some mistakes.
    pub fn set_problem_rules(&mut self, rules: ProblemSet) {
        if self.problem_rules != rules {
            self.problem_rules = rules;
            self.state += 1;
        }
    }

    fn forget_tiles(&mut self, keep: impl Fn(RangeRef) -> bool) {
        for pane in &mut self.panes {
            pane.tiles.retain(|range, _| keep(*range));
        }
    }

    fn forget_headings(&mut self) {
        for strip in self.strips.iter_mut().flatten() {
            strip.blocks.retain(|_, _| false);
        }
    }

    /// The places of everything, as of the last change of the view or the workbook.
    pub fn view(&self) -> Option<&ViewLayout> {
        self.view.as_ref()
    }

    pub fn settings(&self) -> SceneView {
        self.settings
    }

    fn planner(&self) -> &PagePlanner {
        self.planner.get_or_init(|| PagePlanner::new(self.cache.render.clone(), self.cache.context.clone()))
    }

    /// The pages that the view of a worksheet shows. Those of the state before are taken where
    /// nothing changed but the zoom.
    fn pages_of(
        &self,
        before: Option<&Shown>,
        workbook: &Workbook,
        sheet: &Worksheet,
        environment: &CalculationEnvironment,
    ) -> ShownPages {
        if sheet.kind != SheetKind::Worksheet || sheet.view.mode == ViewMode::Normal {
            return ShownPages::None;
        }
        let is_same = |before: &&Shown| {
            before.sheet == sheet.id
                && before.workbook.is_state_of(workbook)
                && before.workbook.is_same_sheet(workbook, sheet.id)
                && Arc::ptr_eq(&before.workbook.names, &workbook.names)
        };
        if let Some(before) = before.filter(is_same) {
            return before.pages.clone();
        }
        match sheet.view.mode {
            ViewMode::Normal => ShownPages::None,
            ViewMode::PageBreakPreview => ShownPages::Breaks(Rc::new(self.planner().breaks(workbook, environment, sheet.id))),
            ViewMode::PageLayout => {
                let grid = self.planner().grid(workbook, environment, sheet.id);
                grid.map_or(ShownPages::None, |grid| ShownPages::Grid(Rc::new(grid)))
            }
        }
    }

    /// Takes a state of a workbook. Costs little where it differs in little from the one before.
    pub fn set_workbook(&mut self, workbook: &Workbook, sheet: SheetId, environment: &CalculationEnvironment) {
        let Some(worksheet) = workbook.sheet(sheet) else {
            return;
        };
        let before = self.shown.take();
        let is_chart = worksheet.kind != SheetKind::Worksheet;
        let pages = self.pages_of(before.as_ref(), workbook, worksheet, environment);
        // The pages of Page Layout are as large as their paper, and the cells as they are printed.
        let mut zoom = self.settings.zoom * pages.grid().map_or(1.0, |grid| grid.scale);
        let (page, size) = (inner(&worksheet.page).size(), self.settings.size);
        if is_chart && worksheet.view.fits_window {
            zoom = (size.width / page.width).min(size.height / page.height).clamp(0.1, 4.0);
        }
        let scale = self.cache.scale(workbook, zoom, self.settings.density);
        let is_same_plain = before.as_ref().is_some_and(|before| {
            !is_chart
                && before.plain.scale == scale
                && before.worksheet().is_some_and(|old| {
                    Arc::ptr_eq(&old.rows, &worksheet.rows)
                        && Arc::ptr_eq(&old.columns, &worksheet.columns)
                        && old.view.right_to_left == worksheet.view.right_to_left
                        && old.view.show_formulas == worksheet.view.show_formulas
                })
        });
        let plain = match &before {
            _ if is_chart => {
                let pixels = |length: f64| (length * scale.density).round();
                let window = (pixels(size.width), pixels(size.height));
                let chart = if worksheet.view.fits_window {
                    window
                } else {
                    (pixels(page.width * scale.zoom), pixels(page.height * scale.zoom))
                };
                let whole = |(width, height): (f64, f64)| (width.max(1.0) as i32, height.max(1.0) as i32);
                let window = (window.0 as i64, window.1 as i64);
                Rc::new(SheetLayout::of_chart(whole(chart), window, scale))
            }
            Some(before) if is_same_plain => before.plain.clone(),
            _ => Rc::new(SheetLayout::new(worksheet, scale)),
        };
        let layout = match &pages {
            ShownPages::Grid(grid) => {
                let layout = grid.place(&worksheet.page, &plain);
                let same = before.as_ref().filter(|before| *before.layout == layout);
                same.map_or_else(|| Rc::new(layout), |before| before.layout.clone())
            }
            _ => plain.clone(),
        };
        let is_same_layout =
            before.as_ref().is_some_and(|before| Rc::ptr_eq(&before.layout, &layout) || is_chart && *before.layout == *layout);
        let is_same_outline = is_same_layout
            && before
                .as_ref()
                .and_then(Shown::worksheet)
                .is_some_and(|old| old.summary_below == worksheet.summary_below && old.summary_right == worksheet.summary_right);
        if !is_same_outline {
            self.chrome = None;
        }
        let mut rules = None;
        match before.as_ref().and_then(|before| Some((before, before.worksheet()?))) {
            Some((before, old)) => {
                let changes = Changes::new((&before.workbook, old, &before.plain), (workbook, worksheet, &plain));
                if changes.is_none() {
                    rules = Some(before.rules.clone());
                } else {
                    self.forget_tiles(|range| !changes.touch(range));
                }
                if !is_same_plain {
                    self.forget_headings();
                }
            }
            None => {
                self.forget_tiles(|_| false);
                self.forget_headings();
            }
        }
        if rules.is_none() {
            self.state += 1;
        }
        let rules = rules.unwrap_or_else(|| Looks::new(workbook, environment, sheet).prepared());
        self.drawings.follow(before.as_ref().map(|before| &before.workbook), workbook);
        let drawings = match &before {
            Some(before)
                if is_same_layout && before.worksheet().is_some_and(|old| Arc::ptr_eq(&old.drawings, &worksheet.drawings)) =>
            {
                before.drawings.clone()
            }
            _ => Rc::new(places(&layout, worksheet)),
        };
        (self.drawn_overlay, self.drawn_pages) = (None, None);
        let is_same_note = |before: &Shown| before.worksheet().is_some_and(|old| Arc::ptr_eq(&old.comments, &worksheet.comments));
        if !is_same_layout || !before.as_ref().is_some_and(is_same_note) {
            self.has_notes = None;
        }
        let (workbook, environment) = (workbook.clone(), environment.clone());
        self.shown = Some(Shown { workbook, sheet, layout, plain, pages, environment, rules, drawings });
        self.arrange();
    }

    /// The pages that Page Break Preview shows.
    pub fn page_breaks(&self) -> Option<&PageBreaks> {
        match &self.shown.as_ref()?.pages {
            ShownPages::Breaks(breaks) => Some(breaks),
            _ => None,
        }
    }

    /// The line of Page Break Preview at a point of the window.
    pub fn page_edge_at(&self, point: Point) -> Option<PageEdge> {
        self.page_breaks()?.edge_at(self.view.as_ref()?, point)
    }

    /// Moves a line of Page Break Preview; see [`PagePlanner::move_edge`].
    pub fn move_page_edge(
        &self,
        workbook: &mut Workbook,
        environment: &CalculationEnvironment,
        sheet: SheetId,
        edge: PageEdge,
        to: u32,
    ) -> ferroui_spreadsheet_core::edit::Result<()> {
        self.planner().move_edge(workbook, environment, sheet, edge, to)
    }

    /// Whether a point of the window is in the room for the headers of a page in Page Layout:
    /// `Some(true)` for that of the footers.
    pub fn page_header_at(&self, point: Point) -> Option<bool> {
        let shown = self.shown.as_ref()?;
        shown.pages.grid()?.header_at(&shown.worksheet()?.page, self.view.as_ref()?, point)
    }

    /// Scrolls, zooms or gives the window another size.
    pub fn set_view(&mut self, settings: SceneView) {
        if self.settings == settings {
            return;
        }
        // The place of the chart on a chart sheet is that in the window.
        let is_chart = self.is_chart();
        let has_new_scale = self.settings.zoom != settings.zoom
            || self.settings.density != settings.density
            || is_chart && self.settings.size != settings.size;
        self.settings = settings;
        match self.shown.take() {
            Some(shown) if has_new_scale => {
                let (workbook, sheet, environment) = (shown.workbook.clone(), shown.sheet, shown.environment.clone());
                self.shown = Some(shown);
                self.set_workbook(&workbook, sheet, &environment);
            }
            shown => {
                self.shown = shown;
                self.arrange();
            }
        }
    }

    pub fn set_overlay(&mut self, overlay: Overlay) {
        self.overlay = overlay;
    }

    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    /// Finds the places of the panes and headings.
    fn arrange(&mut self) {
        let Some(shown) = &self.shown else { return };
        let Some(sheet) = shown.worksheet() else {
            return;
        };
        let scale = shown.layout.scale;
        let normal = CellStyle::default().font;
        let font = shown.workbook.styles.named.first().map_or(&normal, |named| &named.style.font);
        self.cache.prepare(&shown.workbook, scale);
        let heading_height = i64::from(self.cache.font(font).line) + (scale.density.round() as i64).max(1);
        let is_worksheet = sheet.kind == SheetKind::Worksheet;
        let deepest = |axis: &ferroui_spreadsheet_core::worksheet::Axis| {
            if sheet.view.show_outline && is_worksheet {
                u32::from(axis.outline_depth())
            } else {
                0
            }
        };
        let options = ViewOptions {
            size: self.settings.size,
            scroll: self.settings.scroll,
            second_scroll: self.settings.second_scroll,
            in_first: self.settings.in_first,
            show_headings: sheet.view.show_headings && is_worksheet,
            outline_levels: (deepest(&sheet.rows), deepest(&sheet.columns)),
            heading_height,
        };
        // Page Layout has one pane.
        let is_paged = shown.pages.grid().is_some();
        let split = match sheet.view.split {
            Some(Split { at: (x, y), .. }) if !is_paged && is_worksheet => {
                let pixels = |points: f64| {
                    (points > 0.0).then(|| (points * crate::layout::PIXELS_PER_POINT * scale.density).round() as i64)
                };
                (pixels(y), pixels(x))
            }
            _ => (None, None),
        };
        let frozen = if is_paged || !is_worksheet { (0, 0) } else { sheet.view.frozen };
        self.view = Some(ViewLayout::new(shown.layout.clone(), options, frozen, split));
    }

    /// Whether the scene shows a sheet without cells.
    pub fn is_chart(&self) -> bool {
        self.shown.as_ref().and_then(Shown::worksheet).is_some_and(|sheet| sheet.kind != SheetKind::Worksheet)
    }

    fn vector(pixels: (i64, i64), unit: f64) -> Vector3D {
        Vector3D::new(pixels.0 as f64 * unit, pixels.1 as f64 * unit, 0.0)
    }

    fn record(&self, draw: impl FnOnce(&mut dyn Canvas)) -> Data {
        record(&self.compositor, &self.cache, draw)
    }

    /// Brings the visuals up to date with the workbook, the view and the overlay.
    pub fn update(&mut self) -> Work {
        self.clock += 1;
        let Some(view) = self.view.clone() else {
            return Work::default();
        };
        let mut work = Work::default();
        self.update_chrome(&view);
        for is_rows in [false, true] {
            work.headings += self.update_headings(&view, is_rows);
        }
        let unit = view.unit();
        for (index, (column, row, _)) in view.panes().enumerate() {
            let (across, down) = (view.columns[column], view.rows[row]);
            let ranges = self.blocks_of(&view, across.visible(), down.visible());
            work.tiles += self.record_tiles(index, &ranges, usize::MAX);
            let lead = self.lead(&view, column, row);
            // A mirrored worksheet lies to the left of its origin.
            let start = if view.sheet.is_mirrored { across.length + across.origin } else { lead.0 - across.origin };
            let places: Vec<_> = ranges
                .iter()
                .map(|range| {
                    let [left, top, right, _] = view.sheet.pixels(*range);
                    let left = if view.sheet.is_mirrored { -right } else { left };
                    (*range, (left as f64 * unit, top as f64 * unit))
                })
                .collect();
            let pane = &mut self.panes[index];
            for mover in &pane.movers {
                mover.set_offset(Self::vector((start, lead.1 - down.origin), unit));
            }
            pane.tiles.show(&places, self.clock);
            pane.tiles.trim(MOST_TILES, self.clock);
            let across = across.visible();
            let across = if view.sheet.is_mirrored { -across.end..-across.start } else { across };
            work.drawings += self.update_drawings(&view, index, across, down.visible());
        }
        self.update_notes();
        self.update_pages(&view);
        self.update_overlay(&view);
        work
    }

    /// Shows the drawings that are seen in a pane. The positions are those of [`DrawingPlace`].
    fn update_drawings(&mut self, view: &ViewLayout, pane: usize, across: Range<i64>, down: Range<i64>) -> usize {
        let Some(shown) = &self.shown else { return 0 };
        let Some(sheet) = shown.worksheet() else {
            return 0;
        };
        let (unit, mut count) = (view.unit(), 0);
        let length = |range: &Range<i64>| (range.end - range.start) as f64;
        let seen = Rect::new(across.start as f64, down.start as f64, length(&across), length(&down));
        let seen = seen.inflate(margin(&view.sheet));
        let input = DrawingInput { workbook: &shown.workbook, environment: &shown.environment, sheet: shown.sheet };
        let mut wanted = Vec::new();
        for place in shown.drawings.iter().filter(|place| place.bounds.intersects(seen)) {
            let painted = self.drawings.paint(&self.cache, input, &sheet.drawings[place.index], place.size);
            wanted.push((place.id, (place.matrix.m31 * unit, place.matrix.m32 * unit)));
            let turn = Matrix { m31: 0.0, m32: 0.0, ..place.matrix } * Matrix::create_scale(unit, unit);
            let drawn = Drawn(painted, turn);
            let deck = &mut self.panes[pane].drawings;
            if deck.cards.get(&place.id).is_none_or(|card| card.made_for != drawn) {
                count += 1;
                let data = record(&self.compositor, &self.cache, |canvas| {
                    canvas.push_transform(turn);
                    canvas.scene(&drawn.0.scene);
                    canvas.pop();
                });
                deck.insert(&self.compositor, place.id, data, drawn, self.clock);
            }
        }
        let deck = &mut self.panes[pane].drawings;
        deck.show_in_order(&wanted, self.clock);
        deck.trim(MOST_DRAWINGS, self.clock);
        count
    }

    /// The drawing at a point of the window, the one in front first, with the point in it.
    pub fn drawing_at(&self, point: Point) -> Option<(&DrawingPlace, Point)> {
        let view = self.view.as_ref()?;
        if !matches!(view.hit(point), Hit::Cell { .. }) {
            return None;
        }
        let (x, y) = self.to_sheet(point)?;
        let x = if view.sheet.is_mirrored { -x } else { x };
        let places = self.shown.as_ref()?.drawings.iter().rev();
        places.filter_map(|place| Some((place, place.local(x as f64, y as f64, 0.0)?))).next()
    }

    /// The places of the drawings of the worksheet, from the back to the front.
    pub fn drawing_places(&self) -> &[DrawingPlace] {
        self.shown.as_ref().map_or(&[], |shown| &shown.drawings)
    }

    /// A drawing of the worksheet as it is shown.
    pub fn painted(&mut self, id: u32) -> Option<Rc<Painted>> {
        let shown = self.shown.as_ref()?;
        let place = shown.drawings.iter().find(|place| place.id == id)?;
        let drawing = shown.worksheet()?.drawings.get(place.index)?;
        let input = DrawingInput { workbook: &shown.workbook, environment: &shown.environment, sheet: shown.sheet };
        Some(self.drawings.paint(&self.cache, input, drawing, place.size))
    }

    /// How a slicer of the worksheet is scrolled, and what the pointer is over.
    pub fn slicer_view(&self, id: u32) -> SlicerView {
        self.shown.as_ref().map(|shown| self.drawings.slicer_view(shown.sheet, id)).unwrap_or_default()
    }

    /// Shows a slicer of the worksheet in another way. Returns whether that changes something.
    pub fn set_slicer_view(&mut self, id: u32, view: SlicerView) -> bool {
        let sheet = self.shown.as_ref().map(|shown| shown.sheet);
        sheet.is_some_and(|sheet| self.drawings.set_slicer_view(sheet, id, view))
    }

    /// What the pointer does to a form control of the worksheet, and how a list is scrolled.
    pub fn control_view(&self, id: u32) -> ControlView {
        self.shown.as_ref().map(|shown| self.drawings.control_view(shown.sheet, id)).unwrap_or_default()
    }

    /// Shows a form control of the worksheet in another way. Returns whether that changes something.
    pub fn set_control_view(&mut self, id: u32, view: ControlView) -> bool {
        let sheet = self.shown.as_ref().map(|shown| shown.sheet);
        sheet.is_some_and(|sheet| self.drawings.set_control_view(sheet, id, view))
    }

    /// Says which shape of the worksheet is typed into: one that bends its text does not, while it is.
    pub fn set_edited_drawing(&mut self, id: Option<u32>) {
        let sheet = self.shown.as_ref().map(|shown| shown.sheet);
        self.drawings.set_edited(sheet.zip(id));
    }

    /// The color of a paragraph of a shape, `0xAARRGGBB`.
    pub fn text_color(&self, text: &FigureText, paragraph: usize) -> Option<u32> {
        self.drawings.text_color(text, paragraph)
    }

    /// Records tiles around the visible ones, the nearest first, so that scrolling finds them ready.
    /// Returns whether there is more to do.
    pub fn prefetch(&mut self, most: usize) -> bool {
        let Some(view) = self.view.clone() else {
            return false;
        };
        let (across, down) = view.scrolled();
        let (a, b) = (across.visible(), down.visible());
        let first = |start: i64, band: &[crate::view::Band]| start.max(if band.len() > 1 { band[0].length } else { 0 });
        let margin = (across.length / 2, down.length);
        let around =
            (first(a.start - margin.0, &view.columns)..a.end + margin.0, first(b.start - margin.1, &view.rows)..b.end + margin.1);
        let mut ranges = self.blocks_of(&view, a.clone(), around.1);
        ranges.extend(self.blocks_of(&view, around.0, b));
        let Some(index) = self.panes.len().checked_sub(1) else {
            return false;
        };
        ranges.retain(|range| !self.has_tile(index, range));
        self.record_tiles(index, &ranges, most);
        ranges.len() > most
    }

    /// The tiles between positions.
    fn blocks_of(&self, view: &ViewLayout, across: Range<i64>, down: Range<i64>) -> Vec<RangeRef> {
        if self.is_chart() {
            return Vec::new();
        }
        let most = |length: f64| (length * view.sheet.scale.density) as i64;
        let columns: Vec<Range<u32>> = blocks(&view.sheet.columns, across, most(TILE.0)).collect();
        blocks(&view.sheet.rows, down, most(TILE.1))
            .flat_map(|rows| {
                columns.iter().map(move |columns| {
                    let start = ferroui_spreadsheet_core::CellRef::new(rows.start, columns.start);
                    RangeRef::new(start, ferroui_spreadsheet_core::CellRef::new(rows.end - 1, columns.end - 1))
                })
            })
            .collect()
    }

    /// Whether a tile draws the lines at the left of its cells and above them: nothing else does
    /// where a page begins.
    fn has_edges(layout: &SheetLayout, range: &RangeRef) -> (bool, bool) {
        let begins = |track: &Track, index: u32| track.has_gaps() && track.without_gap(index).start == index;
        (begins(&layout.columns, range.start.column), begins(&layout.rows, range.start.row))
    }

    fn has_tile(&self, pane: usize, range: &RangeRef) -> bool {
        let Some(shown) = &self.shown else { return false };
        let card = self.panes[pane].tiles.cards.get(range);
        card.is_some_and(|card| {
            card.made_for.edges == Self::has_edges(&shown.layout, range)
                && (card.made_for.checked.0 == self.state || card.made_for.problems == self.problems_in(shown, *range))
        })
    }

    /// The cells of a tile that are marked for a mistake.
    fn problems_in(&self, shown: &Shown, range: RangeRef) -> Vec<CellRef> {
        let mut cells = Vec::new();
        if let Some(sheet) = shown.worksheet().filter(|sheet| !sheet.view.show_formulas) {
            let finder = ProblemFinder::new(&shown.workbook, sheet, &shown.environment, self.problem_rules);
            finder.for_each(range, |cell, _| cells.push(cell));
        }
        cells
    }

    /// Records the tiles of a pane that are not there yet, at most so many.
    fn record_tiles(&mut self, pane: usize, ranges: &[RangeRef], most: usize) -> usize {
        let Some(shown) = &self.shown else { return 0 };
        let Some(sheet) = shown.worksheet() else {
            return 0;
        };
        let (mut missing, mut same) = (Vec::new(), Vec::new());
        for range in ranges {
            if !self.has_tile(pane, range) {
                missing.push(range);
            } else if self.panes[pane].tiles.cards.get(range).is_some_and(|card| card.made_for.checked.0 != self.state) {
                same.push(*range);
            }
            if missing.len() == most {
                break;
            }
        }
        let mut new = Vec::new();
        let mut looks = None;
        for range in missing {
            let looks =
                looks.get_or_insert_with(|| Looks::with(&shown.workbook, &shown.environment, shown.sheet, shown.rules.clone()));
            let (edges, problems) = (Self::has_edges(&shown.layout, range), self.problems_in(shown, *range));
            let mut painter = SheetPainter::new(&self.cache, &shown.workbook, sheet, &shown.plain, looks);
            painter = painter.with_problems(&problems);
            if edges != (false, false) {
                let options = PaintOptions { edges, ..painter.options() };
                painter = painter.with_options(options);
            }
            let data = self.record(|canvas| painter.paint(*range, canvas));
            new.push((*range, data, TileKind { edges, problems, checked: Checked(self.state) }));
        }
        let count = new.len();
        for range in same {
            if let Some(card) = self.panes[pane].tiles.cards.get_mut(&range) {
                card.made_for.checked = Checked(self.state);
            }
        }
        for (range, data, kind) in new {
            self.panes[pane].tiles.insert(&self.compositor, range, data, kind, self.clock);
        }
        count
    }

    /// How far a pane reaches over the headings, so that the borders at the very edge of the
    /// worksheet are seen.
    fn lead(&self, view: &ViewLayout, column: usize, row: usize) -> (i64, i64) {
        let line = (view.sheet.scale.density.round() as i64).max(1);
        let lead = |origin: i64| if origin == 0 { line } else { 0 };
        (lead(view.columns[column].origin), lead(view.rows[row].origin))
    }

    /// Places the panes and strips and draws the lines between them.
    fn update_chrome(&mut self, view: &ViewLayout) {
        if self.chrome.as_ref() == Some(view) {
            return;
        }
        let colors = *self.cache.colors();
        let size = view.options.size;
        let is_new_size = self.chrome.as_ref().is_none_or(|old| old.options.size != size);
        if is_new_size {
            self.root.set_size(Vector::new(size.width, size.height));
            self.back.set_size(Vector::new(size.width, size.height));
        }
        self.back.set_color(Color::from_uint32(colors.outside));
        let count = view.panes().count();
        while self.panes.len() < count {
            let clip = self.compositor.create_container_visual();
            let paper = self.compositor.create_solid_color_visual();
            let sheets = drawing(&self.compositor);
            let (tiles, drawings) = (Deck::new(&self.compositor), Deck::new(&self.compositor));
            let drawing_clip = self.compositor.create_container_visual();
            let movers = [(); 2].map(|()| container(&self.compositor));
            movers[0].children().add(tiles.mover.clone());
            movers[1].children().add(drawings.mover.clone());
            let notes = drawing(&self.compositor);
            movers[1].children().add((*notes).clone());
            clip.children().add((*paper).clone());
            clip.children().add((*sheets).clone());
            clip.children().add(movers[0].clone());
            drawing_clip.children().add(movers[1].clone());
            self.has_notes = None;
            self.panes_root.children().add(clip.clone());
            self.drawings_root.children().add(drawing_clip.clone());
            let over_clip = self.compositor.create_container_visual();
            let over = drawing(&self.compositor);
            over_clip.children().add((*over).clone());
            self.over_root.children().add(over_clip.clone());
            self.panes.push(Pane { clip, paper, sheets, tiles, drawing_clip, drawings, notes, movers, over_clip, over });
        }
        for pane in self.panes.drain(count..) {
            self.panes_root.children().remove(&pane.clip);
            self.over_root.children().remove(&pane.over_clip);
            self.drawings_root.children().remove(&pane.drawing_clip);
            take_apart(&pane.clip);
            take_apart(&pane.over_clip);
            take_apart(&pane.drawing_clip);
        }
        let is_chart = self.is_chart();
        for (index, (column, row, area)) in view.panes().enumerate() {
            let (lead_x, lead_y) = self.lead(view, column, row);
            let pane = &mut self.panes[index];
            let place = |area: [i64; 4]| view.to_view(area);
            let outer = place([area[0] - lead_x, area[1] - lead_y, area[2], area[3]]);
            for clip in [&pane.clip, &pane.drawing_clip] {
                clip.set_offset(Vector3D::new(outer.x, outer.y, 0.0));
                clip.set_size(Vector::new(outer.width, outer.height));
            }
            // The paper ends with the last row and column.
            let end_x = (view.columns[column].place(view.sheet.columns.end())).clamp(area[0], area[2]);
            let end_y = (view.rows[row].place(view.sheet.rows.end())).clamp(area[1], area[3]);
            // That of a chart sheet is as large as its chart.
            let (start_x, start_y) = if is_chart {
                let start = |band: Band, track: &Track| band.place(track.start(0));
                (start(view.columns[column], &view.sheet.columns), start(view.rows[row], &view.sheet.rows))
            } else {
                (area[0], area[1])
            };
            let paper = place([start_x.clamp(area[0], end_x), start_y.clamp(area[1], end_y), end_x, end_y]);
            pane.paper.set_offset(Vector3D::new(paper.x - outer.x, paper.y - outer.y, 0.0));
            pane.paper.set_size(Vector::new(paper.width, paper.height));
            pane.paper.set_color(Color::from_uint32(colors.paper));
            pane.sheets.set_offset(Vector3D::new(-outer.x, -outer.y, 0.0));
            // A frame at the edge of a pane reaches over it; but not where cells are hidden behind it.
            let margin = 3 * (view.sheet.scale.density.round() as i64).max(1);
            let over = place([area[0] - margin, area[1] - margin, area[2] + margin, area[3] + margin]);
            pane.over_clip.set_offset(Vector3D::new(over.x, over.y, 0.0));
            pane.over_clip.set_size(Vector::new(over.width, over.height));
            pane.over.set_offset(Vector3D::new(-over.x, -over.y, 0.0));
        }
        for (is_rows, bands) in [(false, &view.columns), (true, &view.rows)] {
            let strips = &mut self.strips[usize::from(is_rows)];
            let count = if view.options.show_headings { bands.len() } else { 0 };
            while strips.len() < count {
                let clip = self.compositor.create_container_visual();
                let blocks = Deck::new(&self.compositor);
                clip.children().add(blocks.mover.clone());
                self.strips_root.children().add(clip.clone());
                strips.push(Strip { clip, blocks });
            }
            for strip in strips.drain(count..) {
                self.strips_root.children().remove(&strip.clip);
                take_apart(&strip.clip);
            }
            for (strip, band) in strips.iter().zip(bands) {
                let area = if is_rows {
                    [view.outline.0, band.at, view.headings.0, band.at + band.length]
                } else {
                    [band.at, view.outline.1, band.at + band.length, view.headings.1]
                };
                let area = view.to_view(area);
                strip.clip.set_offset(Vector3D::new(area.x, area.y, 0.0));
                strip.clip.set_size(Vector::new(area.width, area.height));
            }
        }
        let outline = match self.shown.as_ref().and_then(Shown::worksheet) {
            Some(sheet) if view.outline != (0, 0) => self.record(|canvas| crate::outline::draw(&self.cache, view, sheet, canvas)),
            _ => None,
        };
        self.outline.set_draw_list(outline);
        let corner = self.record(|canvas| self.draw_corner(view, canvas));
        self.corner.set_draw_list(corner);
        let lines = self.record(|canvas| {
            let (line, brush) = ((view.sheet.scale.density.round() as i64).max(1), self.cache.brush(colors.freeze));
            let thickness = |is_frozen: bool| if is_frozen { line } else { 4 * line };
            if view.columns.len() > 1 {
                let at = view.columns[1].at;
                canvas.fill(&brush, view.to_view([at - thickness(view.is_frozen.1), view.outline.1, at, view.size.1]));
            }
            if view.rows.len() > 1 {
                let at = view.rows[1].at;
                canvas.fill(&brush, view.to_view([view.outline.0, at - thickness(view.is_frozen.0), view.size.0, at]));
            }
        });
        self.lines.set_draw_list(lines);
        self.chrome = Some(view.clone());
    }

    /// The square above the row headings that selects everything.
    fn draw_corner(&self, view: &ViewLayout, canvas: &mut dyn Canvas) {
        if !view.options.show_headings {
            return;
        }
        let colors = *self.cache.colors();
        let (line, unit) = ((view.sheet.scale.density.round() as i64).max(1), view.unit());
        let [left, top, right, bottom] = [view.outline.0, view.outline.1, view.headings.0, view.headings.1];
        canvas.fill(&self.cache.brush(colors.heading), view.to_view([left, top, right, bottom]));
        let brush = self.cache.brush(colors.heading_line);
        canvas.fill(&brush, view.to_view([right - line, top, right, bottom]));
        canvas.fill(&brush, view.to_view([left, bottom - line, right, bottom]));
        let area = view.to_view([left, top, right - line, bottom - line]);
        let side = (area.width.min(area.height) * 0.55).min(12.0 * self.settings.zoom.max(0.5));
        let (x, y) = (area.right() - 3.0 * unit, area.bottom() - 3.0 * unit);
        let x = if view.sheet.is_mirrored { area.x + 3.0 * unit + side } else { x };
        let corner = if view.sheet.is_mirrored { x - side } else { x };
        let triangle =
            crate::shapes::Outline::new(&*self.cache.render).polygon(&[(x, y), (x - side, y), (corner, y - side)]).finish();
        canvas.geometry(Some(&self.cache.brush(0xFFB4_B4B4)), None, &triangle);
    }

    fn update_headings(&mut self, view: &ViewLayout, is_rows: bool) -> usize {
        if !view.options.show_headings {
            return 0;
        }
        let track = if is_rows { &view.sheet.rows } else { &view.sheet.columns };
        let (bands, unit) = (if is_rows { &view.rows } else { &view.columns }, view.unit());
        let breadth = if is_rows { view.headings.0 - view.outline.0 } else { view.headings.1 - view.outline.1 };
        let most = (TILE.1 * view.sheet.scale.density) as i64;
        let mut count = 0;
        let mut strips = std::mem::take(&mut self.strips[usize::from(is_rows)]);
        for (band, strip) in bands.iter().zip(&mut strips) {
            let mut places = Vec::new();
            for block in blocks(track, band.visible(), most) {
                let key = (block.start, block.end);
                let made_for = (states(block.clone(), is_rows, &self.overlay.selection), breadth);
                if strip.blocks.cards.get(&key).is_none_or(|card| card.made_for != made_for) {
                    count += 1;
                    let data = self.record(|canvas| {
                        draw_headings(&self.cache, &view.sheet, block.clone(), is_rows, breadth, &made_for.0, canvas);
                    });
                    strip.blocks.insert(&self.compositor, key, data, made_for, self.clock);
                }
                let start = if is_rows || !view.sheet.is_mirrored { track.start(block.start) } else { -track.start(block.end) };
                places.push((key, if is_rows { (0.0, start as f64 * unit) } else { (start as f64 * unit, 0.0) }));
            }
            let start = if is_rows || !view.sheet.is_mirrored { -band.origin } else { band.length + band.origin };
            strip.blocks.mover.set_offset(Self::vector(if is_rows { (0, start) } else { (start, 0) }, unit));
            strip.blocks.show(&places, self.clock);
            strip.blocks.trim(100, self.clock);
        }
        self.strips[usize::from(is_rows)] = strips;
        count
    }

    /// Draws the notes that stay on the worksheet.
    fn update_notes(&mut self) {
        if self.has_notes.is_some() {
            return;
        }
        let Some((shown, sheet)) = self.shown.as_ref().and_then(|shown| Some((shown, shown.worksheet()?))) else {
            return;
        };
        let has_notes = sheet.comments.values().any(|comment| comment.is_visible);
        let mut data = None;
        if has_notes {
            let layout = &shown.layout;
            // Drawings of a mirrored worksheet lie to the left of its origin.
            let start = if layout.is_mirrored { -layout.columns.end() as f64 * layout.scale.unit() } else { 0.0 };
            data = self.record(|canvas| {
                canvas.push_transform(Matrix::create_translation(start, 0.0));
                crate::pages::draw_notes(&self.cache, sheet, layout, RangeRef::ALL, canvas);
                canvas.pop();
            });
        }
        for pane in &self.panes {
            pane.notes.set_draw_list(data.clone());
        }
        self.has_notes = Some(has_notes);
    }

    /// Draws the paper of Page Layout.
    fn update_pages(&mut self, view: &ViewLayout) {
        if self.drawn_pages.as_ref() == Some(view) {
            return;
        }
        let Some((shown, sheet)) = self.shown.as_ref().and_then(|shown| Some((shown, shown.worksheet()?))) else {
            return;
        };
        let recorded: Vec<Data> = match shown.pages.grid() {
            Some(grid) => {
                let looks = Looks::with(&shown.workbook, &shown.environment, shown.sheet, shown.rules.clone());
                let painter = SheetPainter::new(&self.cache, &shown.workbook, sheet, &shown.plain, &looks);
                let input = PageInput {
                    planner: self.planner(),
                    workbook: &shown.workbook,
                    environment: &shown.environment,
                    sheet,
                    painter: &painter,
                };
                let panes = view.panes();
                let draw = |(column, row, _): (usize, usize, [i64; 4])| {
                    self.record(|canvas| grid.draw_paper(&input, &self.cache, view, (column, row), canvas))
                };
                panes.map(draw).collect()
            }
            None => view.panes().map(|_| None).collect(),
        };
        for (pane, data) in self.panes.iter().zip(recorded) {
            pane.sheets.set_draw_list(data);
        }
        self.drawn_pages = Some(view.clone());
    }

    fn update_overlay(&mut self, view: &ViewLayout) {
        let Some(sheet) = self.shown.as_ref().and_then(Shown::worksheet) else {
            return;
        };
        if self.drawn_overlay.as_ref().is_some_and(|(overlay, place)| *overlay == self.overlay && place == view) {
            return;
        }
        let active = self
            .overlay
            .active
            .map_or(RangeRef::cell(Default::default()), |cell| sheet.merge_at(cell).unwrap_or(RangeRef::cell(cell)));
        let pages = self.shown.as_ref().map_or(ShownPages::None, |shown| shown.pages.clone());
        let draw = |(column, row, _): (usize, usize, [i64; 4])| {
            self.record(|canvas| {
                let overlay = |canvas: &mut dyn Canvas| self.overlay.draw(&self.cache, view, column, row, active, canvas);
                match &pages {
                    ShownPages::None => overlay(canvas),
                    ShownPages::Breaks(breaks) => {
                        breaks.draw(&self.cache, view, column, row, canvas);
                        overlay(canvas);
                    }
                    ShownPages::Grid(grid) => grid.draw_over(&sheet.page, &self.cache, view, (column, row), canvas, &overlay),
                }
            })
        };
        let recorded: Vec<Data> = view.panes().map(draw).collect();
        for (pane, data) in self.panes.iter().zip(recorded) {
            pane.over.set_draw_list(data);
        }
        self.drawn_overlay = Some((self.overlay.clone(), view.clone()));
    }

    /// The point of the window in the coordinates of the worksheet, in device pixels.
    pub fn to_sheet(&self, point: Point) -> Option<(i64, i64)> {
        let view = self.view.as_ref()?;
        let (x, y) = view.to_pixels(point);
        let along = |bands: &[crate::view::Band], place: i64| {
            let band = bands.iter().rev().find(|band| place >= band.at).unwrap_or(&bands[0]);
            place - band.at + band.origin
        };
        Some((along(&view.columns, x), along(&view.rows, y)))
    }
}
