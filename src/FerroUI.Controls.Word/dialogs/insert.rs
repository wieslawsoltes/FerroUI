//! What is put into the text: links, bookmarks, references, captions, symbols, fields, dates and
//! large first letters.

use super::form::{above, column, grid, heading, row, Form};
use super::measure::Unit;
use super::preview::{select_paragraph, Preview};
use super::DialogButtons;
use crate::characters;
use crate::dates::{pictures, Names};
use crate::languages::Letters;
use crate::panes::ink;
use crate::session;
use ferroui_base::Ref;
use ferroui_controls_office::{Tile, TileGallery, TileGroup};
use ferroui_word_model::edit::{
    is_bookmark_name, Action, Caption, DropCapLook, Editor, Shown, Target, TargetKind,
};
use ferroui_word_model::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A text that fits into one line of a list.
fn short(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    if line.chars().count() <= 70 {
        return line.to_owned();
    }
    let mut cut: String = line.chars().take(68).collect();
    cut.push('\u{2026}');
    cut
}

fn name_of(target: &Target) -> String {
    if target.number.is_empty() {
        short(&target.text)
    } else {
        short(&format!("{} {}", target.number, target.text))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum LinkKind {
    Address,
    Place,
    Mail,
}

pub(super) fn open_link(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let (known, shown, in_one) = session.read(|editor| {
        let range = editor.selection().range();
        if editor.selected_object().is_some() {
            return (editor.link_here(), String::new(), false);
        }
        let known = editor.document().link_at(&range.start);
        let around = known.as_ref().map_or(&range, |(around, _)| around).clone();
        (
            known.map(|(_, link)| link),
            editor.document().text_of(&around),
            around.start.path == around.end.path,
        )
    });
    let places: Vec<Target> = session.ask(|editor| {
        let mut all = editor.targets(TargetKind::Heading);
        all.extend(editor.targets(TargetKind::Bookmark));
        all
    });
    let target = known.as_ref().and_then(|link| link.target.clone());
    let anchor = known.as_ref().and_then(|link| link.anchor.clone());
    let mail = target
        .as_deref()
        .and_then(|target| target.strip_prefix("mailto:"))
        .map(|mail| mail.split_once("?subject=").unwrap_or((mail, "")));
    let start = match (&target, &anchor, mail) {
        (_, _, Some(_)) => LinkKind::Mail,
        (None, Some(_), _) => LinkKind::Place,
        _ => LinkKind::Address,
    };
    let kind = form.radio(
        &[
            (LinkKind::Address, "Web page or file"),
            (LinkKind::Place, "This document"),
            (LinkKind::Mail, "E-mail"),
        ],
        Some(&start),
    );
    let text = form.line(Some(if in_one { shown.as_str() } else { "" }));
    text.enable(in_one);
    let text = if in_one {
        text
    } else {
        text.hint("<<Selection in Document>>")
    };
    let address = match (&target, &anchor) {
        (Some(target), Some(anchor)) => format!("{target}#{anchor}"),
        (Some(target), None) if mail.is_none() => target.to_string(),
        _ => String::new(),
    };
    let address = form.line(Some(&address)).hint("https://");
    form.start_with(address.text_box());
    let names: Vec<String> = [String::from("Top of the document")]
        .into_iter()
        .chain(places.iter().map(name_of))
        .collect();
    let chosen = anchor.as_deref().and_then(|anchor| {
        if anchor == "_top" {
            return Some(0);
        }
        let place = session.read(|editor| editor.document().bookmark(anchor))?;
        let index = places.iter().position(|target| {
            &*target.name == anchor || target.range.start.path == place.range.start.path
        })?;
        Some(index + 1)
    });
    let list = form.list(&names, chosen, 190.0);
    let to = form.line(Some(mail.map_or("", |mail| mail.0)));
    let subject = mail.map_or(String::new(), |mail| mail.1.replace("%20", " "));
    let subject = form.line(Some(&subject));
    let tip = known.as_ref().and_then(|link| link.tooltip.clone());
    let tip = form.line(tip.as_deref());
    let pages = [
        above("Address", address.view()),
        above("Select a place in this document", list.view()),
        column([
            above("E-mail address", to.view()),
            above("Subject", subject.view()),
        ]),
    ];
    let mut parts = vec![
        row(kind.views()),
        above("Text to display", text.view()),
        super::form::pile(pages.clone()),
        above("ScreenTip", tip.view()),
    ];
    if known.is_some() {
        let weak = Rc::downgrade(form);
        let remove = form.button("Remove Link", move || {
            if let Some(form) = weak.upgrade() {
                form.session.edit(|editor| editor.remove_link());
                form.close();
            }
        });
        parts.push(row([remove.upcast()]));
    }
    let view = super::form::wide(column(parts), 460.0);
    let own = kind.clone();
    form.on_change(move || {
        for (page, kind) in pages
            .iter()
            .zip([LinkKind::Address, LinkKind::Place, LinkKind::Mail])
        {
            page.set_is_visible(own.is(&kind));
        }
    });
    form.show("Link", view, DialogButtons::default(), move || {
        let shown = text.changed().filter(|text| !text.is_empty());
        let shown = shown.as_deref();
        let tip = Some(tip.get()).filter(|tip| !tip.trim().is_empty());
        let tooltip = tip.as_deref().map(Str::from);
        match kind.get().unwrap_or(LinkKind::Address) {
            LinkKind::Address => {
                let address = address.get();
                let address = address.trim();
                if address.is_empty() {
                    return false;
                }
                // What has no scheme and looks like the address of a page is one.
                let address = if address.starts_with("www.") {
                    format!("http://{address}")
                } else {
                    address.to_owned()
                };
                let link = Hyperlink {
                    tooltip,
                    ..Hyperlink::to(&address)
                };
                session.edit(|editor| editor.set_link(&link, shown));
            }
            LinkKind::Mail => {
                let (to, subject) = (to.get(), subject.get());
                let to = to.trim().trim_start_matches("mailto:");
                if to.is_empty() {
                    return false;
                }
                let subject = subject.trim().replace(' ', "%20");
                let address = match subject.is_empty() {
                    true => format!("mailto:{to}"),
                    false => format!("mailto:{to}?subject={subject}"),
                };
                let link = Hyperlink {
                    target: Some(address.into()),
                    tooltip,
                    history: Some(true),
                    ..Hyperlink::default()
                };
                session.edit(|editor| editor.set_link(&link, shown));
            }
            LinkKind::Place => match list.get() {
                None => return false,
                Some(0) => {
                    let link = Hyperlink {
                        anchor: Some("_top".into()),
                        tooltip,
                        history: Some(true),
                        ..Hyperlink::default()
                    };
                    let has_text = session.read(|editor| !editor.selection().is_caret());
                    let usual = (!has_text).then_some("Top of the Document");
                    session.edit(|editor| editor.set_link(&link, shown.or(usual)));
                }
                Some(index) => {
                    let place = &places[index - 1];
                    session.edit(|editor| editor.link_to(place, tip.as_deref(), shown));
                }
            },
        }
        true
    })
}

pub(super) fn open_bookmark(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let hidden = form.check("Hidden bookmarks", Some(false));
    let order = form.radio(&[(false, "Name"), (true, "Location")], Some(&false));
    let names = {
        let (session, hidden, order) = (session.clone(), hidden.clone(), order.clone());
        move || -> Vec<String> {
            let all = session.read(|editor| editor.document().bookmarks());
            let mut names: Vec<String> = all
                .iter()
                .filter(|bookmark| hidden.is_on() || !bookmark.is_hidden())
                .map(|bookmark| bookmark.name.to_string())
                .collect();
            if !order.is(&true) {
                names.sort_by_key(|name| name.to_lowercase());
            }
            names
        }
    };
    let name = form.line(Some(""));
    let now = Rc::new(RefCell::new(names()));
    let list = form.list(&now.borrow(), None, 190.0);
    let fill = {
        let (now, list) = (now.clone(), list.clone());
        Rc::new(move || {
            let new = names();
            if *now.borrow() != new {
                list.fill(&new, None);
                *now.borrow_mut() = new;
            }
        })
    };
    let weak = Rc::downgrade(form);
    let (own, field) = (session.clone(), name.clone());
    let go = form.button("Go To", move || {
        let name = field.get();
        if own.edit(|editor| editor.go_to_bookmark(name.trim())) {
            if let Some(form) = weak.upgrade() {
                form.close();
            }
        }
    });
    let (own, field, again) = (session.clone(), name.clone(), fill.clone());
    let delete = form.button("Delete", move || {
        let name = field.get();
        own.edit(|editor| editor.delete_bookmark(name.trim()));
        field.set("");
        again();
    });
    let view = super::form::wide(
        column([
            above("Bookmark name", name.view()),
            list.view(),
            row([super::form::text("Sort by")]
                .into_iter()
                .chain(order.views())
                .chain([hidden.view()])),
            row([delete.clone().upcast(), go.clone().upcast()]),
        ]),
        400.0,
    );
    let (field, shown) = (name.clone(), list.clone());
    let last = Cell::new(None);
    form.on_change(move || {
        fill();
        let chosen = shown.get();
        if last.replace(chosen) != chosen {
            if let Some(name) = chosen.and_then(|index| now.borrow().get(index).cloned()) {
                field.set(&name);
            }
        }
        let text = field.get();
        let is_known = now
            .borrow()
            .iter()
            .any(|name| name.eq_ignore_ascii_case(text.trim()));
        go.set_is_enabled(is_known);
        delete.set_is_enabled(is_known);
    });
    let buttons = DialogButtons {
        accept: Some("Add"),
        cancel: "Close",
        ..DialogButtons::default()
    };
    form.show("Bookmark", view, buttons, move || {
        let name = name.get();
        let name = name.trim();
        is_bookmark_name(name) && session.edit(|editor| editor.add_bookmark(name))
    })
}

pub(super) fn open_reference(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let kind = form.choice(
        &[
            (TargetKind::NumberedItem, "Numbered item"),
            (TargetKind::Heading, "Heading"),
            (TargetKind::Bookmark, "Bookmark"),
            (TargetKind::Footnote, "Footnote"),
            (TargetKind::Endnote, "Endnote"),
            (TargetKind::Caption, "Figure, table or equation"),
        ],
        Some(&TargetKind::Heading),
    );
    let shown_for = |kind: TargetKind| -> Vec<(Shown, &'static str)> {
        let numbers = [
            (Shown::Number, "Paragraph number"),
            (Shown::NumberAlone, "Paragraph number (no context)"),
            (Shown::NumberFull, "Paragraph number (full context)"),
        ];
        let mut all = Vec::new();
        match kind {
            TargetKind::Heading => all.push((Shown::Text, "Heading text")),
            TargetKind::Bookmark => all.push((Shown::Text, "Bookmark text")),
            TargetKind::NumberedItem => {}
            TargetKind::Footnote | TargetKind::Endnote => {
                all.push((Shown::Text, "Number"));
                all.push((Shown::NoteMark, "Number (formatted)"));
            }
            TargetKind::Caption => all.extend([
                (Shown::Text, "Entire caption"),
                (Shown::LabelAndNumber, "Only label and number"),
                (Shown::CaptionText, "Only caption text"),
            ]),
        }
        if matches!(
            kind,
            TargetKind::Heading | TargetKind::Bookmark | TargetKind::NumberedItem
        ) {
            all.push((Shown::Page, "Page number"));
            all.extend(numbers);
            if kind == TargetKind::NumberedItem {
                all.push((Shown::Text, "Paragraph text"));
            }
        } else {
            all.push((Shown::Page, "Page number"));
        }
        all.push((Shown::Place, "Above/below"));
        all
    };
    let choices: Vec<_> = TargetKind::ALL
        .iter()
        .map(|kind| {
            let options = shown_for(*kind);
            let first = options[0].0;
            (*kind, form.choice(&options, Some(&first)))
        })
        .collect();
    let list = form.list(&[], None, 220.0);
    let link = form.check("Insert as hyperlink", Some(true));
    let fields = super::form::pile(choices.iter().map(|(_, choice)| choice.view()));
    let view = super::form::wide(
        column([
            grid(
                "*,*",
                [
                    above("Reference type", kind.view()),
                    above("Insert reference to", fields),
                ],
            ),
            link.view(),
            above("For which", list.view()),
        ]),
        500.0,
    );
    let places: Rc<RefCell<Vec<Target>>> = Rc::default();
    let (own, found, shown, known) = (kind.clone(), places.clone(), list.clone(), session.clone());
    let all = choices.clone();
    let last = Cell::new(None);
    form.on_change(move || {
        let now = own.get();
        if last.replace(now) == now {
            return;
        }
        for (kind, choice) in &all {
            choice.view().set_is_visible(Some(*kind) == now);
        }
        let Some(kind) = now else { return };
        let targets = known.ask(|editor| editor.targets(kind));
        let names: Vec<String> = targets.iter().map(name_of).collect();
        shown.fill(&names, (!names.is_empty()).then_some(0));
        *found.borrow_mut() = targets;
    });
    let buttons = DialogButtons {
        accept: Some("Insert"),
        cancel: "Cancel",
        ..DialogButtons::default()
    };
    form.show("Cross-reference", view, buttons, move || {
        let target = list
            .get()
            .and_then(|index| places.borrow().get(index).cloned());
        let (Some(target), Some(kind)) = (target, kind.get()) else {
            return false;
        };
        let shown = choices
            .iter()
            .find(|(own, _)| *own == kind)
            .and_then(|(_, choice)| choice.get())
            .unwrap_or(Shown::Text);
        session.edit(|editor| editor.insert_reference(&target, shown, link.is_on()));
        if shown == Shown::Page {
            let range = session.read(|editor| {
                let caret = &editor.selection().focus;
                TextRange {
                    start: caret.with_offset(0),
                    end: caret.clone(),
                }
            });
            session.update_fields(Some(&range));
        }
        true
    })
}

pub(super) fn open_caption(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let in_table = session.read(|editor| editor.selected_cells().is_some());
    let usual = if in_table { "Table" } else { "Figure" };
    let label = form.editable(&["Figure", "Table", "Equation"], usual);
    let text = form.line(Some(""));
    let hides = form.check("Exclude label from caption", Some(false));
    let format = form.choice(
        &super::page::FORMATS[..1]
            .iter()
            .chain(&super::page::FORMATS[3..7])
            .copied()
            .collect::<Vec<_>>(),
        Some(&NumberFormat::Decimal),
    );
    let above_it = form.choice(
        &[
            (true, "Above selected item"),
            (false, "Below selected item"),
        ],
        Some(&in_table),
    );
    let view = super::form::wide(
        column([
            grid(
                "*,*",
                [
                    above("Label", label.view()),
                    above("Numbering", format.view()),
                ],
            ),
            above("Caption", text.view()),
            above("Position", above_it.view()),
            hides.view(),
        ]),
        400.0,
    );
    form.show("Caption", view, DialogButtons::default(), move || {
        let label = label.get();
        let label = label.trim();
        if label.is_empty() {
            return false;
        }
        let text = text.get();
        let text = text.trim();
        // A text that starts with a letter is set off from the number.
        let text = match text.chars().next() {
            Some(first) if first.is_alphanumeric() => format!(" {text}"),
            _ => text.to_owned(),
        };
        let caption = Caption {
            label: label.to_owned(),
            hides_label: hides.is_on(),
            format: format.get().unwrap_or(NumberFormat::Decimal),
            text,
            is_above: above_it.get() == Some(true),
        };
        session.edit(|editor| editor.insert_caption(&caption))
    })
}

/// Groups of characters that fonts have and keyboards do not.
const SYMBOLS: [(&str, &str); 9] = [
    (
        "Punctuation",
        "\u{2013}\u{2014}\u{2026}\u{2018}\u{2019}\u{201C}\u{201D}\u{201A}\u{201E}\u{2039}\u{203A}\u{AB}\u{BB}\u{2020}\u{2021}\u{2022}\u{B7}\u{B6}\u{A7}\u{A1}\u{BF}\u{2030}\u{2032}\u{2033}",
    ),
    (
        "Signs",
        "\u{A9}\u{AE}\u{2122}\u{2117}\u{2120}\u{2116}\u{B0}\u{AA}\u{BA}\u{B9}\u{B2}\u{B3}\u{BC}\u{BD}\u{BE}\u{2153}\u{2154}\u{215B}\u{215C}\u{215D}\u{215E}",
    ),
    (
        "Currency",
        "$\u{A2}\u{A3}\u{A5}\u{20AC}\u{20A3}\u{20A4}\u{20A6}\u{20A7}\u{20A9}\u{20AA}\u{20AB}\u{20B9}\u{20BA}\u{20BD}\u{20BF}\u{192}\u{A4}",
    ),
    (
        "Mathematics",
        "\u{B1}\u{D7}\u{F7}\u{2212}\u{2213}\u{2217}\u{221A}\u{221B}\u{221E}\u{2220}\u{2227}\u{2228}\u{2229}\u{222A}\u{222B}\u{222E}\u{2234}\u{2235}\u{223C}\u{2248}\u{2245}\u{2260}\u{2261}\u{2264}\u{2265}\u{226A}\u{226B}\u{2282}\u{2283}\u{2286}\u{2287}\u{2208}\u{2209}\u{220B}\u{2205}\u{2200}\u{2203}\u{2202}\u{2206}\u{2207}\u{220F}\u{2211}\u{2295}\u{2297}\u{22A5}\u{22C5}",
    ),
    (
        "Arrows",
        "\u{2190}\u{2191}\u{2192}\u{2193}\u{2194}\u{2195}\u{2196}\u{2197}\u{2198}\u{2199}\u{21A8}\u{21B5}\u{21D0}\u{21D1}\u{21D2}\u{21D3}\u{21D4}\u{21BA}\u{21BB}",
    ),
    (
        "Greek",
        "\u{391}\u{392}\u{393}\u{394}\u{395}\u{396}\u{397}\u{398}\u{399}\u{39A}\u{39B}\u{39C}\u{39D}\u{39E}\u{39F}\u{3A0}\u{3A1}\u{3A3}\u{3A4}\u{3A5}\u{3A6}\u{3A7}\u{3A8}\u{3A9}\u{3B1}\u{3B2}\u{3B3}\u{3B4}\u{3B5}\u{3B6}\u{3B7}\u{3B8}\u{3B9}\u{3BA}\u{3BB}\u{3BC}\u{3BD}\u{3BE}\u{3BF}\u{3C0}\u{3C1}\u{3C2}\u{3C3}\u{3C4}\u{3C5}\u{3C6}\u{3C7}\u{3C8}\u{3C9}",
    ),
    (
        "Shapes",
        "\u{25A0}\u{25A1}\u{25AA}\u{25AB}\u{25B2}\u{25B3}\u{25BA}\u{25BC}\u{25BD}\u{25C4}\u{25C6}\u{25C7}\u{25CA}\u{25CB}\u{25CF}\u{25D8}\u{25D9}\u{2605}\u{2606}\u{2660}\u{2663}\u{2665}\u{2666}\u{266A}\u{266B}\u{263A}\u{263B}\u{263C}\u{2640}\u{2642}\u{2610}\u{2611}\u{2612}\u{2713}\u{2714}\u{2717}\u{2718}",
    ),
    (
        "Letters",
        "\u{C0}\u{C1}\u{C2}\u{C3}\u{C4}\u{C5}\u{C6}\u{C7}\u{C8}\u{C9}\u{CA}\u{CB}\u{CC}\u{CD}\u{CE}\u{CF}\u{D0}\u{D1}\u{D2}\u{D3}\u{D4}\u{D5}\u{D6}\u{D8}\u{D9}\u{DA}\u{DB}\u{DC}\u{DD}\u{DE}\u{DF}\u{E0}\u{E1}\u{E2}\u{E3}\u{E4}\u{E5}\u{E6}\u{E7}\u{E8}\u{E9}\u{EA}\u{EB}\u{EC}\u{ED}\u{EE}\u{EF}\u{F0}\u{F1}\u{F2}\u{F3}\u{F4}\u{F5}\u{F6}\u{F8}\u{F9}\u{FA}\u{FB}\u{FC}\u{FD}\u{FE}\u{FF}\u{104}\u{105}\u{106}\u{107}\u{10C}\u{10D}\u{110}\u{111}\u{118}\u{119}\u{11A}\u{11B}\u{141}\u{142}\u{143}\u{144}\u{150}\u{151}\u{152}\u{153}\u{158}\u{159}\u{15A}\u{15B}\u{15E}\u{15F}\u{160}\u{161}\u{170}\u{171}\u{178}\u{179}\u{17A}\u{17B}\u{17C}\u{17D}\u{17E}",
    ),
    ("Spaces", "\u{A0}\u{2002}\u{2003}\u{2005}\u{2009}\u{200A}\u{202F}\u{200B}\u{200C}\u{200D}"),
];

/// Fonts whose characters are pictures, and how many of them there are.
const PICTURE_FONTS: [&str; 5] = [
    "Symbol",
    "Wingdings",
    "Wingdings 2",
    "Wingdings 3",
    "Webdings",
];

/// The names of characters that show nothing.
fn space_name(char: char) -> Option<&'static str> {
    Some(match char {
        '\u{A0}' => "No-Break Space",
        '\u{2002}' => "En Space",
        '\u{2003}' => "Em Space",
        '\u{2005}' => "1/4 Em Space",
        '\u{2009}' => "Thin Space",
        '\u{200A}' => "Hair Space",
        '\u{202F}' => "Narrow No-Break Space",
        '\u{200B}' => "No-Width Optional Break",
        '\u{200C}' => "No-Width Non Break",
        '\u{200D}' => "Zero-Width Joiner",
        _ => return None,
    })
}

pub(super) fn open_symbol(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let font = form.choice(
        &[("", "(normal text)")]
            .into_iter()
            .chain(PICTURE_FONTS.map(|font| (font, font)))
            .collect::<Vec<_>>(),
        Some(&""),
    );
    let group = form.choice(
        &SYMBOLS
            .iter()
            .enumerate()
            .map(|(index, (name, _))| (index, *name))
            .collect::<Vec<_>>(),
        Some(&0),
    );
    let code = form.line(Some(""));
    let gallery = TileGallery::new();
    gallery.set_tile_size(30.0, 30.0);
    gallery.set_columns(14);
    let shown: Rc<RefCell<Vec<char>>> = Rc::default();
    let fill = {
        let (gallery, shown, group, font) =
            (gallery.clone(), shown.clone(), group.clone(), font.clone());
        move || {
            let name = font.get().unwrap_or_default();
            let chars: Vec<char> = if name.is_empty() {
                let index = group.get().unwrap_or(0);
                SYMBOLS[index].1.chars().collect()
            } else {
                (0x21..=0xFF_u32)
                    .filter(|code| *code < 0x7F || *code > 0xA0)
                    .filter_map(|code| char::from_u32(0xF000 + code))
                    .collect()
            };
            let family = Some(name).filter(|name| !name.is_empty());
            let tiles = chars
                .iter()
                .map(|char| {
                    let name = match space_name(*char) {
                        Some(name) => name.to_owned(),
                        None => format!("Character {:04X}", u32::from(*char)),
                    };
                    let text = match space_name(*char) {
                        Some(_) => "\u{2423}".to_owned(),
                        None => char.to_string(),
                    };
                    symbol_tile(name, text, family, &gallery)
                })
                .collect();
            gallery.set_groups(vec![TileGroup::new("", tiles)]);
            *shown.borrow_mut() = chars;
        }
    };
    let (own, field, all) = (gallery.downgrade(), code.clone(), shown.clone());
    gallery
        .picked(move |index| {
            let Some(char) = all.borrow().get(index).copied() else {
                return;
            };
            if let Some(gallery) = own.upgrade() {
                gallery.set_selected(Some(index));
            }
            field.set(&format!("{:04X}", u32::from(char)));
        })
        .detach();
    let scroll = super::form::scrolled(gallery.upcast(), 250.0);
    let view = super::form::wide(
        column([
            grid(
                "*,*,*",
                [
                    above("Font", font.view()),
                    above("Subset", group.view()),
                    above("Character code", code.view()),
                ],
            ),
            scroll,
        ]),
        460.0,
    );
    let last = Cell::new(None);
    let (kinds, groups) = (font.clone(), group.clone());
    form.on_change(move || {
        let now = Some((kinds.get(), groups.get()));
        if last.replace(now) != now {
            fill();
        }
        groups.enable(kinds.get() == Some(""));
    });
    let buttons = DialogButtons {
        accept: Some("Insert"),
        cancel: "Close",
        ..DialogButtons::default()
    };
    form.show("Symbol", view, buttons, move || {
        let text = code.get();
        let text = text.trim().trim_start_matches("U+");
        let char = u32::from_str_radix(text, 16).ok().and_then(char::from_u32);
        let Some(char) = char.filter(|char| !char.is_control()) else {
            return false;
        };
        let font = font.get().unwrap_or_default();
        session.edit(|editor| {
            if font.is_empty() {
                characters::insert_sign(editor, &char.to_string())
            } else {
                let unit = u16::try_from(u32::from(char)).unwrap_or(0xF020);
                editor.insert_symbol(font, if unit < 0x100 { 0xF000 + unit } else { unit })
            }
        })
    })
}

/// A sign of a font as a tile of a gallery.
pub(super) fn symbol_tile(
    name: String,
    text: String,
    font: Option<&'static str>,
    gallery: &Ref<TileGallery>,
) -> Tile {
    let gallery = gallery.downgrade();
    Tile::new(name, move |context, area| {
        if let Some(gallery) = gallery.upgrade() {
            crate::canvas::draw_symbol(context, &text, font, ink(&gallery), area);
        }
    })
}

/// A field of the list: its name, what it is for, and the code to begin with.
const FIELDS: [(&str, &str, &str); 40] = [
    ("AUTHOR", "The name of the author of the document", "AUTHOR"),
    (
        "COMMENTS",
        "The comments of the document properties",
        "COMMENTS",
    ),
    (
        "CREATEDATE",
        "The date the document was created",
        "CREATEDATE \\@ \"M/d/yyyy h:mm am/pm\"",
    ),
    ("DATE", "Today's date", "DATE \\@ \"M/d/yyyy\""),
    (
        "DOCPROPERTY",
        "A property of the document",
        "DOCPROPERTY Title",
    ),
    (
        "DOCVARIABLE",
        "A variable of the document",
        "DOCVARIABLE Name",
    ),
    ("EDITTIME", "The time the document was edited", "EDITTIME"),
    ("FILENAME", "The name of the document", "FILENAME"),
    ("FILESIZE", "The size of the file", "FILESIZE \\k"),
    ("HYPERLINK", "A link", "HYPERLINK \"https://\""),
    ("IF", "One text or the other", "IF 1 = 1 \"yes\" \"no\""),
    ("INDEX", "An index of the marked entries", "INDEX \\c \"2\""),
    ("INFO", "Data of the document properties", "INFO Title"),
    (
        "KEYWORDS",
        "The keywords of the document properties",
        "KEYWORDS",
    ),
    ("LASTSAVEDBY", "Who saved the document last", "LASTSAVEDBY"),
    ("LISTNUM", "A number of a list in the text", "LISTNUM"),
    ("MERGEFIELD", "A field of a mail merge", "MERGEFIELD Name"),
    ("NOTEREF", "The number of a note", "NOTEREF Bookmark"),
    ("NUMCHARS", "The number of characters", "NUMCHARS"),
    ("NUMPAGES", "The number of pages", "NUMPAGES"),
    ("NUMWORDS", "The number of words", "NUMWORDS"),
    ("PAGE", "The number of the page", "PAGE"),
    ("PAGEREF", "The page of a bookmark", "PAGEREF Bookmark \\h"),
    (
        "PRINTDATE",
        "The date the document was printed",
        "PRINTDATE",
    ),
    ("QUOTE", "A text", "QUOTE \"Text\""),
    ("REF", "The text of a bookmark", "REF Bookmark \\h"),
    ("REVNUM", "How often the document was saved", "REVNUM"),
    (
        "SAVEDATE",
        "The date the document was last saved",
        "SAVEDATE",
    ),
    ("SECTION", "The number of the section", "SECTION"),
    (
        "SECTIONPAGES",
        "The number of pages of the section",
        "SECTIONPAGES",
    ),
    ("SEQ", "A sequence of numbers", "SEQ Figure \\* ARABIC"),
    ("SET", "Gives a bookmark a text", "SET Bookmark \"Text\""),
    (
        "STYLEREF",
        "The nearest text of a style",
        "STYLEREF \"Heading 1\"",
    ),
    (
        "SUBJECT",
        "The subject of the document properties",
        "SUBJECT",
    ),
    ("TEMPLATE", "The name of the template", "TEMPLATE"),
    ("TIME", "The time of the day", "TIME \\@ \"h:mm am/pm\""),
    ("TITLE", "The title of the document properties", "TITLE"),
    ("TOC", "A table of contents", "TOC \\o \"1-3\" \\h \\z \\u"),
    ("USERNAME", "The name of the user", "USERNAME"),
    (
        "= (Formula)",
        "The result of a calculation",
        "= 1 + 1 \\# \"0.00\"",
    ),
];

pub(super) fn open_field(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let names = FIELDS.map(|(name, ..)| name.to_owned());
    let list = form.list(&names, Some(21), 280.0);
    let code = form.line(Some(FIELDS[21].2)).tall(90.0);
    let about = ferroui_controls::TextBlock::new();
    about.set_text_wrapping(ferroui_base::media::TextWrapping::Wrap);
    let keeps = form.check("Preserve formatting during updates", Some(false));
    let view = grid(
        "190,300",
        [
            above("Field names", list.view()),
            column([
                above("Field code", code.view()),
                heading("Description"),
                about.clone().upcast(),
                keeps.view(),
            ]),
        ],
    );
    let (own, field) = (list.clone(), code.clone());
    let last = Cell::new(Some(21));
    form.on_change(move || {
        let now = own.get();
        if let Some((_, about_it, code)) = now.and_then(|index| FIELDS.get(index)) {
            about.set_text(Some(*about_it));
            if last.get() != now {
                field.set(code);
            }
        }
        last.set(now);
    });
    form.show("Field", view, DialogButtons::default(), move || {
        let mut code = code.get().trim().replace('\n', " ");
        if code.is_empty() {
            return false;
        }
        if keeps.is_on() && !code.contains("MERGEFORMAT") {
            code.push_str(" \\* MERGEFORMAT");
        }
        let start = session.read(|editor| editor.selection().range().start);
        let is_done = session.edit(|editor| editor.insert_field(&code, ""));
        if is_done {
            let end = session.read(|editor| editor.selection().focus.clone());
            session.update_fields(Some(&TextRange { start, end }));
        }
        is_done
    })
}

pub(super) fn open_date(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let now = session::now();
    let known = session.ask(|editor| editor.format()).run.language;
    let language = form.language(Some(known.as_deref().unwrap_or("en-US")));
    let forms = Rc::new(RefCell::new(Vec::<(String, String)>::new()));
    let list = form.list(&[], None, 260.0);
    let updates = form.check("Update automatically", Some(false));
    let view = super::form::wide(
        column([
            above("Available formats", list.view()),
            above("Language", language.view()),
            updates.view(),
        ]),
        320.0,
    );
    let (tongue, shown, own) = (language.clone(), list.clone(), forms.clone());
    let last = RefCell::new(None);
    form.on_change(move || {
        let new = tongue.get();
        if last.replace(new.clone()) == new {
            return;
        }
        let new = new.as_deref();
        let mut forms = own.borrow_mut();
        let text = |picture: &String| now.format(picture, new, &Names);
        *forms = (pictures(new, true).into_iter())
            .map(|picture| (text(&picture), picture))
            .collect();
        let texts: Vec<String> = forms.iter().map(|(text, _)| text.clone()).collect();
        shown.fill(&texts, Some(shown.get().unwrap_or(0).min(texts.len() - 1)));
    });
    form.show("Date and Time", view, DialogButtons::default(), move || {
        let forms = forms.borrow();
        let Some((text, format)) = list.get().and_then(|index| forms.get(index)) else {
            return false;
        };
        session.edit(|editor| {
            editor.change(Action::InsertField, |editor| {
                // The field finds its language in the text.
                if let Some(language) = language.changed() {
                    characters::format_text(editor, &language_props(&language));
                }
                if updates.is_on() {
                    let name = if format.contains('y') { "DATE" } else { "TIME" };
                    editor.insert_field(&format!("{name} \\@ \"{format}\""), text)
                } else {
                    editor.insert_text(text)
                }
            })
        })
    })
}

/// The properties of a text in a language, whatever letters it has.
fn language_props(language: &Str) -> RunProps {
    let is = |letters| (Letters::of(language) == letters).then(|| language.clone());
    RunProps {
        language: Some(language.clone()),
        language_east_asia: is(Letters::EastAsian),
        language_complex: is(Letters::Complex),
        ..RunProps::default()
    }
}

pub(super) fn open_drop_cap(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let known = session.read(|editor| {
        let at = editor.selection().range().start;
        let paragraph = editor.document().paragraph(&at)?;
        let frame = paragraph.props.frame.clone()?;
        let space = frame.horizontal_space.unwrap_or(0);
        Some((frame.drop_cap?, frame.lines.unwrap_or(3), space))
    });
    let (_, lines_now, space_now) = known.unwrap_or((DropCap::Drop, 3, 0));
    let kind = form.radio(
        &[
            (None, "None"),
            (Some(DropCap::Drop), "Dropped"),
            (Some(DropCap::Margin), "In margin"),
        ],
        Some(&known.map(|(kind, ..)| kind)),
    );
    let font = form.font(session.ask(|editor| editor.format()).font.as_deref());
    let lines = form.number(Unit::count(1, 10), Some(f64::from(lines_now)), None);
    let distance = form.number(form.twips(0.0, 22.0), Some(f64::from(space_now)), None);
    let preview = Preview::sized(&session, 300.0, 110.0);
    let view = column([
        heading("Position"),
        row(kind.views()),
        heading("Options"),
        above("Font", font.view()),
        grid(
            "*,*",
            [
                above("Lines to drop", lines.view()),
                above("Distance from text", distance.view()),
            ],
        ),
        heading("Preview"),
        preview.clone().upcast(),
    ]);
    let look = {
        let (kind, font, lines, distance) =
            (kind.clone(), font.clone(), lines.clone(), distance.clone());
        move || {
            kind.get().flatten().map(|kind| DropCapLook {
                kind,
                lines: lines.whole().unwrap_or(3),
                distance: distance.whole().unwrap_or(0),
                font: font
                    .changed()
                    .map(|name| name.split(" (").next().unwrap_or_default().to_owned()),
            })
        }
    };
    let words = "Sample text sample text sample text sample text sample text sample text sample \
                 text sample text sample text sample text sample text sample text sample text.";
    let base = preview
        .editor(&session, &[(words, false)])
        .document()
        .clone();
    let (own, shown) = (look.clone(), preview.clone());
    let (one, two, three, four) = (kind.clone(), font.view(), lines.clone(), distance.clone());
    form.on_change(move || {
        let is_on = one.get().flatten().is_some();
        two.set_is_enabled(is_on);
        three.enable(is_on);
        four.enable(is_on);
        let mut editor = Editor::new(base.clone());
        select_paragraph(&mut editor, 0);
        if one.is(&Some(DropCap::Margin)) {
            // The preview has little margin of its own.
            editor.format_paragraphs(&ParagraphProps {
                indent_start: Some(600),
                ..ParagraphProps::default()
            });
        }
        // The height of a line of the preview: text of 11 points with single spacing.
        editor.set_drop_cap(own().as_ref(), 13.4);
        shown.show(editor.document());
    });
    form.show("Drop Cap", view, DialogButtons::default(), move || {
        let line = session.line_height().unwrap_or(14.0) as f32;
        let look = look();
        if look.is_some() || known.is_some() {
            session.edit(|editor| editor.set_drop_cap(look.as_ref(), line));
        }
        true
    })
}
