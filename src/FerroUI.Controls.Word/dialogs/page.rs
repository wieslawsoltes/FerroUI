//! The paper: its size, margins and columns, numbers of lines and pages, and what is behind the
//! text.

use super::form::{above, column, grid, heading, nothing, row, tabs, Choice, Form, Number, View};
use super::measure::Unit;
use super::preview::{filled_page, Preview};
use super::DialogButtons;
use crate::commands::WordCommand;
use ferroui_word_model::edit::{Editor, SectionScope, Watermark};
use ferroui_word_model::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

/// The sizes of paper with their names, in twips, and the numbers that printers know them by.
pub(crate) const PAPERS: [(&str, i32, i32, i32); 14] = [
    ("Letter", 12_240, 15_840, 1),
    ("Legal", 12_240, 20_160, 5),
    ("Tabloid", 15_840, 24_480, 3),
    ("Statement", 7_920, 12_240, 6),
    ("Executive", 10_440, 15_120, 7),
    ("A3", 16_838, 23_811, 8),
    ("A4", 11_906, 16_838, 9),
    ("A5", 8_391, 11_906, 11),
    ("A6", 5_953, 8_391, 70),
    ("B4 (JIS)", 14_570, 20_636, 12),
    ("B5 (JIS)", 10_318, 14_570, 13),
    ("Envelope #10", 5_940, 13_680, 20),
    ("Envelope DL", 6_236, 12_472, 27),
    ("Envelope C5", 9_184, 12_983, 28),
];

/// The index of the paper that a page has, whichever way it lies.
pub(crate) fn paper_of(size: &PageSize) -> Option<usize> {
    let (short, long) = (size.width.min(size.height), size.width.max(size.height));
    PAPERS
        .iter()
        .position(|(_, width, height, _)| (width - short).abs() < 20 && (height - long).abs() < 20)
}

fn scopes(form: &Rc<Form>) -> Choice<SectionScope> {
    let (sections, in_text) = form.session.read(|editor| {
        let selection = editor.selection();
        (
            editor.document().sections().len(),
            selection.range().start.story == StoryId::BODY,
        )
    });
    let mut options = Vec::new();
    if sections > 1 {
        options.push((SectionScope::Selected, "This section"));
    }
    if in_text {
        options.push((SectionScope::FromHere, "This point forward"));
    }
    options.push((SectionScope::Document, "Whole document"));
    let usual = options[0].0;
    let usual = if sections > 1 {
        usual
    } else {
        SectionScope::Document
    };
    form.choice(&options, Some(&usual))
}

/// Changes a page for a preview as it would be changed in the document.
fn preview_page(form: &Form, preview: &Preview, change: &mut dyn FnMut(&mut SectionProps)) {
    let document = form.session.read(|editor| editor.document().empty_like());
    let base = form.session.read(Editor::section_format);
    let mut editor = Editor::new(document);
    filled_page(&mut editor);
    editor.change_page(SectionScope::Document, &mut |section| {
        *section = SectionProps {
            headers: None,
            change: None,
            ..base.clone()
        };
        if section.page_size.is_none() || section.margins.is_none() {
            let usual = SectionProps::letter();
            section.page_size = section.page_size.or(usual.page_size);
            section.margins = section.margins.or(usual.margins);
        }
        change(section);
    });
    preview.show_page(editor.document());
}

