//! A whole page: the ground, the borders, the parts and what stands beside the text.

use super::ink::{Ground, Side};
use super::{PagePainter, PaintOptions, Pale, Sheet};
use crate::context::Arrangement;
use crate::flow::FragmentKind;
use crate::node::is_upright;
use crate::objects::Area;
use crate::page::{Layout, Part};
use crate::units::{points, twips};
use ferroui_document_text::{LineOptions, ParagraphSource, Run, RunContent};
use ferroui_drawingml::drawing::{Group, Layer, Scene};
use ferroui_geometry::{Point, Rect};
use ferroui_openxml::units::hex_color;
use ferroui_rendering_contracts::media::imaging::BitmapBlendingMode;
use ferroui_word_model::*;
use std::rc::Rc;
use std::sync::Arc;

impl Layout {
    /// Draws a page that is made ([`Layout::ensure_page`]). The origin is the corner of the page.
    pub fn paint(
        &self,
        index: usize,
        painter: &PagePainter,
        options: PaintOptions,
    ) -> Option<Rc<Scene>> {
        let page = &self.pages.get(index)?.page;
        painter.ink.scale.set(options.scale);
        let sheet = self.sheet(index, painter, options);
        let mut scene = Scene::new();
        let whole = Area {
            left: 0.0,
            top: 0.0,
            right: page.width,
            bottom: page.height,
        };
        let color = options.background.then(|| self.ground()).flatten();
        let ground = Ground::default().with(color);
        if let Some(color) = color {
            sheet.ink.fill(&mut scene, whole, color);
            sheet.page_fill(&mut scene, whole);
        }
        let section = &self.outline.sections[page.start.section];
        let borders = section
            .props
            .borders
            .as_deref()
            .filter(|borders| match borders.display {
                BorderDisplay::AllPages => true,
                BorderDisplay::FirstPage => page.start.first,
                BorderDisplay::NotFirstPage => !page.start.first,
            });
        let arrangement = self.context.options.arrangement;
        let borders = borders.filter(|_| !page.start.blank && arrangement.has_edges());
        if let Some(borders) = borders.filter(|borders| !borders.in_front) {
            sheet.page_borders(&mut scene, borders, whole, &page.place.margins);
        }
        let is_edge = |part: &&Part| matches!(part.kind, StoryKind::Header | StoryKind::Footer);
        let mut edges = Scene::new();
        for part in page.parts.iter().filter(is_edge) {
            sheet.content(&mut edges, &part.content, (part.left, part.top), ground);
        }
        sheet.changes.borrow_mut().clear();
        add_part(
            &mut scene,
            edges,
            options.pale == Some(Pale::HeadersAndFooters),
        );

        sheet
            .upright
            .set(arrangement.has_edges() && is_upright(section.props.text_direction, true));
        let mut body = Scene::new();
        let text: Vec<&Part> = page.parts.iter().filter(|part| !is_edge(part)).collect();
        for part in &text {
            sheet.floats(
                &mut body,
                &part.content.floats,
                true,
                (part.left, part.top),
                ground,
            );
        }
        for part in &text {
            sheet.blocks(&mut body, &part.content, (part.left, part.top), ground);
        }
        let ink = ground.readable();
        for &(from, to) in &page.rules {
            sheet
                .ink
                .line(&mut body, from, to, sheet.ink.pen(ink, 0.9, None, false));
        }
        self.line_numbers(&sheet, &mut body, index);
        self.breaks(&sheet, &mut body, index);
        self.outline_marks(&sheet, &mut body, index);
        for part in &text {
            sheet.floats(
                &mut body,
                &part.content.floats,
                false,
                (part.left, part.top),
                ground,
            );
        }
        let changes = sheet.changes.take();
        let margins = page.place.margins;
        let margins = page.turn.map_or(margins, |turn| turn.area_inward(margins));
        let x = (margins.left - 16.0).max(4.0);
        for (top, bottom) in joined(changes) {
            let area = Area {
                left: x,
                top,
                right: x + 1.0,
                bottom,
            };
            sheet.ink.fill(&mut body, area, [0xA0, 0x30, 0x30]);
        }
        if let Some(turn) = &page.turn {
            let text = std::mem::take(&mut body);
            body.transformed(&Rc::new(text), turn.matrix());
        }
        add_part(&mut scene, body, options.pale == Some(Pale::Body));
        if let Some(borders) = borders.filter(|borders| borders.in_front) {
            sheet.page_borders(&mut scene, borders, whole, &page.place.margins);
        }
        // What is larger than the paper ends with it.
        let paper = Rect::new(0.0, 0.0, page.width, page.height);
        if arrangement.has_edges() && !paper.inflate(0.5).contains_rect(scene.bounds()) {
            let inside = Group {
                clip: Some(sheet.ink.render.create_rectangle_geometry(paper)),
                content: Rc::new(std::mem::take(&mut scene)),
                ..Group::default()
            };
            scene.group(inside);
        }
        Some(Rc::new(scene))
    }

