//! The panes to find and replace text and formatting, and to go to a place by its number.

use super::{flat_button, Pane};
use crate::describe::{describe_paragraph, describe_run};
use crate::dialogs::form::{above, column, grid, heading, row, text, Form, Line, View};
use crate::dialogs::search::{ask_font, ask_paragraph};
use crate::menus::Entry;
use crate::session::WordSession;
use crate::word_editor::WordEditor;
use ferroui_base::input::{InputElement, Key, KeyEventArgs, KeyModifiers};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::TextWrapping;
use ferroui_base::{Point, Ref, Thickness, WeakRef};
use ferroui_controls::{Button, Control, ScrollViewer, TextBlock};
use ferroui_word_model::edit::{PlaceKind, Replacement, Search};
use ferroui_word_model::{ParagraphProps, RunProps, Str, StyleKind};
use std::cell::RefCell;
use std::rc::Rc;

/// The codes of what cannot be typed.
const SPECIAL: [(&str, &str); 22] = [
    ("Paragraph Mark", "^p"),
    ("Tab Character", "^t"),
    ("Any Character", "^?"),
    ("Any Digit", "^#"),
    ("Any Letter", "^$"),
    ("White Space", "^w"),
    ("Manual Line Break", "^l"),
    ("Manual Page Break", "^m"),
    ("Column Break", "^n"),
    ("Section Break", "^b"),
    ("Footnote or Endnote Mark", "^f"),
    ("Comment Mark", "^a"),
    ("Field", "^d"),
    ("Graphic", "^g"),
    ("Nonbreaking Space", "^s"),
    ("Nonbreaking Hyphen", "^~"),
    ("Optional Hyphen", "^-"),
    ("Em Dash", "^+"),
    ("En Dash", "^="),
    ("Section Character", "^%"),
    ("Paragraph Character", "^v"),
    ("Caret Character", "^^"),
];

const SPECIAL_NEW: [(&str, &str); 14] = [
    ("Found Text", "^&"),
    ("Clipboard Contents", "^c"),
    ("Paragraph Mark", "^p"),
    ("Tab Character", "^t"),
    ("Manual Line Break", "^l"),
    ("Manual Page Break", "^m"),
    ("Column Break", "^n"),
    ("Nonbreaking Space", "^s"),
    ("Nonbreaking Hyphen", "^~"),
    ("Optional Hyphen", "^-"),
    ("Em Dash", "^+"),
    ("En Dash", "^="),
    ("Section Character", "^%"),
    ("Caret Character", "^^"),
];

/// Characters of patterns.
const PATTERNS: [(&str, &str); 9] = [
    ("Any Character", "?"),
    ("Any Number of Characters", "*"),
    ("One of These Characters", "[]"),
    ("None of These Characters", "[!]"),
    ("Beginning of a Word", "<"),
    ("End of a Word", ">"),
    ("One or More Times", "@"),
    ("A Number of Times", "{1,}"),
    ("A Group", "()"),
];

/// The formatting that belongs to one of the two texts.
#[derive(Clone, Default)]
struct Looks {
    run: RunProps,
    paragraph: ParagraphProps,
}

impl Looks {
    fn words(&self, form: &Form) -> String {
        let mut words = form.session.ask(|editor| {
            let mut words = Vec::new();
            for style in [&self.paragraph.style, &self.run.style]
                .into_iter()
                .flatten()
            {
                let name = editor.document().styles.get(style);
                let name = name.map_or_else(|| style.clone(), |style| style.name.clone());
                words.push(format!("Style: {name}"));
            }
            words.extend(describe_run(&self.run, editor.resolver()));
            words
        });
        words.extend(describe_paragraph(&self.paragraph, form.metric));
        words.join(", ")
    }
}

/// A text with its formatting and the buttons for both.
struct Side {
    line: Line,
    looks: RefCell<Looks>,
    note: Ref<TextBlock>,
    codes: &'static [(&'static str, &'static str)],
    is_new: bool,
}

