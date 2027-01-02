//! What lies above the cells: pictures, shapes, groups, diagrams and charts.
//!
//! A drawing is laid out and painted once, at 100 %, and shown at every zoom with a transform. The
//! charts and the texts that come from cells are painted again when those cells changed.

use crate::cache::Cache;
use crate::canvas::Canvas;
use crate::controls::{ControlView, PaintedControl};
use crate::diagrams::{ground_of, lay_out_diagram, PaintedDiagram};
use crate::layout::SheetLayout;
use crate::slicers::{is_same_slicer, PaintedSlicer, SlicerView};
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::diagram::read_drawing;
use ferroui_drawingml::drawing::{Image, ImageSource, Painter, Scene};
use ferroui_drawingml::fill::{Fill, RelativeInsets};
use ferroui_drawingml::picture::{Blip, PictureFill};
use ferroui_drawingml::properties::ThemeContext;
use ferroui_drawingml::text::{Field, ListStyle};
use ferroui_drawingml::theme::Theme;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_openxml::units::{emu_to_pixels, pixels_to_emu};
use ferroui_openxml::{rel, Element, SmallStr};
use ferroui_openxml_charts::data::{formulas, refresh, DataSource, WorkbookData};
use ferroui_openxml_charts::figure::{plain_styles, upright_bounds, Figure, FigureKind, FigurePainter, FigureText};
use ferroui_openxml_charts::pivot::{field_buttons, follow_table, table_of};
use ferroui_openxml_charts::{ChartDrawing, ChartSpace, Defaults};
use ferroui_openxml_diagram::{Diagram, DiagramLayout};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::calc::{areas_of, AreaRef};
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior, Drawing, DrawingContent, Marker, Picture};
use ferroui_spreadsheet_core::worksheet::{SheetKind, Worksheet};
use ferroui_spreadsheet_core::{parse_formula, CalculationEnvironment, Expression, SheetId, Workbook};
use ferroui_spreadsheet_xlsx::{theme_of, DrawingObject, EmbeddedPart, PartContent, RelatedPart, RelatedTarget, Source};
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The size of the texts in shapes that do not say one, in points.
const TEXT_SIZE: f64 = 11.0;

/// The rectangle of an anchor in device pixels: left, top, right and bottom.
pub fn anchor_area(layout: &SheetLayout, anchor: &Anchor) -> [f64; 4] {
    let pixels = |emu: i64| emu_to_pixels(emu) * layout.scale.pixels();
    let place = |marker: &Marker| {
        // An offset does not lead out of its cell, also where that got smaller.
        let along = |track: &crate::layout::Track, index: u32, offset: i64| {
            track.start(index) as f64 + pixels(offset).clamp(0.0, f64::from(track.size(index))).round()
        };
        (
            along(&layout.columns, marker.cell.column, marker.column_offset),
            along(&layout.rows, marker.cell.row, marker.row_offset),
        )
    };
    let (left, top, right, bottom) = match anchor {
        Anchor::TwoCells { from, to, .. } => {
            let ((left, top), (right, bottom)) = (place(from), place(to));
            // A drawing is as large as its cells, without the margins of pages between them.
            let length = |track: &crate::layout::Track, from: f64, to: f64| {
                if track.has_gaps() {
                    track.length(from as i64, to as i64) as f64
                } else {
                    to - from
                }
            };
            (left, top, left + length(&layout.columns, left, right), top + length(&layout.rows, top, bottom))
        }
        Anchor::OneCell { from, width, height } => {
            let (left, top) = place(from);
            (left, top, left + pixels(*width).round(), top + pixels(*height).round())
        }
        Anchor::Absolute { x, y, width, height } => {
            let (left, top) = (pixels(*x).round(), pixels(*y).round());
            (left, top, left + pixels(*width).round(), top + pixels(*height).round())
        }
    };
    [left, top, right.max(left), bottom.max(top)]
}

