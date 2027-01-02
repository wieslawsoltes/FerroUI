//! Pictures and shapes: their place, size and look, and what they show in words.

use super::form::{above, column, grid, heading, nothing, row, tabs, wide, Form};
use super::measure::Unit;
use super::DialogButtons;
use ferroui_word_model::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

/// The selected drawing and its place in the text. In a group it is the one that is selected in
/// it.
fn selected(form: &Form) -> Option<(Position, Drawing)> {
    form.session
        .read(|editor| Some((editor.selected_object()?, editor.selected_drawing()?)))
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
    // Text goes around a group, and not around what is in it.
    let old = session.read(|editor| editor.document().drawing_at(&at)?.anchor.clone());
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
            (None, "Exactly at"),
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
            (None, "Exactly at"),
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
                });
                editor.change_chosen(&at, |drawing| {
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
                    editor.change_chosen(&at, |drawing| {
                        drawing.set_decorative(is_decorative);
                    });
                }
            });
        });
        true
    })
}