pub(super) fn open(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let format = session.read(Editor::section_format);
    let (size, margins) = (format.size(), format.page_margins());
    let (mirrors, folds, even) = session.read(|editor| {
        let settings = &editor.document().settings;
        (
            settings.flag("mirrorMargins"),
            settings.flag("bookFoldPrinting"),
            settings.flag("evenAndOddHeaders"),
        )
    });
    let unit = form.twips(0.0, 22.0);
    let signed = form.twips(-22.0, 22.0);
    let has = format.margins.is_some();
    let margin = |unit: Unit, value: i32| form.number(unit, has.then_some(f64::from(value)), None);
    let (top, bottom) = (margin(signed, margins.top), margin(signed, margins.bottom));
    let (left, right) = (margin(unit, margins.left), margin(unit, margins.right));
    let gutter = margin(unit, margins.gutter);
    let (header, footer) = (margin(unit, margins.header), margin(unit, margins.footer));
    let side = form.choice(
        &[(false, "Left"), (true, "Right")],
        Some(&format.right_gutter.unwrap_or(false)),
    );
    let landscape = form.radio(
        &[(false, "Portrait"), (true, "Landscape")],
        format
            .page_size
            .map(|size| size.width > size.height)
            .as_ref(),
    );
    #[derive(Clone, Copy, PartialEq)]
    enum Pages {
        Normal,
        Mirror,
        Book,
    }
    let pages = form.choice(
        &[
            (Pages::Normal, "Normal"),
            (Pages::Mirror, "Mirror margins"),
            (Pages::Book, "Book fold"),
        ],
        Some(match (folds, mirrors) {
            (true, _) => &Pages::Book,
            (_, true) => &Pages::Mirror,
            _ => &Pages::Normal,
        }),
    );
    let mut papers: Vec<(usize, &str)> = PAPERS
        .iter()
        .enumerate()
        .map(|(index, (name, ..))| (index, *name))
        .collect();
    papers.push((PAPERS.len(), "Custom size"));
    let known = format
        .page_size
        .map(|size| paper_of(&size).unwrap_or(PAPERS.len()));
    let paper = form.choice(&papers, known.as_ref());
    let sheet = form.twips(0.1, 22.0);
    let has_size = format.page_size.is_some();
    let width = form.number(sheet, has_size.then_some(f64::from(size.width)), None);
    let height = form.number(sheet, has_size.then_some(f64::from(size.height)), None);
    let start = form.choice(
        &[
            (SectionStart::NextPage, "New page"),
            (SectionStart::Continuous, "Continuous"),
            (SectionStart::NextColumn, "New column"),
            (SectionStart::EvenPage, "Even page"),
            (SectionStart::OddPage, "Odd page"),
        ],
        Some(&format.start.unwrap_or(SectionStart::NextPage)),
    );
    let odd_even = form.check("Different odd and even", Some(even));
    let first_page = form.check(
        "Different first page",
        Some(format.title_page.unwrap_or(false)),
    );
    let vertical = form.choice(
        &[
            (VerticalAlign::Top, "Top"),
            (VerticalAlign::Center, "Center"),
            (VerticalAlign::Both, "Justified"),
            (VerticalAlign::Bottom, "Bottom"),
        ],
        Some(&format.vertical_align.unwrap_or(VerticalAlign::Top)),
    );
    let suppress = form.check(
        "Suppress endnotes",
        Some(format.no_endnotes.unwrap_or(false)),
    );
    let right_to_left = form.choice(
        &[(false, "Left-to-right"), (true, "Right-to-left")],
        Some(&format.right_to_left.unwrap_or(false)),
    );
    let direction = form.choice(
        &[
            (0, "Horizontal"),
            (1, "From top to bottom"),
            (3, "From bottom to top"),
        ],
        Some(&format.text_direction.map_or(0, TextDirection::turns)),
    );
    let scope = scopes(form);
    let preview = Preview::sized(&session, 180.0, 220.0);

    let margin_page = column([
        grid(
            "*,*",
            [
                above("Top", top.view()),
                above("Bottom", bottom.view()),
                above("Left", left.view()),
                above("Right", right.view()),
                above("Gutter", gutter.view()),
                above("Gutter position", side.view()),
            ],
        ),
        heading("Orientation"),
        row(landscape.views()),
        above("Multiple pages", pages.view()),
    ]);
    let paper_page = column([
        above("Paper size", paper.view()),
        grid(
            "*,*",
            [above("Width", width.view()), above("Height", height.view())],
        ),
    ]);
    let weak = Rc::downgrade(form);
    let go = move |command: WordCommand| {
        let weak = weak.clone();
        move || {
            if let Some(form) = weak.upgrade() {
                form.go_on_with(command);
            }
        }
    };
    let layout_page = column([
        grid(
            "*,*",
            [
                above("Section start", start.view()),
                above("Section direction", right_to_left.view()),
                above("Header from edge", header.view()),
                above("Footer from edge", footer.view()),
                above("Vertical alignment", vertical.view()),
                above("Text direction", direction.view()),
            ],
        ),
        odd_even.view(),
        first_page.view(),
        suppress.view(),
        row([
            form.button("Line Numbers\u{2026}", go(WordCommand::LineNumbersDialog))
                .upcast(),
            form.button("Borders\u{2026}", go(WordCommand::PageBordersDialog))
                .upcast(),
        ]),
    ]);
    let fields = tabs(vec![
        ("Margins", margin_page),
        ("Paper", paper_page),
        ("Layout", layout_page),
    ]);
    let view = grid(
        "360,190",
        [
            fields.upcast(),
            column([
                heading("Preview"),
                preview.clone().upcast(),
                above("Apply to", scope.view()),
            ]),
        ],
    );

    let apply = {
        let numbers = [
            top.clone(),
            bottom.clone(),
            left.clone(),
            right.clone(),
            header.clone(),
            footer.clone(),
            gutter.clone(),
        ];
        let (width, height) = (width.clone(), height.clone());
        let (start, vertical, side) = (start.clone(), vertical.clone(), side.clone());
        let direction = direction.clone();
        Rc::new(move |section: &mut SectionProps| {
            let mut margins = section.page_margins();
            let places = [
                &mut margins.top,
                &mut margins.bottom,
                &mut margins.left,
                &mut margins.right,
                &mut margins.header,
                &mut margins.footer,
                &mut margins.gutter,
            ];
            let mut is_other = false;
            for (number, place) in numbers.iter().zip(places) {
                if let Some(value) = number.changed() {
                    (*place, is_other) = (value, true);
                }
            }
            if is_other {
                section.margins = Some(margins);
            }
            if width.is_changed() || height.is_changed() {
                let old = section.size();
                let new = PageSize {
                    width: width.whole().unwrap_or(old.width),
                    height: height.whole().unwrap_or(old.height),
                    ..old
                };
                section.page_size = Some(PageSize {
                    landscape: new.width > new.height,
                    code: paper_of(&new).map(|paper| PAPERS[paper].3),
                    ..new
                });
            }
            let usual = |value: Option<bool>| value.filter(|value| *value);
            if let Some(start) = start.changed() {
                section.start = Some(start);
            }
            if let Some(align) = vertical.changed() {
                section.vertical_align = Some(align);
            }
            if let Some(turns) = direction.changed() {
                section.text_direction = match turns {
                    1 => Some(TextDirection::TbRl),
                    3 => Some(TextDirection::BtLr),
                    _ => None,
                };
            }
            if let Some(side) = side.changed() {
                section.right_gutter = usual(Some(side));
            }
            if let Some(on) = first_page.changed() {
                section.title_page = usual(Some(on));
            }
            if let Some(on) = suppress.changed() {
                section.no_endnotes = usual(Some(on));
            }
            if let Some(on) = right_to_left.changed() {
                section.right_to_left = usual(Some(on));
            }
        })
    };
    let weak = Rc::downgrade(form);
    let show = apply.clone();
    let (sides, paper_field) = (landscape.clone(), paper.clone());
    let margins = [top.clone(), right.clone(), bottom.clone(), left.clone()];
    let last = Cell::new((landscape.get(), paper.get()));
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        let (old_side, old_paper) = last.get();
        let (side, kind) = (sides.get(), paper_field.get());
        if side != old_side && old_side.is_some() {
            // The paper turns, and the margins with it.
            let (wide, high) = (width.get(), height.get());
            width.set(high);
            height.set(wide);
            let [top, right, bottom, left] = &margins;
            let old = [top.get(), right.get(), bottom.get(), left.get()];
            let turned = match side {
                Some(true) => [old[3], old[0], old[1], old[2]],
                _ => [old[1], old[2], old[3], old[0]],
            };
            for (number, value) in margins.iter().zip(turned) {
                number.set(value.map(f64::abs));
            }
        } else if kind != old_paper {
            if let Some((_, short, long, _)) = kind.and_then(|kind| PAPERS.get(kind)) {
                let (short, long) = (f64::from(*short), f64::from(*long));
                let is_wide = side == Some(true);
                width.set(Some(if is_wide { long } else { short }));
                height.set(Some(if is_wide { short } else { long }));
            }
        } else if let (Some(width), Some(height)) = (width.whole(), height.whole()) {
            let size = PageSize {
                width,
                height,
                landscape: false,
                code: None,
            };
            paper_field.set(Some(&paper_of(&size).unwrap_or(PAPERS.len())));
            sides.set(&(width > height));
        }
        last.set((sides.get(), paper_field.get()));
        preview_page(&form, &preview, &mut |section| show(section));
    });
    form.show("Page Setup", view, DialogButtons::default(), move || {
        session.edit(|editor| {
            editor.change(ferroui_word_model::edit::Action::Section, |editor| {
                editor.change_page(scope.get().unwrap_or_default(), &mut |section| {
                    apply(section)
                });
                if let Some(on) = odd_even.changed() {
                    editor.set_even_headers(on);
                }
                if let Some(pages) = pages.changed() {
                    editor.change_settings(|settings| {
                        settings.set_flag("mirrorMargins", pages == Pages::Mirror);
                        settings.set_flag("bookFoldPrinting", pages == Pages::Book);
                    });
                }
            });
        });
        true
    })
}

