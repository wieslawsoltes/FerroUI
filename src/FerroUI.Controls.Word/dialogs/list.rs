//! Lists: bullets, numbers and their levels.

use super::form::{above, column, grid, heading, nothing, wide, Form};
use super::measure::Unit;
use super::page::FORMATS;
use super::preview::Preview;
use super::DialogButtons;
use ferroui_controls_office::{Tile, TileGallery};
use ferroui_word_model::edit::{Editor, Selection};
use ferroui_word_model::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// The bullets that the gallery has: the text with its font.
pub(crate) const BULLETS: [(&str, Option<&str>); 16] = [
    ("\u{F0B7}", Some("Symbol")),
    ("o", Some("Courier New")),
    ("\u{F0A7}", Some("Wingdings")),
    ("\u{F076}", Some("Wingdings")),
    ("\u{F0D8}", Some("Wingdings")),
    ("\u{F0FC}", Some("Wingdings")),
    ("\u{F0A8}", Some("Wingdings")),
    ("\u{2013}", None),
    ("\u{2014}", None),
    ("\u{2022}", None),
    ("\u{25E6}", None),
    ("\u{25AA}", None),
    ("\u{25AB}", None),
    ("\u{2192}", None),
    ("\u{2605}", None),
    ("*", None),
];

/// A picture of a list with three lines.
pub(crate) fn list_tile(name: &str, heads: [String; 3], font: Option<&'static str>) -> Tile {
    Tile::new(name, move |context, area| {
        let step = area.height / 3.0;
        for (index, head) in heads.iter().enumerate() {
            let top = area.y + step * index as f64;
            let place = ferroui_base::Rect::new(area.x + 2.0, top, area.width * 0.45, step);
            crate::canvas::draw_symbol(context, head, font, place);
            let y = (top + step / 2.0).floor() + 0.5;
            let from = ferroui_base::Point::new(area.x + area.width * 0.55, y);
            let to = ferroui_base::Point::new(area.right() - 3.0, y);
            context.draw_line(&crate::canvas::pen(0xFFB0_B0B0, 2.0), from, to);
        }
    })
}

/// The list at the caret as the dialogs change it: its definition and the level.
fn current(editor: &mut Editor) -> Option<(AbstractList, u8)> {
    let (list, level) = editor.format().list.flatten()?;
    let document = editor.document();
    let numbering = &document.numbering;
    let definition = numbering.definition_of(numbering.list(list)?, &document.styles)?;
    Some(((**definition).clone(), level))
}

/// Shows three paragraphs of a list, or one of each level.
fn show_list(preview: &Preview, form: &Form, list: &AbstractList, level: u8, all: bool) {
    let count = if all { 9 } else { 3 };
    let lines = vec![
        (
            "\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}",
            true
        );
        count
    ];
    let mut editor = preview.editor(&form.session, &lines);
    let document = editor.document();
    let (start, end) = (
        document.start_of(StoryId::BODY),
        document.end_of(StoryId::BODY),
    );
    editor.select(Selection::new(start, end));
    editor.format_paragraphs(&ParagraphProps {
        before: Some(0),
        after: Some(0),
        line: Some(240),
        line_rule: Some(LineRule::Auto),
        ..ParagraphProps::default()
    });
    let mut list = list.clone();
    for level in &mut list.levels {
        // The styles of the levels would number other paragraphs.
        level.style = None;
    }
    (list.style_link, list.number_style_link) = (None, None);
    editor.toggle_list(&list);
    if all {
        for index in 0..count {
            super::preview::select_paragraph(&mut editor, index);
            editor.set_level(index as u8);
        }
    } else {
        editor.set_level(level);
    }
    preview.show(editor.document());
}

