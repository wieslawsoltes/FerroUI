//! Pictures and shapes: their place, size and look, and what they show in words.

use super::form::{
    above, column, grid, heading, nothing, row, tabs, wide, Form, Picked, Swatch, View,
};
use super::measure::Unit;
use super::DialogButtons;
use ferroui_controls_office::PaletteColor;
use ferroui_drawingml::color::{DrawingColor, SchemeColor, SchemeSlot, TransformKind};
use ferroui_drawingml::effect::{Effects, OuterShadow};
use ferroui_drawingml::fill::{Fill, GradientFill, FILLS};
use ferroui_drawingml::line::{ArrowKind, DashKind, Line, LineDash, LineEnd};
use ferroui_openxml::{Element, Ns};
use ferroui_word_model::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

/// The selected drawing and its place in the text.
fn selected(form: &Form) -> Option<(Position, Drawing)> {
    form.session.read(|editor| {
        let at = editor.selected_object()?;
        let drawing = editor.document().drawing_at(&at)?.clone();
        Some((at, drawing))
    })
}

/// How text goes around an object.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum WrapStyle {
    Inline,
    Square,
    Tight,
    Through,
    TopBottom,
    Behind,
    Front,
}

impl WrapStyle {
    pub const ALL: [(Self, &'static str); 7] = [
        (Self::Inline, "In line with text"),
        (Self::Square, "Square"),
        (Self::Tight, "Tight"),
        (Self::Through, "Through"),
        (Self::TopBottom, "Top and bottom"),
        (Self::Behind, "Behind text"),
        (Self::Front, "In front of text"),
    ];

    pub fn of(anchor: Option<&Anchor>) -> Self {
        let Some(anchor) = anchor else {
            return Self::Inline;
        };
        match &anchor.wrap {
            TextWrap::None if anchor.behind_text => Self::Behind,
            TextWrap::None => Self::Front,
            TextWrap::Square(_) => Self::Square,
            TextWrap::Tight { through: false, .. } => Self::Tight,
            TextWrap::Tight { .. } => Self::Through,
            TextWrap::TopBottom => Self::TopBottom,
        }
    }

    /// The wrapping of the model, with the contour that the object has.
    pub fn to_model(self, side: WrapSide, old: Option<&Anchor>) -> Option<(TextWrap, bool)> {
        let contour = match old.map(|anchor| &anchor.wrap) {
            Some(TextWrap::Tight { contour, .. }) => contour.clone(),
            _ => Arc::from([(0, 0), (0, 21_600), (21_600, 21_600), (21_600, 0), (0, 0)]),
        };
        let tight = |through| TextWrap::Tight {
            side,
            through,
            contour,
        };
        Some(match self {
            Self::Inline => return None,
            Self::Square => (TextWrap::Square(side), false),
            Self::Tight => (tight(false), false),
            Self::Through => (tight(true), false),
            Self::TopBottom => (TextWrap::TopBottom, false),
            Self::Behind => (TextWrap::None, true),
            Self::Front => (TextWrap::None, false),
        })
    }
}

pub(super) fn open_layout(form: &Rc<Form>) -> bool {
    let Some((at, drawing)) = selected(form) else {
        return false;
    };
    let session = form.session.clone();
    let old = drawing.anchor.clone();
    let anchor = old.as_deref().cloned().unwrap_or_default();
    let emu = form.emus(-22.0, 22.0);

    // ----- Position -----
    let align_of = |place: Place| match place {
        Place::Align(align) => Some(align),
        _ => None,
    };
    let offset_of = |place: Place| match place {
        Place::Offset(offset) => offset as f64,
        _ => 0.0,
    };
    let across = form.choice(
        &[
            (None, "Absolute position"),
            (Some(AnchorAlign::Left), "Left"),
            (Some(AnchorAlign::Center), "Centered"),
            (Some(AnchorAlign::Right), "Right"),
            (Some(AnchorAlign::Inside), "Inside"),
            (Some(AnchorAlign::Outside), "Outside"),
        ],
        Some(&align_of(anchor.horizontal.1)),
    );
    let x = form.number(emu, Some(offset_of(anchor.horizontal.1)), None);
    let across_from = form.choice(
        &[
            (HorizontalBase::Margin, "Margin"),
            (HorizontalBase::Page, "Page"),
            (HorizontalBase::Column, "Column"),
            (HorizontalBase::Character, "Character"),
            (HorizontalBase::LeftMargin, "Left margin"),
            (HorizontalBase::RightMargin, "Right margin"),
            (HorizontalBase::InsideMargin, "Inside margin"),
            (HorizontalBase::OutsideMargin, "Outside margin"),
        ],
        Some(&anchor.horizontal.0),
    );
    let down = form.choice(
        &[
            (None, "Absolute position"),
            (Some(AnchorAlign::Top), "Top"),
            (Some(AnchorAlign::Center), "Centered"),
            (Some(AnchorAlign::Bottom), "Bottom"),
            (Some(AnchorAlign::Inside), "Inside"),
            (Some(AnchorAlign::Outside), "Outside"),
        ],
        Some(&align_of(anchor.vertical.1)),
    );
    let y = form.number(emu, Some(offset_of(anchor.vertical.1)), None);
    let down_from = form.choice(
        &[
            (VerticalBase::Margin, "Margin"),
            (VerticalBase::Page, "Page"),
            (VerticalBase::Paragraph, "Paragraph"),
            (VerticalBase::Line, "Line"),
            (VerticalBase::TopMargin, "Top margin"),
            (VerticalBase::BottomMargin, "Bottom margin"),
            (VerticalBase::InsideMargin, "Inside margin"),
            (VerticalBase::OutsideMargin, "Outside margin"),
        ],
        Some(&anchor.vertical.0),
    );
    let moves = form.check(
        "Move object with text",
        Some(matches!(
            anchor.vertical.0,
            VerticalBase::Paragraph | VerticalBase::Line
        )),
    );
    let locked = form.check("Lock anchor", Some(anchor.locked));
    let overlap = form.check("Allow overlap", Some(anchor.allow_overlap));
    let in_cell = form.check("Layout in table cell", Some(anchor.in_cell));
    let position_page = column([
        heading("Horizontal"),
        grid(
            "*,*,*",
            [
                above("Alignment", across.view()),
                above("Position", x.view()),
                above("Relative to", across_from.view()),
            ],
        ),
        heading("Vertical"),
        grid(
            "*,*,*",
            [
                above("Alignment", down.view()),
                above("Position", y.view()),
                above("Relative to", down_from.view()),
            ],
        ),
        heading("Options"),
        grid(
            "*,*",
            [moves.view(), overlap.view(), locked.view(), in_cell.view()],
        ),
    ]);

    // ----- Text wrapping -----
    let style_now = WrapStyle::of(old.as_deref());
    let style = form.radio(&WrapStyle::ALL, Some(&style_now));
    let side_now = match &anchor.wrap {
        TextWrap::Square(side) | TextWrap::Tight { side, .. } => *side,
        _ => WrapSide::Both,
    };
    let side = form.choice(
        &[
            (WrapSide::Both, "Both sides"),
            (WrapSide::Left, "Left only"),
            (WrapSide::Right, "Right only"),
            (WrapSide::Largest, "Largest only"),
        ],
        Some(&side_now),
    );
    let gap = form.emus(0.0, 22.0);
    let gaps = anchor
        .distance
        .map(|distance| form.number(gap, Some(distance as f64), None));
    let wrap_page = column([
        heading("Wrapping style"),
        grid("*,*", style.views()),
        above("Wrap text", side.view()),
        heading("Distance from text"),
        grid(
            "*,*,*,*",
            [
                above("Top", gaps[1].view()),
                above("Bottom", gaps[3].view()),
                above("Left", gaps[0].view()),
                above("Right", gaps[2].view()),
            ],
        ),
    ]);

    // ----- Size -----
    let size = form.emus(0.0, 22.0);
    let width = form.number(size, Some(drawing.width as f64), None);
    let height = form.number(size, Some(drawing.height as f64), None);
    let turn = Unit {
        per: 60_000.0,
        suffix: "\u{B0}",
        ..Unit::count(-3600 * 60_000, 3600 * 60_000)
    };
    let rotation = form.number(turn, Some(f64::from(drawing.rotation())), None);
    let original = drawing.picture_resource().and_then(|index| {
        let data = session.read(|editor| {
            let (data, _) = editor.document().resource_data(index)?;
            Some(data)
        })?;
        session.picture_size(&data)
    });
    let (own_width, own_height) = original.unwrap_or((drawing.width, drawing.height));
    let share = |now: i64, whole: i64| 100.0 * now as f64 / whole.max(1) as f64;
    let percent = Unit::percent(1, 10_000);
    let scale_x = form.number(percent, Some(share(drawing.width, own_width).round()), None);
    let scale_y = form.number(
        percent,
        Some(share(drawing.height, own_height).round()),
        None,
    );
    let keeps = form.check("Lock aspect ratio", Some(drawing.keeps_ratio()));
    let (wide_field, high_field) = (width.clone(), height.clone());
    let weak = Rc::downgrade(form);
    let reset = form.button("Reset", move || {
        if let Some(form) = weak.upgrade() {
            form.quietly(|| {
                wide_field.set(Some(own_width as f64));
                high_field.set(Some(own_height as f64));
            });
        }
    });
    let size_page = column([
        heading("Size"),
        grid(
            "*,*,*",
            [
                above("Height", height.view()),
                above("Width", width.view()),
                above("Rotation", rotation.view()),
            ],
        ),
        heading("Scale"),
        grid(
            "*,*,*",
            [
                above("Height", scale_y.view()),
                above("Width", scale_x.view()),
                nothing(),
            ],
        ),
        row([keeps.view(), reset.upcast()]),
    ]);
    let pages = tabs(vec![
        ("Position", position_page),
        ("Text Wrapping", wrap_page),
        ("Size", size_page),
    ]);
    let view = wide(pages.upcast(), 470.0);

    {
        let (style, side, gaps) = (style.clone(), side.clone(), gaps.clone());
        let (across, x, across_from) = (across.clone(), x.clone(), across_from.clone());
        let (down, y, down_from) = (down.clone(), y.clone(), down_from.clone());
        let (moves, overlap, locked, in_cell) = (
            moves.clone(),
            overlap.clone(),
            locked.clone(),
            in_cell.clone(),
        );
        let (width, height, keeps) = (width.clone(), height.clone(), keeps.clone());
        let last = Cell::new((width.get(), height.get(), scale_x.get(), scale_y.get()));
        let last_moves = Cell::new(moves.is_on());
        form.on_change(move || {
            // A change of one side changes the other one, and the scale follows the size.
            let (w, h, sx, sy) = last.get();
            let scaled = |share: Option<f64>, whole: i64| {
                share.map(|share| (share / 100.0 * whole as f64).round())
            };
            if scale_x.get() != sx {
                width.set(scaled(scale_x.get(), own_width));
            }
            if scale_y.get() != sy {
                height.set(scaled(scale_y.get(), own_height));
            }
            let ratio = h.unwrap_or(1.0).max(1.0) / w.unwrap_or(1.0).max(1.0);
            if keeps.is_on() && width.get() != w && height.get() == h {
                height.set(width.get().map(|width| (width * ratio).round()));
            } else if keeps.is_on() && height.get() != h && width.get() == w {
                width.set(height.get().map(|height| (height / ratio).round()));
            }
            let now = (width.get(), height.get());
            let percents = (
                now.0.map(|now| share(now as i64, own_width).round()),
                now.1.map(|now| share(now as i64, own_height).round()),
            );
            scale_x.set(percents.0);
            scale_y.set(percents.1);
            last.set((now.0, now.1, scale_x.get(), scale_y.get()));

            if moves.is_on() != last_moves.replace(moves.is_on()) {
                let base = if moves.is_on() {
                    VerticalBase::Paragraph
                } else {
                    VerticalBase::Page
                };
                down_from.set(Some(&base));
            }
            let style = style.get().unwrap_or(WrapStyle::Inline);
            let floats = style != WrapStyle::Inline;
            let has_sides = matches!(
                style,
                WrapStyle::Square | WrapStyle::Tight | WrapStyle::Through
            );
            side.enable(has_sides);
            for (index, gap) in gaps.iter().enumerate() {
                let is_above = index % 2 == 1;
                gap.enable(match style {
                    WrapStyle::Square => true,
                    WrapStyle::TopBottom => is_above,
                    WrapStyle::Tight | WrapStyle::Through => !is_above,
                    _ => false,
                });
            }
            across.enable(floats);
            x.enable(floats && across.get() == Some(None));
            across_from.enable(floats);
            down.enable(floats);
            y.enable(floats && down.get() == Some(None));
            down_from.enable(floats);
            for check in [&moves, &overlap, &locked, &in_cell] {
                check.enable(floats);
            }
        });
    }
    form.show("Layout", view, DialogButtons::default(), move || {
        let style = style.get().unwrap_or(style_now);
        let side = side.get().unwrap_or(side_now);
        let wrap = style.to_model(side, old.as_deref());
        let place = |align: Option<AnchorAlign>, offset: Option<f64>| match align {
            Some(align) => Place::Align(align),
            None => Place::Offset(offset.unwrap_or(0.0) as i64),
        };
        let new = wrap.map(|(wrap, behind_text)| {
            let is_percent = matches!(anchor.horizontal.1, Place::Percent(_));
            let is_moved = across.changed().is_some() || x.is_changed();
            let horizontal = match is_percent && !is_moved {
                true => anchor.horizontal.1,
                false => place(across.get().flatten(), x.get()),
            };
            let is_percent = matches!(anchor.vertical.1, Place::Percent(_));
            let is_moved = down.changed().is_some() || y.is_changed();
            let vertical = match is_percent && !is_moved {
                true => anchor.vertical.1,
                false => place(down.get().flatten(), y.get()),
            };
            Anchor {
                wrap,
                behind_text,
                locked: locked.is_on(),
                allow_overlap: overlap.is_on(),
                in_cell: in_cell.is_on(),
                horizontal: (across_from.get().unwrap_or(anchor.horizontal.0), horizontal),
                vertical: (down_from.get().unwrap_or(anchor.vertical.0), vertical),
                distance: [0, 1, 2, 3].map(|index| gaps[index].get().unwrap_or(0.0) as i64),
                ..anchor.clone()
            }
        });
        let size = (width.get(), height.get());
        session.edit(|editor| {
            editor.change(ferroui_word_model::edit::Action::Object, |editor| {
                // A new floating object gets its place among the others first.
                if old.is_none() && new.is_some() {
                    let wrap = new.as_ref().map(|new| (new.wrap.clone(), new.behind_text));
                    editor.set_object_wrap(&at, wrap);
                }
                editor.change_drawing(&at, |drawing| {
                    let order = drawing.anchor.as_ref().map(|anchor| anchor.order);
                    let new = new.clone().map(|mut new| {
                        new.order = order.unwrap_or(new.order);
                        if width.is_changed() {
                            new.relative_width = None;
                        }
                        if height.is_changed() {
                            new.relative_height = None;
                        }
                        new
                    });
                    if new.as_ref() != drawing.anchor.as_deref() {
                        drawing.set_anchor(new.as_ref());
                    }
                    if let (Some(width), Some(height)) = size {
                        if (width as i64, height as i64) != (drawing.width, drawing.height) {
                            drawing.set_size(width as i64, height as i64);
                        }
                    }
                    if let Some(rotation) = rotation.changed() {
                        drawing.set_rotation(rotation);
                    }
                    if let Some(keeps) = keeps.changed() {
                        drawing.set_keeps_ratio(keeps);
                    }
                });
            });
        });
        true
    })
}

pub(super) fn open_text(form: &Rc<Form>) -> bool {
    let Some((at, drawing)) = selected(form) else {
        return false;
    };
    let session = form.session.clone();
    let text = form.line(Some(&drawing.description)).tall(120.0);
    let decorative = form.check("Mark as decorative", Some(drawing.is_decorative()));
    let view = wide(
        column([
            super::form::text(
                "How would you describe this object and its context to someone who cannot see it?",
            ),
            text.view(),
            decorative.view(),
        ]),
        400.0,
    );
    let (own, field) = (decorative.clone(), text.clone());
    form.on_change(move || field.enable(!own.is_on()));
    form.show("Alt Text", view, DialogButtons::default(), move || {
        let is_decorative = decorative.is_on();
        let text = if is_decorative {
            String::new()
        } else {
            text.get()
        };
        session.edit(|editor| {
            editor.change(ferroui_word_model::edit::Action::Object, |editor| {
                editor.describe_object(&at, text.trim());
                if decorative.changed().is_some() {
                    editor.change_drawing(&at, |drawing| {
                        drawing.set_decorative(is_decorative);
                    });
                }
            });
        });
        true
    })
}

/// How much of a color shows, from 0 to 1.
fn opacity_of(color: &DrawingColor) -> f64 {
    let changes = color.transforms.iter().rev();
    let alpha = changes
        .filter(|change| change.kind == TransformKind::Alpha)
        .map(|change| f64::from(change.value) / 100_000.0)
        .next();
    alpha.unwrap_or(1.0)
}

fn with_opacity(mut color: DrawingColor, opacity: f64) -> DrawingColor {
    color
        .transforms
        .retain(|change| change.kind != TransformKind::Alpha);
    if opacity >= 1.0 {
        return color;
    }
    color.with(TransformKind::Alpha, (opacity * 100_000.0).round() as i32)
}

/// A color of a drawing for the palette, and the other way round.
fn swatch(form: &Rc<Form>, color: Option<&DrawingColor>) -> Swatch {
    let color = color.and_then(PaletteColor::from_drawing);
    let color = color.map(|color| form.colors.to_model(color));
    form.color(color, None, None)
}

pub(crate) fn to_drawing(form: &Form, swatch: &Swatch) -> Option<DrawingColor> {
    match swatch.get()? {
        Picked::Color(color) => form.colors.to_palette(&color).to_drawing(),
        Picked::None => None,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum FillKind {
    Style,
    None,
    Solid,
    Gradient,
    Other,
}

#[derive(Clone, Copy, PartialEq)]
enum LineKind {
    Style,
    None,
    Solid,
}

pub(super) fn open_format(form: &Rc<Form>) -> bool {
    let Some((at, drawing)) = selected(form) else {
        return false;
    };
    let Some(props) = drawing.part("spPr") else {
        // Groups and the shapes of older programs have only a place and a size.
        return open_layout(form);
    };
    let session = form.session.clone();
    let is_picture = drawing.picture_resource().is_some();

    // ----- Fill -----
    let fill = Fill::find(props);
    let fill_kind = match &fill {
        None => FillKind::Style,
        Some(Fill::None) => FillKind::None,
        Some(Fill::Solid(_)) => FillKind::Solid,
        Some(Fill::Gradient(_)) => FillKind::Gradient,
        Some(_) => FillKind::Other,
    };
    let mut kinds = vec![
        (FillKind::Style, "Automatic"),
        (FillKind::None, "No fill"),
        (FillKind::Solid, "Solid fill"),
        (FillKind::Gradient, "Gradient fill"),
    ];
    if fill_kind == FillKind::Other {
        kinds.push((FillKind::Other, "Picture or pattern"));
    }
    let fill_choice = form.choice(&kinds, Some(&fill_kind));
    let colors: [Option<DrawingColor>; 2] = match &fill {
        Some(Fill::Solid(color)) => [Some(color.clone()), None],
        Some(Fill::Gradient(gradient)) => [
            gradient.stops.first().map(|stop| stop.color.clone()),
            gradient.stops.last().map(|stop| stop.color.clone()),
        ],
        _ => [None, None],
    };
    let fill_one = swatch(form, colors[0].as_ref());
    let fill_two = swatch(form, colors[1].as_ref());
    let opacity = colors[0].as_ref().map_or(1.0, opacity_of);
    let clear = form.number(
        Unit::percent(0, 100),
        Some(((1.0 - opacity) * 100.0).round()),
        None,
    );
    let angle = form.number(
        Unit {
            suffix: "\u{B0}",
            step: 15.0,
            ..Unit::count(0, 359)
        },
        Some(90.0),
        None,
    );

    // ----- Line -----
    let line = props.child(Ns::A, "ln").map(Line::read);
    let line_kind = match line.as_ref().and_then(|line| line.fill.as_ref()) {
        None => LineKind::Style,
        Some(Fill::None) => LineKind::None,
        Some(_) => LineKind::Solid,
    };
    let line_choice = form.choice(
        &[
            (LineKind::Style, "Automatic"),
            (LineKind::None, "No line"),
            (LineKind::Solid, "Solid line"),
        ],
        Some(&line_kind),
    );
    let line_color = match line.as_ref().and_then(|line| line.fill.as_ref()) {
        Some(Fill::Solid(color)) => swatch(form, Some(color)),
        _ => swatch(form, None),
    };
    let line_width = form.number(
        Unit::points(12_700.0, 0.25, 0.0, 1584.0),
        line.as_ref()
            .and_then(|line| line.width)
            .map(|width| width as f64),
        None,
    );
    let dash_now = match line.as_ref().and_then(|line| line.dash.as_ref()) {
        Some(LineDash::Preset(kind)) => *kind,
        _ => DashKind::Solid,
    };
    let dashes = [
        (DashKind::Solid, "Solid"),
        (DashKind::SystemDot, "Round dots"),
        (DashKind::SystemDash, "Square dots"),
        (DashKind::Dash, "Dashes"),
        (DashKind::DashDot, "Dash and dot"),
        (DashKind::LongDash, "Long dashes"),
        (DashKind::LongDashDot, "Long dash and dot"),
        (DashKind::LongDashDotDot, "Long dash and two dots"),
    ];
    let dash = form.picture_choice(
        dashes.map(|(kind, name)| (kind, name.to_owned())).to_vec(),
        Some(&dash_now),
        |kind, context, area| {
            let y = (area.y + area.height / 2.0).floor() + 0.5;
            let pattern = kind.pattern();
            let mut x = area.x;
            let mut index = 0;
            while x < area.right() {
                let length = match pattern.get(index % pattern.len().max(1)) {
                    Some(length) => length * 2.0,
                    None => area.width,
                };
                if index % 2 == 0 {
                    let end = (x + length).min(area.right());
                    context.draw_line(
                        &crate::canvas::pen(0xFF70_7070, 2.0),
                        ferroui_base::Point::new(x, y),
                        ferroui_base::Point::new(end, y),
                    );
                }
                x += length.max(0.5);
                index += 1;
            }
        },
    );
    let ends = [
        (ArrowKind::None, "None"),
        (ArrowKind::Triangle, "Arrow"),
        (ArrowKind::Arrow, "Open arrow"),
        (ArrowKind::Stealth, "Stealth arrow"),
        (ArrowKind::Diamond, "Diamond"),
        (ArrowKind::Oval, "Oval"),
    ];
    let end_of = |end: Option<LineEnd>| end.map_or(ArrowKind::None, |end| end.kind);
    let head = form.choice(
        &ends,
        Some(&end_of(line.as_ref().and_then(|line| line.head))),
    );
    let tail = form.choice(
        &ends,
        Some(&end_of(line.as_ref().and_then(|line| line.tail))),
    );
    let is_open = drawing.is_line();

    // ----- Shadow -----
    let effects = Effects::find(props).unwrap_or_default();
    let shadow_now = effects.outer_shadow.as_deref().cloned();
    let has_shadow = form.check("Shadow", Some(shadow_now.is_some()));
    let usual = OuterShadow::new(DrawingColor::rgb(0), 50_800, 38_100, 2_700_000);
    let shadow = shadow_now.clone().unwrap_or(usual);
    let shadow_color = swatch(form, Some(&shadow.color));
    let points = |value: i64| {
        form.number(
            Unit::points(12_700.0, 1.0, 0.0, 200.0),
            Some(value as f64),
            None,
        )
    };
    let blur = points(shadow.blur);
    let distance = points(shadow.distance);
    let direction = form.number(
        Unit {
            per: 60_000.0,
            suffix: "\u{B0}",
            step: 15.0,
            ..Unit::count(0, 359 * 60_000)
        },
        Some(f64::from(shadow.direction)),
        None,
    );
    let soft = points(effects.soft_edge.unwrap_or(0));

    // ----- Picture -----
    let crop = drawing.crop();
    let crops = crop.map(|part| {
        form.number(
            Unit {
                per: 1000.0,
                ..Unit::percent(-100_000, 100_000)
            },
            Some(f64::from(part)),
            None,
        )
    });
    let (bright_now, contrast_now) = drawing.brightness();
    let level = Unit {
        per: 1000.0,
        step: 5.0,
        ..Unit::percent(-100_000, 100_000)
    };
    let bright = form.number(level, Some(f64::from(bright_now)), None);
    let contrast = form.number(level, Some(f64::from(contrast_now)), None);

    // ----- Text -----
    let body = drawing.part("bodyPr").cloned();
    let inset = |name: &str, usual: i64| {
        let value = body
            .as_ref()
            .and_then(|body| body.attr(name)?.parse::<i64>().ok());
        form.number(
            form.emus(0.0, 22.0),
            Some(value.unwrap_or(usual) as f64),
            None,
        )
    };
    let insets = [
        inset("lIns", 91_440),
        inset("tIns", 45_720),
        inset("rIns", 91_440),
        inset("bIns", 45_720),
    ];
    let attr = |name: &str| {
        body.as_ref()
            .and_then(|body| body.attr(name))
            .map(str::to_owned)
    };
    let text_at = form.choice(
        &[("t", "Top"), ("ctr", "Middle"), ("b", "Bottom")],
        Some(&match attr("anchor").as_deref() {
            Some("ctr") => "ctr",
            Some("b") => "b",
            _ => "t",
        }),
    );
    let text_turn = form.choice(
        &[
            ("horz", "Horizontal"),
            ("vert", "Rotate all text 90\u{B0}"),
            ("vert270", "Rotate all text 270\u{B0}"),
        ],
        Some(&match attr("vert").as_deref() {
            Some("vert" | "eaVert") => "vert",
            Some("vert270") => "vert270",
            _ => "horz",
        }),
    );
    let fits = form.check(
        "Resize shape to fit text",
        Some(
            body.as_ref()
                .is_some_and(|body| body.child(Ns::A, "spAutoFit").is_some()),
        ),
    );
    let wraps = form.check(
        "Wrap text in shape",
        Some(attr("wrap").as_deref() != Some("none")),
    );

    let fill_page = column([
        heading("Fill"),
        above("Fill", fill_choice.view()),
        grid(
            "*,*",
            [
                above("Color", fill_one.view()),
                above("Second color", fill_two.view()),
                above("Transparency", clear.view()),
                above("Angle", angle.view()),
            ],
        ),
        heading("Line"),
        grid(
            "*,*",
            [
                above("Line", line_choice.view()),
                above("Color", line_color.view()),
                above("Width", line_width.view()),
                above("Dash type", dash.view()),
            ],
        ),
        if is_open {
            grid(
                "*,*",
                [
                    above("Begin arrow", head.view()),
                    above("End arrow", tail.view()),
                ],
            )
        } else {
            nothing()
        },
    ]);
    let effect_page = column([
        has_shadow.view(),
        grid(
            "*,*",
            [
                above("Color", shadow_color.view()),
                above("Blur", blur.view()),
                above("Distance", distance.view()),
                above("Angle", direction.view()),
            ],
        ),
        heading("Soft edges"),
        grid("*,*", [above("Size", soft.view()), nothing()]),
    ]);
    let mut pages: Vec<(&str, View)> = vec![("Fill & Line", fill_page), ("Effects", effect_page)];
    if is_picture {
        pages.push((
            "Picture",
            column([
                heading("Picture corrections"),
                grid(
                    "*,*",
                    [
                        above("Brightness", bright.view()),
                        above("Contrast", contrast.view()),
                    ],
                ),
                heading("Crop"),
                grid(
                    "*,*",
                    [
                        above("Left", crops[0].view()),
                        above("Right", crops[2].view()),
                        above("Top", crops[1].view()),
                        above("Bottom", crops[3].view()),
                    ],
                ),
            ]),
        ));
    } else if body.is_some() {
        pages.push((
            "Text Box",
            column([
                grid(
                    "*,*",
                    [
                        above("Vertical alignment", text_at.view()),
                        above("Text direction", text_turn.view()),
                    ],
                ),
                fits.view(),
                wraps.view(),
                heading("Internal margins"),
                grid(
                    "*,*",
                    [
                        above("Left", insets[0].view()),
                        above("Right", insets[2].view()),
                        above("Top", insets[1].view()),
                        above("Bottom", insets[3].view()),
                    ],
                ),
            ]),
        ));
    }
    let view = wide(tabs(pages).upcast(), 440.0);
    {
        let (fill_choice, fill_one, fill_two) =
            (fill_choice.clone(), fill_one.clone(), fill_two.clone());
        let (clear, angle) = (clear.clone(), angle.clone());
        let (line_choice, line_color, line_width) =
            (line_choice.clone(), line_color.clone(), line_width.clone());
        let has_shadow = has_shadow.clone();
        let shadow_fields = [blur.clone(), distance.clone(), direction.clone()];
        let shadow_color = shadow_color.clone();
        form.on_change(move || {
            // A color that is chosen asks for a fill.
            if fill_one.changed().is_some()
                && fill_choice.changed().is_none()
                && matches!(fill_choice.get(), Some(FillKind::Style | FillKind::None))
            {
                fill_choice.set(Some(&FillKind::Solid));
            }
            if line_color.changed().is_some()
                && line_choice.changed().is_none()
                && line_choice.get() != Some(LineKind::Solid)
            {
                line_choice.set(Some(&LineKind::Solid));
            }
            let kind = fill_choice.get();
            let is_filled = matches!(kind, Some(FillKind::Solid | FillKind::Gradient));
            fill_two.enable(kind == Some(FillKind::Gradient));
            angle.enable(kind == Some(FillKind::Gradient));
            clear.enable(is_filled);
            line_width.enable(line_choice.get() != Some(LineKind::None));
            shadow_color.enable(has_shadow.is_on());
            for field in &shadow_fields {
                field.enable(has_shadow.is_on());
            }
        });
    }
    let title = if is_picture {
        "Format Picture"
    } else {
        "Format Shape"
    };
    let weak = Rc::downgrade(form);
    form.show(title, view, DialogButtons::default(), move || {
        let Some(form) = weak.upgrade() else {
            return true;
        };
        let accent = || DrawingColor::scheme(SchemeColor::Slot(SchemeSlot::Accent1));
        let new_fill = (fill_choice.changed().is_some()
            || fill_one.changed().is_some()
            || fill_two.changed().is_some()
            || clear.is_changed()
            || angle.is_changed())
        .then(|| {
            let opacity = 1.0 - clear.get().unwrap_or(0.0) / 100.0;
            let one = to_drawing(&form, &fill_one).unwrap_or_else(accent);
            let one = with_opacity(one, opacity);
            match fill_choice.get() {
                Some(FillKind::None) => Some(Fill::None),
                Some(FillKind::Solid) => Some(Fill::Solid(one)),
                Some(FillKind::Gradient) => {
                    let white = || DrawingColor::rgb(0xFF_FFFF);
                    let two = to_drawing(&form, &fill_two).unwrap_or_else(white);
                    let angle = angle.get().unwrap_or(90.0);
                    Some(Fill::Gradient(Box::new(GradientFill::linear(
                        angle,
                        [one, with_opacity(two, opacity)],
                    ))))
                }
                Some(FillKind::Other) => fill.clone(),
                _ => None,
            }
        });
        let new_line = (line_choice.changed().is_some()
            || line_color.changed().is_some()
            || line_width.is_changed()
            || dash.changed().is_some()
            || head.changed().is_some()
            || tail.changed().is_some())
        .then(|| {
            let mut new = line.clone().unwrap_or_default();
            match line_choice.get() {
                Some(LineKind::None) => return Line::none(),
                Some(LineKind::Solid) => {
                    let black = || DrawingColor::rgb(0);
                    let color = to_drawing(&form, &line_color).unwrap_or_else(black);
                    new.fill = Some(Fill::Solid(color));
                }
                _ => new.fill = None,
            }
            if let Some(width) = line_width.changed() {
                new.width = Some(i64::from(width));
            }
            if let Some(kind) = dash.changed() {
                new.dash = Some(LineDash::Preset(kind));
            }
            if let Some(kind) = head.changed() {
                new.head = Some(LineEnd::new(kind));
            }
            if let Some(kind) = tail.changed() {
                new.tail = Some(LineEnd::new(kind));
            }
            new
        });
        let is_shaded = has_shadow.changed().is_some()
            || soft.is_changed()
            || (has_shadow.is_on()
                && (shadow_color.changed().is_some()
                    || blur.is_changed()
                    || distance.is_changed()
                    || direction.is_changed()));
        let new_effects = is_shaded.then(|| {
            let mut new = effects.clone();
            new.outer_shadow = has_shadow.is_on().then(|| {
                let mut shadow = shadow.clone();
                if let Some(color) = shadow_color.changed().and(to_drawing(&form, &shadow_color)) {
                    shadow.color = with_opacity(color, opacity_of(&shadow.color));
                }
                shadow.blur = blur.get().unwrap_or(0.0) as i64;
                shadow.distance = distance.get().unwrap_or(0.0) as i64;
                shadow.direction = direction.whole().unwrap_or(0);
                Box::new(shadow)
            });
            let edge = soft.get().unwrap_or(0.0) as i64;
            new.soft_edge = (edge > 0).then_some(edge);
            new
        });
        let crop = crops
            .iter()
            .any(super::form::Number::is_changed)
            .then(|| [0, 1, 2, 3].map(|index| crops[index].whole().unwrap_or(0)));
        let levels = (bright.is_changed() || contrast.is_changed())
            .then(|| (bright.whole().unwrap_or(0), contrast.whole().unwrap_or(0)));
        session.edit(|editor| {
            editor.change_drawing(&at, |drawing| {
                if let Some(fill) = &new_fill {
                    drawing.set_look(&FILLS, fill.as_ref().map(Fill::write));
                }
                if let Some(line) = &new_line {
                    drawing.set_look(&["ln"], Some(line.write("ln")));
                }
                if let Some(effects) = &new_effects {
                    drawing.set_look(&Effects::ELEMENTS, Some(effects.write()));
                }
                if let Some(crop) = crop {
                    drawing.set_crop(crop);
                }
                if let Some((brightness, contrast)) = levels {
                    drawing.set_brightness(brightness, contrast);
                }
                drawing.edit_part("bodyPr", |body| {
                    let names = ["lIns", "tIns", "rIns", "bIns"];
                    for (name, field) in names.into_iter().zip(&insets) {
                        if let Some(value) = field.changed() {
                            body.set_attr(Ns::NONE, name, value.to_string());
                        }
                    }
                    if let Some(at) = text_at.changed() {
                        body.set_attr(Ns::NONE, "anchor", at);
                    }
                    if let Some(turn) = text_turn.changed() {
                        body.set_attr(Ns::NONE, "vert", turn);
                    }
                    if let Some(on) = wraps.changed() {
                        body.set_attr(Ns::NONE, "wrap", if on { "square" } else { "none" });
                    }
                    if let Some(on) = fits.changed() {
                        body.children.retain(|node| {
                            !matches!(node, ferroui_openxml::xml::Node::Element(child)
                                if matches!(&*child.local, "spAutoFit" | "noAutofit" | "normAutofit"))
                        });
                        let name = if on { "spAutoFit" } else { "noAutofit" };
                        body.push(Element::new(Ns::A, name));
                    }
                });
            })
        });
        true
    })
}
