//! Galleries for texts: styles, colors, effects, lists, symbols and equations.

use super::gallery::{palette, Choice, Gallery, Run};
use super::sample::{close_up, select_all, select_paragraph, Frame, Samples};
use super::WordFlyout;
use crate::canvas::{brush, draw_symbol};
use crate::characters;
use crate::colors::Colors;
use crate::commands::WordCommand as C;
use crate::dialogs::list::BULLETS;
use crate::equations::equation_tiles as equation_tile_group;
use crate::panes::shown_name;
use crate::session::WordSession;
use crate::word_editor::WordEditor;
use ferroui_base::media;
use ferroui_base::{Rect, Ref, Thickness};
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::{Control, ScrollViewer, StackPanel};
use ferroui_controls_office::{
    equation_structures, equation_symbols, known_equations, DrawTile, EquationItem, PaletteColor,
    TileGallery, TileLabels,
};
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::looks::{EffectGroup, EffectPreset, TextLook};
use ferroui_openxml::{Element, Ns};
use ferroui_word_model::edit::{Editor, Outline, ShapeLook};
use ferroui_word_model::{
    builtin_style, AbstractList, Anchor, Highlight, Justification, NumberFormat, ParagraphProps,
    Place, RunProps, StoryId, Str, StyleKind, Underline, UnderlineKind, VerticalBase,
};
use std::rc::Rc;
use std::sync::Arc;

// ----- Styles -----

/// A style of the gallery: its identifier, unless the document does not have it yet, and its name.
fn quick_styles(session: &WordSession) -> Vec<(Option<Str>, Str)> {
    session.read(|editor| {
        let styles = &editor.document().styles;
        let mut all: Vec<(i32, Option<Str>, Str)> = Vec::new();
        for style in styles.iter() {
            let is_for_text = matches!(style.kind, StyleKind::Paragraph | StyleKind::Character);
            if is_for_text && style.quick && !style.hidden && !style.semi_hidden {
                let priority = style.priority.unwrap_or(0);
                all.push((priority, Some(style.id.clone()), style.name.clone()));
            }
        }
        for name in ferroui_word_model::text_style_names() {
            let known = styles.by_name(name).is_some();
            let style = builtin_style(name).filter(|style| {
                !known && style.quick && !style.unhide_when_used && !style.semi_hidden
            });
            if let Some(style) = style {
                all.push((style.priority.unwrap_or(0), None, style.name));
            }
        }
        all.sort_by_key(|(priority, ..)| *priority);
        all.into_iter().map(|(_, id, name)| (id, name)).collect()
    })
}

fn give_style(editor: &mut Editor, (id, name): &(Option<Str>, Str)) {
    match id {
        Some(id) => editor.set_style(id),
        None => editor.set_style_by_name(name),
    };
}

pub(super) fn style_gallery(session: &Rc<WordSession>) -> Gallery {
    let styles = quick_styles(session);
    let samples = Samples::new(session);
    let format = session.ask(Editor::format);
    let here = match format.character_style {
        Some(Some(style)) => Some(style),
        _ => format.paragraph_style.or_else(|| {
            session.read(|editor| {
                let styles = &editor.document().styles;
                let usual = styles.default_style(StyleKind::Paragraph);
                usual.map(|style| style.id.clone())
            })
        }),
    };
    let selected = styles
        .iter()
        .position(|(id, _)| id.is_some() && *id == here);
    let choices = styles.into_iter().map(|style| {
        let seen = style.clone();
        let draw = samples.tile(Frame::of(82.0, 38.0).margins(5.0, 7.0), move |editor| {
            editor.insert_text("AaBbCcDdEe");
            select_all(editor);
            give_style(editor, &seen);
            close_up(editor);
            editor.format_paragraphs(&ParagraphProps {
                indent_start: Some(0),
                indent_end: Some(0),
                first_line: Some(0),
                justification: Some(Justification::Start),
                borders: Some(Arc::default()),
                ..Default::default()
            });
            if editor.format().run.size.is_some_and(|size| size > 34) {
                let mut smaller = RunProps::default();
                smaller.set_size(34);
                editor.format_text(&smaller);
            }
        });
        let name = shown_name(&style.1);
        Choice::new(name, draw, move |editor| give_style(editor, &style))
    });
    Gallery::new((82.0, 38.0), 5)
        .labels(TileLabels::Below(18.0))
        .part("", choices.collect())
        .selected(selected)
        .rows(&[C::NewStyleDialog, C::ClearFormat, C::StylesPane])
}

