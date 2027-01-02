//! Pictures, and boxes with text.

use super::css::{self, Css};
use super::{escape, Writer};
use crate::content::*;
use crate::depict::is_for_pages;
use crate::figures::{figures, Figure, FigureKind, Shape};
use crate::html::data::to_base64;
use crate::props::{AnchorAlign, Frame, FrameWrap, HorizontalAnchor, VerticalAnchor};
use ferroui_openxml::units::{EMU_PER_INCH, EMU_PER_PIXEL, EMU_PER_TWIP};
use std::fmt::Write;
use std::rc::Rc;

fn emu_points(emu: i64) -> f64 {
    emu as f64 * 72.0 / EMU_PER_INCH as f64
}

impl Writer<'_, '_> {
    /// Writes a drawing: its pictures where it is, and boxes with text behind the paragraph.
    pub(super) fn drawing(&mut self, drawing: &Drawing) {
        let figures = figures(self.document, &self.resolver, drawing);
        for figure in &figures {
            match &figure.kind {
                FigureKind::Picture { resource, crop } => {
                    self.picture(drawing, figure, *resource, *crop);
                }
                FigureKind::Shape(shape) => self.text_box(drawing, figure, shape),
                FigureKind::Unknown => {}
            }
        }
    }

    fn address(&mut self, resource: u32) -> Option<Rc<str>> {
        if let Some(known) = self.addresses.get(&resource) {
            return Some(known.clone());
        }
        let found = self.document.resources.get(resource)?;
        if found.external {
            return Some(Rc::from(&*found.target));
        }
        let (data, kind) = self.document.resource_data(resource)?;
        if self.options.plain && !is_for_pages(kind) || data.is_empty() {
            return None;
        }
        let address: Rc<str> = match self.options.pictures {
            Some(name) => name(resource, kind, &data).into(),
            None => {
                let mut text = format!("data:{kind};base64,");
                to_base64(&data, &mut text);
                text.into()
            }
        };
        if address.len() < 100_000 {
            self.addresses.insert(resource, address.clone());
        }
        Some(address)
    }

    fn picture(&mut self, drawing: &Drawing, figure: &Figure, resource: u32, crop: [i32; 4]) {
        let description = drawing.description.trim();
        let Some(address) = self.address(resource) else {
            escape(description, &mut self.out);
            return;
        };
        let [_, _, width, height] = figure.rect;
        if width <= 0 || height <= 0 {
            return;
        }
        let mut css = Css::default();
        // What is cut off is outside of an element around the picture.
        let share = |side: usize| f64::from(crop[side].clamp(-90_000, 90_000)) / 100_000.0;
        let (wide, high) = (1.0 - share(0) - share(2), 1.0 - share(1) - share(3));
        let is_cut = crop != [0; 4] && wide > 0.01 && high > 0.01;
        let (own_width, own_height) = if is_cut {
            (width as f64 / wide, height as f64 / high)
        } else {
            (width as f64, height as f64)
        };
        let mut around = Css::default();
        let start = self.out.len();
        let class = match &drawing.anchor {
            Some(anchor) => self.lift(anchor, figure),
            None => String::new(),
        };
        {
            let place = if is_cut { &mut around } else { &mut css };
            if let Some(anchor) = &drawing.anchor {
                self.float(place, anchor, drawing.width);
            }
            let mut turns = String::new();
            if figure.rotation != 0 {
                let _ = write!(
                    turns,
                    "rotate({}deg)",
                    (f64::from(figure.rotation) / 600.0).round() / 100.0
                );
            }
            match figure.flip {
                (true, true) => turns.push_str(" scale(-1,-1)"),
                (true, false) => turns.push_str(" scaleX(-1)"),
                (false, true) => turns.push_str(" scaleY(-1)"),
                _ => {}
            }
            if !turns.is_empty() {
                place.add("transform", turns.trim_start());
            }
        }
        let length = |css: &mut Css, name: &str, emu: f64| {
            css.name(name);
            css::points(&mut css.0, emu * 72.0 / EMU_PER_INCH as f64);
        };
        if let Some(anchor) = drawing.anchor.as_ref().filter(|_| !self.options.plain) {
            self.frame_css(&mut css, &frame_of(drawing, figure));
            if anchor.behind_text {
                css.add("z-index", "-1");
            }
        }
        length(&mut css, "width", own_width);
        length(&mut css, "height", own_height);
        if is_cut {
            length(&mut css, "margin-left", -own_width * share(0));
            length(&mut css, "margin-top", -own_height * share(1));
            around.add("display", "inline-block");
            around.add("overflow", "hidden");
            length(&mut around, "width", width as f64);
            length(&mut around, "height", height as f64);
            let _ = write!(self.out, "<span{class} style=\"{}\">", around.0);
        }
        let pixels = |emu: f64| (emu / EMU_PER_PIXEL as f64).round().max(1.0) as i64;
        let _ = write!(
            self.out,
            "<img{} width=\"{}\" height=\"{}\" alt=\"",
            if is_cut { "" } else { &class },
            pixels(own_width),
            pixels(own_height)
        );
        escape(description, &mut self.out);
        let _ = write!(self.out, "\" style=\"{}\" src=\"", css.0);
        escape(&address, &mut self.out);
        self.out.push_str("\">");
        if is_cut {
            self.out.push_str("</span>");
        }
        if !class.is_empty() && !self.is_held {
            let text = self.out.split_off(start);
            self.lifted.push_str(&text);
        }
    }

