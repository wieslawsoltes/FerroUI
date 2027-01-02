//! Indents, spacing and breaks of paragraphs, and their tab stops.

use super::form::{
    above, column, grid, heading, nothing, row, tabs, Check, Choice, Form, Number, View,
};
use super::measure::Unit;
use super::preview::{select_paragraph, Preview};
use super::DialogButtons;
use crate::commands::WordCommand;
use ferroui_controls::Control;
use ferroui_word_model::edit::Editor;
use ferroui_word_model::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// How the first line begins.
#[derive(Clone, Copy, PartialEq)]
enum Special {
    None,
    First,
    Hanging,
}

/// How high lines are.
#[derive(Clone, Copy, PartialEq)]
enum Lines {
    Single,
    OneAndHalf,
    Double,
    AtLeast,
    Exactly,
    Multiple,
}

/// A property that is on or off.
type Field = fn(&mut ParagraphProps) -> &mut Option<bool>;

/// The fields of a paragraph. The dialog for styles has them too.
pub(super) struct ParagraphFields {
    pub view: View,
    justification: Choice<Justification>,
    outline: Choice<u8>,
    direction: Choice<bool>,
    start: Number,
    end: Number,
    special: Choice<Special>,
    by: Number,
    mirror: Check,
    before: Number,
    after: Number,
    lines: Choice<Lines>,
    at: Number,
    at_points: Number,
    contextual: Check,
    checks: Vec<(
        Check,
        Field,
        bool, // The box says the opposite of the property.
    )>,
    last: Cell<(Option<Special>, Option<Lines>)>,
    /// The indent before, whose first line goes into it.
    hanging: bool,
}