// ----- Colors -----

pub(super) fn set_color(editor: &mut Editor, colors: &Colors, color: PaletteColor) {
    let over = RunProps {
        color: Some(colors.to_model(color)),
        ..RunProps::default()
    };
    characters::format_text(editor, &over);
    if characters::is_text(editor) {
        // A fill that is an effect would hide the color.
        editor.set_text_effects(&["textFill"], &[]);
    }
}

pub(super) fn color_palette(
    editor: &WordEditor,
    session: &Rc<WordSession>,
    done: &Rc<dyn Fn()>,
) -> Ref<Control> {
    let colors = Rc::new(Colors::of(session));
    let now = session.ask(characters::format).run.color;
    let selected = now.map(|color| colors.to_palette(&color));
    palette(
        editor,
        (true, None),
        selected,
        done,
        move |editor, color| set_color(editor, &colors, color),
        |editor, color| editor.remember_choice(WordFlyout::FontColor, color),
    )
    .upcast()
}

const HIGHLIGHTS: [(Highlight, &str); 15] = [
    (Highlight::Yellow, "Yellow"),
    (Highlight::Green, "Bright Green"),
    (Highlight::Cyan, "Turquoise"),
    (Highlight::Magenta, "Pink"),
    (Highlight::Blue, "Blue"),
    (Highlight::Red, "Red"),
    (Highlight::DarkBlue, "Dark Blue"),
    (Highlight::DarkCyan, "Teal"),
    (Highlight::DarkGreen, "Green"),
    (Highlight::DarkMagenta, "Violet"),
    (Highlight::DarkRed, "Dark Red"),
    (Highlight::DarkYellow, "Dark Yellow"),
    (Highlight::DarkGray, "Gray 50%"),
    (Highlight::LightGray, "Gray 25%"),
    (Highlight::Black, "Black"),
];

fn rgb_of(highlight: Highlight) -> u32 {
    let [r, g, b] = highlight.rgb().unwrap_or([255; 3]);
    u32::from_be_bytes([0, r, g, b])
}

/// The highlight that has a color, which is one of a few.
pub(super) fn highlight_of(color: PaletteColor) -> Highlight {
    let known = HIGHLIGHTS
        .iter()
        .find(|(highlight, _)| color == PaletteColor::Rgb(rgb_of(*highlight)));
    known.map_or(Highlight::None, |(highlight, _)| *highlight)
}

pub(super) fn set_highlight(editor: &mut Editor, highlight: Highlight) {
    let over = RunProps {
        highlight: Some(highlight),
        ..RunProps::default()
    };
    characters::format_text(editor, &over);
}

/// Fills a tile with a color.
fn color_tile(rgb: u32) -> DrawTile {
    Rc::new(move |context, area| {
        context.draw_rectangle(
            Some(&brush(0xFF00_0000 | rgb)),
            None,
            area.inflate(-3.0),
            2.0,
            2.0,
            &Default::default(),
        );
    })
}

pub(super) fn highlight_gallery(_: &WordEditor, session: &Rc<WordSession>) -> Gallery {
    let now = session.ask(characters::format).run.highlight;
    let choices = HIGHLIGHTS.iter().map(|(highlight, name)| {
        Choice::new(*name, color_tile(rgb_of(*highlight)), move |editor| {
            set_highlight(editor, *highlight);
        })
    });
    Gallery::new((30.0, 26.0), 5)
        .part("", choices.collect())
        .selected(
            HIGHLIGHTS
                .iter()
                .position(|(highlight, _)| Some(*highlight) == now),
        )
        .after(|editor, index| {
            let color = PaletteColor::Rgb(rgb_of(HIGHLIGHTS[index].0));
            editor.remember_choice(WordFlyout::Highlight, color);
        })
        .row("No Color", "", |editor| {
            if let Some(session) = editor.session() {
                session.edit(|editor| set_highlight(editor, Highlight::None));
            }
        })
}