/// The columns a dialog can set apart from each other.
const COLUMNS: usize = 6;

pub(super) fn open_columns(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let format = session.read(Editor::section_format);
    let (size, margins) = (format.size(), format.page_margins());
    let room = (size.width - margins.left - margins.right - margins.gutter).max(720);
    let now = format.columns.clone().unwrap_or_default();
    let count = form.number(Unit::count(1, 45), Some(f64::from(now.count.max(1))), None);
    let line = form.check("Line between", Some(now.separator));
    let equal = form.check("Equal column width", Some(now.widths.is_empty()));
    let scope = scopes(form);
    let unit = form.twips(0.1, 22.0);
    let even = move |count: i32, space: i32| (room - space * (count - 1)) / count.max(1);
    let widths: Vec<(Number, Number)> = (0..COLUMNS)
        .map(|index| {
            let (width, space) = now
                .widths
                .get(index)
                .copied()
                .unwrap_or((even(i32::from(now.count.max(1)), now.space), now.space));
            (
                form.number(unit, Some(f64::from(width)), None),
                form.number(form.twips(0.0, 22.0), Some(f64::from(space)), None),
            )
        })
        .collect();
    let preview = Preview::sized(&session, 180.0, 220.0);
    let mut cells = vec![
        super::form::text("Column"),
        super::form::text("Width"),
        super::form::text("Spacing"),
    ];
    let mut rows: Vec<[View; 3]> = Vec::new();
    for (index, (width, space)) in widths.iter().enumerate() {
        let line = [
            super::form::text(&format!("{}", index + 1)),
            width.view(),
            space.view(),
        ];
        rows.push(line.clone());
        cells.extend(line);
    }
    // What is usual is a click away.
    let (own, same) = (count.clone(), equal.clone());
    let presets = [("One", 1.0), ("Two", 2.0), ("Three", 3.0)].map(|(name, columns)| {
        let (own, same, weak) = (own.clone(), same.clone(), Rc::downgrade(form));
        let button = form.button(name, move || {
            if let Some(form) = weak.upgrade() {
                form.quietly(|| {
                    own.set(Some(columns));
                    same.set(true);
                });
            }
        });
        button.upcast()
    });
    let (own, same, parts) = (count.clone(), equal.clone(), widths.clone());
    let sided = [("Left", false), ("Right", true)].map(|(name, is_right)| {
        let (own, same, parts, weak) = (
            own.clone(),
            same.clone(),
            parts.clone(),
            Rc::downgrade(form),
        );
        let button = form.button(name, move || {
            let Some(form) = weak.upgrade() else { return };
            form.quietly(|| {
                own.set(Some(2.0));
                same.set(false);
                let narrow = f64::from((room - 720) / 3);
                let wide = f64::from(room - 720) - narrow;
                let order = if is_right {
                    [wide, narrow]
                } else {
                    [narrow, wide]
                };
                for ((width, space), value) in parts.iter().zip(order) {
                    width.set(Some(value));
                    space.set(Some(720.0));
                }
            });
        });
        button.upcast()
    });
    let fields = column([
        heading("Presets"),
        row(presets.into_iter().chain(sided)),
        grid("*,*", [above("Number of columns", count.view()), nothing()]),
        row([line.view(), equal.view()]),
        heading("Width and spacing"),
        grid("60,*,*", cells),
    ]);
    let view = grid(
        "370,190",
        [
            fields,
            column([
                heading("Preview"),
                preview.clone().upcast(),
                above("Apply to", scope.view()),
            ]),
        ],
    );
    let columns = {
        let (count, line, equal, widths) =
            (count.clone(), line.clone(), equal.clone(), widths.clone());
        Rc::new(move || {
            let number = count.whole().unwrap_or(1).clamp(1, 45) as usize;
            let space = widths[0].1.whole().unwrap_or(720);
            let is_equal = equal.is_on() || number > COLUMNS || number == 1;
            let apart = widths.iter().take(number).enumerate().map(|(index, one)| {
                let behind = if index + 1 < number {
                    one.1.whole().unwrap_or(0)
                } else {
                    0
                };
                (one.0.whole().unwrap_or(720), behind)
            });
            Columns {
                count: number as u16,
                space,
                separator: line.is_on(),
                widths: if is_equal {
                    Vec::new()
                } else {
                    apart.collect()
                },
            }
        })
    };
    let weak = Rc::downgrade(form);
    let own = columns.clone();
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        let now = own();
        let number = usize::from(now.count);
        let is_equal = now.widths.is_empty();
        for (index, ((width, space), line)) in widths.iter().zip(&rows).enumerate() {
            let is_shown = index < number.min(COLUMNS) && (index == 0 || !is_equal);
            for view in line {
                view.set_is_visible(is_shown);
            }
            space.enable(number > 1 && index + 1 < number);
            width.enable(!is_equal);
            if is_equal {
                let each = even(i32::from(now.count), now.space);
                width.set(Some(f64::from(each.max(144))));
                space.set(Some(f64::from(now.space)));
            }
        }
        equal.enable(number <= COLUMNS);
        preview_page(&form, &preview, &mut |section| {
            section.columns = Some(now.clone());
        });
    });
    form.show("Columns", view, DialogButtons::default(), move || {
        let over = SectionProps {
            columns: Some(columns()),
            ..SectionProps::default()
        };
        session.edit(|editor| editor.format_sections(&over, scope.get().unwrap_or_default()));
        true
    })
}