/// The anchor of the same kind as another one that has a rectangle of device pixels.
pub fn anchor_at(layout: &SheetLayout, like: &Anchor, area: [f64; 4]) -> Anchor {
    let emu = |pixels: f64| pixels_to_emu(pixels / layout.scale.pixels());
    let marker = |x: f64, y: f64| {
        let along = |track: &crate::layout::Track, place: f64| {
            let place = place.clamp(0.0, track.end().max(1) as f64 - 1.0);
            let index = track.at(place as i64);
            (index, emu(place - track.start(index) as f64))
        };
        let ((column, column_offset), (row, row_offset)) = (along(&layout.columns, x), along(&layout.rows, y));
        Marker { cell: CellRef::new(row, column), column_offset, row_offset }
    };
    let [left, top, right, bottom] = area;
    let (width, height) = (emu((right - left).max(0.0)), emu((bottom - top).max(0.0)));
    let end = |track: &crate::layout::Track, from: f64, to: f64| {
        if track.has_gaps() {
            track.after(from as i64, (to - from) as i64) as f64
        } else {
            to
        }
    };
    let (right, bottom) = (end(&layout.columns, left, right), end(&layout.rows, top, bottom));
    match like {
        Anchor::TwoCells { behavior, .. } => {
            Anchor::TwoCells { from: marker(left, top), to: marker(right, bottom), behavior: *behavior }
        }
        Anchor::OneCell { .. } => Anchor::OneCell { from: marker(left, top), width, height },
        Anchor::Absolute { .. } => Anchor::Absolute { x: emu(left.max(0.0)), y: emu(top.max(0.0)), width, height },
    }
}

/// The anchor of a drawing after rows or columns changed, from its anchor before and the one that
/// the change left: a drawing that only moves with its cells keeps its size, and a fixed one its
/// place.
pub fn anchor_after(before: (&SheetLayout, &Anchor), after: (&SheetLayout, &Anchor)) -> Anchor {
    let Anchor::TwoCells { behavior, .. } = after.1 else { return *after.1 };
    let old = anchor_area(before.0, before.1);
    match behavior {
        AnchorBehavior::MoveAndSize => *after.1,
        AnchorBehavior::Fixed => anchor_at(after.0, after.1, old),
        AnchorBehavior::Move => {
            let [left, top, ..] = anchor_area(after.0, after.1);
            anchor_at(after.0, after.1, [left, top, left + old[2] - old[0], top + old[3] - old[1]])
        }
    }
}

/// Where a drawing is in the worksheet.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawingPlace {
    pub id: u32,
    /// The place in the list of the worksheet, from the back to the front.
    pub index: usize,
    /// The size in pixels at 100 %, before it is turned.
    pub size: Size,
    /// From the coordinates of the drawing, which begin at 0, 0, to device pixels from the corner
    /// of the worksheet. They grow to the right also in a mirrored worksheet, which ends at 0.
    pub matrix: Matrix,
    /// The rectangle around the turned drawing in those device pixels.
    pub bounds: Rect,
}

impl DrawingPlace {
    pub fn new(layout: &SheetLayout, drawing: &Drawing, index: usize) -> Self {
        Self::in_area(layout, anchor_area(layout, &drawing.anchor), drawing, index)
    }

    /// The place of a drawing on a rectangle of the worksheet: left, top, right and bottom.
    fn in_area(layout: &SheetLayout, [left, top, right, bottom]: [f64; 4], drawing: &Drawing, index: usize) -> Self {
        let start = if layout.is_mirrored { -right } else { left };
        let scale = layout.scale.pixels();
        let area = Rect::new(start / scale, top / scale, (right - left) / scale, (bottom - top) / scale);
        let transform = upright_bounds(turn_of(drawing), EmuRect::from_pixels(area));
        let size = transform.size();
        let matrix = transform.matrix() * Matrix::create_scale(scale, scale);
        Self { id: drawing.id, index, size, matrix, bounds: Rect::from_size(size).transform_to_aabb(matrix) }
    }

    /// The point of the drawing at a place of the worksheet, where the place is on its rectangle.
    pub fn local(&self, x: f64, y: f64, tolerance: f64) -> Option<Point> {
        let point = Point::new(x, y) * self.matrix.try_invert()?;
        Rect::from_size(self.size).inflate(tolerance).contains(point).then_some(point)
    }
}

/// How a drawing is turned and mirrored.
fn turn_of(drawing: &Drawing) -> Transform2D {
    Transform2D {
        rotation: drawing.rotation,
        flips_horizontally: drawing.flip_horizontal,
        flips_vertically: drawing.flip_vertical,
        ..Transform2D::default()
    }
}

