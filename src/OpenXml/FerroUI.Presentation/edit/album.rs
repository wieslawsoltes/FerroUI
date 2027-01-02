//! Photo albums: slides with one or more pictures each.

use super::{Editor, Selection};
use crate::model::{PlaceholderKind, Shape, SheetRef};
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::text::{TextAlignment, TextBody};
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml::units::{EMU_PER_INCH, EMU_PER_POINT};
use std::sync::Arc;

/// How many pictures a slide of an album has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AlbumLayout {
    /// One picture that is as large as the slide.
    Fit,
    /// One picture with space around it.
    #[default]
    One,
    Two,
    Four,
}

impl AlbumLayout {
    pub const ALL: [Self; 4] = [Self::Fit, Self::One, Self::Two, Self::Four];

    pub fn name(self) -> &'static str {
        match self {
            Self::Fit => "Fit to slide",
            Self::One => "1 picture",
            Self::Two => "2 pictures",
            Self::Four => "4 pictures",
        }
    }

    fn columns_and_rows(self) -> (i64, i64) {
        match self {
            Self::Fit | Self::One => (1, 1),
            Self::Two => (2, 1),
            Self::Four => (2, 2),
        }
    }
}

/// What is around the pictures of an album.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AlbumFrame {
    #[default]
    None,
    Rounded,
    White,
    Black,
}

impl AlbumFrame {
    pub const ALL: [Self; 4] = [Self::None, Self::Rounded, Self::White, Self::Black];

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "Rectangle",
            Self::Rounded => "Rounded rectangle",
            Self::White => "Simple frame, white",
            Self::Black => "Simple frame, black",
        }
    }

    fn put_around(self, picture: &mut Shape) {
        let line = |color| Line {
            width: Some(6 * EMU_PER_POINT),
            fill: Some(Fill::Solid(DrawingColor::rgb(color))),
            ..Line::default()
        };
        let properties = picture.properties_mut();
        match self {
            Self::None => {}
            Self::Rounded => properties.geometry = Some(Geometry::of_name("roundRect")),
            Self::White => properties.line = Some(Arc::new(line(0xFF_FFFF))),
            Self::Black => properties.line = Some(Arc::new(line(0))),
        }
    }
}

/// The pictures of an album, and how their slides look.
#[derive(Clone, Debug, Default)]
pub struct Album {
    /// The files of the pictures with their names, which are the captions.
    pub pictures: Vec<(Arc<[u8]>, String)>,
    /// The text of a slide before the pictures; without a text there is none.
    pub title: String,
    pub layout: AlbumLayout,
    pub frame: AlbumFrame,
    pub has_captions: bool,
}

/// The largest place in an area for something of a size.
fn fitted(size: (i64, i64), area: EmuRect) -> EmuRect {
    let scale = (area.width as f64 / size.0.max(1) as f64).min(area.height as f64 / size.1.max(1) as f64);
    let (width, height) = ((size.0 as f64 * scale).round() as i64, (size.1 as f64 * scale).round() as i64);
    EmuRect::new(area.x + (area.width - width) / 2, area.y + (area.height - height) / 2, width, height)
}