impl Side {
    fn show(&self, form: &Form) {
        let words = self.looks.borrow().words(form);
        self.note.set_is_visible(!words.is_empty());
        self.note.set_text(Some(&format!("Format: {words}")));
    }
}

fn small(text: &str) -> Ref<TextBlock> {
    let note = TextBlock::new();
    note.set_text(Some(text));
    note.set_text_wrapping(TextWrapping::Wrap);
    note
}

/// Puts a code where the caret of a field is.
fn insert(line: &Line, code: &str) {
    let text = line.text_box();
    text.set_selected_text(Some(code));
    text.focus();
}

/// The menu below a button of the pane.
fn open_menu(editor: &Ref<WordEditor>, button: &Button, entries: Vec<Entry>) {
    let below = Point::new(0.0, button.bounds().height);
    let at = button.translate_point(below, editor).unwrap_or_default();
    editor.show_menu_over(entries, at);
}

fn entry(name: impl Into<String>, run: impl Fn(&WordEditor) + 'static) -> Entry {
    Entry::Other(name.into(), false, Rc::new(run))
}

type Changed = Rc<dyn Fn()>;

/// What the Format button offers.
fn format_entries(form: &Rc<Form>, side: &Rc<Side>, changed: &Changed) -> Vec<Entry> {
    let session = form.session.clone();
    let owner = form.editor.clone();
    let mut entries = Vec::new();
    let title = match side.is_new {
        true => ["Replace with Font", "Replace with Paragraph"],
        false => ["Find Font", "Find Paragraph"],
    };
    let (own, told, editor, other) = (
        side.clone(),
        changed.clone(),
        owner.clone(),
        session.clone(),
    );
    entries.push(entry("Font\u{2026}", move |_| {
        let Some(editor) = editor.upgrade() else {
            return;
        };
        let start = own.looks.borrow().run.clone();
        let (own, told) = (own.clone(), told.clone());
        ask_font(&editor, &other, &start, title[0], move |run| {
            own.looks.borrow_mut().run = run;
            told();
        });
    }));
    let (own, told, editor, other) = (
        side.clone(),
        changed.clone(),
        owner.clone(),
        session.clone(),
    );
    entries.push(entry("Paragraph\u{2026}", move |_| {
        let Some(editor) = editor.upgrade() else {
            return;
        };
        let start = own.looks.borrow().paragraph.clone();
        let (own, told) = (own.clone(), told.clone());
        ask_paragraph(&editor, &other, &start, title[1], move |props| {
            own.looks.borrow_mut().paragraph = props;
            told();
        });
    }));
    let styles: Vec<(Str, Str, StyleKind)> = session.read(|editor| {
        let styles = editor.document().styles.iter();
        let kinds = [StyleKind::Paragraph, StyleKind::Character];
        let shown = styles.filter(|style| !style.hidden && kinds.contains(&style.kind));
        let shown = shown.map(|style| (style.id.clone(), style.name.clone(), style.kind));
        let mut shown: Vec<_> = shown.collect();
        shown.sort_by_key(|(_, name, _)| name.to_lowercase());
        shown
    });
    let styles = styles.into_iter().map(|(id, name, kind)| {
        let (own, told) = (side.clone(), changed.clone());
        entry(name.to_string(), move |_| {
            let mut looks = own.looks.borrow_mut();
            let is_text = kind == StyleKind::Character;
            looks.run.style = is_text.then(|| id.clone());
            looks.paragraph.style = (!is_text).then(|| id.clone());
            drop(looks);
            told();
        })
    });
    entries.push(Entry::Menu("Style", styles.collect()));
    let marked = [("Highlight", true), ("Not Highlight", false)];
    for (name, is_on) in marked {
        let (own, told) = (side.clone(), changed.clone());
        entries.push(entry(name, move |_| {
            own.looks.borrow_mut().run.highlight = Some(match is_on {
                true => ferroui_word_model::Highlight::Yellow,
                false => ferroui_word_model::Highlight::None,
            });
            told();
        }));
    }
    entries.push(Entry::Line);
    let (own, told) = (side.clone(), changed.clone());
    entries.push(entry("No Formatting", move |_| {
        *own.looks.borrow_mut() = Looks::default();
        told();
    }));
    entries
}