/// The images among the parts of a drawing.
struct Images<'a>(&'a [RelatedPart]);

impl ImageSource for Images<'_> {
    fn image(&self, relationship: &str) -> Option<Image> {
        match &self.0.iter().find(|related| related.id == relationship)?.target {
            RelatedTarget::Part(part) => match &part.content {
                PartContent::Data(data) => Some(Image { data: data.clone(), content_type: part.content_type.as_ref().into() }),
                PartContent::Markup(_) => None,
            },
            RelatedTarget::External(_) => None,
        }
    }
}

/// The one image of a picture.
struct OneImage<'a>(&'a Picture);

impl ImageSource for OneImage<'_> {
    fn image(&self, _relationship: &str) -> Option<Image> {
        Some(Image { data: self.0.data.clone(), content_type: self.0.content_type.as_ref().into() })
    }
}

/// A chart as it was drawn.
pub struct PaintedChart {
    pub space: Rc<ChartSpace>,
    pub drawing: ChartDrawing,
}

/// A drawing as it was drawn, at 100 % and not turned.
pub struct Painted {
    pub scene: Rc<Scene>,
    /// The chart, where the drawing is one.
    pub chart: Option<Rc<PaintedChart>>,
    /// The diagram of a SmartArt graphic.
    pub diagram: Option<Rc<PaintedDiagram>>,
    /// The text of a shape, for a caret in it.
    pub text: Option<Rc<FigureText>>,
    pub slicer: Option<Rc<PaintedSlicer>>,
    pub control: Option<Rc<PaintedControl>>,
}

/// The cells that a drawing shows.
#[derive(Default)]
struct Sources {
    areas: Vec<AreaRef>,
    /// Formulas that can lead to other cells with the next change.
    is_any: bool,
}

struct Entry {
    content: DrawingContent,
    figure: Rc<Figure>,
    painted: Option<((Size, Transform2D), Rc<Painted>, Sources)>,
}

fn is_same_content(one: &DrawingContent, two: &DrawingContent) -> bool {
    match (one, two) {
        (DrawingContent::Picture(one), DrawingContent::Picture(two)) => Arc::ptr_eq(&one.data, &two.data) && one.crop == two.crop,
        (DrawingContent::Other(one), DrawingContent::Other(two)) => Arc::ptr_eq(one, two),
        (DrawingContent::Slicer(one), DrawingContent::Slicer(two)) => one == two,
        (DrawingContent::Control(one), DrawingContent::Control(two)) => one == two,
        _ => false,
    }
}

fn object(content: &DrawingContent) -> Option<&DrawingObject> {
    match content {
        DrawingContent::Other(payload) => payload.as_any().downcast_ref(),
        DrawingContent::Picture(_) | DrawingContent::Slicer(_) | DrawingContent::Control(_) => None,
    }
}

/// Whether the graphic of a frame is of a kind that is drawn here.
fn is_known(data: &Element) -> bool {
    data.elements().any(|child| matches!(&*child.local, "chart" | "relIds"))
}

fn read_figure(content: &DrawingContent) -> Figure {
    match content {
        DrawingContent::Picture(picture) => {
            let [left, top, right, bottom] = picture.crop;
            let crop = RelativeInsets { left, top, right, bottom };
            Figure::picture(PictureFill { crop, ..PictureFill::stretched(Blip::embedded("image")) })
        }
        // They are no figures.
        DrawingContent::Slicer(_) | DrawingContent::Control(_) => Figure::picture(PictureFill::stretched(Blip::default())),
        DrawingContent::Other(_) => {
            let object = object(content);
            let figure = object.and_then(|object| Figure::read(object.content()));
            let fallback = || {
                let object = object?;
                let older = |element: &Element| {
                    let fallback = element.child_local("Fallback")?;
                    fallback.elements().find_map(Figure::read)
                };
                let around = object.alternate.as_ref().and_then(|(_, fallback)| fallback.as_ref());
                older(&object.element).or_else(|| {
                    around.and_then(|element| Figure::read(element).or_else(|| element.elements().find_map(Figure::read)))
                })
            };
            match figure {
                Some(figure) if !matches!(&figure.kind, FigureKind::Graphic(data) if !is_known(data)) => figure,
                figure => fallback().or(figure).unwrap_or_else(|| Figure::picture(PictureFill::stretched(Blip::default()))),
            }
        }
    }
}

