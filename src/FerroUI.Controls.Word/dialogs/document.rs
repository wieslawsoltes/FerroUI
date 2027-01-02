//! The document as a whole: its properties, protection, settings and statistics.

use super::form::{above, column, grid, heading, nothing, tabs, text, wide, Form, View};
use super::measure::Unit;
use super::DialogButtons;
use ferroui_openxml::properties::{CoreProperties, CustomValue};
use ferroui_word_model::edit::{Action, Personal};
use ferroui_word_model::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Two columns of names and values that cannot be changed.
fn facts(rows: impl IntoIterator<Item = (String, String)>) -> View {
    grid(
        "190,*",
        rows.into_iter()
            .flat_map(|(name, value)| [text(&name), text(&value)]),
    )
}

/// A property with a name of its own as text.
fn shown(value: &CustomValue) -> String {
    match value {
        CustomValue::Text(text) | CustomValue::Date(text) => text.clone(),
        CustomValue::Integer(value) => value.to_string(),
        CustomValue::Number(value) => value.to_string(),
        CustomValue::Boolean(true) => "Yes".to_owned(),
        CustomValue::Boolean(false) => "No".to_owned(),
        CustomValue::Other(element) => element.text(),
    }
}

/// A date of the properties in the usual form.
fn date(value: Option<&String>) -> String {
    value.map_or(String::new(), |value| {
        value.trim_end_matches('Z').replace('T', " ")
    })
}

pub(super) fn open_properties(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let (core, extended, custom) = session.read(|editor| {
        let document = editor.document();
        (
            document.core.clone(),
            document.extended.clone(),
            document.custom.clone(),
        )
    });
    let pages = session.printed(|layout, _| {
        layout.finish();
        layout.page_count()
    });
    let counts = session.read(|editor| editor.document().statistics(true));
    let line = |value: &Option<String>| form.line(value.as_deref());
    let title = line(&core.title);
    let subject = line(&core.subject);
    let author = line(&core.creator);
    let manager = line(&extended.get("Manager"));
    let company = line(&extended.get("Company"));
    let category = line(&core.category);
    let keywords = line(&core.keywords);
    let status = line(&core.content_status);
    let comments = line(&core.description).tall(80.0);
    let summary = column([
        above("Title", title.view()),
        grid(
            "*,*",
            [
                above("Subject", subject.view()),
                above("Author", author.view()),
                above("Manager", manager.view()),
                above("Company", company.view()),
                above("Category", category.view()),
                above("Keywords", keywords.view()),
                above("Status", status.view()),
                nothing(),
            ],
        ),
        above("Comments", comments.view()),
    ]);
    let statistics = facts([
        ("Created".into(), date(core.created.as_ref())),
        ("Modified".into(), date(core.modified.as_ref())),
        ("Printed".into(), date(core.last_printed.as_ref())),
        (
            "Last saved by".into(),
            core.last_modified_by.clone().unwrap_or_default(),
        ),
        (
            "Revision number".into(),
            core.revision.clone().unwrap_or_default(),
        ),
        (
            "Total editing time".into(),
            extended
                .get("TotalTime")
                .map_or(String::new(), |time| format!("{time} minutes")),
        ),
        ("Pages".into(), pages.to_string()),
        ("Paragraphs".into(), counts.paragraphs.to_string()),
        ("Words".into(), counts.words.to_string()),
        ("Characters".into(), counts.characters.to_string()),
        (
            "Characters (with spaces)".into(),
            counts.characters_with_spaces.to_string(),
        ),
    ]);

    // ----- Properties with names of their own -----
    let items = Rc::new(RefCell::new(custom.items.clone()));
    let names = |items: &[(String, CustomValue)]| -> Vec<String> {
        items
            .iter()
            .map(|(name, value)| format!("{name}: {}", shown(value)))
            .collect()
    };
    let list = form.list(&names(&items.borrow()), None, 150.0);
    let name = form.line(Some(""));
    let value = form.line(Some(""));
    let (own, view, field, other) = (items.clone(), list.clone(), name.clone(), value.clone());
    let add = form.button("Add", move || {
        let name = field.get().trim().to_owned();
        if name.is_empty() {
            return;
        }
        let mut items = own.borrow_mut();
        items.retain(|(known, _)| *known != name);
        items.push((name, CustomValue::Text(other.get())));
        view.fill(&names(&items), Some(items.len() - 1));
    });
    let (own, view) = (items.clone(), list.clone());
    let delete = form.button("Delete", move || {
        let mut items = own.borrow_mut();
        if let Some(index) = view.get().filter(|index| *index < items.len()) {
            items.remove(index);
            view.fill(&names(&items), None);
        }
    });
    let custom_page = column([
        grid(
            "*,*",
            [above("Name", name.view()), above("Value", value.view())],
        ),
        super::form::row([add.upcast(), delete.upcast()]),
        above("Properties", list.view()),
    ]);
    let view = wide(
        tabs(vec![
            ("Summary", summary),
            ("Statistics", statistics),
            ("Custom", custom_page),
        ])
        .upcast(),
        460.0,
    );
    form.show("Properties", view, DialogButtons::default(), move || {
        let take = |field: &super::form::Line, old: &Option<String>| match field.changed() {
            Some(text) => Some(text).filter(|text| !text.trim().is_empty()),
            None => old.clone(),
        };
        let new = CoreProperties {
            title: take(&title, &core.title),
            subject: take(&subject, &core.subject),
            creator: take(&author, &core.creator),
            category: take(&category, &core.category),
            keywords: take(&keywords, &core.keywords),
            content_status: take(&status, &core.content_status),
            description: take(&comments, &core.description),
            ..core.clone()
        };
        let items = items.borrow().clone();
        session.edit(|editor| {
            editor.change_document(Action::Settings, |document| {
                document.core = new;
                for (name, field) in [("Manager", &manager), ("Company", &company)] {
                    if let Some(text) = field.changed() {
                        document.extended.set(name, text);
                    }
                }
                document.custom.items = items;
            })
        });
        true
    })
}

