//! Zooms: pictures of slides and sections that a show goes into.

use super::shapes::union;
use super::{Editor, Selection};
use crate::model::{Presentation, Shape, ShapeContent, SheetRef, SlideLook, Zoom, ZoomTarget};
use crate::render::{FieldValues, RenderOptions, SheetColors};
use crate::show::LinkAction;
use ferroui_drawingml::color::{ColorBase, DrawingColor};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::picture::Blip;
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml::{ct, rel};
use ferroui_rendering_contracts::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use std::sync::Arc;

/// The width of the pictures of slides in pixels. They are seen much smaller than a slide.
const PIXELS: f64 = 960.0;
/// How many pictures the editor remembers what they were made from.
const KNOWN: usize = 256;

/// A picture of a slide that is in the document, and what it was made from.
pub(super) struct Drawn {
    uri: String,
    shows_background: bool,
    look: SlideLook,
}

/// The places for pictures of slides in an area: as large as possible, but not wider than a limit,
/// and all together in the middle.
fn grid(area: EmuRect, count: usize, slide: (i64, i64), widest: i64) -> Vec<EmuRect> {
    let (count, aspect) = (count.max(1) as i64, slide.1 as f64 / slide.0.max(1) as f64);
    let gap = area.width / 40;
    let size_in = |columns: i64| {
        let rows = (count + columns - 1) / columns;
        let by_width = (area.width - gap * (columns - 1)) / columns;
        let by_height = ((area.height - gap * (rows - 1)) / rows) as f64 / aspect;
        by_width.min(by_height as i64).min(widest).max(1)
    };
    // With the same size, fewer rows are better.
    let columns = (1..=count).max_by_key(|columns| (size_in(*columns), *columns)).unwrap_or(1);
    let width = size_in(columns);
    let height = (width as f64 * aspect).round() as i64;
    let rows = (count + columns - 1) / columns;
    let left = area.x + (area.width - columns * width - (columns - 1) * gap) / 2;
    let top = area.y + (area.height - rows * height - (rows - 1) * gap) / 2;
    (0..count)
        .map(|index| (index % columns, index / columns))
        .map(|(column, row)| EmuRect::new(left + column * (width + gap), top + row * (height + gap), width, height))
        .collect()
}

impl Editor {
    /// Puts zooms of slides and sections on the slide. They are selected then.
    pub fn insert_zooms(&mut self, targets: &[ZoomTarget]) -> bool {
        if !matches!(self.view(), SheetRef::Slide(_)) {
            return false;
        }
        self.run("Insert Zoom", None, |editor| {
            let (width, height) = editor.document().slide_size();
            let area = EmuRect::new(width / 20, height / 20, width * 9 / 10, height * 9 / 10);
            let places = grid(area, targets.len(), (width, height), width / 4);
            let added: Vec<u32> =
                targets.iter().zip(places).filter_map(|(target, place)| editor.add_zoom(target, place)).collect();
            let is_changed = !added.is_empty();
            editor.state.selection = Selection::shapes(added);
            is_changed
        })
    }

    /// Adds a slide in front of the first one of some slides, with a picture of each of them. The
    /// slides begin sections, which the pictures lead to.
    pub fn insert_summary(&mut self, slides: &[usize]) -> bool {
        let mut slides = slides.to_vec();
        slides.sort_unstable();
        slides.dedup();
        slides.retain(|slide| *slide < self.document().slide_count());
        let Some(first) = slides.first().copied() else { return false };
        let salt = (self.now, self.version());
        self.run("Insert Summary Zoom", None, |editor| {
            let mut document = editor.document().clone();
            let sections: Vec<_> = slides.iter().filter_map(|slide| section_at(&mut document, *slide, salt)).collect();
            let master = document.layout_of(&document.slide(first)).map_or(0, |(master, _)| master);
            let is_title_only = |layout: &usize| {
                document.layout(master, *layout).is_some_and(|sheet| sheet.attribute("type") == Some("titleOnly"))
            };
            let layout = (0..document.layout_count(master)).find(is_title_only).unwrap_or(0);
            if !document.insert_slide(first, master, layout) {
                return false;
            }
            let mut all = document.sections();
            let place = all.iter().position(|section| Some(&section.id) == sections.first()).unwrap_or(0);
            all.insert(
                place,
                crate::model::Section {
                    name: "Summary Section".into(),
                    id: crate::model::new_guid((salt, "summary")).as_str().into(),
                    slides: document.slide_id(first).into_iter().collect(),
                },
            );
            document.set_sections(&all);
            editor.state.document = document;
            (editor.state.view, editor.state.slides) = (SheetRef::Slide(first), vec![first]);
            editor.touch();
            let (width, height) = editor.document().slide_size();
            let area = EmuRect::new(width / 14, height / 4, width * 6 / 7, height * 13 / 20);
            let places = grid(area, sections.len(), (width, height), width / 2);
            let targets = sections.into_iter().map(ZoomTarget::Section);
            let added: Vec<u32> =
                targets.zip(&places).filter_map(|(target, place)| editor.add_zoom(&target, *place)).collect();
            let bounds = places.iter().copied().reduce(union).unwrap_or(area);
            let summary = editor.change_sheet(|sheet| {
                let (pictures, others) =
                    std::mem::take(&mut sheet.shapes).into_iter().partition(|shape| added.contains(&shape.id));
                sheet.shapes = others;
                let free = added.iter().max().map_or(1, |highest| highest + 1);
                let mut group = Shape::group(pictures, bounds);
                group.name = format!("Summary Zoom {}", free - 1).as_str().into();
                group.id = free;
                group.keep_as_summary();
                sheet.shapes.push(Arc::new(group));
                free
            });
            editor.state.selection = summary.map(Selection::shape).unwrap_or_default();
            !added.is_empty()
        })
    }