pub(super) fn open_line_numbers(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let now = session.read(Editor::section_format).line_numbers;
    let on = form.check("Add line numbering", Some(now.is_some()));
    let values = now.unwrap_or(LineNumbers {
        every: 1,
        start: 1,
        distance: None,
        restart: LineNumberRestart::NewPage,
    });
    let start = form.number(Unit::count(1, 32_767), Some(f64::from(values.start)), None);
    let every = form.number(Unit::count(1, 100), Some(f64::from(values.every)), None);
    let distance = form.number(
        form.twips(0.0, 22.0),
        values.distance.map(f64::from),
        Some("Auto"),
    );
    let distance = if values.distance.is_none() {
        distance.with_word()
    } else {
        distance
    };
    let restart = form.radio(
        &[
            (LineNumberRestart::NewPage, "Restart each page"),
            (LineNumberRestart::NewSection, "Restart each section"),
            (LineNumberRestart::Continuous, "Continuous"),
        ],
        Some(&values.restart),
    );
    let scope = scopes(form);
    let view = column([
        on.view(),
        grid(
            "*,*",
            [
                above("Start at", start.view()),
                above("From text", distance.view()),
                above("Count by", every.view()),
                above("Apply to", scope.view()),
            ],
        ),
        heading("Numbering"),
        column(restart.views()),
    ]);
    let (own, one, two, three, four) = (
        on.clone(),
        start.clone(),
        every.clone(),
        distance.clone(),
        restart.clone(),
    );
    form.on_change(move || {
        let is_on = own.is_on();
        one.enable(is_on);
        two.enable(is_on);
        three.enable(is_on);
        four.enable(is_on);
    });
    form.show("Line Numbers", view, DialogButtons::default(), move || {
        let numbers = on.is_on().then(|| LineNumbers {
            every: every.whole().unwrap_or(1),
            start: start.whole().unwrap_or(1),
            distance: distance.whole(),
            restart: restart.get().unwrap_or(LineNumberRestart::NewPage),
        });
        session.edit(|editor| {
            editor.change_page(scope.get().unwrap_or_default(), &mut |section| {
                section.line_numbers = numbers;
            })
        });
        true
    })
}