pub(super) fn open_count(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let pages = session.printed(|layout, _| {
        layout.finish();
        layout.page_count()
    });
    let selected = session.read(|editor| {
        let ranges = editor.selection().ranges(editor.document());
        (!editor.selection().is_caret()).then(|| editor.document().statistics_of(&ranges))
    });
    let notes = form.check("Include textboxes, footnotes and endnotes", Some(true));
    let values: Vec<_> = (0..5).map(|_| ferroui_controls::TextBlock::new()).collect();
    let names = [
        "Words",
        "Characters (no spaces)",
        "Characters (with spaces)",
        "Paragraphs",
        "Lines",
    ];
    let mut cells = vec![
        text("Pages"),
        text(&if selected.is_some() {
            String::from("\u{2014}")
        } else {
            pages.to_string()
        }),
    ];
    for (name, value) in names.iter().zip(&values) {
        cells.extend([text(name), value.clone().upcast()]);
    }
    notes.enable(selected.is_none());
    let view = wide(column([grid("*,90", cells), notes.view()]), 370.0);
    let (own, known) = (notes.clone(), session.clone());
    form.on_change(move || {
        let counts = selected
            .unwrap_or_else(|| known.read(|editor| editor.document().statistics(own.is_on())));
        let lines = match selected {
            Some(_) => "\u{2014}".to_owned(),
            None => known.printed(|layout, _| layout.line_count()).to_string(),
        };
        let shown = [
            counts.words.to_string(),
            counts.characters.to_string(),
            counts.characters_with_spaces.to_string(),
            counts.paragraphs.to_string(),
            lines,
        ];
        for (block, value) in values.iter().zip(shown) {
            block.set_text(Some(&value));
        }
    });
    let buttons = DialogButtons {
        accept: None,
        cancel: "Close",
        ..DialogButtons::default()
    };
    form.show("Word Count", view, buttons, || true)
}

pub(super) fn open_protect(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let now = session.read(|editor| editor.document().settings.protection());
    if now.enforced && now.kind.is_some_and(|kind| kind != ProtectionKind::None) {
        return open_unprotect(form, now);
    }
    let kind = form.choice(
        &[
            (ProtectionKind::TrackedChanges, "Tracked changes"),
            (ProtectionKind::Comments, "Comments"),
            (ProtectionKind::Forms, "Filling in forms"),
            (ProtectionKind::ReadOnly, "No changes (read only)"),
        ],
        Some(
            &now.kind
                .filter(|kind| *kind != ProtectionKind::None)
                .unwrap_or(ProtectionKind::ReadOnly),
        ),
    );
    let formatting = form.check(
        "Limit formatting to a selection of styles",
        Some(now.formatting),
    );
    let first = form.line(Some("")).secret();
    let again = form.line(Some("")).secret();
    let wrong = ferroui_controls::TextBlock::new();
    wrong.set_text(Some("The passwords are not the same."));
    wrong.set_is_visible(false);
    let view = wide(
        column([
            above("Allow only this type of editing", kind.view()),
            formatting.view(),
            heading("Password (optional)"),
            above("Enter new password", first.view()),
            above("Reenter password to confirm", again.view()),
            text("The document is not encrypted. Anyone with the right tools can still change it."),
            wrong.clone().upcast(),
        ]),
        400.0,
    );
    form.show(
        "Start Enforcing Protection",
        view,
        DialogButtons::default(),
        move || {
            if first.get() != again.get() {
                wrong.set_is_visible(true);
                return false;
            }
            let protection = Protection {
                kind: kind.get(),
                enforced: true,
                formatting: formatting.is_on(),
                password: None,
            };
            let password = first.get();
            let protection = match password.is_empty() {
                true => protection,
                false => protection.with_password(&password),
            };
            session.edit(|editor| {
                editor.change_settings(|settings| settings.set_protection(&protection))
            });
            true
        },
    )
}

