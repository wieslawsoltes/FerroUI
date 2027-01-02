//! Objects of other programs: files that are embedded in a slide.

use super::{image_type, Editor, Merge, Selection};
use crate::model::{ObjectFile, ObjectInfo, Presentation, Shape, ShapeContent, SheetRef};
use crate::render::{RenderOptions, SlideRenderer};
use ferroui_drawingml::picture::Blip;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::Point;
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_openxml::xml::Node;
use ferroui_openxml::{ct, rel, Element, Ns};
use ferroui_rendering_contracts::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use std::sync::Arc;

/// The size of an icon with the name of its file.
const ICON: (i64, i64) = (EMU_PER_INCH, EMU_PER_INCH * 9 / 10);
/// How many letters of a name are under an icon.
const NAME_LENGTH: usize = 32;

/// The picture of a slide.
pub(super) fn slide_picture(
    renderer: &SlideRenderer,
    document: &Presentation,
    slide: usize,
    options: RenderOptions,
    shows_background: bool,
    pixels: f64,
) -> Option<Vec<u8>> {
    let laid = renderer.lay_out(document.context(&document.slide(slide)), document.slide_size(), options, None);
    let frame = renderer.frame(&laid);
    let scene = if shows_background { frame.whole } else { frame.content };
    let mut png = Vec::new();
    let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
    renderer.bitmap_of(&scene, laid.size, pixels / laid.size.width.max(1.0)).save(&mut png, &options).ok()?;
    Some(png)
}