/// The formats of numbers that pages, notes and lists offer, with the first numbers.
pub(crate) const FORMATS: [(NumberFormat, &str); 12] = [
    (NumberFormat::Decimal, "1, 2, 3, \u{2026}"),
    (NumberFormat::NumberInDash, "- 1 -, - 2 -, - 3 -, \u{2026}"),
    (NumberFormat::DecimalZero, "01, 02, 03, \u{2026}"),
    (NumberFormat::LowerLetter, "a, b, c, \u{2026}"),
    (NumberFormat::UpperLetter, "A, B, C, \u{2026}"),
    (NumberFormat::LowerRoman, "i, ii, iii, \u{2026}"),
    (NumberFormat::UpperRoman, "I, II, III, \u{2026}"),
    (NumberFormat::Ordinal, "1st, 2nd, 3rd, \u{2026}"),
    (NumberFormat::CardinalText, "One, Two, Three, \u{2026}"),
    (NumberFormat::OrdinalText, "First, Second, Third, \u{2026}"),
    (NumberFormat::Chicago, "*, \u{2020}, \u{2021}, \u{2026}"),
    (
        NumberFormat::DecimalEnclosedCircle,
        "\u{2460}, \u{2461}, \u{2462}, \u{2026}",
    ),
];

pub(super) fn open_page_numbers(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let now = session.read(Editor::section_format).page_numbers;
    let now = now.unwrap_or_default();
    let format = form.choice(&FORMATS, Some(&now.format.unwrap_or(NumberFormat::Decimal)));
    let chapters = form.check("Include chapter number", Some(now.chapter_style.is_some()));
    let levels: Vec<String> = (1..=9).map(|level| format!("Heading {level}")).collect();
    let levels: Vec<(u8, &str)> = (1..=9).zip(levels.iter().map(String::as_str)).collect();
    let level = form.choice(&levels, Some(&now.chapter_style.unwrap_or(1)));
    let separators = [
        ("hyphen", "- (hyphen)"),
        ("period", ". (period)"),
        ("colon", ": (colon)"),
        ("emDash", "\u{2014} (em dash)"),
        ("enDash", "\u{2013} (en dash)"),
    ];
    let separator = form.choice(
        &separators,
        Some(
            &separators
                .iter()
                .map(|(name, _)| *name)
                .find(|name| Some(*name) == now.chapter_separator.as_deref())
                .unwrap_or("hyphen"),
        ),
    );
    let starts = form.radio(
        &[
            (false, "Continue from previous section"),
            (true, "Start at"),
        ],
        Some(&now.start.is_some()),
    );
    let first = form.number(
        Unit::count(0, 32_767),
        Some(f64::from(now.start.unwrap_or(1))),
        None,
    );
    let view = column([
        above("Number format", format.view()),
        chapters.view(),
        grid(
            "*,*",
            [
                above("Chapter starts with style", level.view()),
                above("Use separator", separator.view()),
            ],
        ),
        heading("Page numbering"),
        starts.view(0),
        row([starts.view(1), first.view()]),
    ]);
    let (own, one, two) = (chapters.clone(), level.clone(), separator.clone());
    let (from, number) = (starts.clone(), first.clone());
    form.on_change(move || {
        one.enable(own.is_on());
        two.enable(own.is_on());
        if number.is_changed() {
            from.set(&true);
        }
    });
    form.show(
        "Page Number Format",
        view,
        DialogButtons::default(),
        move || {
            let numbers = PageNumbers {
                format: format
                    .get()
                    .filter(|format| *format != NumberFormat::Decimal),
                start: starts.is(&true).then(|| first.whole()).flatten(),
                chapter_style: chapters.is_on().then(|| level.get()).flatten(),
                chapter_separator: chapters
                    .is_on()
                    .then(|| separator.get())
                    .flatten()
                    .map(Str::from),
            };
            let is_usual = numbers == PageNumbers::default();
            session.edit(|editor| {
                editor.change_page(SectionScope::Selected, &mut |section| {
                    section.page_numbers = (!is_usual).then(|| numbers.clone());
                })
            });
            true
        },
    )
}