fn open_unprotect(form: &Rc<Form>, protection: Protection) -> bool {
    let session = form.session.clone();
    let has_password = protection.password.is_some();
    let password = form.line(Some("")).secret();
    let wrong = ferroui_controls::TextBlock::new();
    wrong.set_text(Some("The password is not correct."));
    wrong.set_is_visible(false);
    let mut parts = vec![text("The document is protected against changes.")];
    if has_password {
        parts.push(above("Password", password.view()));
    }
    parts.push(wrong.clone().upcast());
    let buttons = DialogButtons {
        accept: Some("Stop Protection"),
        ..DialogButtons::default()
    };
    form.show(
        "Unprotect Document",
        wide(column(parts), 340.0),
        buttons,
        move || {
            if !protection.accepts(&password.get()) {
                wrong.set_is_visible(true);
                return false;
            }
            let off = Protection {
                enforced: false,
                password: None,
                ..protection.clone()
            };
            session.edit(|editor| editor.change_settings(|settings| settings.set_protection(&off)));
            true
        },
    )
}

pub(super) fn open_options(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let Some(editor) = form.editor.upgrade() else {
        return false;
    };
    let view_now = session.view_options();
    let correct_now = session.correct_options();
    let marks = form.check("Show all formatting marks", Some(view_now.shows_marks));
    let gridlines = form.check("Show gridlines of tables", Some(view_now.shows_gridlines));
    let rulers = form.check("Show rulers", Some(view_now.shows_rulers));
    let comments = form.check(
        "Show comments beside the text",
        Some(view_now.shows_comments),
    );
    let spelling = form.check("Check spelling as you type", Some(view_now.checks_spelling));
    let codes = form.check("Show field codes", Some(view_now.layout.field_codes));
    let hidden = form.check("Show hidden text", Some(view_now.layout.hidden_text));
    let metric = form.choice(
        &[(false, "Inches"), (true, "Centimeters")],
        Some(&editor.is_metric()),
    );
    let (author, initials) =
        session.read(|editor| (editor.author.to_string(), editor.initials.to_string()));
    let author = form.line(Some(&author));
    let initials = form.line(Some(&initials));
    let general = column([
        heading("Who edits"),
        grid(
            "2*,*",
            [
                above("User name", author.view()),
                above("Initials", initials.view()),
            ],
        ),
        heading("View"),
        grid(
            "*,*",
            [
                marks.view(),
                gridlines.view(),
                rulers.view(),
                comments.view(),
                spelling.view(),
                codes.view(),
                hidden.view(),
            ],
        ),
        grid(
            "*,*",
            [above("Measurement units", metric.view()), nothing()],
        ),
    ]);
    let quotes = form.check(
        "Straight quotes with curved quotes",
        Some(correct_now.quotes),
    );
    let symbols = form.check(
        "Hyphens with dashes, and (c), ... and -> with symbols",
        Some(correct_now.symbols),
    );
    let numbers = form.check(
        "Ordinals (1st) and fractions (1/2)",
        Some(correct_now.numbers),
    );
    let links = form.check("Internet addresses with links", Some(correct_now.links));
    let sentences = form.check(
        "Capitalize first letter of sentences",
        Some(correct_now.sentences),
    );
    let lists = form.check(
        "Automatic bulleted and numbered lists",
        Some(correct_now.lists),
    );
    let all = [&quotes, &symbols, &numbers, &links, &sentences, &lists];
    let typing = column(
        [heading("Replace and apply while typing")]
            .into_iter()
            .chain(all.iter().map(|check| check.view())),
    );
    let settings = session.read(|editor| editor.document().settings.clone());
    let hyphens = form.check(
        "Automatic hyphenation",
        Some(settings.flag("autoHyphenation")),
    );
    let capital_words = form.check(
        "Hyphenate words in capitals",
        Some(!settings.flag("doNotHyphenateCaps")),
    );
    let number = |name: &str| {
        settings
            .value(name)
            .and_then(|value| value.parse::<f64>().ok())
    };
    let zone = form.number(
        form.twips(0.0, 22.0),
        Some(number("hyphenationZone").unwrap_or(360.0)),
        None,
    );
    let most = form.number(
        Unit::count(0, 32_767),
        Some(number("consecutiveHyphenLimit").unwrap_or(0.0)),
        None,
    );
    let tab = form.number(
        form.twips(0.01, 22.0),
        Some(f64::from(settings.default_tab())),
        None,
    );
    let document_page = column([
        heading("Hyphenation"),
        hyphens.view(),
        capital_words.view(),
        grid(
            "*,*",
            [
                above("Hyphenation zone", zone.view()),
                above("Limit consecutive hyphens to", most.view()),
            ],
        ),
        heading("Tabs"),
        grid("*,*", [above("Default tab stops", tab.view()), nothing()]),
    ]);
    let view = wide(
        tabs(vec![
            ("General", general),
            ("AutoCorrect", typing),
            ("Document", document_page),
        ])
        .upcast(),
        460.0,
    );
    form.show("Options", view, DialogButtons::default(), move || {
        let mut view = session.view_options();
        view.shows_marks = marks.is_on();
        view.shows_gridlines = gridlines.is_on();
        view.shows_rulers = rulers.is_on();
        view.shows_comments = comments.is_on();
        view.checks_spelling = spelling.is_on();
        view.layout.field_codes = codes.is_on();
        view.layout.hidden_text = hidden.is_on();
        session.set_view_options(view);
        if let Some(metric) = metric.changed() {
            editor.set_is_metric(metric);
        }
        if author.changed().is_some() || initials.changed().is_some() {
            session.set_author(&author.get(), &initials.get());
        }
        let mut correct = session.correct_options();
        correct.quotes = quotes.is_on();
        correct.symbols = symbols.is_on();
        correct.numbers = numbers.is_on();
        correct.links = links.is_on();
        correct.sentences = sentences.is_on();
        correct.lists = lists.is_on();
        session.set_correct_options(correct);
        let is_changed = hyphens.changed().is_some()
            || capital_words.changed().is_some()
            || zone.is_changed()
            || most.is_changed()
            || tab.is_changed();
        if is_changed {
            session.edit(|editor| {
                editor.change_settings(|settings| {
                    settings.set_flag("autoHyphenation", hyphens.is_on());
                    settings.set_flag("doNotHyphenateCaps", !capital_words.is_on());
                    if let Some(zone) = zone.changed() {
                        settings.set_value("hyphenationZone", zone.to_string());
                    }
                    if let Some(most) = most.changed() {
                        settings.set_value("consecutiveHyphenLimit", most.to_string());
                    }
                    if let Some(tab) = tab.changed() {
                        settings.set_value("defaultTabStop", tab.to_string());
                    }
                })
            });
        }
        true
    })
}