    pub(super) fn sheet<'a>(
        &'a self,
        index: usize,
        painter: &'a PagePainter,
        options: PaintOptions,
    ) -> Sheet<'a> {
        Sheet {
            painter,
            ink: &painter.ink,
            context: &self.context,
            live: &self.pages[index].page.live,
            options,
            theme: painter.theme(&self.context),
            changes: Default::default(),
            boxes: Default::default(),
            chart: Default::default(),
            depth: Default::default(),
            upright: Default::default(),
        }
    }

    /// The colour behind the text as it is shown now.
    pub fn ground(&self) -> Option<[u8; 3]> {
        let is_shown = self.context.options.arrangement != Arrangement::Draft;
        is_shown.then(|| self.page_color()).flatten()
    }

    /// The colour of the pages, which is for the screen only.
    fn page_color(&self) -> Option<[u8; 3]> {
        let background = self.context.document.background.as_ref()?;
        if !self
            .context
            .resolver
            .settings()
            .flag("displayBackgroundShape")
        {
            return None;
        }
        background
            .attributes
            .iter()
            .find(|attribute| &*attribute.local == "color")
            .and_then(|color| hex_color(&color.value))
    }

    /// The lines between pages and sections in the draft, with their names.
    fn breaks(&self, sheet: &Sheet<'_>, scene: &mut Scene, index: usize) {
        let page = &self.pages[index].page;
        let color = sheet.options.mark_color;
        for &(y, name) in &page.breaks {
            let (left, right) = (page.place.margins.left, page.place.margins.right);
            let mut line = |from: f64, to: f64| {
                // A section ends with two lines.
                let apart = if name.starts_with("Section") {
                    1.5
                } else {
                    0.0
                };
                for y in [y - apart, y + apart] {
                    let pen = sheet.ink.pen(color, 0.8, Some(&[2.0, 2.0]), false);
                    sheet.ink.line(scene, (from, y), (to, y), pen);
                    if apart == 0.0 {
                        break;
                    }
                }
            };
            let props = Arc::new(RunProps {
                size: Some(16),
                ..RunProps::default()
            });
            let format = sheet.context.resolver.paragraph(&Arc::default(), None);
            let look = sheet.context.look(&props, &format);
            let sign = (!name.is_empty()).then(|| sheet.context.sign(name, &look));
            let Some(sign) = sign.flatten() else {
                line(left, right);
                continue;
            };
            let x = (left + right - sign.line.width) / 2.0;
            line(left, x - 6.0);
            line(x + sign.line.width + 6.0, right);
            for run in sign.shape.visual_runs(&sign.line) {
                let Some(glyphs) = run.glyph_run(y + 3.5) else {
                    continue;
                };
                let at = glyphs.baseline_origin();
                glyphs.set_baseline_origin(Point::new(at.x + x, at.y));
                sheet.ink.letters(scene, &glyphs, color);
            }
        }
    }

    /// The numbers of the lines in the margin.
    fn line_numbers(&self, sheet: &Sheet<'_>, scene: &mut Scene, index: usize) {
        let page = &self.pages[index].page;
        let numbers_of = |part: &Part| {
            let numbers = self.outline.sections[part.section].props.line_numbers;
            numbers.filter(|numbers| part.kind == StoryKind::Body && numbers.every > 0)
        };
        if page.parts.iter().all(|part| numbers_of(part).is_none()) {
            return;
        }
        let props = Arc::new(RunProps {
            style: Some("LineNumber".into()),
            ..RunProps::default()
        });
        let format = sheet.context.resolver.paragraph(&Arc::default(), None);
        let look = sheet.context.look(&props, &format);
        for part in &page.parts {
            let Some(numbers) = numbers_of(part) else {
                continue;
            };
            let mut number = part.line;
            let distance = numbers.distance.map_or(24.0, twips);
            for fragment in &part.content.blocks {
                let FragmentKind::Paragraph(paragraph) = &fragment.kind else {
                    continue;
                };
                if paragraph.node.props().suppress_line_numbers == Some(true) {
                    continue;
                }
                for line in paragraph.boxes().iter().filter(|line| !line.beside) {
                    number += 1;
                    let shown = number + numbers.start;
                    if shown % numbers.every != 0 {
                        continue;
                    }
                    let Some(sign) = sheet.context.sign(&shown.to_string(), &look) else {
                        continue;
                    };
                    let x = part.area.left - distance - sign.line.width;
                    let baseline = part.top + paragraph.origin + line.top + line.baseline;
                    for run in sign.shape.visual_runs(&sign.line) {
                        let Some(glyphs) = run.glyph_run(baseline) else {
                            continue;
                        };
                        let at = glyphs.baseline_origin();
                        glyphs.set_baseline_origin(Point::new(at.x + x, at.y));
                        let color = look.color.unwrap_or([0, 0, 0]);
                        sheet.ink.letters(scene, &glyphs, color);
                    }
                }
            }
        }
    }
}