/// The state of a workbook that drawings are painted from.
#[derive(Clone, Copy)]
pub struct DrawingInput<'a> {
    pub workbook: &'a Workbook,
    pub environment: &'a CalculationEnvironment,
    pub sheet: SheetId,
}

/// Paints the drawings of the worksheets of a workbook, and keeps what it painted.
pub struct DrawingLayer {
    /// The theme of the file.
    base: Arc<Theme>,
    /// The theme with the colors and fonts that the workbook has now.
    theme: Theme,
    defaults: Defaults,
    map: ColorMap,
    styles: ListStyle,
    /// Whether the shapes of a diagram without a text ask for one, as on the screen of an editor.
    pub shows_prompts: bool,
    /// The shape whose text is typed into. It is not bent while it is.
    edited: Option<(SheetId, u32)>,
    slicers: FxHashMap<(SheetId, u32), SlicerView>,
    controls: FxHashMap<(SheetId, u32), ControlView>,
    entries: FxHashMap<(SheetId, u32), Entry>,
}

impl Default for DrawingLayer {
    fn default() -> Self {
        Self {
            base: Arc::new(Theme::office()),
            theme: Theme::office(),
            defaults: Defaults::of_version(None),
            map: ColorMap::default(),
            styles: plain_styles(TEXT_SIZE),
            shows_prompts: false,
            edited: None,
            slicers: FxHashMap::default(),
            controls: FxHashMap::default(),
            entries: FxHashMap::default(),
        }
    }
}

impl DrawingLayer {
    /// For the drawings of a file.
    pub fn new(source: &Source) -> Self {
        let version = ferroui_openxml::properties::ExtendedProperties::read(source.package()).ok();
        let version = version.and_then(|known| known.get("AppVersion"));
        Self {
            base: source.theme().clone(),
            theme: Theme::clone(source.theme()),
            defaults: Defaults::of_version(version.as_deref()),
            ..Self::default()
        }
    }

    /// Forgets the charts and texts whose cells differ between two states of a workbook, and
    /// everything where the theme does.
    pub fn follow(&mut self, old: Option<&Workbook>, new: &Workbook) {
        let old = old.filter(|old| old.is_state_of(new));
        let is_same_theme = old.is_some_and(|old| {
            (Arc::ptr_eq(&old.palette, &new.palette) || old.palette.theme == new.palette.theme)
                && old.theme_fonts == new.theme_fonts
        });
        if !is_same_theme {
            self.theme = theme_of(&self.base, new);
            self.entries.clear();
        }
        let Some(old) = old else { return };
        let is_any = old.sheets().len() != new.sheets().len() || new.sheets().any(|sheet| !old.is_same_sheet(new, sheet.id));
        let is_other_name = !Arc::ptr_eq(&old.names, &new.names);
        let is_same = |area: &AreaRef| match (old.sheet(area.sheet), new.sheet(area.sheet)) {
            // The names of worksheets and hidden rows matter too.
            (Some(one), Some(two)) => {
                old.is_same_sheet(new, area.sheet)
                    || (one.cells.is_same_in(&two.cells, area.range)
                        && Arc::ptr_eq(&one.rows, &two.rows)
                        && Arc::ptr_eq(&one.columns, &two.columns))
            }
            _ => false,
        };
        let is_other_cache = !Arc::ptr_eq(&old.slicer_caches, &new.slicer_caches);
        let environment = CalculationEnvironment::default();
        for ((sheet, id), entry) in &mut self.entries {
            if matches!(entry.content, DrawingContent::Control(_)) {
                let shown = entry.painted.as_ref().and_then(|(_, painted, _)| painted.control.clone());
                let is_same =
                    shown.is_some_and(|shown| new.control_value(*sheet, *id, &environment).as_ref() == Some(&shown.value));
                if !is_same {
                    entry.painted = None;
                }
                continue;
            }
            if let DrawingContent::Slicer(slicer) = &entry.content {
                if (is_any || is_other_cache) && !is_same_slicer(old, new, slicer) {
                    entry.painted = None;
                }
                continue;
            }
            let is_stale = entry.painted.as_ref().is_some_and(|(_, _, sources)| {
                ((is_any || is_other_name) && sources.is_any) || (is_any && !sources.areas.iter().all(is_same))
            });
            if is_stale {
                entry.painted = None;
            }
        }
        if is_any {
            self.entries.retain(|(sheet, id), _| {
                new.sheet(*sheet).is_some_and(|sheet| sheet.drawings.iter().any(|drawing| drawing.id == *id))
            });
        }
    }