pub(super) fn fill(pane: &Rc<Pane>) {
    let form = &pane.form;
    let session = form.session.clone();
    let known = session.search();
    let known: Search = known.map(|known| (*known).clone()).unwrap_or_default();
    let selected = session.read(|editor| {
        let range = editor.selection().range();
        let text = editor.document().text_of(&range);
        (!text.is_empty() && !text.contains('\n') && text.len() < 200).then_some(text)
    });
    let text_now = selected.unwrap_or_else(|| known.text.clone());
    let side = |line: Line, codes: &'static [_], is_new: bool, looks: Looks| {
        Rc::new(Side {
            line,
            looks: RefCell::new(looks),
            note: small(""),
            codes,
            is_new,
        })
    };
    let find = side(
        form.line(Some(&text_now)),
        &SPECIAL,
        false,
        Looks {
            run: known.run.clone(),
            paragraph: known.paragraph.clone(),
        },
    );
    let with = side(form.line(None), &SPECIAL_NEW, true, Looks::default());
    pane.set_focus(find.line.view());

    let options = [
        ("Match case", known.match_case),
        ("Find whole words only", known.whole_words),
        ("Use wildcards", known.wildcards),
        ("Sounds like (English)", known.sounds_like),
        ("Find all word forms (English)", known.word_forms),
        ("Match prefix", known.prefix),
        ("Match suffix", known.suffix),
        ("Ignore punctuation characters", known.ignore_punctuation),
        ("Ignore white-space characters", known.ignore_space),
    ];
    let options = options.map(|(name, is_on)| form.check(name, Some(is_on)));

    let changed: Changed = {
        let weak = Rc::downgrade(form);
        Rc::new(move || {
            if let Some(form) = weak.upgrade() {
                form.quietly(|| {});
            }
        })
    };
    let weak = Rc::downgrade(form);
    let side_view = |name: &str, side: &Rc<Side>| {
        let buttons = ["Format \u{25BE}", "Special \u{25BE}"].map(|sign| {
            let button = flat_button(sign, sign.trim_end_matches(['\u{25BE}', ' ']));
            button.set_padding(Thickness::new(6.0, 2.0, 6.0, 2.0));
            button
        });
        let [format, special] = &buttons;
        let (own, told, weak_form) = (side.clone(), changed.clone(), weak.clone());
        let shown: WeakRef<Button> = format.downgrade();
        format.click(move |_, _| {
            let Some((form, button)) = weak_form.upgrade().zip(shown.upgrade()) else {
                return;
            };
            if let Some(editor) = form.editor.upgrade() {
                open_menu(&editor, &button, format_entries(&form, &own, &told));
            }
        });
        let (own, weak_form, patterns) = (side.clone(), weak.clone(), options[2].clone());
        let shown = special.downgrade();
        special.click(move |_, _| {
            let Some((form, button)) = weak_form.upgrade().zip(shown.upgrade()) else {
                return;
            };
            let Some(editor) = form.editor.upgrade() else {
                return;
            };
            let code = |(name, code): &(&'static str, &'static str)| {
                let (own, code) = (own.clone(), *code);
                entry(*name, move |_| insert(&own.line, code))
            };
            let mut entries: Vec<Entry> = own.codes.iter().map(code).collect();
            if patterns.is_on() && !own.is_new {
                entries.push(Entry::Line);
                entries.extend(PATTERNS.iter().map(code));
            }
            open_menu(&editor, &button, entries);
        });
        let [format, special] = buttons;
        column([
            above(name, side.line.view()),
            side.note.clone().upcast(),
            row([format.upcast(), special.upcast()]),
        ])
    };
    let find_view = side_view("Find what", &find);
    let with_view = side_view("Replace with", &with);

    let status = small("");
    status.set_margin(Thickness::new(0.0, 4.0, 0.0, 0.0));
    let make_search = {
        let (find, options) = (find.clone(), options.clone());
        Rc::new(move || {
            let looks = find.looks.borrow().clone();
            let is_on = |index: usize| options[index].is_on();
            Search {
                text: find.line.get(),
                match_case: is_on(0),
                whole_words: is_on(1),
                wildcards: is_on(2),
                sounds_like: is_on(3),
                word_forms: is_on(4),
                prefix: is_on(5),
                suffix: is_on(6),
                ignore_punctuation: is_on(7),
                ignore_space: is_on(8),
                hidden: false,
                run: looks.run,
                paragraph: looks.paragraph,
            }
        })
    };
    let make_new = {
        let (with, session) = (with.clone(), session.clone());
        Rc::new(move || {
            let looks = with.looks.borrow().clone();
            Replacement {
                text: with.line.get(),
                run: looks.run,
                paragraph: looks.paragraph,
                clipboard: session.clip().map(|clip| (*clip).clone()),
            }
        })
    };

    let show = {
        let (weak, session) = (form.editor.clone(), session.clone());
        move || {
            if let Some(editor) = weak.upgrade() {
                let range = session.read(|editor| editor.selection().range());
                editor.canvas().show_range(&range);
            }
        }
    };
    let step = {
        let (session, search, status, show) = (
            session.clone(),
            make_search.clone(),
            status.clone(),
            show.clone(),
        );
        Rc::new(move |forward: bool| {
            let search = search();
            if search.is_empty() {
                return;
            }
            let found = session.edit(|editor| editor.find(&search, forward));
            status.set_text(Some(&match found {
                Err(error) => format!("Nothing was searched for, because {error}."),
                Ok(None) => "Nothing was found.".to_owned(),
                Ok(Some(found)) => {
                    show();
                    match found.wrapped {
                        true if forward => {
                            "The search began again at the start of the document.".to_owned()
                        }
                        true => "The search began again at the end of the document.".to_owned(),
                        false => String::new(),
                    }
                }
            }));
        })
    };
    let replace = {
        let (session, search, new, status, show) = (
            session.clone(),
            make_search.clone(),
            make_new.clone(),
            status.clone(),
            show.clone(),
        );
        move || {
            let (search, new) = (search(), new());
            if search.is_empty() {
                return;
            }
            let found = session.edit(|editor| editor.replace(&search, &new, true));
            status.set_text(Some(&match found {
                Err(error) => format!("Nothing was replaced, because {error}."),
                Ok(None) => "Nothing more was found.".to_owned(),
                Ok(Some(_)) => {
                    show();
                    String::new()
                }
            }));
        }
    };
    let replace_all = {
        let (session, search, new, status) = (
            session.clone(),
            make_search.clone(),
            make_new,
            status.clone(),
        );
        move |is_selection: bool| {
            let (search, new) = (search(), new());
            if search.is_empty() {
                return;
            }
            let range = session.read(|editor| editor.selection().range());
            let within = Some(&range).filter(|range| is_selection && !range.is_empty());
            let count = session.edit(|editor| editor.replace_all(&search, &new, within));
            status.set_text(Some(&match count {
                Err(error) => format!("Nothing was replaced, because {error}."),
                Ok(0) => "Nothing was found.".to_owned(),
                Ok(1) => "1 replacement was made.".to_owned(),
                Ok(count) => format!("{count} replacements were made."),
            }));
        }
    };
    let (next, previous) = (step.clone(), step.clone());
    let all = replace_all.clone();
    let buttons = grid(
        "*,*",
        [
            stretched(form.button("Find Next", move || next(true))),
            stretched(form.button("Find Previous", move || previous(false))),
            stretched(form.button("Replace", replace)),
            stretched(form.button("Replace All", move || all(false))),
        ],
    );
    let selected = form.button("Replace All in Selection", move || replace_all(true));
    let buttons = column([buttons, stretched(selected)]);
    for (line, forward) in [(&find.line, true), (&with.line, true)] {
        let step = step.clone();
        line.view().add_handler_with(
            InputElement::key_down_event(),
            move |_, e: &KeyEventArgs| {
                if e.key == Key::Enter {
                    let is_back = e.key_modifiers.contains(KeyModifiers::SHIFT);
                    step(forward != is_back);
                    e.set_handled(true);
                }
            },
            RoutingStrategies::TUNNEL,
            false,
        );
    }

    let content = column(
        [find_view, with_view, buttons, status.clone().upcast()]
            .into_iter()
            .chain([heading("Search options")])
            .chain(options.iter().map(|option| {
                let view = option.view();
                view.set_min_height(22.0);
                view
            })),
    );
    pane.fill(scrolling(content));

    let weak = Rc::downgrade(form);
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        // What patterns have no use for.
        let is_pattern = options[2].is_on();
        let by_words = options[3].is_on() || options[4].is_on();
        options[2].enable(!by_words);
        for index in [0, 1, 3, 4, 5, 6, 7, 8] {
            options[index].enable(!is_pattern);
        }
        find.show(&form);
        with.show(&form);
        status.set_text(None);
        form.session.set_search(Some(make_search()));
    });
}

