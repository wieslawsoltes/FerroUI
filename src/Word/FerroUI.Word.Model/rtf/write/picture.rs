//! Pictures, shapes and text boxes.

use super::chars::{flag, plain_text, word};
use super::paragraph::End;
use super::Writer;
use crate::content::*;
use crate::exchange::{gif_to_png, picture_info};
use crate::figures::{figures, Figure, FigureKind, Line, Shape};
use crate::props::{AnchorAlign, TextDirection};
use crate::rtf::read::shape_number;
use crate::Color;
use ferroui_openxml::units::EMU_PER_TWIP;
use std::fmt::Write;

/// The longest side a picture can state in twips.
const MAX_GOAL: i64 = 31_680;

impl Writer<'_> {
    pub(super) fn drawing(&mut self, drawing: &Drawing) {
        let figures = figures(self.document, &self.resolver, drawing);
        let Some(first) = figures.first() else {
            return;
        };
        if let (
            None,
            [Figure {
                kind: FigureKind::Picture { resource, crop },
                rotation: 0,
                ..
            }],
        ) = (&drawing.anchor, &*figures)
        {
            let size = [drawing.width, drawing.height];
            if let Some(address) = self.linked_picture(*resource) {
                self.out
                    .push_str("{\\field{\\*\\fldinst {INCLUDEPICTURE \"");
                plain_text(&mut self.out, &address.replace('\\', "\\\\"));
                self.out.push_str("\" \\\\d}}{\\fldrslt }}");
            } else if let Some(picture) = self.picture(*resource, size, *crop, Some(drawing)) {
                self.out.push_str("{\\*\\shppict");
                self.out.push_str(&picture);
                self.out.push('}');
            }
            return;
        }
        if self.depth > super::MAX_STORIES {
            return;
        }
        let place = place_words(drawing);
        let common = self.common_props(drawing);
        if figures.len() == 1 {
            self.out.push_str("{\\shp{\\*\\shpinst");
            self.shape_place(drawing, &place);
            self.out.push_str(&common);
            self.figure(first, [drawing.width, drawing.height]);
            self.out.push_str("}}");
            return;
        }
        self.out.push_str("{\\shpgrp{\\*\\shpinst");
        self.shape_place(drawing, &place);
        for (name, value) in [
            ("groupLeft", 0),
            ("groupTop", 0),
            ("groupRight", drawing.width / EMU_PER_TWIP),
            ("groupBottom", drawing.height / EMU_PER_TWIP),
        ] {
            prop(&mut self.out, name, value);
        }
        self.out.push_str(&common);
        for figure in &figures {
            self.out.push_str("{\\shp{\\*\\shpinst");
            self.shape_id();
            let [left, top, width, height] = figure.rect.map(|side| side / EMU_PER_TWIP);
            for (name, value) in [
                ("relLeft", left),
                ("relTop", top),
                ("relRight", left + width),
                ("relBottom", top + height),
            ] {
                prop(&mut self.out, name, value);
            }
            self.figure(figure, [figure.rect[2], figure.rect[3]]);
            self.out.push_str("}}");
        }
        self.out.push_str("}}");
    }

    fn linked_picture(&self, resource: u32) -> Option<String> {
        let resource = self.document.resources.get(resource)?;
        resource.external.then(|| resource.target.to_string())
    }

    fn shape_id(&mut self) {
        self.shapes += 1;
        word(&mut self.out, "shplid", 1024 + self.shapes);
    }

    /// The box of a shape, and how it floats.
    fn shape_place(&mut self, drawing: &Drawing, place: &str) {
        let (size, margins) = &self.page;
        // A share is also stated as the distance it is on this page.
        let offset = |place: &Place, whole: i32| match place {
            Place::Offset(offset) => (offset / EMU_PER_TWIP) as i32,
            Place::Percent(share) => (i64::from(whole) * i64::from(*share) / 100_000) as i32,
            Place::Align(_) => 0,
        };
        let (left, top) = drawing.anchor.as_ref().map_or((0, 0), |anchor| {
            let across = match anchor.horizontal.0 {
                HorizontalBase::Page => size.width,
                HorizontalBase::LeftMargin | HorizontalBase::InsideMargin => margins.left,
                HorizontalBase::RightMargin | HorizontalBase::OutsideMargin => margins.right,
                _ => self.text_width,
            };
            let down = match anchor.vertical.0 {
                VerticalBase::Page => size.height,
                VerticalBase::TopMargin | VerticalBase::InsideMargin => margins.top,
                VerticalBase::BottomMargin | VerticalBase::OutsideMargin => margins.bottom,
                _ => size.height - margins.top - margins.bottom,
            };
            (
                offset(&anchor.horizontal.1, across),
                offset(&anchor.vertical.1, down),
            )
        });
        word(&mut self.out, "shpleft", left);
        word(&mut self.out, "shptop", top);
        word(
            &mut self.out,
            "shpright",
            left + (drawing.width / EMU_PER_TWIP) as i32,
        );
        word(
            &mut self.out,
            "shpbottom",
            top + (drawing.height / EMU_PER_TWIP) as i32,
        );
        self.out.push_str(place);
        self.shape_id();
    }

    /// The link of a shape or a picture as its property.
    fn link_prop(&self, drawing: &Drawing) -> String {
        let mut out = String::new();
        let Some(link) = self.document.drawing_link(drawing) else {
            return out;
        };
        out.push_str("{\\sp{\\sn pihlShape}{\\sv {\\*\\hl");
        for (name, text) in [("hlloc", &link.anchor), ("hlsrc", &link.target)] {
            if let Some(text) = text {
                let _ = write!(out, "{{\\{name} ");
                plain_text(&mut out, text);
                out.push('}');
            }
        }
        out.push_str("}}}");
        prop(&mut out, "fIsButton", 1);
        if let Some(text) = &link.tooltip {
            out.push_str("{\\sp{\\sn wzTooltip}{\\sv ");
            plain_text(&mut out, text);
            out.push_str("}}");
        }
        out
    }

    /// The properties of a shape that do not depend on what it is.
    fn common_props(&self, drawing: &Drawing) -> String {
        let mut out = String::new();
        for (name, text) in [
            ("wzName", &drawing.name),
            ("wzDescription", &drawing.description),
        ] {
            if !text.is_empty() {
                let _ = write!(out, "{{\\sp{{\\sn {name}}}{{\\sv ");
                plain_text(&mut out, text);
                out.push_str("}}");
            }
        }
        out.push_str(&self.link_prop(drawing));
        let Some(anchor) = &drawing.anchor else {
            prop(&mut out, "fPseudoInline", 1);
            return out;
        };
        let (base, place) = &anchor.horizontal;
        let base = match base {
            HorizontalBase::Margin => 0,
            HorizontalBase::Page => 1,
            HorizontalBase::Column => 2,
            HorizontalBase::Character => 3,
            HorizontalBase::LeftMargin => 4,
            HorizontalBase::RightMargin => 5,
            HorizontalBase::InsideMargin => 6,
            HorizontalBase::OutsideMargin => 7,
        };
        match place {
            Place::Align(align) => prop(&mut out, "posh", align_number(*align)),
            Place::Percent(share) => prop(&mut out, "pctHorizPos", i64::from(*share / 100)),
            Place::Offset(_) => {}
        }
        prop(&mut out, "posrelh", base);
        let (base, place) = &anchor.vertical;
        let base = match base {
            VerticalBase::Margin => 0,
            VerticalBase::Page => 1,
            VerticalBase::Paragraph => 2,
            VerticalBase::Line => 3,
            VerticalBase::TopMargin => 4,
            VerticalBase::BottomMargin => 5,
            VerticalBase::InsideMargin => 6,
            VerticalBase::OutsideMargin => 7,
        };
        match place {
            Place::Align(align) => prop(&mut out, "posv", align_number(*align)),
            Place::Percent(share) => prop(&mut out, "pctVertPos", i64::from(*share / 100)),
            Place::Offset(_) => {}
        }
        prop(&mut out, "posrelv", base);
        for (size, base_name, share_name) in [
            (&anchor.relative_width, "sizerelh", "pctHoriz"),
            (&anchor.relative_height, "sizerelv", "pctVert"),
        ] {
            if let Some((base, share)) = size {
                prop(&mut out, share_name, i64::from(*share / 100));
                prop(&mut out, base_name, i64::from(&**base == "page"));
            }
        }
        let names = [
            "dxWrapDistLeft",
            "dyWrapDistTop",
            "dxWrapDistRight",
            "dyWrapDistBottom",
        ];
        for (name, distance) in names.into_iter().zip(anchor.distance) {
            prop(&mut out, name, distance);
        }
        prop(&mut out, "fLayoutInCell", i64::from(anchor.in_cell));
        prop(&mut out, "fAllowOverlap", i64::from(anchor.allow_overlap));
        if anchor.behind_text {
            prop(&mut out, "fBehindDocument", 1);
        }
        out
    }

    fn figure(&mut self, figure: &Figure, size: [i64; 2]) {
        if figure.rotation != 0 {
            let turn = i64::from(figure.rotation) * 65_536 / 60_000;
            prop(&mut self.out, "rotation", turn);
        }
        for (is_on, name) in [(figure.flip.0, "fFlipH"), (figure.flip.1, "fFlipV")] {
            if is_on {
                prop(&mut self.out, name, 1);
            }
        }
        match &figure.kind {
            FigureKind::Picture { resource, crop } => {
                prop(&mut self.out, "shapeType", 75);
                let names = [
                    "cropFromLeft",
                    "cropFromTop",
                    "cropFromRight",
                    "cropFromBottom",
                ];
                for (name, part) in names.into_iter().zip(crop) {
                    if *part != 0 {
                        prop(&mut self.out, name, i64::from(*part) * 65_536 / 100_000);
                    }
                }
                prop(&mut self.out, "fLine", 0);
                if let Some(picture) = self.picture(*resource, size, [0; 4], None) {
                    self.out.push_str("{\\sp{\\sn pib}{\\sv ");
                    self.out.push_str(&picture);
                    self.out.push_str("}}");
                }
            }
            FigureKind::Shape(shape) => self.shape(shape),
            FigureKind::Unknown => {
                // The room a chart takes.
                self.shape(&Shape {
                    geometry: "rect".into(),
                    line: Some(Line {
                        width: 9525,
                        color: [0xBF; 3],
                        dash: "solid".into(),
                        arrows: [false; 2],
                    }),
                    wraps: true,
                    ..Shape::default()
                });
            }
        }
    }

    fn shape(&mut self, shape: &Shape) {
        let out = &mut self.out;
        let has_text = shape.story.is_some() || !shape.lines.is_empty();
        let kind = if shape.outline.is_some() {
            0
        } else if has_text && &*shape.geometry == "rect" {
            202
        } else {
            shape_number(&shape.geometry).unwrap_or(1)
        };
        if let Some(outline) = &shape.outline {
            let (points, parts) = outline.numbers();
            prop(out, "geoRight", outline.size[0]);
            prop(out, "geoBottom", outline.size[1]);
            // Lines and curves.
            prop(out, "shapePath", 4);
            for (name, value) in [("pVerticies", points), ("pSegmentInfo", parts)] {
                let _ = write!(out, "{{\\sp{{\\sn {name}}}{{\\sv {value}}}}}");
            }
        }
        prop(out, "shapeType", i64::from(kind));
        let number = |color: [u8; 3]| {
            i64::from(color[0]) | i64::from(color[1]) << 8 | i64::from(color[2]) << 16
        };
        match shape.fill {
            Some(color) => {
                prop(out, "fillColor", number(color));
                prop(out, "fFilled", 1);
            }
            None => prop(out, "fFilled", 0),
        }
        match &shape.line {
            Some(line) => {
                prop(out, "lineColor", number(line.color));
                prop(out, "lineWidth", line.width);
                let dashes = [
                    "solid",
                    "sysDash",
                    "sysDot",
                    "sysDashDot",
                    "sysDashDotDot",
                    "dot",
                    "dash",
                    "lgDash",
                    "dashDot",
                    "lgDashDot",
                    "lgDashDotDot",
                ];
                let dash = dashes.iter().position(|dash| **dash == *line.dash);
                if let Some(dash) = dash.filter(|dash| *dash > 0) {
                    prop(out, "lineDashing", dash as i64);
                }
                let names = ["lineStartArrowhead", "lineEndArrowhead"];
                for (name, is_on) in names.into_iter().zip(line.arrows) {
                    if is_on {
                        prop(out, name, 1);
                    }
                }
                prop(out, "fLine", 1);
            }
            None => prop(out, "fLine", 0),
        }
        if !has_text {
            return;
        }
        let names = ["dxTextLeft", "dyTextTop", "dxTextRight", "dyTextBottom"];
        for (name, margin) in names.into_iter().zip(shape.margins) {
            prop(out, name, margin);
        }
        prop(out, "anchorText", i64::from(shape.anchor));
        prop(out, "fFitShapeToText", i64::from(shape.fits_text));
        if !shape.wraps {
            prop(out, "WrapText", 2);
        }
        match shape.direction {
            Some(TextDirection::TbRl) => prop(out, "txflTextFlow", 3),
            Some(TextDirection::BtLr) => prop(out, "txflTextFlow", 2),
            Some(TextDirection::TbRlV | TextDirection::TbLrV) => prop(out, "txflTextFlow", 1),
            _ => {}
        }
        out.push_str("{\\shptxt ");
        match shape
            .story
            .and_then(|story| self.document.story(story).cloned())
        {
            Some(story) => self.story(&story, End::Paragraph),
            None => {
                for line in &shape.lines {
                    self.out.push_str("\\pard\\plain \\ltrpar");
                    let alignment = match &*line.alignment {
                        "ctr" => "qc",
                        "r" => "qr",
                        "just" => "qj",
                        _ => "ql",
                    };
                    flag(&mut self.out, alignment);
                    self.out.push_str(" {\\f0");
                    word(&mut self.out, "fs", line.size.unwrap_or(20));
                    if line.is_bold {
                        flag(&mut self.out, "b");
                    }
                    if let Some(color) = line.color {
                        let color = self.color(&Color::Rgb(color));
                        word(&mut self.out, "cf", color);
                    }
                    self.out.push(' ');
                    plain_text(&mut self.out, &line.text);
                    self.out.push_str("\\par }");
                }
            }
        }
        self.out.push('}');
    }

    /// A picture with its data. `size` is the one of the part that is shown.
    fn picture(
        &mut self,
        resource: u32,
        size: [i64; 2],
        crop: [i32; 4],
        described: Option<&Drawing>,
    ) -> Option<String> {
        let (data, _) = self.document.resource_data(resource)?;
        let info = picture_info(&data);
        let kind = info.map_or("", |info| info.content_type);
        let png = (kind == "image/gif").then(|| gif_to_png(&data)).flatten();
        let bytes: &[u8] = png.as_deref().unwrap_or(&data);
        let (format, bytes) = match kind {
            "image/jpeg" => ("jpegblip", bytes),
            "image/x-emf" => ("emfblip", bytes),
            // The head that says how big the picture is belongs to files only.
            "image/x-wmf" if bytes.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) => {
                ("wmetafile8", bytes.get(22..)?)
            }
            "image/x-wmf" => ("wmetafile8", bytes),
            "image/bmp" => ("dibitmap0", bytes.get(14..)?),
            // Programs that look at the data know others too.
            _ => ("pngblip", bytes),
        };
        let mut out = String::with_capacity(bytes.len() * 2 + 400);
        out.push_str("{\\pict");
        if let Some(drawing) = described {
            let texts = [
                ("wzName", &drawing.name),
                ("wzDescription", &drawing.description),
            ];
            let link = self.link_prop(drawing);
            if !link.is_empty() || texts.iter().any(|(_, text)| !text.is_empty()) {
                out.push_str("{\\*\\picprop");
                out.push_str(&link);
                for (name, text) in texts {
                    if !text.is_empty() {
                        let _ = write!(out, "{{\\sp{{\\sn {name}}}{{\\sv ");
                        plain_text(&mut out, text);
                        out.push_str("}}");
                    }
                }
                out.push('}');
            }
        }
        // The size of the whole picture, of which parts can be cut off.
        let whole = [0, 1].map(|side| {
            let left = 100_000 - i64::from(crop[side]) - i64::from(crop[side + 2]);
            (size[side].max(0) * 100_000 / left.max(1000) / EMU_PER_TWIP).max(1)
        });
        for (side, name) in ["piccropl", "piccropt", "piccropr", "piccropb"]
            .into_iter()
            .enumerate()
        {
            let part = whole[side % 2] * i64::from(crop[side]) / 100_000;
            if part != 0 {
                word(&mut out, name, part as i32);
            }
        }
        for (side, names) in [
            ["picwgoal", "picscalex", "picw"],
            ["pichgoal", "picscaley", "pich"],
        ]
        .into_iter()
        .enumerate()
        {
            let goal = whole[side].min(MAX_GOAL);
            word(&mut out, names[0], goal as i32);
            word(
                &mut out,
                names[1],
                ((whole[side] * 100 + goal / 2) / goal) as i32,
            );
            // Hundredths of a millimetre.
            word(&mut out, names[2], (goal * 2540 / 1440) as i32);
        }
        flag(&mut out, format);
        out.push_str("\r\n");
        let digit = |digit: u8| char::from(b"0123456789abcdef"[usize::from(digit)]);
        for line in bytes.chunks(64) {
            for byte in line {
                out.push(digit(byte >> 4));
                out.push(digit(byte & 15));
            }
            out.push_str("\r\n");
        }
        out.push('}');
        Some(out)
    }
}