    /// A drawing at a size. It is painted only where it or what it shows changed.
    pub fn paint(&mut self, cache: &Cache, input: DrawingInput<'_>, drawing: &Drawing, size: Size) -> Rc<Painted> {
        let key = (size, turn_of(drawing));
        let id = (input.sheet, drawing.id);
        let is_known = self.entries.get(&id).is_some_and(|entry| is_same_content(&entry.content, &drawing.content));
        if !is_known {
            let mut figure = read_figure(&drawing.content);
            if let Some(text) = figure.text.as_mut().filter(|text| self.edited == Some(id) && text.properties.warp.is_some()) {
                Arc::make_mut(&mut text.properties).warp = None;
            }
            self.entries.insert(id, Entry { content: drawing.content.clone(), figure: Rc::new(figure), painted: None });
        }
        if let Some((_, painted, _)) = self.entries[&id].painted.as_ref().filter(|(known, ..)| *known == key) {
            return painted.clone();
        }
        let figure = self.entries[&id].figure.clone();
        let (painted, sources) = match &drawing.content {
            DrawingContent::Slicer(slicer) => {
                let view = self.slicers.get(&id).copied().unwrap_or_default();
                let (scene, slicer) = crate::slicers::paint(cache, input.workbook, input.environment, slicer, view, size);
                let scene = Rc::new(scene);
                let slicer = Some(Rc::new(slicer));
                (Painted { scene, chart: None, diagram: None, text: None, slicer, control: None }, Sources::default())
            }
            DrawingContent::Control(control) => {
                let view = self.controls.get(&id).copied().unwrap_or_default();
                // Its cells can lead elsewhere with any change, and there are few of them.
                let value = input.workbook.control_value(input.sheet, drawing.id, input.environment).unwrap_or_default();
                let (scene, control) = crate::controls::paint(cache, control, value, view, size);
                let (scene, control) = (Rc::new(scene), Some(Rc::new(control)));
                let painted = Painted { scene, chart: None, diagram: None, text: None, slicer: None, control };
                (painted, Sources::default())
            }
            content => self.paint_figure(cache, input, content, &figure, size, turn_of(drawing).matrix()),
        };
        let painted = Rc::new(painted);
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.painted = Some((key, painted.clone(), sources));
        }
        painted
    }

    /// Says which shape is typed into.
    pub fn set_edited(&mut self, edited: Option<(SheetId, u32)>) {
        let before = std::mem::replace(&mut self.edited, edited);
        if before != edited {
            for id in [before, edited].into_iter().flatten() {
                self.entries.remove(&id);
            }
        }
    }

    /// How a slicer is scrolled, and what the pointer is over.
    pub fn slicer_view(&self, sheet: SheetId, id: u32) -> SlicerView {
        self.slicers.get(&(sheet, id)).copied().unwrap_or_default()
    }

    /// Shows a slicer in another way. Returns whether that changes something.
    pub fn set_slicer_view(&mut self, sheet: SheetId, id: u32, view: SlicerView) -> bool {
        if self.slicers.insert((sheet, id), view).unwrap_or_default() == view {
            return false;
        }
        if let Some(entry) = self.entries.get_mut(&(sheet, id)) {
            entry.painted = None;
        }
        true
    }

    /// What the pointer does to a form control, and how a list is scrolled.
    pub fn control_view(&self, sheet: SheetId, id: u32) -> ControlView {
        self.controls.get(&(sheet, id)).copied().unwrap_or_default()
    }

    /// Shows a form control in another way. Returns whether that changes something.
    pub fn set_control_view(&mut self, sheet: SheetId, id: u32, view: ControlView) -> bool {
        if self.controls.insert((sheet, id), view).unwrap_or_default() == view {
            return false;
        }
        if let Some(entry) = self.entries.get_mut(&(sheet, id)) {
            entry.painted = None;
        }
        true
    }

    /// The color of a paragraph of a shape, `0xAARRGGBB`, for a caret in it.
    pub fn text_color(&self, text: &FigureText, paragraph: usize) -> Option<u32> {
        let laid = text.layout.paragraphs.get(paragraph)?;
        let characters = laid.runs.first().or(laid.properties.characters.as_ref())?;
        let Some(Fill::Solid(color)) = &characters.fill else { return None };
        let context = ThemeContext { theme: &self.theme, map: &self.map };
        Some(color.resolve(&context.colors(None)).to_color().to_uint32())
    }

    fn paint_figure(
        &self,
        cache: &Cache,
        input: DrawingInput<'_>,
        content: &DrawingContent,
        figure: &Figure,
        size: Size,
        turn: Matrix,
    ) -> (Painted, Sources) {
        let sources = RefCell::new(Sources::default());
        let (chart, diagram) = (RefCell::new(None), RefCell::new(None));
        let one_image;
        let images;
        let (source, related): (&dyn ImageSource, &[RelatedPart]) = match (content, object(content)) {
            (DrawingContent::Picture(picture), _) => {
                one_image = OneImage(picture);
                (&one_image, &[])
            }
            (_, Some(object)) => {
                images = Images(&object.related);
                (&images, &object.related)
            }
            _ => (&ferroui_drawingml::drawing::NoImages, &[]),
        };
        let job = Job { layer: self, cache, input, sources: &sources, chart: &chart, diagram: &diagram };
        let painter = Painter {
            render: &*cache.render,
            images: &cache.images,
            source,
            context: ThemeContext { theme: &self.theme, map: &self.map },
        };
        let (scene, text) = job.with_painter(painter, related, |painter| painter.scene_with_text(figure, size, turn, None));
        let is_graphic = matches!(figure.kind, FigureKind::Graphic(_));
        let painted = Painted {
            scene: Rc::new(scene),
            chart: chart.into_inner().filter(|_| is_graphic),
            diagram: diagram.into_inner().filter(|_| is_graphic),
            text: text.map(Rc::new),
            slicer: None,
            control: None,
        };
        (painted, sources.into_inner())
    }

    /// Lays out a chart that is on no worksheet, such as one of a gallery, with the theme of the
    /// workbook.
    pub fn paint_chart(&self, cache: &Cache, space: &ChartSpace, size: Size) -> ferroui_openxml_charts::ChartDrawing {
        let painter = Painter {
            render: &*cache.render,
            images: &cache.images,
            source: &ferroui_drawingml::drawing::NoImages,
            context: ThemeContext { theme: &self.theme, map: &self.map },
        };
        ferroui_openxml_charts::draw(space, size, &painter, &cache.context)
    }

    /// Lays out a diagram with the theme of the workbook, as `lay_out_diagram` does.
    pub fn lay_out_diagram(&self, cache: &Cache, diagram: &Diagram, size: Size) -> DiagramLayout {
        let context = ThemeContext { theme: &self.theme, map: &self.map };
        lay_out_diagram(diagram, size, context, &cache.context, self.shows_prompts)
    }

    /// Draws a diagram that is on no worksheet, such as one of a gallery. `related` has the images
    /// that it refers to.
    pub fn paint_diagram(&self, cache: &Cache, diagram: &Diagram, related: &[RelatedPart], size: Size) -> Scene {
        let images = Images(related);
        let figures = Figure::of_shapes(self.lay_out_diagram(cache, diagram, size).shapes);
        let painter = Painter {
            render: &*cache.render,
            images: &cache.images,
            source: &images,
            context: ThemeContext { theme: &self.theme, map: &self.map },
        };
        let painter =
            FigurePainter { painter, text: &cache.context, styles: &self.styles, field: &|_, _| None, graphic: &|_, _| None };
        painter.group(&figures, None, size, Matrix::IDENTITY, None)
    }

    /// Draws the drawings of a worksheet that are seen in a rectangle of device pixels, which
    /// begins at 0, 0 of the canvas.
    pub fn draw(
        &mut self,
        cache: &Cache,
        input: DrawingInput<'_>,
        layout: &SheetLayout,
        area: Rect,
        is_shown: impl Fn(&Drawing) -> bool,
        canvas: &mut dyn Canvas,
    ) {
        let Some(sheet) = input.workbook.sheet(input.sheet) else { return };
        let unit = layout.scale.unit();
        for (index, drawing) in sheet.drawings.iter().enumerate().filter(|(_, drawing)| !drawing.is_hidden && is_shown(drawing)) {
            let place = DrawingPlace::new(layout, drawing, index);
            if !place.bounds.inflate(margin(layout)).intersects(area) {
                continue;
            }
            let painted = self.paint(cache, input, drawing, place.size);
            let to_canvas = Matrix::create_translation(-area.x, -area.y) * Matrix::create_scale(unit, unit);
            canvas.push_transform(place.matrix * to_canvas);
            canvas.scene(&painted.scene);
            canvas.pop();
        }
    }
}