// ----- Effects -----

/// What a look gives the text of a document.
fn give_look(editor: &mut Editor, look: &TextLook) {
    let props = look.properties();
    let named = |mut element: Element, name: &str| {
        element.local = name.into();
        element
    };
    let mut new = Vec::new();
    if let Some(effects) = &props.effects {
        new.extend(text_effects(effects));
    }
    if let Some(line) = &props.line {
        new.push(named(line.write("ln"), "textOutline"));
    }
    if let Some(fill) = &props.fill {
        new.push(Element::new(Ns::A, "textFill").with_child(fill.write()));
    }
    let names = ["glow", "shadow", "reflection", "textOutline", "textFill"];
    editor.set_text_effects(&names, &new);
}

/// The effects of a shape as those of a text, which has fewer.
fn text_effects(effects: &Effects) -> Vec<Element> {
    const NAMES: [(&str, &str); 3] = [
        ("glow", "glow"),
        ("outerShdw", "shadow"),
        ("reflection", "reflection"),
    ];
    let all = effects.write();
    let named = NAMES.iter().filter_map(|(name, own)| {
        let mut element = all.child(Ns::A, name)?.clone();
        element.local = (*own).into();
        Some(element)
    });
    named.collect()
}

/// A large letter with an effect.
fn letter(samples: &Samples, run: Run) -> DrawTile {
    samples.tile(Frame::paper(56.0, 46.0).margins(2.0, 1.0), move |editor| {
        editor.insert_text("A");
        close_up(editor);
        editor.format_paragraphs(&ParagraphProps {
            justification: Some(Justification::Center),
            ..Default::default()
        });
        let mut large = RunProps {
            bold: Some(true),
            ..RunProps::default()
        };
        large.set_size(54);
        editor.format_text(&large);
        run(editor);
    })
}

pub(super) fn effect_gallery(session: &Rc<WordSession>) -> Gallery {
    let samples = Samples::new(session);
    let choice = |name: &str, run: Run| Choice {
        name: name.to_owned(),
        draw: letter(&samples, Rc::clone(&run)),
        run,
    };
    let looks = TextLook::all().iter().map(|look| {
        let run: Run = Rc::new(move |editor: &mut Editor| give_look(editor, look));
        choice(look.name, run)
    });
    let mut gallery = Gallery::new((56.0, 46.0), 5).part("Looks", looks.collect());
    let groups = [
        ("Shadow", EffectGroup::Shadow, "shadow"),
        ("Reflection", EffectGroup::Reflection, "reflection"),
        ("Glow", EffectGroup::Glow, "glow"),
    ];
    for (title, group, name) in groups {
        let presets = EffectPreset::all(group).into_iter();
        // Text has no shadows on its inside.
        let presets = presets.filter(|preset| !preset.name.starts_with("Inside"));
        let choices = presets.map(|preset| {
            let mut effects = Effects::default();
            preset.apply(&mut effects);
            let new = text_effects(&effects);
            let run: Run = Rc::new(move |editor: &mut Editor| {
                editor.set_text_effects(&[name], &new);
            });
            choice(&preset.name, run)
        });
        gallery = gallery.part(title, choices.collect());
    }
    gallery
        .row("Clear Text Effects", "ClearFormatting", |editor| {
            if let Some(session) = editor.session() {
                session.edit(|editor| {
                    let names = ["glow", "shadow", "reflection", "textOutline", "textFill"];
                    editor.set_text_effects(&names, &[]);
                });
            }
        })
        .rows(&[C::FontDialog])
}