/// Adds a part of the page, pale where another one is edited.
fn add_part(scene: &mut Scene, part: Scene, pale: bool) {
    if pale {
        let layer = Layer {
            blend: BitmapBlendingMode::SourceOver,
            opacity: 0.5,
        };
        scene.group(Group {
            layer: Some(layer),
            content: Rc::new(part),
            ..Group::default()
        });
    } else {
        scene.append(&part);
    }
}

/// Heights that touch, as one.
fn joined(mut spans: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    spans.sort_by(|one, other| one.0.total_cmp(&other.0));
    let mut joined: Vec<(f64, f64)> = Vec::new();
    for (top, bottom) in spans {
        match joined.last_mut() {
            Some(last) if top <= last.1 + 0.5 => last.1 = last.1.max(bottom),
            _ => joined.push((top, bottom)),
        }
    }
    joined
}

impl Sheet<'_> {
    fn page_borders(&self, scene: &mut Scene, borders: &PageBorders, page: Area, text: &Area) {
        let space = |border: &Option<Border>| {
            border
                .as_ref()
                .map_or(0.0, |border| points(f64::from(border.space)))
        };
        let width = |border: &Option<Border>| {
            border
                .as_ref()
                .map_or(0.0, |border| crate::units::eighths(border.width()))
        };
        let area = match borders.offset_from {
            BorderOffset::Page => Area {
                left: page.left + space(&borders.left),
                top: page.top + space(&borders.top),
                right: page.right - space(&borders.right),
                bottom: page.bottom - space(&borders.bottom),
            },
            BorderOffset::Text => Area {
                left: text.left - space(&borders.left) - width(&borders.left),
                top: text.top - space(&borders.top) - width(&borders.top),
                right: text.right + space(&borders.right) + width(&borders.right),
                bottom: text.bottom + space(&borders.bottom) + width(&borders.bottom),
            },
        };
        let mut draw = |border: &Option<Border>, side: Side, along: (f64, f64), at: f64| {
            let Some(border) = border else { return };
            let color = self
                .context
                .resolver
                .rgb(&border.color)
                .unwrap_or([0, 0, 0]);
            self.ink.border(scene, border, side, along, at, color);
        };
        draw(&borders.top, Side::Top, (area.left, area.right), area.top);
        draw(
            &borders.bottom,
            Side::Bottom,
            (area.left, area.right),
            area.bottom,
        );
        // The pictures in the corners belong to the rows above and below.
        let corner = |border: &Option<Border>| {
            let border = border.as_ref().filter(|border| border.art.is_some());
            border.map_or(0.0, |border| crate::units::eighths(border.width()))
        };
        let upright = (
            area.top + corner(&borders.top),
            area.bottom - corner(&borders.bottom),
        );
        draw(&borders.left, Side::Left, upright, area.left);
        draw(&borders.right, Side::Right, upright, area.right);
    }

    /// A picture in the place of the number of a list; returns whether there is one.
    pub fn bullet(&self, scene: &mut Scene, picture: u32, rect: Rect) -> bool {
        let pictures = &self.context.resolver.numbering().pictures;
        let element = pictures
            .iter()
            .find(|(number, _)| *number == picture as i32);
        element.is_some_and(|(_, element)| self.picture_bullet(scene, element, rect))
    }
}

/// Text on one line that is not of the document.
pub(crate) struct Sign {
    pub shape: ferroui_document_text::ShapedParagraph,
    pub line: ferroui_document_text::Line,
}

impl crate::context::Context {
    /// Shapes a sign or a number in the font of a look.
    pub fn sign(&self, text: &str, look: &crate::context::Look) -> Option<Sign> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let runs = [Run {
            length: units.len(),
            style: look.style.clone(),
            content: RunContent::Text,
        }];
        let shape = self
            .text
            .shape(&ParagraphSource::new(&units, &runs, look.style.clone()));
        let line = shape.break_line(&self.text, 0, &LineOptions::new(1e6))?;
        Some(Sign { shape, line })
    }
}