fn prop(out: &mut String, name: &str, value: i64) {
    let _ = write!(out, "{{\\sp{{\\sn {name}}}{{\\sv {value}}}}}");
}

fn align_number(align: AnchorAlign) -> i64 {
    match align {
        AnchorAlign::Left | AnchorAlign::Top | AnchorAlign::Inline => 1,
        AnchorAlign::Center => 2,
        AnchorAlign::Right | AnchorAlign::Bottom => 3,
        AnchorAlign::Inside => 4,
        AnchorAlign::Outside => 5,
    }
}

/// How text runs around a drawing, and what its place is measured from.
fn place_words(drawing: &Drawing) -> String {
    let mut out = String::from("\\shpfhdr0");
    let Some(anchor) = &drawing.anchor else {
        // Programs without shapes in the line give it a line of its own.
        out.push_str("\\shpbxcolumn\\shpbypara\\shpwr1\\shpwrk0\\shpfblwtxt0\\shpz0");
        return out;
    };
    out.push_str(match anchor.horizontal.0 {
        HorizontalBase::Page | HorizontalBase::LeftMargin => "\\shpbxpage",
        HorizontalBase::Column | HorizontalBase::Character => "\\shpbxcolumn",
        _ => "\\shpbxmargin",
    });
    out.push_str("\\shpbxignore");
    out.push_str(match anchor.vertical.0 {
        VerticalBase::Page | VerticalBase::TopMargin => "\\shpbypage",
        VerticalBase::Paragraph | VerticalBase::Line => "\\shpbypara",
        _ => "\\shpbymargin",
    });
    out.push_str("\\shpbyignore");
    let (wrap, side) = match &anchor.wrap {
        TextWrap::TopBottom => (1, WrapSide::Both),
        TextWrap::Square(side) => (2, *side),
        TextWrap::None => (3, WrapSide::Both),
        TextWrap::Tight { side, through, .. } => (if *through { 5 } else { 4 }, *side),
    };
    word(&mut out, "shpwr", wrap);
    let side = match side {
        WrapSide::Both => 0,
        WrapSide::Left => 1,
        WrapSide::Right => 2,
        WrapSide::Largest => 3,
    };
    word(&mut out, "shpwrk", side);
    word(&mut out, "shpfblwtxt", i32::from(anchor.behind_text));
    let order = i32::try_from(anchor.order).unwrap_or(i32::MAX);
    word(&mut out, "shpz", order);
    if anchor.locked {
        flag(&mut out, "shplockanchor");
    }
    out
}