pub(super) fn open_bullet(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let known = session.ask(current);
    let (list, level) = known
        .clone()
        .unwrap_or_else(|| (AbstractList::usual_bullets(), 0));
    let now = list.levels[usize::from(level)].clone();
    let font_now = now.run.font_ascii.as_ref().and_then(|font| match font {
        FontRef::Name(name) => Some(name.to_string()),
        FontRef::Theme(_) => None,
    });
    let chosen: Rc<RefCell<(String, Option<String>)>> =
        Rc::new(RefCell::new(if now.format == NumberFormat::Bullet {
            (now.text.to_string(), font_now)
        } else {
            (BULLETS[0].0.into(), BULLETS[0].1.map(str::to_owned))
        }));
    let gallery = TileGallery::new();
    gallery.set_tile_size(36.0, 36.0);
    gallery.set_columns(8);
    let tiles = BULLETS.iter().map(|(text, font)| {
        Tile::new(
            format!("Bullet {:04X}", text.chars().next().map_or(0, u32::from)),
            move |context, area| crate::canvas::draw_symbol(context, text, *font, area),
        )
    });
    gallery.set_tiles(tiles.collect());
    let code = form.line(Some(""));
    let color = form.color(
        Some(now.run.color.unwrap_or(Color::Auto)),
        Some([0, 0, 0]),
        None,
    );
    let align = form.choice(
        &[
            (Justification::Start, "Left"),
            (Justification::Center, "Centered"),
            (Justification::End, "Right"),
        ],
        Some(&now.justification),
    );
    let (own, weak, field) = (chosen.clone(), Rc::downgrade(form), code.clone());
    let tiles = gallery.downgrade();
    gallery
        .picked(move |index| {
            let (text, font) = BULLETS[index];
            *own.borrow_mut() = (text.into(), font.map(str::to_owned));
            if let Some(gallery) = tiles.upgrade() {
                gallery.set_selected(Some(index));
            }
            field.set("");
            if let Some(form) = weak.upgrade() {
                form.quietly(|| {});
            }
        })
        .detach();
    let preview = Preview::sized(&session, 300.0, 84.0);
    let view = wide(
        column([
            heading("Bullet character"),
            gallery.upcast(),
            grid(
                "*,*,*",
                [
                    above("Other", code.view()),
                    above("Color", color.view()),
                    above("Alignment", align.view()),
                ],
            ),
            heading("Preview"),
            preview.clone().upcast(),
        ]),
        330.0,
    );
    let made = {
        let (chosen, color, align) = (chosen.clone(), color.clone(), align.clone());
        move || {
            let (text, font) = chosen.borrow().clone();
            let mut level = now.clone();
            (level.format, level.text) = (NumberFormat::Bullet, text.into());
            level.picture = None;
            let run = Arc::make_mut(&mut level.run);
            match font {
                Some(font) => {
                    run.set_font(&font);
                    run.font_east_asia = None;
                    run.font_hint = Some(FontHint::Default);
                }
                None => {
                    run.font_ascii = None;
                    run.font_high_ansi = None;
                    run.font_complex = None;
                }
            }
            if let Some(color) = color.changed() {
                run.color = match color {
                    super::form::Picked::Color(Color::Auto) | super::form::Picked::None => None,
                    super::form::Picked::Color(color) => Some(color),
                };
            }
            level.justification = align.get().unwrap_or(Justification::Start);
            level
        }
    };
    let (weak, own, field) = (Rc::downgrade(form), made.clone(), code.clone());
    let base = list.clone();
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        if let Some(char) = field.get().trim().chars().next() {
            *chosen.borrow_mut() = (char.to_string(), None);
        }
        let mut list = base.clone();
        list.levels[usize::from(level)] = own();
        show_list(&preview, &form, &list, level, false);
    });
    form.show(
        "Define New Bullet",
        view,
        DialogButtons::default(),
        move || {
            let new = made();
            session.edit(|editor| {
                if known.is_some() {
                    editor.change_list(|list, level| list.levels[usize::from(level)] = new)
                } else {
                    let mut list = list.clone();
                    list.levels[0] = new;
                    editor.toggle_list(&list)
                }
            });
            true
        },
    )
}

