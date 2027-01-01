//! The ink of a laid out equation, and its drawing.

use super::parts::{Laid, Part};
use super::MathLayout;
use crate::font::glyph_run;
use ferroui_drawingml::color::Rgba;
use ferroui_drawingml::drawing::{solid_brush, DrawTarget, Group, Scene};
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_rendering_contracts::media::immutable::{ImmutableDashStyle, ImmutablePen};
use ferroui_rendering_contracts::media::{GlyphRun, GlyphTypeface, IPen, PenLineCap, PenLineJoin};
use std::rc::Rc;

/// Something that is drawn, at its place in the layout.
pub(crate) enum Ink {
    Glyphs {
        typeface: Rc<GlyphTypeface>,
        size: f64,
        color: Rgba,
        glyphs: Vec<(u16, f64, f64)>,
    },
    Text {
        run: Rc<GlyphRun>,
        scale: (f64, f64),
        color: Rgba,
        x: f64,
        y: f64,
    },
    Scaled {
        typeface: Rc<GlyphTypeface>,
        glyph: u16,
        size: f64,
        scale: (f64, f64),
        color: Rgba,
        x: f64,
        y: f64,
    },
    Rule {
        area: Rect,
        color: Rgba,
    },
    Line {
        from: Point,
        to: Point,
        thickness: f64,
        color: Rgba,
    },
    Placeholder {
        area: Rect,
        color: Rgba,
    },
}

/// How many of the last groups of glyphs are looked through for one that a glyph goes with.
const RECENT: usize = 6;

impl MathLayout {
    /// Takes the parts of a box to their places.
    pub(super) fn flatten(&mut self, laid: Laid, x: f64, y: f64) {
        for placed in laid.parts {
            let (x, y) = (x + placed.x, y + placed.y);
            match placed.part {
                Part::Laid(inner) => self.flatten(inner, x, y),
                Part::Row(mark) => {
                    if let Some(row) = self.rows.get_mut(mark.row) {
                        row.add(mark, x, y);
                    }
                }
                Part::Glyph {
                    typeface,
                    glyph,
                    size,
                    color,
                } => self.add_glyph(typeface, glyph, size, color, x, y),
                Part::Text { run, scale, color } => self.ink.push(Ink::Text {
                    run,
                    scale,
                    color,
                    x,
                    y,
                }),
                Part::Scaled {
                    typeface,
                    glyph,
                    size,
                    scale,
                    color,
                } => {
                    self.ink.push(Ink::Scaled {
                        typeface,
                        glyph,
                        size,
                        scale,
                        color,
                        x,
                        y,
                    });
                }
                Part::Rule {
                    width,
                    height,
                    color,
                } => {
                    self.ink.push(Ink::Rule {
                        area: Rect::new(x, y, width, height),
                        color,
                    });
                }
                Part::Line {
                    to,
                    thickness,
                    color,
                } => {
                    let from = Point::new(x, y);
                    self.ink.push(Ink::Line {
                        from,
                        to: Point::new(x + to.0, y + to.1),
                        thickness,
                        color,
                    });
                }
                Part::Placeholder {
                    width,
                    height,
                    color,
                } => {
                    self.ink.push(Ink::Placeholder {
                        area: Rect::new(x, y, width, height),
                        color,
                    });
                }
            }
        }
    }

    fn add_glyph(
        &mut self,
        typeface: Rc<GlyphTypeface>,
        glyph: u16,
        size: f64,
        color: Rgba,
        x: f64,
        y: f64,
    ) {
        let known = self
            .ink
            .iter_mut()
            .rev()
            .take(RECENT)
            .find_map(|ink| match ink {
                Ink::Glyphs {
                    typeface: own,
                    size: own_size,
                    color: own_color,
                    glyphs,
                } if Rc::ptr_eq(own, &typeface) && *own_size == size && *own_color == color => {
                    Some(glyphs)
                }
                _ => None,
            });
        match known {
            Some(glyphs) => glyphs.push((glyph, x, y)),
            None => self.ink.push(Ink::Glyphs {
                typeface,
                size,
                color,
                glyphs: vec![(glyph, x, y)],
            }),
        }
    }