const UNDERLINES: [(UnderlineKind, &str); 17] = [
    (UnderlineKind::Single, "Underline"),
    (UnderlineKind::Double, "Double Underline"),
    (UnderlineKind::Thick, "Thick Underline"),
    (UnderlineKind::Words, "Words Only"),
    (UnderlineKind::Dotted, "Dotted Underline"),
    (UnderlineKind::DottedHeavy, "Thick Dotted Underline"),
    (UnderlineKind::Dash, "Dashed Underline"),
    (UnderlineKind::DashedHeavy, "Thick Dashed Underline"),
    (UnderlineKind::DashLong, "Long Dashes"),
    (UnderlineKind::DashLongHeavy, "Thick Long Dashes"),
    (UnderlineKind::DotDash, "Dot-Dash Underline"),
    (UnderlineKind::DashDotHeavy, "Thick Dot-Dash Underline"),
    (UnderlineKind::DotDotDash, "Dot-Dot-Dash Underline"),
    (
        UnderlineKind::DashDotDotHeavy,
        "Thick Dot-Dot-Dash Underline",
    ),
    (UnderlineKind::Wave, "Wave Underline"),
    (UnderlineKind::WavyHeavy, "Thick Wave Underline"),
    (UnderlineKind::WavyDouble, "Double Wave Underline"),
];

pub(super) fn underline_gallery(session: &Rc<WordSession>) -> Gallery {
    let samples = Samples::new(session);
    let now = session.ask(characters::format).run.underline;
    let choices = UNDERLINES.iter().map(|(kind, name)| {
        let run = move |editor: &mut Editor| {
            let line = characters::format(editor).run.underline;
            let color = line.and_then(|line| line.color);
            let over = RunProps {
                underline: Some(Underline { kind: *kind, color }),
                ..RunProps::default()
            };
            characters::format_text(editor, &over);
        };
        let draw = samples.tile(Frame::of(150.0, 24.0).margins(6.0, 2.0), move |editor| {
            editor.insert_text("Underlined text");
            close_up(editor);
            run(editor);
        });
        Choice::new(*name, draw, run)
    });
    let selected = UNDERLINES
        .iter()
        .position(|(kind, _)| now.as_ref().is_some_and(|now| now.kind == *kind));
    Gallery::new((150.0, 24.0), 1)
        .part("", choices.collect())
        .selected(selected)
        .rows(&[C::FontDialog])
}

// ----- Lists -----

/// The definition of the list at the caret.
fn list_here(session: &WordSession) -> Option<AbstractList> {
    let (list, level) = session.ask(Editor::format).list.flatten()?;
    session.read(|editor| {
        let document = editor.document();
        let numbering = &document.numbering;
        let definition = numbering.definition_of(numbering.list(list)?, &document.styles)?;
        // The level that is seen counts.
        let mut definition = (**definition).clone();
        definition.levels.drain(..usize::from(level).min(8));
        Some(definition)
    })
}

/// Whether the first levels of two lists are the same.
fn looks_first(one: &AbstractList, other: &AbstractList) -> bool {
    let first = |list: &AbstractList| {
        let level = list.levels.first()?;
        let text = level.text.replace(|c: char| c.is_ascii_digit(), "");
        Some((level.format, text, level.run.font_ascii.clone()))
    };
    first(one) == first(other)
}

fn in_list(editor: &mut Editor, list: &AbstractList) {
    // A list that is there is changed, and not taken away.
    editor.remove_list();
    editor.toggle_list(list);
}

fn nothing(samples: &Samples, frame: Frame) -> Choice {
    let draw = samples.tile(frame.margins(4.0, frame.page.1 / 2.0 - 9.0), |editor| {
        editor.insert_text("None");
        close_up(editor);
        editor.format_paragraphs(&ParagraphProps {
            justification: Some(Justification::Center),
            ..Default::default()
        });
    });
    Choice::new("None", draw, |editor| {
        editor.remove_list();
    })
}