impl Editor {
    /// Inserts the slides of an album behind the selected ones. Returns whether all of its pictures
    /// can be shown; nothing is changed when one can not.
    pub fn insert_album(&mut self, album: &Album) -> bool {
        let photos: Option<Vec<_>> = album.pictures.iter().map(|(data, _)| self.photo(data)).collect();
        let Some(photos) = photos.filter(|photos| !photos.is_empty()) else { return false };
        let (width, height) = self.document().slide_size();
        let margin = if album.layout == AlbumLayout::Fit { 0 } else { width.min(height) / 16 };
        let caption = if album.has_captions { EMU_PER_INCH * 2 / 5 } else { 0 };
        let (columns, rows) = album.layout.columns_and_rows();
        let cell = ((width - margin * (columns + 1)) / columns, (height - margin * (rows + 1)) / rows);
        self.run("Photo Album", None, |editor| {
            editor.leave_text();
            let master = editor.master();
            let layout_of = |editor: &Self, kind: &str| {
                let document = editor.document();
                let is_it = |layout: &usize| {
                    document.layout(master, *layout).is_some_and(|sheet| sheet.attribute("type") == Some(kind))
                };
                (0..document.layout_count(master)).find(is_it)
            };
            let first = editor.chosen_slides().last().map_or(0, |last| last + 1);
            if !album.title.is_empty() {
                let layout = layout_of(editor, "title").unwrap_or(0);
                if !editor.new_slide(Some((master, layout))) {
                    return false;
                }
                editor.change_sheet(|sheet| {
                    let title = sheet.shapes.iter_mut().find(|shape| {
                        let kind = shape.placeholder.as_ref().map(|placeholder| placeholder.kind);
                        matches!(kind, Some(PlaceholderKind::Title | PlaceholderKind::CenteredTitle))
                    });
                    if let Some(title) = title {
                        Arc::make_mut(title).text = Some(Arc::new(TextBody::new(&album.title)));
                    }
                });
            }
            let blank = layout_of(editor, "blank").or_else(|| layout_of(editor, "titleOnly")).unwrap_or(0);
            let pictures: Vec<_> = album.pictures.iter().zip(&photos).collect();
            for chunk in pictures.chunks((columns * rows) as usize) {
                if !editor.new_slide(Some((master, blank))) {
                    return false;
                }
                for (index, ((data, name), photo)) in chunk.iter().enumerate() {
                    let (column, row) = (index as i64 % columns, index as i64 / columns);
                    let (x, y) = (margin + column * (cell.0 + margin), margin + row * (cell.1 + margin));
                    let place = fitted(photo.seen(), EmuRect::new(x, y, cell.0, cell.1 - caption));
                    let Some(blip) = editor.picture_blip(data) else { return false };
                    let mut picture = Shape::picture(blip, place);
                    picture.set_transform(Some(photo.place(place)));
                    album.frame.put_around(&mut picture);
                    picture.name = name.as_str().into();
                    editor.change_sheet(|sheet| sheet.add_shape(picture, "Picture"));
                    if album.has_captions {
                        let mut text = TextBody::new(name);
                        for paragraph in &mut text.paragraphs {
                            let paragraph = Arc::make_mut(paragraph);
                            Arc::make_mut(&mut paragraph.properties).alignment = Some(TextAlignment::Center);
                        }
                        let place = EmuRect::new(x, place.y + place.height, cell.0, caption);
                        let caption = Shape::text_box(text, place);
                        editor.change_sheet(|sheet| sheet.add_shape(caption, "TextBox"));
                    }
                }
            }
            editor.state.view = SheetRef::Slide(first);
            editor.state.slides = vec![first];
            editor.state.selection = Selection::default();
            true
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::tests::{check, editor, picture};

    #[test]
    fn an_album_has_a_slide_for_every_few_pictures() {
        let mut editor = editor();
        let (slides, steps) = (editor.document().slide_count(), editor.version());
        let pictures: Vec<_> = (0..3).map(|index| (picture(), format!("Picture {index}"))).collect();
        let mut album = Album { pictures, title: "Summer".into(), has_captions: true, ..Album::default() };
        album.layout = AlbumLayout::Two;
        album.frame = AlbumFrame::White;
        assert!(editor.insert_album(&album));
        assert_ne!(editor.version(), steps);
        let back = check(&editor);
        assert_eq!(back.slide_count(), slides + 3);
        assert_eq!(back.slide(slides).title().as_deref(), Some("Summer"));
        let (width, height) = back.slide_size();
        let size = editor.image_size(&picture()).unwrap();
        for (slide, count) in [(slides + 1, 2), (slides + 2, 1)] {
            let sheet = back.slide(slide);
            let places = |is_picture: bool| {
                let shapes = sheet.shapes.iter().filter(move |shape| shape.picture_fill().is_some() == is_picture);
                shapes.filter(|shape| shape.placeholder.is_none()).map(|it| it.transform().unwrap().bounds)
            };
            assert_eq!((places(true).count(), places(false).count()), (count, count));
            for (place, caption) in places(true).zip(places(false)) {
                assert!((place.width * size.1 / size.0 - place.height).abs() < 4, "{place:?}");
                assert!(place.x > 0 && place.x + place.width < width && caption.y + caption.height < height);
                assert!(caption.y >= place.y + place.height - 1);
            }
        }
        assert_eq!(
            back.slide(slides + 1)
                .shapes
                .iter()
                .filter(|shape| shape.text.as_ref().is_some_and(|text| text.text() == "Picture 1"))
                .count(),
            1
        );
        // All of it is one step, and nothing comes in when a file is no picture.
        editor.undo();
        assert_eq!(editor.document().slide_count(), slides);
        album.pictures.push((Arc::from(&b"text"[..]), "No".into()));
        assert!(!editor.insert_album(&album));
        album.pictures = vec![(picture(), "One".into())];
        (album.layout, album.has_captions, album.title) = (AlbumLayout::Fit, false, String::new());
        assert!(editor.insert_album(&album));
        let sheet = editor.sheet();
        let place = sheet.shapes.iter().find(|shape| shape.picture_fill().is_some()).unwrap().transform().unwrap();
        assert!(place.bounds.width == width || place.bounds.height == height);
    }
}