impl ParagraphFields {
    pub fn new(form: &Rc<Form>, props: &ParagraphProps, under: Vec<View>) -> Self {
        let justification = form.choice(
            &[
                (Justification::Start, "Left"),
                (Justification::Center, "Centered"),
                (Justification::End, "Right"),
                (Justification::Both, "Justified"),
                (Justification::Distribute, "Distributed"),
            ],
            props.justification.as_ref(),
        );
        let levels: Vec<(u8, String)> = (0..9)
            .map(|level| (level, format!("Level {}", level + 1)))
            .collect();
        let levels: Vec<(u8, &str)> = [(9, "Body Text")]
            .into_iter()
            .chain(levels.iter().map(|(level, name)| (*level, name.as_str())))
            .collect();
        let outline = form.choice(&levels, Some(&props.outline_level.unwrap_or(9)));
        let direction = form.choice(
            &[(false, "Left-to-right"), (true, "Right-to-left")],
            props.right_to_left.as_ref(),
        );
        // A hanging first line belongs to the indent in the model, and is shown apart from it.
        let first = props.first_line;
        let special = first.map(|first| match first {
            0 => Special::None,
            1.. => Special::First,
            _ => Special::Hanging,
        });
        let hanging = first.unwrap_or(0).min(0);
        let indent = form.twips(-22.0, 22.0);
        let start = form.number(
            indent,
            props.indent_start.map(|start| f64::from(start + hanging)),
            None,
        );
        let end = form.number(indent, props.indent_end.map(f64::from), None);
        let special = form.choice(
            &[
                (Special::None, "(none)"),
                (Special::First, "First line"),
                (Special::Hanging, "Hanging"),
            ],
            special.as_ref(),
        );
        let by = form.number(
            form.twips(0.0, 22.0),
            first
                .filter(|first| *first != 0)
                .map(|first| f64::from(first.abs())),
            None,
        );
        let mirror = form.check("Mirror indents", props.mirror_indents);
        let points = Unit::points(20.0, 6.0, 0.0, 1584.0);
        let space = |value: Option<i32>, auto: Option<bool>| {
            let number = form.number(points, value.map(f64::from), Some("Auto"));
            if auto == Some(true) {
                number.with_word()
            } else {
                number
            }
        };
        let before = space(props.before, props.before_auto);
        let after = space(props.after, props.after_auto);
        let (line, rule) = (props.line, props.line_rule.unwrap_or(LineRule::Auto));
        let lines_now = line.map(|line| match (rule, line) {
            (LineRule::AtLeast, _) => Lines::AtLeast,
            (LineRule::Exact, _) => Lines::Exactly,
            (_, 240) => Lines::Single,
            (_, 360) => Lines::OneAndHalf,
            (_, 480) => Lines::Double,
            _ => Lines::Multiple,
        });
        let lines = form.choice(
            &[
                (Lines::Single, "Single"),
                (Lines::OneAndHalf, "1.5 lines"),
                (Lines::Double, "Double"),
                (Lines::AtLeast, "At least"),
                (Lines::Exactly, "Exactly"),
                (Lines::Multiple, "Multiple"),
            ],
            lines_now.as_ref(),
        );
        let multiple = Unit {
            per: 240.0,
            step: 0.5,
            ..Unit::count(15, 31_680)
        };
        let is_multiple = lines_now == Some(Lines::Multiple);
        let at = form.number(multiple, line.filter(|_| is_multiple).map(f64::from), None);
        let at_points = form.number(
            Unit::points(20.0, 1.0, 0.7, 1584.0),
            line.filter(|_| rule != LineRule::Auto).map(f64::from),
            None,
        );
        let contextual = form.check(
            "Don't add space between paragraphs of the same style",
            props.contextual_spacing,
        );
        let breaks: [(&str, Option<bool>, Field, bool); 6] = [
            (
                "Widow/Orphan control",
                props.widow_control,
                |props| &mut props.widow_control,
                false,
            ),
            (
                "Keep with next",
                props.keep_next,
                |props| &mut props.keep_next,
                false,
            ),
            (
                "Keep lines together",
                props.keep_lines,
                |props| &mut props.keep_lines,
                false,
            ),
            (
                "Page break before",
                props.page_break_before,
                |props| &mut props.page_break_before,
                false,
            ),
            (
                "Suppress line numbers",
                props.suppress_line_numbers,
                |props| &mut props.suppress_line_numbers,
                false,
            ),
            (
                "Don't hyphenate",
                props.suppress_hyphens,
                |props| &mut props.suppress_hyphens,
                false,
            ),
        ];
        let east: [(&str, Option<bool>, Field, bool); 6] = [
            (
                "Use Asian rules for the first and last character",
                props.kinsoku,
                |props| &mut props.kinsoku,
                false,
            ),
            (
                "Allow Latin text to wrap in the middle of a word",
                props.word_wrap,
                |props| &mut props.word_wrap,
                true,
            ),
            (
                "Allow hanging punctuation",
                props.overflow_punctuation,
                |props| &mut props.overflow_punctuation,
                false,
            ),
            (
                "Compress punctuation at the start of a line",
                props.top_line_punctuation,
                |props| &mut props.top_line_punctuation,
                false,
            ),
            (
                "Space between Asian and Latin text",
                props.auto_space_letters,
                |props| &mut props.auto_space_letters,
                false,
            ),
            (
                "Space between Asian text and numbers",
                props.auto_space_digits,
                |props| &mut props.auto_space_digits,
                false,
            ),
        ];
        let make = |(name, value, field, turned): (&str, Option<bool>, Field, bool)| {
            let value = value.map(|value| value != turned);
            (form.check(name, value), field, turned)
        };
        let mut breaks = Vec::from(breaks);
        if props.outline_level.is_some_and(|level| level < 9) {
            breaks.push((
                "Collapsed by default",
                props.collapsed,
                |props| &mut props.collapsed,
                false,
            ));
        }
        let breaks: Vec<_> = breaks.into_iter().map(make).collect();
        let east: Vec<_> = east.into_iter().map(make).collect();

        let at_both = grid("*", [at.view(), at_points.view()]);
        let general = grid(
            "*,*,*",
            [
                above("Alignment", justification.view()),
                above("Outline level", outline.view()),
                above("Direction", direction.view()),
            ],
        );
        let indents = grid(
            "*,*,*,*",
            [
                above("Before text", start.view()),
                above("After text", end.view()),
                above("Special", special.view()),
                above("By", by.view()),
            ],
        );
        let spacing = grid(
            "*,*,*,*",
            [
                above("Before", before.view()),
                above("After", after.view()),
                above("Line spacing", lines.view()),
                above("At", at_both),
            ],
        );
        let plain = column([
            general,
            heading("Indentation"),
            indents,
            mirror.view(),
            heading("Spacing"),
            spacing,
            contextual.view(),
        ]);
        let pagination = column(
            [heading("Pagination")]
                .into_iter()
                .chain(breaks[..4].iter().map(|(check, ..)| check.view()))
                .chain([heading("Formatting exceptions")])
                .chain(breaks[4..].iter().map(|(check, ..)| check.view())),
        );
        let asian = column(east.iter().map(|(check, ..)| check.view()));
        let pages = tabs(vec![
            ("Indents and Spacing", plain),
            ("Line and Page Breaks", pagination),
            ("Asian Typography", asian),
        ]);
        let mut parts = vec![pages.upcast()];
        parts.extend(under);
        Self {
            view: column(parts),
            justification,
            outline,
            direction,
            start,
            end,
            special,
            by,
            mirror,
            before,
            after,
            lines,
            at,
            at_points,
            contextual,
            checks: breaks.into_iter().chain(east).collect(),
            last: Cell::new((first.map(|_| Special::None), lines_now)),
            hanging: hanging != 0,
        }
    }