pub(super) fn bullet_gallery(session: &Rc<WordSession>) -> Gallery {
    let samples = Samples::new(session);
    let here = list_here(session);
    let mut choices = vec![nothing(&samples, Frame::of(44.0, 44.0))];
    let mut selected = here.is_none().then_some(0);
    for (index, (text, font)) in BULLETS.iter().enumerate() {
        let list = AbstractList::bullets(text, *font);
        if here.as_ref().is_some_and(|here| looks_first(here, &list)) {
            selected = Some(index + 1);
        }
        let draw: DrawTile = Rc::new(move |context, area| draw_symbol(context, text, *font, area));
        let name = format!("Bullet {}", index + 1);
        choices.push(Choice::new(name, draw, move |editor| {
            in_list(editor, &list)
        }));
    }
    Gallery::new((44.0, 44.0), 6)
        .part("Bullet Library", choices)
        .selected(selected)
        .rows(&[C::Indent, C::Outdent, C::BulletDialog])
}

/// Three lines in a list. A line of em dashes stands for a text.
fn list_tile(samples: &Samples, frame: Frame, levels: bool, run: Run) -> DrawTile {
    samples.tile(frame.margins(8.0, 12.0), move |editor| {
        editor.insert_text(
            "\u{2014}\u{2014}\u{2014}\n\u{2014}\u{2014}\u{2014}\n\u{2014}\u{2014}\u{2014}",
        );
        close_up(editor);
        let mut small = RunProps::default();
        small.set_size(28);
        editor.format_text(&small);
        select_all(editor);
        run(editor);
        if levels {
            for level in 1..3 {
                select_paragraph(editor, level);
                editor.set_level(level as u8);
            }
        }
        // The signs of a text are pale, and the numbers are not.
        for index in 0..3 {
            select_paragraph(editor, index);
            super::sample::fade(editor);
        }
    })
}

pub(super) fn number_gallery(session: &Rc<WordSession>) -> Gallery {
    use NumberFormat::{Decimal, LowerLetter, LowerRoman, UpperLetter, UpperRoman};
    const KINDS: [(NumberFormat, &str, &str); 8] = [
        (Decimal, "%1.", "1. 2. 3."),
        (Decimal, "%1)", "1) 2) 3)"),
        (UpperRoman, "%1.", "I. II. III."),
        (UpperLetter, "%1.", "A. B. C."),
        (LowerLetter, "%1)", "a) b) c)"),
        (LowerLetter, "%1.", "a. b. c."),
        (LowerRoman, "%1.", "i. ii. iii."),
        (Decimal, "(%1)", "(1) (2) (3)"),
    ];
    let (samples, frame) = (Samples::new(session), Frame::of(126.0, 99.0));
    let here = list_here(session);
    let mut choices = vec![nothing(&samples, frame)];
    let mut selected = here.is_none().then_some(0);
    for (index, (format, text, name)) in KINDS.iter().enumerate() {
        let list = AbstractList::numbers(*format, text);
        if here.as_ref().is_some_and(|here| looks_first(here, &list)) {
            selected = Some(index + 1);
        }
        let run: Run = Rc::new(move |editor: &mut Editor| in_list(editor, &list));
        let draw = list_tile(&samples, frame, false, Rc::clone(&run));
        choices.push(Choice {
            name: (*name).to_owned(),
            draw,
            run,
        });
    }
    Gallery::new((84.0, 66.0), 3)
        .part("Numbering Library", choices)
        .selected(selected)
        .rows(&[
            C::Indent,
            C::Outdent,
            C::NumberDialog,
            C::NumberValueDialog,
            C::RestartList,
            C::ContinueList,
        ])
}

