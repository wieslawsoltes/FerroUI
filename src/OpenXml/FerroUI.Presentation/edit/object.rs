//! Objects of other programs: files that are embedded in a slide.

use super::{Editor, Selection};
use crate::model::{ObjectFile, ObjectInfo, Presentation, Shape};
use crate::render::{RenderOptions, SlideRenderer};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::Point;
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_openxml::xml::Node;
use ferroui_openxml::{Element, Ns};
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

/// What is seen of an embedded file, with its size in EMU.
struct FilePicture {
    data: Arc<[u8]>,
    size: (i64, i64),
    is_icon: bool,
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

    /// The picture of a file. Presentations are seen with their first slide.
    fn picture_of_file(&self, file: &ObjectFile) -> Option<FilePicture> {
        let picture = |document: &Presentation, shows_background, pixels| {
            slide_picture(&self.renderer, document, 0, RenderOptions::default(), shows_background, pixels)
        };
        if matches!(file.extension().as_str(), "pptx" | "pptm" | "sldx") {
            let shown = Presentation::open(Arc::clone(&file.data)).ok().filter(|shown| shown.slide_count() > 0);
            if let Some(shown) = shown {
                let (width, height) = shown.slide_size();
                let own = self.document().slide_size().0 / 2;
                let size = (own, (own as f64 * height as f64 / width.max(1) as f64).round() as i64);
                let data = picture(&shown, true, 960.0)?.into();
                return Some(FilePicture { data, size, is_icon: false });
            }
        }
        Some(FilePicture { data: picture(&icon_of(file)?, false, 384.0)?.into(), size: ICON, is_icon: true })
    }

    /// Puts a file into a shape: a part for it, a relationship, and a picture with the size.
    fn embed(&mut self, file: &ObjectFile, shape: &mut Shape, place: impl FnOnce((i64, i64)) -> EmuRect) -> bool {
        let Some(FilePicture { data, size, is_icon }) = self.picture_of_file(file) else { return false };
        let Some(blip) = self.picture_blip(&data) else { return false };
        let Some((kind, uri)) = self.state.document.add_object(file) else { return false };
        let Some(relationship) = self.change_sheet(|sheet| sheet.relate(kind, &uri)) else { return false };
        let bounds = place(size);
        shape.set_transform(Some(Transform2D { bounds, ..shape.transform().unwrap_or_default() }));
        shape.set_object(file, &relationship, Shape::picture(blip, bounds), is_icon);
        true
    }

    /// Embeds a file in the slide. Presentations are seen with their first slide, and other files as
    /// an icon with their name. The object is selected then.
    pub fn insert_object(&mut self, file: &ObjectFile, at: Option<Point>) -> Option<u32> {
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
            if !editor.embed(file, &mut shape, place) {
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
    /// it is, with the width it has.
    pub fn replace_object(&mut self, file: &ObjectFile) -> bool {
        self.run("Replace Object", None, |editor| {
            let Some(id) = editor.state.selection.single().filter(|_| editor.object().is_some()) else { return false };
            let sheet = editor.sheet();
            let Some(mut shape) = sheet.shape(id).map(|shape| Shape::clone(shape)) else { return false };
            let old = shape.transform().unwrap_or_default().bounds;
            let place = |size: (i64, i64)| {
                let height = (old.width as f64 * size.1 as f64 / size.0.max(1) as f64).round() as i64;
                EmuRect::new(old.x, old.y, old.width, height)
            };
            if !editor.embed(file, &mut shape, place) {
                return false;
            }
            shape.description = Some(file.name.as_str().into());
            editor.change_sheet(|sheet| sheet.change_shape(id, |known| *known = shape)).is_some()
        })
    }
}