    /// Gives fields that belong together values that fit.
    pub fn settle(&self) {
        let (special, lines) = (self.special.get(), self.lines.get());
        let (old_special, old_lines) = self.last.replace((special, lines));
        if special != old_special {
            match special {
                Some(Special::None) => self.by.set(None),
                Some(_) if self.by.get().is_none() => self.by.set(Some(720.0)),
                _ => {}
            }
        } else if self.by.get().is_some_and(|by| by > 0.0) && special == Some(Special::None) {
            self.special.set(Some(&Special::First));
            self.last.set((Some(Special::First), lines));
        }
        let in_points = matches!(lines, Some(Lines::AtLeast | Lines::Exactly));
        if lines != old_lines {
            match lines {
                Some(Lines::Multiple) => self.at.set(Some(720.0)),
                Some(Lines::AtLeast | Lines::Exactly) if self.at_points.get().is_none() => {
                    self.at_points.set(Some(240.0));
                }
                _ => {}
            }
            if !matches!(lines, Some(Lines::Multiple)) {
                self.at.set(None);
            }
        } else if !in_points && self.at.is_changed() && self.at.get().is_some() {
            self.lines.set(Some(&Lines::Multiple));
            self.last.set((self.special.get(), Some(Lines::Multiple)));
        }
        self.at.view().set_is_visible(!in_points);
        self.at_points.view().set_is_visible(in_points);
    }

    /// What was changed.
    pub fn props(&self) -> ParagraphProps {
        let mut props = ParagraphProps {
            justification: self.justification.changed(),
            outline_level: self.outline.changed(),
            right_to_left: self.direction.changed(),
            mirror_indents: self.mirror.changed(),
            contextual_spacing: self.contextual.changed(),
            indent_end: self.end.changed(),
            ..ParagraphProps::default()
        };
        if self.special.changed().is_some() || self.by.is_changed() || self.start.is_changed() {
            let by = self.by.whole().unwrap_or(0);
            let first = match self.special.get() {
                Some(Special::First) => Some(by),
                Some(Special::Hanging) => Some(-by),
                Some(Special::None) => Some(0),
                None => None,
            };
            if self.special.changed().is_some() || self.by.is_changed() {
                props.first_line = first;
            }
            let hangs = self.hanging || self.special.get() == Some(Special::Hanging);
            if self.start.is_changed() || hangs {
                props.indent_start = self
                    .start
                    .whole()
                    .map(|start| start - first.unwrap_or(0).min(0));
            }
        }
        for (number, value, auto) in [
            (&self.before, &mut props.before, &mut props.before_auto),
            (&self.after, &mut props.after, &mut props.after_auto),
        ] {
            if number.is_changed() {
                *value = number.whole();
                *auto = Some(number.is_word());
            }
        }
        if self.lines.changed().is_some() || self.at.is_changed() || self.at_points.is_changed() {
            let line = match self.lines.get() {
                Some(Lines::Single) => Some((240, LineRule::Auto)),
                Some(Lines::OneAndHalf) => Some((360, LineRule::Auto)),
                Some(Lines::Double) => Some((480, LineRule::Auto)),
                Some(Lines::Multiple) => self.at.whole().map(|line| (line, LineRule::Auto)),
                Some(Lines::AtLeast) => {
                    self.at_points.whole().map(|line| (line, LineRule::AtLeast))
                }
                Some(Lines::Exactly) => self.at_points.whole().map(|line| (line, LineRule::Exact)),
                None => None,
            };
            props.line = line.map(|(line, _)| line);
            props.line_rule = line.map(|(_, rule)| rule);
        }
        for (check, field, turned) in &self.checks {
            *field(&mut props) = check.changed().map(|on| on != *turned);
        }
        props
    }
}