pub(super) fn outline_gallery(session: &Rc<WordSession>) -> Gallery {
    const KINDS: [(Outline, &str, bool); 7] = [
        (Outline::Parentheses, "1) a) i)", false),
        (Outline::Decimal, "1. 1.1. 1.1.1.", false),
        (Outline::Bullets, "Bullets", false),
        (Outline::Articles, "Article I. Section 1.01", true),
        (Outline::Headings, "1 Heading 1, 1.1 Heading 2", true),
        (Outline::Roman, "I. Heading 1, A. Heading 2", true),
        (Outline::Chapter, "Chapter 1 Heading 1", true),
    ];
    let (samples, frame) = (Samples::new(session), Frame::of(186.0, 126.0));
    let here = list_here(session);
    let mut choices = vec![nothing(&samples, frame)];
    let mut selected = here.is_none().then_some(0);
    for (index, (kind, name, for_headings)) in KINDS.iter().enumerate() {
        let (kind, for_headings) = (*kind, *for_headings);
        let list = AbstractList::outline(kind);
        if here.as_ref().is_some_and(|here| here.looks_like(&list)) {
            selected = Some(index + 1);
        }
        let own = list.clone();
        let run: Run = Rc::new(move |editor: &mut Editor| in_list(editor, &own));
        let draw = list_tile(&samples, frame, true, Rc::clone(&run));
        let run: Run = Rc::new(move |editor: &mut Editor| {
            if for_headings {
                editor.number_headings(list.clone());
            } else {
                in_list(editor, &list);
            }
        });
        choices.push(Choice {
            name: (*name).to_owned(),
            draw,
            run,
        });
    }
    Gallery::new((102.0, 69.0), 4)
        .part("List Library", choices)
        .selected(selected)
        .rows(&[C::Indent, C::Outdent, C::MultilevelDialog])
}

// ----- What is inserted -----

/// Signs that are not on a keyboard.
const SYMBOLS: [(&str, &str); 5] = [
    ("Signs", "©®™°§¶†‡•…–—“”‘’«»¿¡·€£¥¢"),
    ("Mathematics", "±×÷≈≠≤≥∞√∑∏∫∂∆∈∉∩∪⊂∀∃∅"),
    ("Arrows", "←↑→↓↔⇐⇒⇔↩"),
    ("Greek", "αβγδεθλμπρσφψωΓΔΘΛΠΣΦΨΩ"),
    ("Shapes", "■□▪▲△▼◆◇●○★☆✓✗♠♣♥♦"),
];

pub(super) fn symbol_gallery(_: &Rc<WordSession>) -> Gallery {
    let mut gallery = Gallery::new((30.0, 30.0), 11).without_preview();
    for (title, signs) in SYMBOLS {
        let choices = signs.chars().map(|sign| {
            let text = sign.to_string();
            let shown = text.clone();
            let draw: DrawTile = Rc::new(move |context, area| {
                draw_symbol(context, &shown, None, area.inflate(4.0));
            });
            Choice::new(text.clone(), draw, move |editor| {
                characters::insert_sign(editor, &text);
            })
        });
        gallery = gallery.part(title, choices.collect());
    }
    gallery.rows(&[
        C::SymbolDialog,
        C::NonBreakingSpace,
        C::NonBreakingHyphen,
        C::OptionalHyphen,
    ])
}

pub(super) fn word_art_gallery(session: &Rc<WordSession>) -> Gallery {
    let samples = Samples::new(session);
    let choices = TextLook::all().iter().map(|look| {
        let run: Run = Rc::new(move |editor: &mut Editor| give_look(editor, look));
        let draw = letter(&samples, run);
        Choice::new(look.name, draw, move |editor: &mut Editor| {
            let mut text = editor.selected_line();
            if text.is_empty() {
                "Your text here".clone_into(&mut text);
            }
            let anchor = Anchor {
                vertical: (VerticalBase::Paragraph, Place::Offset(0)),
                ..Anchor::default()
            };
            // Four inches and a line of large letters.
            let size = (3_657_600, 914_400);
            let style = ShapeLook::plain_text(StoryId::BODY);
            if editor
                .insert_box(("rect", "WordArt"), size, &anchor, &style)
                .is_none()
            {
                return;
            }
            editor.insert_text(&text);
            select_story(editor);
            let mut large = RunProps {
                bold: Some(true),
                ..RunProps::default()
            };
            large.set_size(72);
            editor.format_text(&large);
            editor.format_paragraphs(&ParagraphProps {
                justification: Some(Justification::Center),
                after: Some(0),
                ..ParagraphProps::default()
            });
            give_look(editor, look);
        })
    });
    Gallery::new((56.0, 46.0), 5)
        .part("", choices.collect())
        .without_preview()
}