/// A page with the kind of a file on it, and its name below.
fn icon_of(file: &ObjectFile) -> Option<Presentation> {
    let extension = file.extension();
    let color = match extension.as_str() {
        "doc" | "docx" | "docm" | "rtf" => "2B579A",
        "xls" | "xlsx" | "xlsm" | "xlsb" | "csv" => "217346",
        "ppt" | "pptx" | "pptm" | "sldx" => "C43E1C",
        "pdf" => "B3261E",
        _ => "5F6368",
    };
    let kind: String = extension.to_ascii_uppercase().chars().take(4).collect();
    let mut name: Vec<char> = file.name.chars().collect();
    if name.len() > NAME_LENGTH {
        // The end has the extension.
        name.splice(NAME_LENGTH - 11..name.len() - 10, ['…']);
    }
    let shape = |id: u32, (x, y, width, height): (i64, i64, i64, i64), look: &str, text: Option<(&str, &str)>| {
        let unit = EMU_PER_INCH / 100;
        let bounds = format!(
            r#"<a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm>"#,
            x * unit,
            y * unit,
            width * unit,
            height * unit
        );
        let body = text.map(|(look, _)| {
            format!(
                r#"<p:txBody><a:bodyPr lIns="0" tIns="0" rIns="0" bIns="0" anchor="{}"><a:noAutofit/></a:bodyPr><a:p><a:pPr algn="ctr"/><a:r>{look}<a:t/></a:r></a:p></p:txBody>"#,
                if look.contains(" b=") { "ctr" } else { "t" }
            )
        });
        let markup = format!(
            r#"<p:sp xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:nvSpPr><p:cNvPr id="{id}" name=""/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{bounds}{look}</p:spPr>{}</p:sp>"#,
            body.unwrap_or_default()
        );
        let mut element = Element::parse(&markup).ok()?;
        element.visit_mut(&mut |element| {
            if let (Some((_, text)), true) = (text, element.is(Ns::A, "t")) {
                element.children = vec![Node::Text(text.into())];
            }
        });
        Shape::read(&element)
    };
    let geometry = |preset: &str| format!(r#"<a:prstGeom prst="{preset}"><a:avLst/></a:prstGeom>"#);
    let fill = |color: &str| format!(r#"<a:solidFill><a:srgbClr val="{color}"/></a:solidFill>"#);
    let line = format!(r#"<a:ln w="9525">{}</a:ln>"#, fill("8A8886"));
    let page = format!("{}{}{line}", geometry("snip1Rect"), fill("FFFFFF"));
    let band = format!("{}{}", geometry("rect"), fill(color));
    let plain = format!("{}<a:noFill/>", geometry("rect"));
    let letters = |size: u32, color: &str, more: &str| format!(r#"<a:rPr sz="{size}"{more}>{}</a:rPr>"#, fill(color));
    let (on_band, below) = (letters(900, "FFFFFF", r#" b="1""#), letters(800, "262626", ""));
    let name: String = name.into_iter().collect();
    let shapes = [
        shape(2, (30, 3, 40, 50), &page, None)?,
        shape(3, (24, 24, 40, 16), &band, Some((&on_band, &kind)))?,
        shape(4, (0, 58, 100, 30), &plain, Some((&below, &name)))?,
    ];
    let mut document = Presentation::new();
    document.set_slide_size(ICON.0, ICON.1);
    document.change_slide(0, |sheet| sheet.shapes = shapes.into_iter().map(Arc::new).collect());
    Some(document)
}

/// What a slide shows of an embedded file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectPicture {
    /// A file with an image.
    pub data: Arc<[u8]>,
    /// How large it is by itself, in EMU.
    pub size: (i64, i64),
    /// It stands for the file, and is no picture of what is in it.
    pub is_icon: bool,
}

/// The parts that a change of an object has made. The changes that follow it in the same step have
/// them for themselves, and so replace what is in them.
#[derive(Clone)]
pub(super) struct ObjectParts {
    /// The kind of the relationship to the file.
    kind: &'static str,
    file: String,
    picture: Option<String>,
}

impl Editor {
    /// The object of another program that is selected alone.
    pub fn object(&self) -> Option<ObjectInfo> {
        let sheet = self.sheet();
        sheet.shape(self.state.selection.single()?)?.object(&sheet)
    }

    /// The file in the selected object. There is none when the presentation only has a link to it.
    pub fn object_file(&self) -> Option<ObjectFile> {
        let sheet = self.sheet();
        self.document().object_file(&sheet, sheet.shape(self.state.selection.single()?)?)
    }

    /// The part with the file of an object, to see whether it is still the same one.
    pub fn object_part(&self, view: SheetRef, id: u32) -> Option<Arc<[u8]>> {
        let sheet = self.document().sheet(view)?;
        self.document().object_part(&sheet, sheet.shape(id)?)
    }

    /// The picture of a file. Presentations are seen with their first slide.
    fn picture_of_file(&self, file: &ObjectFile) -> Option<ObjectPicture> {
        let picture = |document: &Presentation, shows_background, pixels| {
            slide_picture(&self.renderer, document, 0, RenderOptions::default(), shows_background, pixels)
        };
        if matches!(file.extension().as_str(), "pptx" | "pptm" | "sldx" | "ppt") {
            let shown = Presentation::open(Arc::clone(&file.data)).ok().filter(|shown| shown.slide_count() > 0);
            if let Some(shown) = shown {
                let (width, height) = shown.slide_size();
                let own = self.document().slide_size().0 / 2;
                let size = (own, (own as f64 * height as f64 / width.max(1) as f64).round() as i64);
                let data = picture(&shown, true, 960.0)?.into();
                return Some(ObjectPicture { data, size, is_icon: false });
            }
        }
        Some(ObjectPicture { data: picture(&icon_of(file)?, false, 384.0)?.into(), size: ICON, is_icon: true })
    }

    /// Puts a file into a shape: a part for it, a relationship, and a picture with the size.
    fn embed(
        &mut self,
        file: &ObjectFile,
        picture: Option<&ObjectPicture>,
        shape: &mut Shape,
        place: impl FnOnce((i64, i64)) -> EmuRect,
    ) -> bool {
        let picture = picture.cloned().or_else(|| self.picture_of_file(file));
        let Some(ObjectPicture { data, size, is_icon }) = picture else { return false };
        let Some(blip) = self.picture_blip(&data) else { return false };
        let Some((kind, uri)) = self.state.document.add_object(file) else { return false };
        let Some(relationship) = self.change_sheet(|sheet| sheet.relate(kind, &uri)) else { return false };
        let bounds = place(size);
        shape.set_transform(Some(Transform2D { bounds, ..shape.transform().unwrap_or_default() }));
        shape.set_object(file, &relationship, Shape::picture(blip, bounds), is_icon);
        true
    }

    /// Embeds a file in the slide, which shows `picture` of it. Without one, presentations are seen with
    /// their first slide, and other files as an icon with their name. The object is selected then.
    pub fn insert_object(
        &mut self,
        file: &ObjectFile,
        picture: Option<&ObjectPicture>,
        at: Option<Point>,
    ) -> Option<u32> {
        let mut id = None;
        self.run("Insert Object", None, |editor| {
            let mut shape = Shape::object_frame();
            let middle = editor.free_place((1, 1), at);
            let center = (middle.x, middle.y);
            let limit = editor.document().sheet_size(editor.view());
            let place = |size: (i64, i64)| {
                let scale = (limit.0 as f64 / size.0 as f64).min(limit.1 as f64 / size.1 as f64).min(1.0);
                let (width, height) = ((size.0 as f64 * scale) as i64, (size.1 as f64 * scale) as i64);
                EmuRect::new(center.0 - width / 2, center.1 - height / 2, width, height)
            };
            if !editor.embed(file, picture, &mut shape, place) {
                return false;
            }
            shape.description = Some(file.name.as_str().into());
            id = editor.change_sheet(|sheet| sheet.add_shape(shape, "Object"));
            editor.state.selection = id.map(Selection::shape).unwrap_or_default();
            id.is_some()
        });
        id
    }

    /// Puts another file, or a newer version of the same one, into the selected object. It stays where
    /// it is, with the width it has. `picture` is as for [`insert_object`](Self::insert_object).
    pub fn replace_object(&mut self, file: &ObjectFile, picture: Option<&ObjectPicture>) -> bool {
        self.run("Replace Object", None, |editor| {
            let Some(id) = editor.state.selection.single().filter(|_| editor.object().is_some()) else { return false };
            let sheet = editor.sheet();
            let Some(mut shape) = sheet.shape(id).map(|shape| Shape::clone(shape)) else { return false };
            let old = shape.transform().unwrap_or_default().bounds;
            let place = |size: (i64, i64)| {
                let height = (old.width as f64 * size.1 as f64 / size.0.max(1) as f64).round() as i64;
                EmuRect::new(old.x, old.y, old.width, height)
            };
            if !editor.embed(file, picture, &mut shape, place) {
                return false;
            }
            shape.description = Some(file.name.as_str().into());
            editor.change_sheet(|sheet| sheet.change_shape(id, |known| *known = shape)).is_some()
        })
    }

    /// Writes the file of an object after something in it changed. Without a `picture` the sheet shows
    /// what it did before; with one, the object grows by `growth` in both directions, which is how much
    /// larger what is seen of the file has become by itself. Changes that follow each other are one
    /// step together.
    pub fn change_object(
        &mut self,
        view: SheetRef,
        id: u32,
        file: &ObjectFile,
        picture: Option<&ObjectPicture>,
        growth: (f64, f64),
    ) -> bool {
        let own = self.object_parts.take().filter(|_| self.merge == Some(Merge::Object(id)) && view == self.state.view);
        let mut parts = None;
        let is_changed = self.run("Edit Object", Some(Merge::Object(id)), |editor| {
            let shown = std::mem::replace(&mut editor.state.view, view);
            parts = editor.put_object(id, file, picture, growth, own);
            editor.state.view = shown;
            parts.is_some()
        });
        self.object_parts = parts;
        is_changed
    }

    /// Changes the file and the picture of an object in the sheet that is edited. Returns their parts.
    fn put_object(
        &mut self,
        id: u32,
        file: &ObjectFile,
        picture: Option<&ObjectPicture>,
        growth: (f64, f64),
        own: Option<ObjectParts>,
    ) -> Option<ObjectParts> {
        let sheet = self.sheet();
        let mut shape = Shape::clone(sheet.shape(id)?);
        let ShapeContent::Object { picture: old, .. } = &shape.content else { return None };
        let old = old.clone();
        let about = shape.object(&sheet).filter(|about| about.link.is_none())?;
        let own_file = own.as_ref().map(|own| (own.kind, own.file.clone()));
        let own_file = own_file.filter(|(_, uri)| self.state.document.replace_object(uri, file));
        let (kind, uri) = own_file.or_else(|| self.state.document.add_object(file))?;
        let relationship = self.change_sheet(|sheet| sheet.relate(kind, &uri))?;
        let mut parts = ObjectParts { kind, file: uri, picture: None };
        let mut bounds = shape.transform().unwrap_or_default().bounds;
        let (seen, is_icon) = match picture {
            Some(picture) => {
                bounds.width = (bounds.width as f64 * growth.0).round() as i64;
                bounds.height = (bounds.height as f64 * growth.1).round() as i64;
                let uri = own.and_then(|own| own.picture);
                let uri = uri.filter(|uri| self.state.document.replace_part(uri, ct::PNG, &picture.data));
                let uri = match uri {
                    Some(uri) => {
                        parts.picture = Some(uri.clone());
                        uri
                    }
                    None => {
                        let (content_type, extension) = image_type(&picture.data)?;
                        let count = self.document().package().parts().len();
                        let uri = self.state.document.add_media(Arc::clone(&picture.data), extension, content_type);
                        // Others can show a picture that was there before.
                        parts.picture = (self.document().package().parts().len() > count).then(|| uri.clone());
                        uri
                    }
                };
                let blip = Blip::embedded(self.change_sheet(|sheet| sheet.relate(rel::IMAGE, &uri))?);
                (Shape::picture(blip, bounds), picture.is_icon)
            }
            None => (Shape::clone(&*old?), about.is_icon),
        };
        shape.set_transform(Some(Transform2D { bounds, ..shape.transform().unwrap_or_default() }));
        shape.set_object(file, &relationship, seen, is_icon);
        self.change_sheet(|sheet| sheet.change_shape(id, |known| *known = shape))??;
        Some(parts)
    }
}