    /// Puts a zoom on the slide at a place, inside of a command.
    fn add_zoom(&mut self, target: &ZoomTarget, place: EmuRect) -> Option<u32> {
        let slide = self.document().slides_of_zoom(target).first().copied()?;
        let id = crate::model::new_guid((self.now, self.version(), slide));
        let zoom = Zoom::new(target.clone(), &id);
        let uri = self.picture_of_slide(slide, zoom.shows_background)?;
        let image = self.change_sheet(|sheet| sheet.relate(rel::IMAGE, &uri))?;
        let mut shape = Shape::picture(Blip::embedded(image), place);
        shape.zoom = Some(Arc::new(zoom));
        // Readers that do not know zooms have a link.
        shape.click = self.hyperlink(&LinkAction::Slide(slide), None);
        shape.description = self.document().slide(slide).title().map(|title| title.as_str().into());
        let gray = DrawingColor { base: ColorBase::Preset("ltGray".into()), transforms: Default::default() };
        shape.properties_mut().line =
            Some(Arc::new(Line { width: Some(3_175), fill: Some(Fill::Solid(gray)), ..Line::default() }));
        let name = match target {
            ZoomTarget::Slide(_) => "Slide Zoom",
            ZoomTarget::Section(_) => "Section Zoom",
        };
        self.change_sheet(|sheet| sheet.add_shape(shape, name))
    }

    /// Draws a slide into a picture of the document. Returns its part.
    fn picture_of_slide(&mut self, slide: usize, shows_background: bool) -> Option<String> {
        let look = self.document().look_of(slide)?;
        let known = self.drawn.iter().find(|known| known.shows_background == shows_background && known.look == look);
        if let Some(known) = known.filter(|known| self.document().package().part(&known.uri).is_some()) {
            return Some(known.uri.clone());
        }
        let (document, renderer) = (&self.state.document, &self.renderer);
        let sheet = document.slide(slide);
        let number = Some(document.first_number() + slide as i32);
        let options = RenderOptions {
            fields: FieldValues { number, now: self.now },
            shows_prompts: false,
            colors: SheetColors::Own,
        };
        let laid = renderer.lay_out(document.context(&sheet), document.slide_size(), options, None);
        let frame = renderer.frame(&laid);
        let scene = if shows_background { frame.whole } else { frame.content };
        let mut png = Vec::new();
        let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
        renderer.bitmap_of(&scene, laid.size, PIXELS / laid.size.width.max(1.0)).save(&mut png, &options).ok()?;
        let uri = self.state.document.add_media(png, "png", ct::PNG);
        if self.drawn.len() >= KNOWN {
            self.drawn.remove(0);
        }
        self.drawn.push(Drawn { uri: uri.clone(), shows_background, look });
        Some(uri)
    }

    /// The selected zoom, or the first one of a summary.
    pub fn zoom(&self) -> Option<Zoom> {
        let sheet = self.sheet();
        let mut found = None;
        for id in &self.state.selection.shapes {
            let Some(shape) = sheet.shape(*id) else { continue };
            shape.visit(&mut |shape| {
                if found.is_none() {
                    found.clone_from(&shape.zoom);
                }
            });
        }
        found.map(Arc::unwrap_or_clone)
    }

    /// Changes the selected zooms, all those of a summary.
    pub fn change_zooms(&mut self, name: &'static str, change: impl Fn(&mut Zoom)) -> bool {
        self.run(name, None, |editor| {
            let is_changed = editor.change_shapes(name, |shape, _| {
                if let Some(zoom) = &mut shape.zoom {
                    change(Arc::make_mut(zoom));
                }
            });
            // With a background or without it is another picture.
            editor.draw_zooms(editor.view());
            is_changed
        })
    }