/// Selects the text of the story with the caret.
pub(super) fn select_story(editor: &mut Editor) {
    let story = editor.selection().focus.story;
    let document = editor.document();
    let (start, end) = (document.start_of(story), document.end_of(story));
    editor.select(ferroui_word_model::edit::Selection::new(start, end));
}

// ----- Equations -----

/// A gallery with the items of equations, which go to the canvas and not to the editor.
fn equation_items(
    editor: &WordEditor,
    groups: Vec<(ferroui_controls_office::TileGroup, Vec<EquationItem>)>,
    tile: (f64, f64),
    columns: i32,
    done: &Rc<dyn Fn()>,
) -> Ref<ScrollViewer> {
    let tiles = TileGallery::new();
    tiles.set_tile_size(tile.0, tile.1);
    tiles.set_columns(columns);
    tiles.set_margin(Thickness::new(0.0, 0.0, 14.0, 0.0));
    let (groups, items): (Vec<_>, Vec<_>) = groups.into_iter().unzip();
    tiles.set_groups(groups);
    let items: Vec<EquationItem> = items.into_iter().flatten().collect();
    let (weak, done) = (editor.to_ref().downgrade(), Rc::clone(done));
    tiles
        .picked(move |index| {
            let Some(editor) = weak.upgrade() else { return };
            done();
            editor.canvas().focus();
            editor.canvas().insert_equation_item(&items[index]);
        })
        .detach();
    let scroll = ScrollViewer::new();
    scroll.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled);
    scroll.set_max_height(440.0);
    scroll.set_content(Some(Rc::new(tiles)));
    scroll
}

/// The color of texts on the ground of flyouts.
fn ink(editor: &WordEditor) -> media::Color {
    let dark = editor.actual_theme_variant() == Some(ferroui_base::styling::ThemeVariant::dark());
    if dark {
        media::Color::from_rgb(0xF0, 0xF0, 0xF0)
    } else {
        media::Color::from_rgb(0x20, 0x20, 0x20)
    }
}

/// Equations that are ready, and the command for an empty one.
pub(super) fn equation_gallery(
    editor: &WordEditor,
    session: &Rc<WordSession>,
    done: &Rc<dyn Fn()>,
) -> Ref<Control> {
    let group = known_equations();
    let tiles = equation_tile_group(&group, session, ink(editor));
    let stack = StackPanel::new();
    let scroll = equation_items(editor, vec![(tiles, group.items)], (250.0, 54.0), 1, done);
    stack.children().add(scroll);
    let rows = [C::InsertEquation, C::EquationPane]
        .map(super::gallery::Row::Command)
        .into();
    super::gallery::add_rows(&stack, rows, editor, done);
    stack.upcast()
}

pub(super) fn equation_tiles(
    editor: &WordEditor,
    session: &Rc<WordSession>,
    kind: WordFlyout,
    done: &Rc<dyn Fn()>,
) -> Ref<Control> {
    let (groups, tile, columns) = match kind {
        WordFlyout::EquationSymbols => (equation_symbols(), (32.0, 32.0), 12),
        _ => (equation_structures(), (64.0, 54.0), 7),
    };
    let color = ink(editor);
    let groups = groups.into_iter().map(|group| {
        let tiles = equation_tile_group(&group, session, color);
        (tiles, group.items)
    });
    equation_items(editor, groups.collect(), tile, columns, done).upcast()
}

/// A place in parts of a whole.
pub(super) fn part(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect::new(x, y, width, height)
}

/// A gray for sketches.
pub(super) const PALE: u32 = 0xFFB4_BAC4;