fn stretched(button: Ref<Button>) -> View {
    button.set_horizontal_alignment(HorizontalAlignment::Stretch);
    button.upcast()
}

/// The content of a pane that scrolls when it is too high.
pub(super) fn scrolling(content: View) -> View {
    let viewer = ScrollViewer::new();
    content.set_margin(Thickness::new(12.0, 4.0, 14.0, 12.0));
    content.set_vertical_alignment(VerticalAlignment::Top);
    viewer.set_content(Some(Control::boxed(&content)));
    viewer.upcast()
}

/// What the document can be searched for by a number.
#[derive(Clone, Copy, PartialEq)]
enum Goal {
    Page,
    Bookmark,
    Place(PlaceKind),
}

const GOALS: [(Goal, &str); 11] = [
    (Goal::Page, "Page"),
    (Goal::Place(PlaceKind::Section), "Section"),
    (Goal::Bookmark, "Bookmark"),
    (Goal::Place(PlaceKind::Heading), "Heading"),
    (Goal::Place(PlaceKind::Comment), "Comment"),
    (Goal::Place(PlaceKind::Footnote), "Footnote"),
    (Goal::Place(PlaceKind::Endnote), "Endnote"),
    (Goal::Place(PlaceKind::Field), "Field"),
    (Goal::Place(PlaceKind::Table), "Table"),
    (Goal::Place(PlaceKind::Graphic), "Graphic"),
    (Goal::Place(PlaceKind::Equation), "Equation"),
];