/// A level of numbers, in a dialog of its own or with all the others.
pub(super) fn open_levels(form: &Rc<Form>, all: bool) -> bool {
    let session = form.session.clone();
    let known = session.ask(current);
    let (list, level) = known.clone().unwrap_or_else(|| {
        let list = if all {
            AbstractList::outline(ferroui_word_model::edit::Outline::Decimal)
        } else {
            AbstractList::numbers(NumberFormat::Decimal, "%1.")
        };
        (list, 0)
    });
    let draft = Rc::new(RefCell::new(list));
    let at = Rc::new(Cell::new(usize::from(level)));
    let now = draft.borrow().levels[at.get()].clone();
    let which: Vec<String> = (1..=9).map(|level| level.to_string()).collect();
    let which = form.list(&which, Some(at.get()), 210.0);
    let mut formats: Vec<(NumberFormat, &str)> = FORMATS.to_vec();
    formats.push((NumberFormat::None, "(none)"));
    formats.push((NumberFormat::Bullet, "Bullet"));
    let format = form.choice(&formats, Some(&now.format));
    // %1 stands for the number of level 1, and so on.
    let text = form.line(Some(&now.text));
    let align = form.choice(
        &[
            (Justification::Start, "Left"),
            (Justification::Center, "Centered"),
            (Justification::End, "Right"),
        ],
        Some(&now.justification),
    );
    let start = form.number(Unit::count(0, 32_767), Some(f64::from(now.start)), None);
    let unit = form.twips(-22.0, 22.0);
    let indent = |level: &Level| {
        let start = level.paragraph.indent_start.unwrap_or(0);
        let first = level.paragraph.first_line.unwrap_or(0);
        (f64::from(start + first), f64::from(start))
    };
    let number_at = form.number(unit, Some(indent(&now).0), None);
    let text_at = form.number(unit, Some(indent(&now).1), None);
    let suffix = form.choice(
        &[
            (LevelSuffix::Tab, "Tab character"),
            (LevelSuffix::Space, "Space"),
            (LevelSuffix::Nothing, "Nothing"),
        ],
        Some(&now.suffix),
    );
    let styles: Vec<(Option<Str>, String)> = session.read(|editor| {
        let all = editor.document().styles.iter();
        let mut all: Vec<_> = all
            .filter(|style| style.kind == StyleKind::Paragraph && !style.hidden)
            .map(|style| (Some(style.id.clone()), style.name.to_string()))
            .collect();
        all.sort_by_key(|(_, name)| name.to_lowercase());
        all.insert(0, (None, "(no style)".into()));
        all
    });
    let styles: Vec<(Option<Str>, &str)> = styles
        .iter()
        .map(|(id, name)| (id.clone(), name.as_str()))
        .collect();
    let style = form.choice(&styles, Some(&now.style));
    let legal = form.check("Legal style numbering", Some(now.legal));
    let preview = Preview::sized(&session, 330.0, if all { 210.0 } else { 84.0 });

    let number_fields = grid(
        "*,*",
        [
            above("Number style", format.view()),
            above("Format (%1: number of level 1)", text.view()),
            above("Start at", start.view()),
            above("Number alignment", align.view()),
        ],
    );
    let view = if all {
        column([
            grid(
                "90,340",
                [
                    above("Level", which.view()),
                    above("Preview", preview.clone().upcast()),
                ],
            ),
            heading("Number format"),
            number_fields,
            grid(
                "*,*",
                [
                    above("Number at", number_at.view()),
                    above("Text indent at", text_at.view()),
                    above("Follow number with", suffix.view()),
                    above("Link level to style", style.view()),
                ],
            ),
            legal.view(),
        ])
    } else {
        column([
            number_fields,
            grid(
                "*,*",
                [
                    above("Number at", number_at.view()),
                    above("Text indent at", text_at.view()),
                    above("Follow number with", suffix.view()),
                    nothing(),
                ],
            ),
            heading("Preview"),
            preview.clone().upcast(),
        ])
    };
    let view = wide(view, 440.0);
    let weak = Rc::downgrade(form);
    let own = draft.clone();
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        let chosen = which.get().unwrap_or(at.get());
        if all && chosen != at.get() {
            at.set(chosen);
            let level = own.borrow().levels[chosen].clone();
            format.set(Some(&level.format));
            text.set(&level.text);
            align.set(Some(&level.justification));
            start.set(Some(f64::from(level.start)));
            number_at.set(Some(indent(&level).0));
            text_at.set(Some(indent(&level).1));
            suffix.set(Some(&level.suffix));
            style.set(Some(&level.style));
            legal.set(level.legal);
        } else {
            let mut list = own.borrow_mut();
            let level = &mut list.levels[at.get()];
            level.format = format.get().unwrap_or(level.format);
            level.text = text.get().as_str().into();
            level.justification = align.get().unwrap_or(level.justification);
            level.start = start.whole().unwrap_or(1);
            level.suffix = suffix.get().unwrap_or(level.suffix);
            level.style = style.get().flatten();
            level.legal = legal.is_on();
            let (number, text) = (number_at.whole(), text_at.whole());
            if let (Some(number), Some(text)) = (number, text) {
                let props = Arc::make_mut(&mut level.paragraph);
                props.indent_start = Some(text);
                props.first_line = Some(number - text);
            }
        }
        show_list(&preview, &form, &own.borrow(), level, all);
    });
    let title = if all {
        "Define New Multilevel List"
    } else {
        "Define New Number Format"
    };
    form.show(title, view, DialogButtons::default(), move || {
        let new = draft.borrow().clone();
        session.edit(|editor| {
            editor.change(ferroui_word_model::edit::Action::List, |editor| {
                let linked: Vec<(Str, u8)> = new
                    .levels
                    .iter()
                    .filter_map(|level| Some((level.style.clone()?, level.level)))
                    .collect();
                if known.is_some() {
                    editor.change_list(|list, _| list.levels.clone_from(&new.levels));
                } else {
                    editor.toggle_list(&new);
                }
                editor.link_list_styles(&linked);
            });
        });
        true
    })
}

pub(super) fn open_start(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    if session.ask(current).is_none() {
        return false;
    }
    let how = form.radio(
        &[
            (true, "Start new list"),
            (false, "Continue from previous list"),
        ],
        Some(&true),
    );
    let value = form.number(Unit::count(0, 32_767), Some(1.0), None);
    let view = column([
        how.view(0),
        how.view(1),
        above("Set value to", value.view()),
    ]);
    let (own, number) = (how.clone(), value.clone());
    form.on_change(move || number.enable(own.is(&true)));
    form.show(
        "Set Numbering Value",
        view,
        DialogButtons::default(),
        move || {
            session.edit(|editor| {
                if how.is(&true) {
                    editor.restart_list(value.whole().unwrap_or(1))
                } else {
                    editor.continue_list()
                }
            });
            true
        },
    )
}