    /// Shows the slides again on the selected zooms that had other pictures.
    pub fn reset_zoom_pictures(&mut self) -> bool {
        self.run("Reset Picture", None, |editor| {
            let (width, height) = editor.document().slide_size();
            editor.change_shapes("Reset Picture", |shape, laid| {
                let Some(zoom) = &mut shape.zoom else { return };
                Arc::make_mut(zoom).has_own_picture = false;
                let ShapeContent::Picture(fill) = &mut shape.content else { return };
                Arc::make_mut(fill).crop = ferroui_drawingml::fill::RelativeInsets::ZERO;
                let mut place = laid.transform;
                let own = (place.bounds.width as f64 * height as f64 / width.max(1) as f64).round() as i64;
                place.bounds.y += (place.bounds.height - own) / 2;
                place.bounds.height = own;
                shape.set_transform(Some(place));
            }) && {
                editor.draw_zooms(editor.view());
                true
            }
        })
    }

    /// Draws the pictures of zooms again whose slides have changed, on all slides. That is no step of
    /// the history, and nothing that has to be saved: the pictures only follow.
    pub fn update_zooms(&mut self) {
        for slide in self.document().slides_with_links() {
            self.update_zooms_on(SheetRef::Slide(slide));
        }
    }

    /// A number that is another one after pictures of zooms were drawn again, which the
    /// [version](Self::version) does not tell.
    pub fn zooms_version(&self) -> u64 {
        self.redrawn
    }

    /// Draws the pictures of the zooms on one slide again whose slides have changed.
    pub(super) fn update_zooms_on(&mut self, view: SheetRef) {
        let version = self.state.version;
        if self.draw_zooms(view) {
            self.redrawn += 1;
            for laid in self.laid.get_mut().iter_mut().filter(|laid| laid.view == view) {
                laid.version = u64::MAX;
            }
        }
        self.state.version = version;
    }

    /// Gives zooms of a sheet new pictures where those they have are not of the slide as it is now.
    fn draw_zooms(&mut self, view: SheetRef) -> bool {
        let Some(sheet) = self.document().sheet(view) else { return false };
        let mut old = Vec::new();
        sheet.visit(&mut |shape| {
            let (Some(zoom), ShapeContent::Picture(fill)) = (&shape.zoom, &shape.content) else { return };
            let Some(slide) = self.document().slides_of_zoom(&zoom.target).first().copied() else { return };
            if zoom.has_own_picture || self.document().is_as_in_file(slide) && zoom.is_as_in_file(fill) {
                return;
            }
            let uri = fill.blip.embed.as_deref().and_then(|id| sheet.resolve(id));
            let look = self.document().look_of(slide);
            let is_known = self.drawn.iter().any(|known| {
                known.shows_background == zoom.shows_background
                    && uri.as_deref().is_some_and(|uri| known.uri.eq_ignore_ascii_case(uri))
                    && look.as_ref() == Some(&known.look)
            });
            if !is_known {
                old.push((shape.id, slide, zoom.shows_background));
            }
        });
        let is_changed = !old.is_empty();
        for (id, slide, shows_background) in old {
            let Some(uri) = self.picture_of_slide(slide, shows_background) else { continue };
            self.state.document.change_sheet(view, |sheet| {
                let image = sheet.relate(rel::IMAGE, &uri);
                sheet.change_shape(id, |shape| {
                    if let ShapeContent::Picture(fill) = &mut shape.content {
                        let fill = Arc::make_mut(fill);
                        fill.blip = Blip { effects: fill.blip.effects.clone(), ..Blip::embedded(image) };
                    }
                });
            });
        }
        if is_changed {
            self.touch();
        }
        is_changed
    }
}

/// The section that begins with a slide, which is made when there is none.
fn section_at(
    document: &mut Presentation,
    slide: usize,
    salt: impl std::hash::Hash,
) -> Option<ferroui_openxml::SmallStr> {
    let id = document.slide_id(slide)?;
    let known = document.sections().into_iter().find(|section| section.slides.first() == Some(&id));
    if let Some(known) = known {
        return Some(known.id);
    }
    let name = document.slide(slide).title().unwrap_or_else(|| format!("Section {}", slide + 1));
    document.add_section(slide, &name, (salt, slide))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_fill_an_area_without_covering_each_other() {
        let area = EmuRect::new(100, 200, 9_000, 4_000);
        for count in 1..=17 {
            let places = grid(area, count, (1_600, 900), 4_000);
            assert_eq!(places.len(), count);
            for (index, one) in places.iter().enumerate() {
                assert!(one.x >= area.x && one.x + one.width <= area.x + area.width, "{count}: {one:?}");
                assert!(one.y >= area.y && one.y + one.height <= area.y + area.height, "{count}: {one:?}");
                let is_apart = |two: &EmuRect| one.x + one.width < two.x || one.y + one.height < two.y;
                assert!(places[index + 1..].iter().all(is_apart), "{count}");
            }
        }
        // One picture is not larger than it may be, and is in the middle.
        assert_eq!(grid(area, 1, (1_600, 900), 1_600), [EmuRect::new(3_800, 1_750, 1_600, 900)]);
    }
}