/// How far a shadow or a thick line reaches over the rectangle of its drawing, in device pixels.
pub(crate) fn margin(layout: &SheetLayout) -> f64 {
    80.0 * layout.scale.pixels()
}

/// The places of the drawings of a worksheet that are not hidden.
pub(crate) fn places(layout: &SheetLayout, sheet: &Worksheet) -> Vec<DrawingPlace> {
    if sheet.kind != SheetKind::Worksheet {
        let area = layout.pixels(RangeRef::cell(CellRef::new(0, 0))).map(|pixels| pixels as f64);
        return sheet.drawings.first().map(|chart| DrawingPlace::in_area(layout, area, chart, 0)).into_iter().collect();
    }
    let drawings = sheet.drawings.iter().enumerate().filter(|(_, drawing)| !drawing.is_hidden);
    drawings.map(|(index, drawing)| DrawingPlace::new(layout, drawing, index)).collect()
}

/// A drawing while it is painted.
struct Job<'a> {
    layer: &'a DrawingLayer,
    cache: &'a Cache,
    input: DrawingInput<'a>,
    sources: &'a RefCell<Sources>,
    chart: &'a RefCell<Option<Rc<PaintedChart>>>,
    diagram: &'a RefCell<Option<Rc<PaintedDiagram>>>,
}