    /// The equation as a scene with the origin of the layout. It is made once.
    pub fn scene(&self) -> &Rc<Scene> {
        self.scene.get_or_init(|| {
            let mut scene = Scene::new();
            // What is behind the text comes first.
            for ink in self
                .ink
                .iter()
                .filter(|ink| matches!(ink, Ink::Rule { .. }))
            {
                self.draw_ink(ink, &mut scene);
            }
            for ink in self
                .ink
                .iter()
                .filter(|ink| !matches!(ink, Ink::Rule { .. }))
            {
                self.draw_ink(ink, &mut scene);
            }
            Rc::new(scene)
        })
    }

    /// Draws the equation with its origin at a point.
    pub fn draw(&self, target: &mut dyn DrawTarget, origin: Point) {
        target.push_transform(Matrix::create_translation(origin.x, origin.y));
        self.scene().draw(target);
        target.pop();
    }

    fn draw_ink(&self, ink: &Ink, scene: &mut Scene) {
        let render = &*self.render;
        match ink {
            Ink::Glyphs {
                typeface,
                size,
                color,
                glyphs,
            } => {
                // A renderer takes the glyphs of a run to be on its baseline when it asks whether
                // a part of the window has any of them, so each height gets a run of its own.
                let mut glyphs = glyphs.clone();
                glyphs.sort_by(|one, other| {
                    (one.2.total_cmp(&other.2)).then(one.1.total_cmp(&other.1))
                });
                for line in glyphs.chunk_by(|one, other| one.2 == other.2) {
                    let run = glyph_run(typeface, *size, line);
                    scene.glyphs(run.platform_impl_with(render), solid_brush(*color));
                }
            }
            Ink::Text {
                run,
                scale,
                color,
                x,
                y,
            } => {
                let mut text = Scene::new();
                text.glyphs(run.platform_impl_with(render), solid_brush(*color));
                let transform =
                    Matrix::create_scale(scale.0, scale.1) * Matrix::create_translation(*x, *y);
                scene.transformed(&Rc::new(text), transform);
            }
            Ink::Scaled {
                typeface,
                glyph,
                size,
                scale,
                color,
                x,
                y,
            } => {
                let outline = glyph_run(typeface, *size, &[(*glyph, 0.0, 0.0)])
                    .build_geometry_impl_with(render);
                let mut text = Scene::new();
                text.geometry(&outline, Some(solid_brush(*color)), None);
                let transform =
                    Matrix::create_scale(scale.0, scale.1) * Matrix::create_translation(*x, *y);
                scene.group(Group {
                    transform: Some(transform),
                    content: Rc::new(text),
                    ..Group::default()
                });
            }
            Ink::Rule { area, color } => {
                scene.geometry(
                    &render.create_rectangle_geometry(*area),
                    Some(solid_brush(*color)),
                    None,
                );
            }
            Ink::Line {
                from,
                to,
                thickness,
                color,
            } => {
                let line = render.create_line_geometry(*from, *to);
                scene.geometry(&line, None, Some(pen(*color, *thickness, None)));
            }
            Ink::Placeholder { area, color } => {
                let thickness = (area.height * 0.045).clamp(0.5, 3.0);
                let inner = area.inflate(-thickness / 2.0);
                let outline = render.create_rectangle_geometry(inner);
                scene.geometry(
                    &outline,
                    None,
                    Some(pen(*color, thickness, Some([1.5, 1.5]))),
                );
            }
        }
    }
}

fn pen(color: Rgba, thickness: f64, dashes: Option<[f64; 2]>) -> Rc<dyn IPen> {
    let dashes = dashes.map(|dashes| Rc::new(ImmutableDashStyle::new(Some(&dashes), 0.0)));
    Rc::new(ImmutablePen::new(
        Some(solid_brush(color)),
        thickness,
        dashes,
        PenLineCap::Flat,
        PenLineJoin::Miter,
        10.0,
    ))
}