/// The pane to go to a page, a table or another thing by its number.
pub(super) fn fill_go_to(pane: &Rc<Pane>) {
    let form = &pane.form;
    let session = form.session.clone();
    let names: Vec<String> = GOALS.iter().map(|(_, name)| (*name).to_owned()).collect();
    let goals = form.list(&names, Some(0), 190.0);
    let number = form.line(None);
    pane.set_focus(number.view());
    let bookmarks: Vec<(Str, String)> = session.read(|editor| {
        let all = editor.document().bookmarks().into_iter();
        let all = all.filter(|bookmark| !bookmark.name.starts_with('_'));
        all.map(|bookmark| (bookmark.name.clone(), bookmark.name.to_string()))
            .collect()
    });
    let options: Vec<(Str, &str)> = bookmarks
        .iter()
        .map(|(id, name)| (id.clone(), name.as_str()))
        .collect();
    let bookmark = form.choice(&options, options.first().map(|(id, _)| id));
    let number_view = above("Number", number.view());
    let bookmark_view = above("Bookmark", bookmark.view());
    let hint = text("With + or \u{2212} before it, the number counts from where the caret is.");
    let status = small("");
    let goal_of = {
        let goals = goals.clone();
        move || goals.get().map_or(Goal::Page, |index| GOALS[index].0)
    };

    let (owner, note) = (form.editor.clone(), status.clone());
    let goal = goal_of.clone();
    let go: Rc<dyn Fn(Option<i64>, bool)> = Rc::new(move |number, is_relative| {
        let Some(editor) = owner.upgrade() else {
            return;
        };
        let is_there = go_to(&editor, &session, goal(), number, is_relative, || {
            bookmark.get()
        });
        note.set_text(Some(match is_there {
            true => "",
            false => "There is no such place.",
        }));
    });
    let accept: Rc<dyn Fn()> = {
        let (go, number) = (go.clone(), number.clone());
        Rc::new(move || {
            let text = number.get().replace('\u{2212}', "-");
            let text = text.trim();
            let value: Option<i64> = text.trim_start_matches('+').parse().ok();
            match value {
                None if text.is_empty() => go(Some(1), true),
                value => go(value, text.starts_with(['+', '-'])),
            }
        })
    };
    let own = accept.clone();
    number.view().add_handler_with(
        InputElement::key_down_event(),
        move |_, e: &KeyEventArgs| {
            if e.key == Key::Enter {
                own();
                e.set_handled(true);
            }
        },
        RoutingStrategies::TUNNEL,
        false,
    );
    let (next, previous) = (go.clone(), go);
    let buttons = grid(
        "*,*",
        [
            stretched(form.button("Previous", move || previous(Some(-1), true))),
            stretched(form.button("Next", move || next(Some(1), true))),
            stretched(form.button("Go To", move || accept())),
        ],
    );
    let content = column([
        above("Go to what", goals.view()),
        number_view.clone(),
        bookmark_view.clone(),
        buttons,
        status.clone().upcast(),
        hint.clone(),
    ]);
    pane.fill(scrolling(content));
    form.on_change(move || {
        let is_bookmark = goal_of() == Goal::Bookmark;
        number_view.set_is_visible(!is_bookmark);
        hint.set_is_visible(!is_bookmark);
        bookmark_view.set_is_visible(is_bookmark);
        status.set_text(None);
    });
}