    /// Lets text run around an element as it runs around a drawing.
    fn float(&self, css: &mut Css, anchor: &Anchor, width: i64) {
        let has_text_beside = matches!(anchor.wrap, TextWrap::Square(_) | TextWrap::Tight { .. });
        if !has_text_beside {
            return;
        }
        let is_right = match anchor.horizontal.1 {
            Place::Align(align) => align == AnchorAlign::Right,
            Place::Offset(offset) => {
                (offset + width / 2) / EMU_PER_TWIP > i64::from(self.text_width) / 2
            }
            Place::Percent(share) => share > 50_000,
        };
        css.add("float", if is_right { "right" } else { "left" });
        css.name("margin");
        let [left, top, right, bottom] = anchor.distance;
        for (index, side) in [top, right, bottom, left].into_iter().enumerate() {
            if index > 0 {
                css.0.push(' ');
            }
            css::points(&mut css.0, emu_points(side));
        }
    }

    /// Takes a picture out of the text that it covers or is behind of, where its place beside the
    /// paragraph is known.
    fn lift(&mut self, anchor: &Anchor, figure: &Figure) -> String {
        let (
            TextWrap::None,
            (HorizontalBase::Column | HorizontalBase::Character, Place::Offset(x)),
            (VerticalBase::Paragraph | VerticalBase::Line, Place::Offset(y)),
        ) = (&anchor.wrap, anchor.horizontal, anchor.vertical)
        else {
            return String::new();
        };
        if self.options.body_only {
            return String::new();
        }
        let mut css = Css::default();
        css.add("position", "absolute");
        let start = match anchor.horizontal.0 {
            HorizontalBase::Column => i64::from(self.line_start) * EMU_PER_TWIP,
            _ => 0,
        };
        for (name, place) in [
            ("margin-left", x + figure.rect[0] - start),
            ("margin-top", y + figure.rect[1]),
        ] {
            css.name(name);
            css::points(&mut css.0, emu_points(place));
        }
        if anchor.behind_text {
            css.add("z-index", "-1");
        }
        self.place_count += 1;
        let number = self.place_count;
        let _ = writeln!(self.places, ".Place{number} {{{}}}", css.0);
        format!(" class=\"Place{number}\"")
    }