const BEFORE: &str = "Previous paragraph previous paragraph previous paragraph previous paragraph previous paragraph previous paragraph previous paragraph previous paragraph.";
const SAMPLE: &str = "Sample text sample text sample text sample text sample text sample text sample text sample text sample text sample text sample text sample text sample text sample text sample text sample text.";
const AFTER: &str = "Following paragraph following paragraph following paragraph following paragraph following paragraph following paragraph following paragraph following paragraph.";

/// A preview of a paragraph between two others.
pub(super) fn sample(preview: &Preview, form: &Form) -> Document {
    let mut editor = preview.editor(
        &form.session,
        &[(BEFORE, true), (SAMPLE, false), (AFTER, true)],
    );
    let start = editor.document().start_of(StoryId::BODY);
    let end = editor.document().end_of(StoryId::BODY);
    editor.select(ferroui_word_model::edit::Selection::new(start, end));
    let mut run = RunProps::default();
    run.set_size(12);
    editor.format_text(&run);
    editor.format_paragraphs(&ParagraphProps {
        before: Some(0),
        after: Some(0),
        line: Some(240),
        line_rule: Some(LineRule::Auto),
        ..ParagraphProps::default()
    });
    editor.document().clone()
}

pub(super) fn open(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let format = session.ask(|editor| editor.format());
    let preview = Preview::sized(&session, 560.0, 118.0);
    let weak = Rc::downgrade(form);
    let more = form.button("Tabs\u{2026}", move || {
        if let Some(form) = weak.upgrade() {
            form.go_on_with(WordCommand::TabsDialog);
        }
    });
    let under = vec![
        heading("Preview"),
        preview.clone().upcast::<Control>(),
        row([more.upcast()]),
    ];
    let fields = Rc::new(ParagraphFields::new(form, &format.paragraph, under));
    let view = fields.view.clone();
    let base = sample(&preview, form);
    let (own, start) = (fields.clone(), format.paragraph.clone());
    form.on_change(move || {
        own.settle();
        let mut editor = Editor::new(base.clone());
        select_paragraph(&mut editor, 1);
        let mut props = start.clone();
        props.apply(&own.props());
        // In the scale of the small text, and only what moves text.
        let small = |value: Option<i32>| value.map(|value| value / 2);
        editor.format_paragraphs(&ParagraphProps {
            justification: props.justification,
            right_to_left: props.right_to_left,
            indent_start: small(props.indent_start),
            indent_end: small(props.indent_end),
            first_line: small(props.first_line),
            before: small(props.before),
            after: small(props.after),
            line: match props.line_rule {
                Some(LineRule::Auto) | None => props.line,
                _ => small(props.line),
            },
            line_rule: props.line_rule,
            ..ParagraphProps::default()
        });
        preview.show(editor.document());
    });
    form.show("Paragraph", view, DialogButtons::default(), move || {
        let props = fields.props();
        if !props.is_empty() {
            session.edit(|editor| editor.format_paragraphs(&props));
        }
        true
    })
}