pub(super) fn open_watermark(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let now = session.read(Editor::watermark);
    let usual = Watermark::default();
    let on = form.radio(
        &[(false, "No watermark"), (true, "Text watermark")],
        Some(&true),
    );
    let words = [
        "ASAP",
        "CONFIDENTIAL",
        "COPY",
        "DO NOT COPY",
        "DRAFT",
        "ORIGINAL",
        "PERSONAL",
        "SAMPLE",
        "TOP SECRET",
        "URGENT",
    ];
    let text = form.editable(&words, now.as_deref().unwrap_or("CONFIDENTIAL"));
    let font = form.font(Some(&usual.font));
    let color = form.color(Some(Color::Rgb(usual.color)), None, None);
    let pale = form.check("Semitransparent", Some(true));
    let diagonal = form.radio(&[(true, "Diagonal"), (false, "Horizontal")], Some(&true));
    let preview = Preview::sized(&session, 180.0, 230.0);
    let fields = column([
        on.view(0),
        on.view(1),
        above("Text", text.view()),
        above("Font", font.view()),
        row([above("Color", color.view()), pale.view()]),
        heading("Layout"),
        row(diagonal.views()),
    ]);
    let view = grid("300,190", [fields, preview.clone().upcast()]);
    let made = {
        let (on, text, font, color, pale, diagonal) = (
            on.clone(),
            text.clone(),
            font.clone(),
            color.clone(),
            pale.clone(),
            diagonal.clone(),
        );
        let (weak, family) = (Rc::downgrade(form), usual.font.clone());
        Rc::new(move || {
            let words = text.get();
            if !on.is(&true) || words.trim().is_empty() {
                return None;
            }
            let form = weak.upgrade()?;
            let rgb = color
                .color()
                .and_then(|color| form.session.ask(|editor| editor.resolver().rgb(&color)));
            Some(Watermark {
                text: words.trim().to_owned(),
                font: font
                    .changed()
                    .map(|name| name.split(" (").next().unwrap_or_default().to_owned())
                    .unwrap_or_else(|| family.clone()),
                color: rgb.unwrap_or([0xC0; 3]),
                pale: pale.is_on(),
                diagonal: diagonal.is(&true),
            })
        })
    };
    let (weak, own) = (Rc::downgrade(form), made.clone());
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        let document = form.session.read(|editor| editor.document().empty_like());
        let base = form.session.read(Editor::section_format);
        let mut editor = Editor::new(document);
        editor.change_page(SectionScope::Document, &mut |section| {
            section.page_size = Some(base.size());
            section.margins = Some(base.page_margins());
        });
        editor.set_watermark(own().as_ref());
        preview.show_page(editor.document());
    });
    form.show(
        "Printed Watermark",
        view,
        DialogButtons::default(),
        move || {
            session.edit(|editor| editor.set_watermark(made().as_ref()));
            true
        },
    )
}

/// Borders around the pages of a section, as [`PageBorders`] has them.
pub(super) fn page_borders(section: &SectionProps) -> PageBorders {
    section.borders.as_deref().cloned().unwrap_or(PageBorders {
        top: None,
        left: None,
        bottom: None,
        right: None,
        offset_from: BorderOffset::Page,
        display: BorderDisplay::AllPages,
        in_front: true,
    })
}

/// The properties with the borders; nothing of them is left when there is none.
pub(super) fn with_page_borders(section: &mut SectionProps, borders: &PageBorders) {
    let sides = [&borders.top, &borders.left, &borders.bottom, &borders.right];
    let has_any = sides
        .into_iter()
        .any(|side| side.as_ref().is_some_and(Border::is_visible));
    section.borders = has_any.then(|| Arc::new(borders.clone()));
}