    /// A shape with text: an element with the borders and the colour of the shape.
    fn text_box(&mut self, drawing: &Drawing, figure: &Figure, shape: &Shape) {
        if shape.story.is_none() && shape.lines.is_empty() || self.depth >= super::MAX_DEPTH {
            return;
        }
        let plain = self.options.plain;
        let mut css = Css::default();
        if !plain {
            self.frame_css(&mut css, &frame_of(drawing, figure));
        }
        if let Some(anchor) = &drawing.anchor {
            self.float(&mut css, anchor, figure.rect[2]);
        }
        let inner = |from: i64, sides: [usize; 2]| {
            (from - shape.margins[sides[0]] - shape.margins[sides[1]]).max(0)
        };
        css.direction(shape.direction, plain);
        css.name("width");
        css::points(&mut css.0, emu_points(inner(figure.rect[2], [0, 2])));
        css.name("min-height");
        css::points(&mut css.0, emu_points(inner(figure.rect[3], [1, 3])));
        match &shape.line {
            Some(line) => {
                css.add("border", "solid ");
                css::color(&mut css.0, line.color);
                css.0.push(' ');
                css::points(&mut css.0, emu_points(line.width).max(0.25));
            }
            None => css.add("border", "none"),
        }
        css.name("padding");
        let [left, top, right, bottom] = shape.margins;
        for (index, side) in [top, right, bottom, left].into_iter().enumerate() {
            if index > 0 {
                css.0.push(' ');
            }
            css::points(&mut css.0, emu_points(side));
        }
        if let Some(fill) = shape.fill {
            css.color("background", fill);
        }
        let before = std::mem::take(&mut self.out);
        self.out.push_str("<div class=\"TextBox\"");
        let name = drawing.description.trim();
        if !name.is_empty() {
            self.out.push_str(" title=\"");
            escape(name, &mut self.out);
            self.out.push('"');
        }
        let _ = writeln!(self.out, " style=\"{}\">", css.0);
        match shape.story {
            Some(story) => self.story(story),
            None => {
                for line in &shape.lines {
                    let mut css = Css::default();
                    css.add("margin", "0pt");
                    match &*line.alignment {
                        "ctr" => css.add("text-align", "center"),
                        "r" => css.add("text-align", "right"),
                        _ => {}
                    }
                    if !plain {
                        if let Some(size) = line.size {
                            css.name("font-size");
                            css::points(&mut css.0, f64::from(size) / 2.0);
                        }
                        if line.is_bold {
                            css.add("font-weight", "bold");
                        }
                        if let Some(color) = line.color {
                            css.name("color");
                            css::color(&mut css.0, color);
                        }
                    }
                    self.out.push_str("<p style=\"");
                    self.out.push_str(&css.0);
                    self.out.push_str("\">");
                    escape(&line.text, &mut self.out);
                    self.out.push_str("</p>\n");
                }
            }
        }
        self.out.push_str("</div>\n");
        let text = std::mem::replace(&mut self.out, before);
        self.boxes.push(text);
    }
}

/// The place of a box with text as that of a frame.
fn frame_of(drawing: &Drawing, figure: &Figure) -> Frame {
    let twips = |emu: i64| (emu / EMU_PER_TWIP).clamp(-31_680, 31_680) as i32;
    let mut frame = Frame {
        width: Some(twips(figure.rect[2])),
        height: Some(twips(figure.rect[3])),
        ..Frame::default()
    };
    let Some(anchor) = &drawing.anchor else {
        return frame;
    };
    frame.wrap = Some(match anchor.wrap {
        TextWrap::None => FrameWrap::None,
        TextWrap::TopBottom => FrameWrap::NotBeside,
        TextWrap::Tight { through: true, .. } => FrameWrap::Through,
        TextWrap::Tight { .. } => FrameWrap::Tight,
        TextWrap::Square(_) => FrameWrap::Around,
    });
    frame.horizontal_space = Some(twips(anchor.distance[0].max(anchor.distance[2])));
    frame.vertical_space = Some(twips(anchor.distance[1].max(anchor.distance[3])));
    frame.horizontal_anchor = Some(match anchor.horizontal.0 {
        HorizontalBase::Page => HorizontalAnchor::Page,
        HorizontalBase::Margin | HorizontalBase::LeftMargin => HorizontalAnchor::Margin,
        _ => HorizontalAnchor::Text,
    });
    frame.vertical_anchor = Some(match anchor.vertical.0 {
        VerticalBase::Page => VerticalAnchor::Page,
        VerticalBase::Margin | VerticalBase::TopMargin => VerticalAnchor::Margin,
        _ => VerticalAnchor::Text,
    });
    match anchor.horizontal.1 {
        Place::Align(align) => frame.x_align = Some(align),
        Place::Offset(offset) => frame.x = Some(twips(offset + figure.rect[0])),
        Place::Percent(_) => {}
    }
    match anchor.vertical.1 {
        Place::Align(align) => frame.y_align = Some(align),
        Place::Offset(offset) => frame.y = Some(twips(offset + figure.rect[1])),
        Place::Percent(_) => {}
    }
    frame
}
