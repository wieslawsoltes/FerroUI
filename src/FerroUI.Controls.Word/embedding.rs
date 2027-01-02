//! Files of other programs in the document: putting them in with a picture of each, and taking them
//! out again.

use crate::session::WordSession;
use ferroui_base::Rect;
use ferroui_drawingml::drawing::Scene;
use ferroui_openxml::units::{pixels_to_emu, EMU_PER_INCH};
use ferroui_openxml::{ct, rel, Package};
use ferroui_openxml_encryption::embedded::EmbeddedFile;
use ferroui_spreadsheet_core::{CalculationEnvironment, Calculator};
use ferroui_spreadsheet_rendering::{DrawingLayer, PageOptions, Pages, PrintedSheet, SceneCanvas};
use ferroui_word_layout::{bitmap_png, scene_bitmap};
use ferroui_word_model::edit::{Editor, Fragment, PasteMode, Picture};
use ferroui_word_model::{docx, Document};
use std::rc::Rc;
use std::sync::Arc;

/// How many letters of a name are under an icon.
const NAME_LENGTH: usize = 32;

/// What is seen for a file.
struct Seen {
    scene: Rc<Scene>,
    /// The part of the scene that is the picture.
    area: Rect,
    is_icon: bool,
}

/// A document with nothing but a page of paper, the kind of a file on it, and its name below.
fn icon_of(file: &EmbeddedFile) -> Option<Document> {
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
        name.splice(NAME_LENGTH - 11..name.len() - 10, ['\u{2026}']);
    }
    let escaped = |text: &str| {
        let text = text.replace('&', "&amp;");
        text.replace('<', "&lt;").replace('>', "&gt;")
    };
    let name = escaped(&name.into_iter().collect::<String>());
    let unit = EMU_PER_INCH / 100;
    let shape = |(x, y, width, height): (i64, i64, i64, i64), look: &str, text: &str| {
        format!(
            "<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/>\
             <a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>{look}</wps:spPr>{text}\
             <wps:bodyPr lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" anchor=\"ctr\"/></wps:wsp>",
            x * unit,
            y * unit,
            width * unit,
            height * unit
        )
    };
    let line = |size: u32, more: &str, text: &str| {
        format!(
            "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/><w:jc w:val=\"center\"/></w:pPr>\
             <w:r><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"Calibri\" \
             w:cs=\"Calibri\"/>{more}<w:sz w:val=\"{size}\"/></w:rPr>{text}</w:r></w:p>"
        )
    };
    let paper = "<a:prstGeom prst=\"snip1Rect\"><a:avLst/></a:prstGeom>\
         <a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill>\
         <a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"8A8886\"/></a:solidFill></a:ln>";
    let band = format!(
        "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
         <a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill>"
    );
    let kind = line(
        18,
        "<w:b/><w:color w:val=\"FFFFFF\"/>",
        &format!("<w:t>{}</w:t>", escaped(&kind)),
    );
    let kind = format!("<wps:txbx><w:txbxContent>{kind}</w:txbxContent></wps:txbx>");
    let (width, height) = (100 * unit, 56 * unit);
    let frame = format!(
        "<a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{width}\" cy=\"{height}\"/>\
         <a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"{width}\" cy=\"{height}\"/></a:xfrm>"
    );
    let shapes = [
        shape((30, 3, 40, 50), paper, ""),
        shape((24, 24, 40, 16), &band, &kind),
    ];
    let drawing = format!(
        "<w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
         <wp:extent cx=\"{width}\" cy=\"{height}\"/><wp:docPr id=\"1\" name=\"\"/><a:graphic>\
         <a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\">\
         <wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr>{frame}</wpg:grpSpPr>{}</wpg:wgp>\
         </a:graphicData></a:graphic></wp:inline></w:drawing>",
        shapes.concat()
    );
    let body = format!(
        "<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
         xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
         xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\" \
         xmlns:wpg=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\"><w:body>\
         {}{}<w:sectPr><w:pgSz w:w=\"1440\" w:h=\"1440\"/><w:pgMar w:top=\"0\" w:right=\"0\" \
         w:bottom=\"0\" w:left=\"0\" w:header=\"0\" w:footer=\"0\" w:gutter=\"0\"/></w:sectPr>\
         </w:body></w:document>",
        line(16, "", &drawing),
        line(
            16,
            "<w:color w:val=\"262626\"/>",
            &format!("<w:t xml:space=\"preserve\">{name}</w:t>")
        ),
    );
    let mut package = Package::new();
    let (root, main) = ("/", "/word/document.xml");
    package.add_related(
        root,
        rel::OFFICE_DOCUMENT,
        main,
        ct::WORD_DOCUMENT,
        body.into_bytes(),
    );
    docx::read(package).ok()
}