fn go_to(
    editor: &WordEditor,
    session: &Rc<WordSession>,
    goal: Goal,
    number: Option<i64>,
    is_relative: bool,
    bookmark: impl FnOnce() -> Option<Str>,
) -> bool {
    let canvas = editor.canvas();
    let is_there = match (goal, number) {
        (Goal::Page, Some(number)) => {
            let here = canvas.focus_page() as i64 + 1;
            let page = if is_relative { here + number } else { number };
            // The last page is only known when all of them are made.
            let count = session.layout(|layout, _| {
                layout.ensure_page(page.max(1) as usize - 1);
                layout.page_count() as i64
            });
            let page = page.clamp(1, count.max(1));
            canvas.go_to_page(page as usize - 1);
            return !is_relative || page != here;
        }
        (Goal::Bookmark, _) => {
            bookmark().is_some_and(|name| session.edit(|editor| editor.go_to_bookmark(&name)))
        }
        (Goal::Place(kind), Some(number)) => session.edit(|editor| match is_relative {
            true => {
                let mut is_there = false;
                for _ in 0..number.unsigned_abs() {
                    if !editor.go_to_place(kind, number > 0) {
                        break;
                    }
                    is_there = true;
                }
                is_there
            }
            false => {
                usize::try_from(number - 1).is_ok_and(|number| editor.go_to_numbered(kind, number))
            }
        }),
        _ => false,
    };
    if is_there {
        let range = session.read(|editor| editor.selection().range());
        canvas.show_range(&range);
    }
    is_there
}
