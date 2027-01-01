//! Slides of another size.

use super::presentation::{Master, SheetEntry};
use super::sheet::Sheet;
use super::{Presentation, Shape, ShapeContent};
use ferroui_drawingml::table::CellRange;
use ferroui_drawingml::text::{CharacterProperties, ListStyle, ParagraphProperties, TextBody, TextSpacing};
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml::Package;
use std::sync::Arc;

/// What happens to the contents of slides that get another size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SizeMode {
    /// Everything stays as large as it is.
    Keep,
    /// Everything is as large as it can be and still fits on the slide.
    #[default]
    Fit,
    /// Everything is so large that it covers the slide, and can go over its edges.
    Fill,
}

/// From one size to another one: how much larger everything is, and how far it is moved.
#[derive(Clone, Copy)]
struct Scale {
    factor: f64,
    offset: (f64, f64),
    /// How much wider and higher the places of a master are, which fill the new slide.
    stretch: Option<(f64, f64)>,
}

impl Scale {
    fn new(from: (i64, i64), to: (i64, i64), mode: SizeMode) -> Self {
        let (x, y) = (to.0 as f64 / from.0.max(1) as f64, to.1 as f64 / from.1.max(1) as f64);
        let factor = match mode {
            SizeMode::Keep => 1.0,
            SizeMode::Fit => x.min(y),
            SizeMode::Fill => x.max(y),
        };
        let offset = |from: i64, to: i64| (to as f64 - from as f64 * factor) / 2.0;
        Self { factor, offset: (offset(from.0, to.0), offset(from.1, to.1)), stretch: None }
    }

    fn length(self, length: i64) -> i64 {
        (length as f64 * self.factor).round() as i64
    }

    fn place(self, bounds: EmuRect) -> EmuRect {
        match self.stretch {
            Some((x, y)) => {
                let part = |value: i64, scale: f64| (value as f64 * scale).round() as i64;
                EmuRect::new(part(bounds.x, x), part(bounds.y, y), part(bounds.width, x), part(bounds.height, y))
            }
            None => EmuRect::new(
                self.length(bounds.x) + self.offset.0.round() as i64,
                self.length(bounds.y) + self.offset.1.round() as i64,
                self.length(bounds.width),
                self.length(bounds.height),
            ),
        }
    }

    fn characters(self, properties: &mut CharacterProperties) {
        if let Some(size) = &mut properties.size {
            // Half points, as in the list of sizes.
            let scaled = (f64::from(*size) * self.factor / 50.0).round() as i32 * 50;
            *size = scaled.clamp(*CharacterProperties::SIZES.start(), *CharacterProperties::SIZES.end());
        }
        if let Some(spacing) = &mut properties.spacing {
            *spacing = (f64::from(*spacing) * self.factor).round() as i32;
        }
    }

    fn paragraph(self, properties: &mut ParagraphProperties) {
        for length in
            [&mut properties.margin_start, &mut properties.margin_end, &mut properties.indent].into_iter().flatten()
        {
            *length = self.length(*length);
        }
        let spacings = [&mut properties.line_spacing, &mut properties.space_before, &mut properties.space_after];
        for spacing in spacings.into_iter().flatten() {
            if let TextSpacing::Points(points) = spacing {
                *points = (f64::from(*points) * self.factor).round() as i32;
            }
        }
        if let Some(characters) = &mut properties.characters {
            self.characters(Arc::make_mut(characters));
        }
    }

    fn list(self, style: &mut ListStyle) {
        for level in style.levels.iter_mut().chain([&mut style.default]).flatten() {
            self.paragraph(Arc::make_mut(level));
        }
    }

    fn text(self, text: &mut TextBody) {
        if !text.list_style.is_empty() {
            self.list(Arc::make_mut(&mut text.list_style));
        }
        for paragraph in &mut text.paragraphs {
            let paragraph = Arc::make_mut(paragraph);
            if *paragraph.properties != ParagraphProperties::default() {
                self.paragraph(Arc::make_mut(&mut paragraph.properties));
            }
            for run in paragraph.runs.iter_mut().filter(|run| run.properties.size.is_some()) {
                self.characters(Arc::make_mut(&mut run.properties));
            }
            if let Some(end) = &mut paragraph.end {
                self.characters(Arc::make_mut(end));
            }
        }
    }

    fn shape(self, shape: &mut Shape, is_outermost: bool) {
        if let (Some(mut transform), true) = (shape.transform(), is_outermost) {
            transform.bounds = self.place(transform.bounds);
            shape.set_transform(Some(transform));
        }
        if let Some(text) = &mut shape.text {
            self.text(Arc::make_mut(text));
        }
        let size = shape.transform().map(|transform| transform.bounds);
        if let ShapeContent::Table(table) = &mut shape.content {
            let table = Arc::make_mut(table);
            if let (Some(size), true) = (size, is_outermost) {
                table.resize(size.width, size.height);
            }
            let all = CellRange { row: 0, column: 0, rows: table.rows.len(), columns: table.columns.len() };
            table.change_cells(all, |_, _, cell| {
                if let Some(text) = &mut cell.text {
                    self.text(Arc::make_mut(text));
                }
            });
        }
        if let Some(children) = shape.children_mut() {
            // The places in a group are in its own coordinates.
            children.iter_mut().for_each(|child| self.shape(Arc::make_mut(child), false));
        }
    }

    fn sheet(self, sheet: &mut Sheet) {
        sheet.shapes.iter_mut().for_each(|shape| self.shape(Arc::make_mut(shape), true));
        if let Some(styles) = &mut sheet.text_styles {
            let styles = Arc::make_mut(styles);
            for style in [&mut styles.title, &mut styles.body, &mut styles.other] {
                self.list(Arc::make_mut(style));
            }
        }
    }
}

/// Makes what is on a slide fit one of another size.
pub(super) fn scale_sheet(sheet: &mut Sheet, from: (i64, i64), to: (i64, i64), mode: SizeMode) {
    if mode != SizeMode::Keep {
        Scale::new(from, to, mode).sheet(sheet);
    }
}

/// Makes a master and its layouts fill slides of another size.
pub(super) fn scale_master(master: &mut Master, package: &Package, from: (i64, i64), to: (i64, i64)) {
    let stretch = (to.0 as f64 / from.0.max(1) as f64, to.1 as f64 / from.1.max(1) as f64);
    let scale = Scale { stretch: Some(stretch), ..Scale::new(from, to, SizeMode::Fit) };
    for entry in std::iter::once(&mut master.entry).chain(&mut master.layouts) {
        let mut sheet = Sheet::clone(&entry.get(package));
        scale.sheet(&mut sheet);
        *entry = SheetEntry::changed(entry.id, Arc::new(sheet));
    }
}

impl Presentation {
    /// Gives the slides another size, and everything on them with it. The places of masters and
    /// layouts always fill the new slide.
    pub fn resize_slides(&mut self, width: i64, height: i64, mode: SizeMode) {
        let (from, to) = (self.slide_size(), (width.max(1), height.max(1)));
        if from == to {
            return;
        }
        let package = Arc::clone(&self.package);
        for master in &mut self.masters {
            scale_master(Arc::make_mut(master), &package, from, to);
        }
        self.change_all(false, |sheet| {
            scale_sheet(sheet, from, to, mode);
            true
        });
        self.set_slide_size(to.0, to.1);
    }
}