fn name_of(what: Personal) -> &'static str {
    match what {
        Personal::Comments => "Comments",
        Personal::Changes => "Tracked changes",
        Personal::Properties => "Author and other properties",
        Personal::HeadersAndFooters => "Headers, footers and watermarks",
        Personal::HiddenText => "Hidden text",
        Personal::HiddenObjects => "Hidden pictures and shapes",
        Personal::Ink => "Ink",
        Personal::CustomData => "Custom XML data",
    }
}

/// Shows what the file has that its author may not want to give away, and removes what is chosen
/// of it.
pub(super) fn open_inspect(form: &Rc<Form>) -> bool {
    const TITLE: &str = "Inspect Document";
    let session = form.session.clone();
    let found = session.ask(|editor| Personal::ALL.map(|what| (what, editor.count_personal(what))));
    if found.iter().all(|(_, count)| *count == 0) {
        let view = wide(
            text("There are no comments, changes, properties or hidden parts in this document."),
            400.0,
        );
        let buttons = DialogButtons {
            accept: None,
            cancel: "Close",
            ..DialogButtons::default()
        };
        return form.show(TITLE, view, buttons, || true);
    }
    let checks = found.map(|(what, count)| {
        let check = form.check(&format!("{} ({count})", name_of(what)), Some(count > 0));
        // The headers are usually meant to be seen.
        check.set(count > 0 && what != Personal::HeadersAndFooters);
        check.enable(count > 0);
        (what, check)
    });
    let about = text(
        "What others may not be meant to see. Choose what is removed from the document. \
         Changes are accepted before their marks go.",
    );
    let views = checks.iter().map(|(_, check)| check.view());
    let view = wide(column(std::iter::once(about).chain(views)), 400.0);
    let chosen = checks.clone();
    let own = Rc::downgrade(form);
    form.on_change(move || {
        if let Some(form) = own.upgrade() {
            form.allow(chosen.iter().any(|(_, check)| check.is_on()));
        }
    });
    let buttons = DialogButtons {
        accept: Some("Remove"),
        ..DialogButtons::default()
    };
    form.show(TITLE, view, buttons, move || {
        session.edit(|editor| {
            editor.change(Action::Other, |editor| {
                for (what, _) in checks.iter().filter(|(_, check)| check.is_on()) {
                    editor.remove_personal(*what);
                }
            });
        });
        true
    })
}