impl Job<'_> {
    fn with_painter<T>(&self, painter: Painter<'_>, related: &[RelatedPart], draw: impl FnOnce(&FigurePainter<'_>) -> T) -> T {
        draw(&FigurePainter {
            painter,
            text: &self.cache.context,
            styles: &self.layer.styles,
            field: &|field, link| self.field(field, link),
            graphic: &|data, size| self.graphic(&painter, related, data, size),
        })
    }

    /// The text of the cell that a shape is linked to.
    fn field(&self, field: &Field, link: Option<&str>) -> Option<String> {
        let link = link.filter(|_| field.kind.as_deref().is_some_and(|kind| kind.eq_ignore_ascii_case("TxLink")))?;
        self.depend_on(link);
        let range = self.data().range(link, false)?;
        let text = range.cells.first()?.text(self.input.workbook.dates);
        Some(text.map(|text| text.to_string()).unwrap_or_default())
    }

    fn data(&self) -> WorkbookData<'_> {
        let DrawingInput { workbook, environment, sheet } = self.input;
        WorkbookData { workbook, environment, sheet }
    }

    /// Remembers the cells of a formula.
    fn depend_on(&self, formula: &str) {
        let DrawingInput { workbook, environment, sheet } = self.input;
        let Ok(expression) = parse_formula(formula.trim_start_matches('=')) else { return };
        let mut sources = self.sources.borrow_mut();
        // A name can stand for a formula that leads to other cells later.
        sources.is_any |= !matches!(expression, Expression::Reference(_));
        sources.areas.extend(areas_of(workbook, environment, &expression, sheet).unwrap_or_default());
    }

    fn graphic(&self, painter: &Painter<'_>, related: &[RelatedPart], data: &Element, size: Size) -> Option<Scene> {
        let part = |matches: &dyn Fn(&RelatedPart) -> bool| -> Option<&Arc<EmbeddedPart>> {
            related.iter().filter(|related| matches(related)).find_map(|related| match &related.target {
                RelatedTarget::Part(part) => Some(part),
                RelatedTarget::External(_) => None,
            })
        };
        let shown = data.elements().next()?;
        match &*shown.local {
            "chart" => {
                let id: SmallStr = shown.attr_ns(ferroui_openxml::Ns::R, "id")?.into();
                self.chart(painter, part(&|related| related.id == id)?, size)
            }
            "relIds" => {
                let diagram = DrawingObject::new(Element::default(), related.to_vec()).diagram();
                let saved = part(&|related| related.rel_type == rel::DIAGRAM_PERSIST_LAYOUT);
                let made = saved.and_then(|part| Some((part, read_drawing(&*element_of(part)?))));
                let (part, shapes) = made.or_else(|| {
                    let part = part(&|related| related.rel_type == rel::DIAGRAM_DATA)?;
                    let (context, prompts) = (&self.cache.context, self.layer.shows_prompts);
                    Some((part, lay_out_diagram(diagram.as_ref()?, size, painter.context, context, prompts).shapes))
                })?;
                let ground = diagram.as_ref().and_then(|diagram| ground_of(diagram, size));
                if let Some(diagram) = diagram {
                    *self.diagram.borrow_mut() = Some(Rc::new(PaintedDiagram::new(diagram, &shapes)));
                }
                let figures: Vec<Figure> = ground.into_iter().chain(Figure::of_shapes(shapes)).collect();
                let images = Images(&part.related);
                let painter = Painter { source: &images, ..*painter };
                let draw = |painter: &FigurePainter<'_>| painter.group(&figures, None, size, Matrix::IDENTITY, None);
                Some(self.with_painter(painter, &part.related, draw))
            }
            _ => None,
        }
    }

    fn chart(&self, painter: &Painter<'_>, part: &EmbeddedPart, size: Size) -> Option<Scene> {
        let mut element = Element::clone(&*element_of(part)?);
        formulas(&element).iter().for_each(|formula| self.depend_on(formula));
        refresh(&mut element, &self.data());
        if let Some((sheet, table)) = table_of(&element, self.input.workbook) {
            self.sources.borrow_mut().areas.push(AreaRef { sheet, range: table.range });
            follow_table(&mut element, self.data());
        }
        let related = |rel_type: &str| {
            let related = part.related.iter().find(|related| related.rel_type == rel_type)?;
            match &related.target {
                RelatedTarget::Part(part) => element_of(part).map(|element| (part, element)),
                RelatedTarget::External(_) => None,
            }
        };
        let style = related(rel::CHART_STYLE).map(|(_, style)| style);
        let mut space = ChartSpace::read_styled(&element, style.as_deref(), self.layer.defaults).ok()?;
        if let Some((_, table)) = table_of(&element, self.input.workbook) {
            let cache = self.input.workbook.pivot_cache(table.cache);
            space.field_buttons = cache.map(|cache| field_buttons(&element, table, cache)).unwrap_or_default();
        }
        let theme = related(rel::THEME_OVERRIDE).map(|(_, over)| painter.context.theme.with_override(&over));
        let images = Images(&part.related);
        let context = ThemeContext { theme: theme.as_ref().unwrap_or(painter.context.theme), ..painter.context };
        let painter = Painter { source: &images, context, ..*painter };
        let drawing = ferroui_openxml_charts::draw(&space, size, &painter, &self.cache.context);
        let mut scene = drawing.scene();
        if let Some((part, shapes)) = related(rel::CHART_DRAWING) {
            let images = Images(&part.related);
            let painter = Painter { source: &images, ..painter };
            scene.append(&self.with_painter(painter, &part.related, |painter| painter.user_shapes(&shapes, size)));
        }
        *self.chart.borrow_mut() = Some(Rc::new(PaintedChart { space: Rc::new(space), drawing }));
        Some(scene)
    }
}

fn element_of(part: &EmbeddedPart) -> Option<std::borrow::Cow<'_, Element>> {
    Some(match &part.content {
        PartContent::Markup(element) => std::borrow::Cow::Borrowed(&**element),
        PartContent::Data(data) => std::borrow::Cow::Owned(Element::parse_bytes(data).ok()?),
    })
}

/// A cell, for the places that an anchor names.
pub fn cells_under(layout: &SheetLayout, anchor: &Anchor) -> RangeRef {
    let [left, top, right, bottom] = anchor_area(layout, anchor).map(|place| place as i64);
    RangeRef::new(layout.cell_at(left, top), layout.cell_at((right - 1).max(left), (bottom - 1).max(top)))
}