impl WordSession {
    /// The cells on the first page of a workbook.
    fn cells_of(&self, data: &Arc<[u8]>) -> Option<(Rc<Scene>, Rect)> {
        let (mut workbook, source) = ferroui_spreadsheet_xlsx::read(data.to_vec()).ok()?;
        let environment = CalculationEnvironment::default();
        Calculator::new().calculate_all(&mut workbook, &environment);
        let sheets = [PrintedSheet::new(workbook.active()?.id)];
        let render = self.painter().render_interface();
        let pages = Pages::new(
            Rc::clone(render),
            self.text(),
            DrawingLayer::new(&source),
            workbook,
            environment,
            &sheets,
            PageOptions::default(),
        );
        pages.page(0)?;
        let mut canvas = SceneCanvas::new(&**render);
        pages.draw(0, &mut canvas);
        let scene = canvas.finish();
        let area = scene.bounds();
        let is_seen = area.width >= 1.0 && area.height >= 1.0;
        is_seen.then(|| (Rc::new(scene), area))
    }

    /// What is seen for a file: its first page for documents and workbooks, and else an icon.
    fn seen_of(&self, file: &EmbeddedFile) -> Option<Seen> {
        let content = match file.extension().as_str() {
            "docx" | "docm" => docx::read_bytes(Arc::clone(&file.data))
                .ok()
                .and_then(|document| self.painter().text_scene(&self.text(), &document)),
            "xlsx" | "xlsm" => self.cells_of(&file.data),
            _ => None,
        };
        let is_icon = content.is_none();
        let (scene, area) = match content {
            Some(content) => content,
            None => self.painter().text_scene(&self.text(), &icon_of(file)?)?,
        };
        Some(Seen {
            scene,
            area,
            is_icon,
        })
    }

    /// The picture for a file, whose description is the name of the file, and whether it is an
    /// icon.
    fn picture_of_file(&self, editor: &mut Editor, file: &EmbeddedFile) -> Option<(Picture, bool)> {
        let Seen {
            scene,
            area,
            is_icon,
        } = self.seen_of(file)?;
        let scale = if is_icon { 4.0 } else { 2.0 };
        let render = &**self.painter().render_interface();
        let data = bitmap_png(&scene_bitmap(&scene, area, scale, render))?;
        let picture = Picture {
            resource: editor.add_picture(ct::PNG, data),
            svg: None,
            width: pixels_to_emu(area.width),
            height: pixels_to_emu(area.height),
            name: String::new(),
            description: file.name.clone(),
        };
        Some((picture, is_icon))
    }

    /// Embeds a file of any kind at the caret. Documents and workbooks are seen with the start of
    /// what is in them, and other files as an icon with their name.
    pub fn insert_object(&self, file: &EmbeddedFile) -> bool {
        self.edit(|editor| {
            editor.can_edit_selection()
                && self
                    .picture_of_file(editor, file)
                    .is_some_and(|(picture, is_icon)| editor.embed_file(file, picture, is_icon))
        })
    }

    /// Puts another file, or a newer version of the same one, into the selected object.
    pub fn replace_object(&self, file: &EmbeddedFile) -> bool {
        self.edit(|editor| {
            let Some(at) = editor.selected_object() else {
                return false;
            };
            self.picture_of_file(editor, file)
                .is_some_and(|(picture, is_icon)| editor.replace_file(&at, file, picture, is_icon))
        })
    }

    /// Puts the text of another document at the caret.
    pub fn insert_document(&self, document: Document) -> bool {
        let fragment = Fragment::new(document, true);
        self.edit(|editor| editor.paste(&fragment, PasteMode::UseDestination))
    }
}
