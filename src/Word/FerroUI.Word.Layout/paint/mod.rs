//! Drawing of pages, as scenes over the rendering contracts.

mod art;
mod chart;
mod depict;
mod diagram;
mod drawing;
mod effects;
mod ink;
mod page;
mod strokes;
mod text;
mod upright;
mod vml;

pub(crate) use text::LinesScene;

use crate::context::Context;
use crate::flow::{Content, FragmentKind};
use crate::node::is_upright;
use crate::objects::{Area, FloatBox, FloatContent};
use crate::shape::Live;
use crate::table::{Edge, TableBox};
pub use art::PICTURES as BORDER_PICTURES;
pub use chart::DocumentChart;
pub use depict::{bitmap_png, scene_bitmap};
pub use diagram::{read_diagram, write_diagram};
pub use drawing::document_theme;
pub(crate) use drawing::BoxAt;
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::drawing::{Image, ImageCache, ImageSource, Painter as ShapePainter, Scene};
use ferroui_drawingml::properties::ThemeContext;
use ferroui_drawingml::theme::Theme as DrawingTheme;
use ferroui_geometry::{Matrix, Rect};
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;
use ferroui_word_model::{Document, StoryId, Theme};
use ink::{Ground, Ink, Side};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
pub use strokes::draw_stroke;

/// The namespace of the word processor.
pub(crate) const W: ferroui_openxml::Ns = ferroui_openxml::Ns::W;

/// What is shown beside the document itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintOptions {
    /// Pixels of the device for one unit of the page. Lines and grounds lie on whole pixels then;
    /// 0 leaves the places as they are, as for a printer.
    pub scale: f64,
    /// Shows signs for spaces, tabs and the ends of paragraphs.
    pub marks: bool,
    pub mark_color: [u8; 3],
    /// Shows the borders of cells that have none.
    pub gridlines: bool,
    /// Shows a gray ground behind the fields of forms.
    pub form_shading: bool,
    /// The header and the footer, or else the body, are shown pale.
    pub pale: Option<Pale>,
    /// Fills the page with the colour of the document.
    pub background: bool,
}

/// The part of a page that is not edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pale {
    HeadersAndFooters,
    Body,
}

impl Default for PaintOptions {
    fn default() -> Self {
        Self {
            scale: 1.0,
            marks: false,
            mark_color: [0x6A, 0x8F, 0xC0],
            gridlines: false,
            form_shading: false,
            pale: None,
            background: true,
        }
    }
}

/// Draws the pages of documents. It keeps decoded pictures, brushes and the theme.
pub struct PagePainter {
    ink: Ink,
    images: ImageCache,
    #[allow(clippy::type_complexity)] // The theme of the document with what it became here.
    theme: RefCell<Option<(Arc<Theme>, Rc<(DrawingTheme, ColorMap)>)>>,
    drawings: drawing::Drawings,
    strokes: strokes::Known,
}

impl PagePainter {
    /// A row of one of the pictures for page borders, by the [name](BORDER_PICTURES) that files
    /// have, with its top left corner at the origin.
    pub fn border_row(&self, name: &str, length: f64, size: f64, color: [u8; 3]) -> Scene {
        let mut scene = Scene::new();
        let top = ink::Side::Top;
        art::row(
            &self.ink,
            &mut scene,
            name,
            top,
            (0.0, length),
            0.0,
            size,
            color,
        );
        scene
    }

    pub fn new(render: Rc<dyn IPlatformRenderInterface>) -> Self {
        let images = ImageCache::default();
        images.add_vector_reader(ferroui_metafile::vector_reader());
        Self {
            ink: Ink::new(render),
            images,
            theme: RefCell::default(),
            drawings: drawing::Drawings::default(),
            strokes: strokes::Known::default(),
        }
    }

    /// The pictures, for adding readers of other formats.
    pub fn images(&self) -> &ImageCache {
        &self.images
    }

    /// What the pictures and the text of the pages are made with.
    pub fn render_interface(&self) -> &Rc<dyn IPlatformRenderInterface> {
        &self.ink.render
    }

    pub(crate) fn theme(&self, context: &Context) -> Rc<(DrawingTheme, ColorMap)> {
        let theme = context.resolver.theme();
        let mut known = self.theme.borrow_mut();
        match &*known {
            Some((source, made)) if Arc::ptr_eq(source, theme) => made.clone(),
            _ => {
                let made = drawing::read_theme(theme);
                let made = Rc::new((made, drawing::color_map(context.resolver.settings())));
                *known = Some((theme.clone(), made.clone()));
                made
            }
        }
    }
}

/// The pictures of a document by the index of their resource.
pub(crate) struct Resources<'a>(pub &'a Document);

impl ImageSource for Resources<'_> {
    fn image(&self, relationship: &str) -> Option<Image> {
        let (data, content_type) = self.0.resource_data(relationship.parse().ok()?)?;
        Some(Image {
            data,
            content_type: content_type.into(),
        })
    }
}