pub(super) fn open_tabs(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let format = session.ask(|editor| editor.format());
    let usual = session.read(|editor| editor.document().settings.default_tab());
    let known: Vec<Tab> = format.paragraph.tabs.unwrap_or_default();
    let known = known.into_iter().filter(|tab| tab.kind != TabKind::Clear);
    let stops: Rc<RefCell<Vec<Tab>>> = Rc::new(RefCell::new(known.collect()));
    let unit = form.twips(-22.0, 22.0);
    let names = move |stops: &[Tab]| -> Vec<String> {
        stops
            .iter()
            .map(|tab| unit.format(f64::from(tab.position)))
            .collect()
    };
    let position = form.number(unit, None, None);
    let list = form.list(&names(&stops.borrow()), None, 150.0);
    let default = form.number(form.twips(0.0, 22.0), Some(f64::from(usual)), None);
    let kind = form.radio(
        &[
            (TabKind::Start, "Left"),
            (TabKind::Center, "Center"),
            (TabKind::End, "Right"),
            (TabKind::Decimal, "Decimal"),
            (TabKind::Bar, "Bar"),
        ],
        Some(&TabKind::Start),
    );
    let leader = form.radio(
        &[
            (TabLeader::None, "None"),
            (TabLeader::Dot, "Dots \u{2026}\u{2026}"),
            (TabLeader::Hyphen, "Dashes -----"),
            (TabLeader::Underscore, "Line ____"),
            (TabLeader::MiddleDot, "Middle dots \u{B7}\u{B7}\u{B7}\u{B7}"),
        ],
        Some(&TabLeader::None),
    );
    // The stop at the position that is written, which is added or changed.
    let set = {
        let (stops, position, kind, leader, list) = (
            stops.clone(),
            position.clone(),
            kind.clone(),
            leader.clone(),
            list.clone(),
        );
        Rc::new(move || {
            let Some(at) = position.whole() else { return };
            let tab = Tab {
                position: at,
                kind: kind.get().unwrap_or(TabKind::Start),
                leader: leader.get().unwrap_or(TabLeader::None),
            };
            let mut stops = stops.borrow_mut();
            stops.retain(|known| known.position != at);
            stops.push(tab);
            stops.sort_by_key(|tab| tab.position);
            let index = stops.iter().position(|known| known.position == at);
            list.fill(&names(&stops), index);
        })
    };
    let own = set.clone();
    let add = form.button("Set", move || own());
    let (own, field, shown) = (stops.clone(), position.clone(), list.clone());
    let remove = form.button("Clear", move || {
        let mut stops = own.borrow_mut();
        if let Some(at) = field.whole() {
            stops.retain(|known| known.position != at);
        }
        shown.fill(&names(&stops), None);
        field.set(None);
    });
    let (own, field, shown) = (stops.clone(), position.clone(), list.clone());
    let remove_all = form.button("Clear All", move || {
        own.borrow_mut().clear();
        shown.fill(&[], None);
        field.set(None);
    });
    let (own, field, shown) = (stops.clone(), position.clone(), list.clone());
    let (kinds, leaders) = (kind.clone(), leader.clone());
    let chosen = Cell::new(None);
    form.on_change(move || {
        let now = shown.get();
        if chosen.replace(now) == now {
            return;
        }
        if let Some(tab) = now.and_then(|index| own.borrow().get(index).copied()) {
            field.set(Some(f64::from(tab.position)));
            kinds.set(&tab.kind);
            leaders.set(&tab.leader);
        }
    });
    let left = column([
        above("Tab stop position", position.view()),
        list.view(),
        above("Default tab stops", default.view()),
    ]);
    let right = column([
        heading("Alignment"),
        grid("*,*", kind.views()),
        heading("Leader"),
        grid("*,*", leader.views()),
        nothing(),
        row([add.upcast(), remove.upcast(), remove_all.upcast()]),
    ]);
    let view = grid("180,300", [left, right]);
    form.show("Tabs", view, DialogButtons::default(), move || {
        // A position that was written and not set counts as well.
        if position.is_changed() && position.get().is_some() {
            set();
        }
        session.edit(|editor| {
            editor.set_tabs(&stops.borrow());
            if let Some(tab) = default.changed().filter(|tab| *tab > 0) {
                editor.change_settings(|settings| {
                    settings.set_value("defaultTabStop", tab.to_string());
                });
            }
        });
        true
    })
}