/// A page while it is drawn.
pub(crate) struct Sheet<'a> {
    pub painter: &'a PagePainter,
    pub ink: &'a Ink,
    pub context: &'a Context,
    pub live: &'a Live,
    pub options: PaintOptions,
    theme: Rc<(DrawingTheme, ColorMap)>,
    /// The heights of lines with revisions.
    pub changes: RefCell<Vec<(f64, f64)>>,
    /// The text boxes of the drawing that is drawn.
    boxes: RefCell<Vec<drawing::BoxAt>>,
    /// The chart of the drawing that is drawn.
    chart: RefCell<Option<Rc<DocumentChart>>>,
    /// How many text boxes are around the content.
    depth: std::cell::Cell<usize>,
    /// East Asian characters stand upright in the lines, which go from top to bottom.
    upright: std::cell::Cell<bool>,
}

impl Sheet<'_> {
    fn with_shapes<T>(&self, draw: impl FnOnce(&ShapePainter<'_>, &Resources<'_>) -> T) -> T {
        let source = Resources(&self.context.document);
        draw(&self.shape_painter(&source), &source)
    }

    /// What draws shapes whose pictures are those of `source`.
    fn shape_painter<'s>(&'s self, source: &'s dyn ImageSource) -> ShapePainter<'s> {
        ShapePainter {
            render: &*self.ink.render,
            images: &self.painter.images,
            source,
            context: self.theme_context(),
        }
    }

    fn theme_context(&self) -> ThemeContext<'_> {
        ThemeContext {
            theme: &self.theme.0,
            map: &self.theme.1,
        }
    }

    fn float(&self, scene: &mut Scene, float: &FloatBox, corner: (f64, f64), ground: Ground) {
        let at = (corner.0 + float.left, corner.1 + float.top);
        match &float.content {
            FloatContent::Drawing(object) => {
                let size = (float.width, float.height);
                if float.turn.is_none() {
                    return self.drawing(scene, object, at, size, ground);
                }
                let mut upright = Scene::new();
                self.drawing(&mut upright, object, (0.0, 0.0), size, ground);
                let moved = Matrix::create_translation(corner.0, corner.1);
                scene.transformed(&Rc::new(upright), float.matrix() * moved);
            }
            FloatContent::Blocks(content) => self.content(scene, content, at, ground),
        }
    }

    /// Draws floating objects, behind the text or in front of it, by their order.
    pub fn floats(
        &self,
        scene: &mut Scene,
        floats: &[FloatBox],
        behind: bool,
        corner: (f64, f64),
        ground: Ground,
    ) {
        let mut these: Vec<&FloatBox> = floats
            .iter()
            .filter(|float| float.behind == behind)
            .collect();
        these.sort_by_key(|float| float.order);
        these
            .into_iter()
            .for_each(|float| self.float(scene, float, corner, ground));
    }

    /// Draws blocks with the objects between and over them.
    pub fn content(
        &self,
        scene: &mut Scene,
        content: &Content,
        corner: (f64, f64),
        ground: Ground,
    ) {
        self.floats(scene, &content.floats, true, corner, ground);
        self.blocks(scene, content, corner, ground);
        self.floats(scene, &content.floats, false, corner, ground);
    }

    pub fn blocks(&self, scene: &mut Scene, content: &Content, corner: (f64, f64), ground: Ground) {
        for fragment in &content.blocks {
            match &fragment.kind {
                FragmentKind::Paragraph(paragraph) => {
                    self.paragraph(scene, paragraph, corner, ground)
                }
                FragmentKind::Table(table) => self.table(scene, table, corner, ground),
            }
        }
    }

    fn table(&self, scene: &mut Scene, table: &TableBox, corner: (f64, f64), ground: Ground) {
        let resolver = &self.context.resolver;
        let (x, y) = (corner.0 + table.left, corner.1 + table.top);
        if let Some(color) = table
            .node
            .props
            .shading
            .as_ref()
            .and_then(|shading| resolver.shade(shading))
        {
            let area = Area {
                left: x,
                top: y,
                right: x + table.width,
                bottom: y + table.height,
            };
            if table.node.props.cell_spacing.is_some() {
                self.ink.fill(scene, area, color);
            }
        }
        let mut grounds = Vec::with_capacity(table.cells.len());
        for cell in &table.cells {
            let own = cell
                .node
                .props
                .shading
                .as_ref()
                .and_then(|shading| resolver.shade(shading));
            let (left, top) = (x + cell.left, y + cell.top);
            if let Some(own) = own {
                self.ink.fill(
                    scene,
                    Area {
                        left,
                        top,
                        right: left + cell.width,
                        bottom: top + cell.height,
                    },
                    own,
                );
            }
            grounds.push(ground.with(own));
        }
        for (cell, ground) in table.cells.iter().zip(&grounds) {
            let at = (
                x + cell.left + cell.inner_left,
                y + cell.top + cell.inner_top,
            );
            let over = cell.inner_top + cell.content.height > cell.height + 1.0;
            if cell.turns == 0 && !over {
                self.content(scene, &cell.content, at, *ground);
                continue;
            }
            // Turned text, and text that is higher than an exact row.
            let mut inner = Scene::new();
            let changes = self.changes.borrow().len();
            if cell.turns == 0 {
                self.content(&mut inner, &cell.content, at, *ground);
            } else {
                let mut text = Scene::new();
                let upright = is_upright(cell.node.props.text_direction, false);
                let outer = self.upright.replace(upright);
                self.content(&mut text, &cell.content, (0.0, 0.0), *ground);
                self.upright.set(outer);
                self.changes.borrow_mut().truncate(changes);
                let turn = if cell.turns == 1 {
                    Matrix::new(0.0, 1.0, -1.0, 0.0, at.0, at.1)
                } else {
                    Matrix::new(0.0, -1.0, 1.0, 0.0, at.0, at.1)
                };
                inner.transformed(&Rc::new(text), turn);
            }
            let rect = Rect::new(x + cell.left, y + cell.top, cell.width, cell.height);
            text::clipped(
                scene,
                inner,
                self.ink.render.create_rectangle_geometry(rect),
            );
        }
        for edge in &table.edges {
            self.edge(scene, edge, (x, y), ground);
        }
        if self.options.gridlines {
            self.gridlines(scene, table, (x, y));
        }
    }

    fn edge(&self, scene: &mut Scene, edge: &Edge, (x, y): (f64, f64), ground: Ground) {
        let color = self
            .context
            .resolver
            .rgb(&edge.border.color)
            .unwrap_or_else(|| ground.readable());
        let (from, to) = (
            (x + edge.from.0, y + edge.from.1),
            (x + edge.to.0, y + edge.to.1),
        );
        let width = crate::units::eighths(edge.border.width());
        // The line lies on the edge, and is as long as to fill the corners.
        let half = width / 2.0;
        if from.1 == to.1 {
            self.ink.border(
                scene,
                &edge.border,
                Side::Top,
                (from.0 - half, to.0 + half),
                from.1 - half,
                color,
            );
        } else if from.0 == to.0 {
            self.ink.border(
                scene,
                &edge.border,
                Side::Left,
                (from.1 - half, to.1 + half),
                from.0 - half,
                color,
            );
        } else {
            self.ink
                .line(scene, from, to, self.ink.pen(color, width, None, false));
        }
    }

    fn gridlines(&self, scene: &mut Scene, table: &TableBox, (x, y): (f64, f64)) {
        let covered = |from: (f64, f64), to: (f64, f64)| {
            let near = |one: f64, other: f64| (one - other).abs() < 0.1;
            table.edges.iter().any(|edge| {
                if near(from.1, to.1) {
                    near(edge.from.1, from.1)
                        && near(edge.to.1, from.1)
                        && edge.from.0 < to.0
                        && edge.to.0 > from.0
                } else {
                    near(edge.from.0, from.0)
                        && near(edge.to.0, from.0)
                        && edge.from.1 < to.1
                        && edge.to.1 > from.1
                }
            })
        };
        let mut lines: Vec<((f64, f64), (f64, f64))> = Vec::new();
        for cell in &table.cells {
            let (x0, y0, x1, y1) = (
                cell.left,
                cell.top,
                cell.left + cell.width,
                cell.top + cell.height,
            );
            for line in [
                ((x0, y0), (x1, y0)),
                ((x0, y1), (x1, y1)),
                ((x0, y0), (x0, y1)),
                ((x1, y0), (x1, y1)),
            ] {
                if !lines.contains(&line) && !covered(line.0, line.1) {
                    lines.push(line);
                }
            }
        }
        let pen = self
            .ink
            .pen([0x9D, 0xB6, 0xD6], 0.75, Some(&[3.0, 3.0]), false);
        for (from, to) in lines {
            self.ink.line(
                scene,
                (x + from.0, y + from.1),
                (x + to.0, y + to.1),
                pen.clone(),
            );
        }
    }

    /// The content of a story from a corner on, such as the text of a text box.
    pub fn story(
        &self,
        scene: &mut Scene,
        story: StoryId,
        corner: (f64, f64),
        width: f64,
        ground: Ground,
    ) {
        if self.depth.get() > 8 {
            return;
        }
        self.depth.set(self.depth.get() + 1);
        let content = self.context.story(story, None).content(self.context, width);
        let changes = self.changes.borrow().len();
        self.content(scene, &content, corner, ground);
        self.changes.borrow_mut().truncate(changes);
        self.depth.set(self.depth.get() - 1);
    }
}
