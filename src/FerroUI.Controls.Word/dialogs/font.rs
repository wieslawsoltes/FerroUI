//! The font: what characters look like.

use super::form::{
    above, column, grid, heading, named, nothing, tabs, wide, Check, Choice, Font, FontSize, Form,
    ListField, Number, Picked, Swatch, View,
};
use super::measure::Unit;
use super::preview::{select_paragraph, Preview};
use super::DialogButtons;
use crate::canvas::pen;
use crate::characters;
use crate::languages::Letters;
use ferroui_base::media::DrawingContext;
use ferroui_base::{Point, Rect};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls_office::LANGUAGES;
use ferroui_word_model::edit::{Editor, Format};
use ferroui_word_model::*;
use std::cell::Cell;
use std::rc::Rc;

const UNDERLINES: [(UnderlineKind, &str); 18] = [
    (UnderlineKind::None, "(none)"),
    (UnderlineKind::Single, "Single"),
    (UnderlineKind::Words, "Words only"),
    (UnderlineKind::Double, "Double"),
    (UnderlineKind::Thick, "Thick"),
    (UnderlineKind::Dotted, "Dotted"),
    (UnderlineKind::DottedHeavy, "Heavy dotted"),
    (UnderlineKind::Dash, "Dashed"),
    (UnderlineKind::DashedHeavy, "Heavy dashed"),
    (UnderlineKind::DashLong, "Long dashes"),
    (UnderlineKind::DashLongHeavy, "Heavy long dashes"),
    (UnderlineKind::DotDash, "Dot and dash"),
    (UnderlineKind::DashDotHeavy, "Heavy dot and dash"),
    (UnderlineKind::DotDotDash, "Two dots and dash"),
    (UnderlineKind::DashDotDotHeavy, "Heavy two dots and dash"),
    (UnderlineKind::Wave, "Wave"),
    (UnderlineKind::WavyHeavy, "Heavy wave"),
    (UnderlineKind::WavyDouble, "Double wave"),
];

/// Draws an underline for the list.
fn draw_line(kind: &UnderlineKind, context: &mut DrawingContext, area: Rect) {
    use UnderlineKind::*;
    let color = 0xFF70_7070;
    let middle = (area.y + area.height / 2.0).floor() + 0.5;
    let (dashes, width): (&[f64], f64) = match kind {
        None => return,
        Single | Words => (&[], 1.0),
        Thick => (&[], 2.5),
        Double => {
            for y in [middle - 1.5, middle + 1.5] {
                let (from, to) = (Point::new(area.x, y), Point::new(area.right(), y));
                context.draw_line(&pen(color, 1.0), from, to);
            }
            return;
        }
        Dotted => (&[2.0, 2.0], 1.0),
        DottedHeavy => (&[2.5, 2.5], 2.5),
        Dash => (&[5.0, 3.0], 1.0),
        DashedHeavy => (&[6.0, 3.0], 2.5),
        DashLong => (&[10.0, 4.0], 1.0),
        DashLongHeavy => (&[10.0, 4.0], 2.5),
        DotDash => (&[2.0, 3.0, 7.0, 3.0], 1.0),
        DashDotHeavy => (&[2.5, 3.0, 7.0, 3.0], 2.5),
        DotDotDash => (&[2.0, 2.0, 2.0, 3.0, 7.0, 3.0], 1.0),
        DashDotDotHeavy => (&[2.5, 2.0, 2.5, 3.0, 7.0, 3.0], 2.5),
        Wave | WavyHeavy | WavyDouble => {
            let width = if *kind == WavyHeavy { 2.0 } else { 1.0 };
            let lines: &[f64] = if *kind == WavyDouble {
                &[-2.0, 2.0]
            } else {
                &[0.0]
            };
            for line in lines {
                let (mut x, mut up) = (area.x, true);
                while x + 3.0 <= area.right() {
                    let (one, two) = if up { (1.5, -1.5) } else { (-1.5, 1.5) };
                    let from = Point::new(x, middle + line + one);
                    let to = Point::new(x + 3.0, middle + line + two);
                    context.draw_line(&pen(color, width), from, to);
                    (x, up) = (x + 3.0, !up);
                }
            }
            return;
        }
    };
    let pen = pen(color, width);
    if dashes.is_empty() {
        let (from, to) = (Point::new(area.x, middle), Point::new(area.right(), middle));
        context.draw_line(&pen, from, to);
        return;
    }
    let mut x = area.x;
    for (index, length) in dashes.iter().cycle().enumerate() {
        if x >= area.right() {
            break;
        }
        if index % 2 == 0 {
            let end = (x + length).min(area.right());
            context.draw_line(&pen, Point::new(x, middle), Point::new(end, middle));
        }
        x += length;
    }
}

/// A property that is on or off.
type Field = fn(&mut RunProps) -> &mut Option<bool>;

/// The fields of a font. The dialogs for styles and for find and replace have them too.
pub(super) struct FontFields {
    pub view: View,
    font: Font,
    font_east_asia: Font,
    face: Choice<(bool, bool)>,
    size: FontSize,
    color: Swatch,
    underline: Choice<UnderlineKind>,
    underline_color: Swatch,
    checks: Vec<(Check, Field)>,
    superscript: Check,
    subscript: Check,
    scale: Number,
    spacing: Number,
    position: Number,
    kerns: Check,
    kern: Number,
    ligatures: Choice<Ligatures>,
    number_spacing: Choice<NumberSpacing>,
    number_form: Choice<NumberForm>,
    set: Choice<u8>,
    alternates: Check,
    has_underline: bool,
}

impl FontFields {
    pub fn new(form: &Rc<Form>, format: &Format, under: Vec<View>) -> Self {
        let run = &format.run;
        let font = form.font(format.font.as_deref());
        let font_east_asia = form.font(format.font_east_asia.as_deref());
        let face = run.bold.zip(run.italic);
        let face = form.choice(
            &[
                ((false, false), "Regular"),
                ((false, true), "Italic"),
                ((true, false), "Bold"),
                ((true, true), "Bold Italic"),
            ],
            face.as_ref(),
        );
        let size = form.font_size(run.size);
        let color = form.color(run.color, Some([0, 0, 0]), None);
        let kind = run.underline.map(|underline| underline.kind);
        let options = UNDERLINES.map(|(kind, name)| (kind, name.to_owned()));
        let underline = form.picture_choice(options.to_vec(), kind.as_ref(), draw_line);
        let underline_color = run.underline.map(|line| line.color.unwrap_or(Color::Auto));
        let underline_color = form.color(underline_color, Some([0, 0, 0]), None);
        let effects: [(&str, Option<bool>, Field); 9] = [
            ("Strikethrough", run.strike, |run| &mut run.strike),
            ("Double strikethrough", run.double_strike, |run| {
                &mut run.double_strike
            }),
            ("Shadow", run.shadow, |run| &mut run.shadow),
            ("Outline", run.outline, |run| &mut run.outline),
            ("Emboss", run.emboss, |run| &mut run.emboss),
            ("Engrave", run.imprint, |run| &mut run.imprint),
            ("Small caps", run.small_caps, |run| &mut run.small_caps),
            ("All caps", run.caps, |run| &mut run.caps),
            ("Hidden", run.vanish, |run| &mut run.vanish),
        ];
        let checks: Vec<_> = effects
            .into_iter()
            .map(|(name, value, field)| (form.check(name, value), field))
            .collect();
        let is_at = |place| run.vertical.map(|vertical| vertical == place);
        let superscript = form.check("Superscript", is_at(VerticalPosition::Superscript));
        let subscript = form.check("Subscript", is_at(VerticalPosition::Subscript));

        let scale = form.number(Unit::percent(1, 600), run.scale.map(f64::from), None);
        let fine = Unit::points(20.0, 0.1, -1584.0, 1584.0);
        let spacing = form.number(fine, run.spacing.map(f64::from), None);
        let half = Unit::points(2.0, 0.5, -1584.0, 1584.0);
        let position = form.number(half, run.position.map(f64::from), None);
        let kerns = form.check(
            "Kerning for fonts of at least",
            run.kern.map(|kern| kern > 0),
        );
        let size_unit = Unit::points(2.0, 1.0, 1.0, 1638.0);
        let kern = run.kern.filter(|kern| *kern > 0).or(run.size).unwrap_or(24);
        let kern = form.number(size_unit, Some(f64::from(kern)), None);
        let ligatures = form.choice(
            &[
                (Ligatures::None, "None"),
                (Ligatures::Standard, "Standard only"),
                (Ligatures::StandardContextual, "Standard and contextual"),
                (
                    Ligatures::StandardHistoricalDiscretional,
                    "Historical and discretionary",
                ),
                (Ligatures::All, "All"),
            ],
            Some(&run.ligatures.unwrap_or(Ligatures::None)),
        );
        let number_spacing = form.choice(
            &[
                (NumberSpacing::Default, "Default"),
                (NumberSpacing::Proportional, "Proportional"),
                (NumberSpacing::Tabular, "Tabular"),
            ],
            Some(&run.number_spacing.unwrap_or(NumberSpacing::Default)),
        );
        let number_form = form.choice(
            &[
                (NumberForm::Default, "Default"),
                (NumberForm::Lining, "Lining"),
                (NumberForm::OldStyle, "Old-style"),
            ],
            Some(&run.number_form.unwrap_or(NumberForm::Default)),
        );
        let names: Vec<String> = (1..=20).map(|set| set.to_string()).collect();
        let sets: Vec<(u8, &str)> = [(0, "Default")]
            .into_iter()
            .chain((1..=20).zip(names.iter().map(String::as_str)))
            .collect();
        let first = run.stylistic_sets.as_ref().and_then(|sets| sets.first());
        let set = form.choice(&sets, Some(first.unwrap_or(&0)));
        let alternates = form.check("Use contextual alternates", run.contextual_alternates);

        let all = checks.iter().map(|(check, _)| check.view());
        let effects = grid(
            "*,*,*",
            all.chain([superscript.view(), subscript.view()])
                .collect::<Vec<_>>(),
        );
        let plain = column([
            grid(
                "2*,*,*",
                [
                    above("Font", font.view()),
                    above("Style", face.view()),
                    above("Size", size.view()),
                ],
            ),
            grid(
                "2*,*,*",
                [
                    above("Asian text font", font_east_asia.view()),
                    nothing(),
                    nothing(),
                ],
            ),
            grid(
                "*,2*,*",
                [
                    above("Font color", color.view()),
                    above("Underline", underline.view()),
                    above("Underline color", underline_color.view()),
                ],
            ),
            heading("Effects"),
            effects,
        ]);
        let cells = [
            named("Scale", scale.view()),
            named("Spacing", spacing.view()),
            named("Position", position.view()),
            [kerns.view(), kern.view()],
        ];
        let open = [
            named("Ligatures", ligatures.view()),
            named("Number spacing", number_spacing.view()),
            named("Number forms", number_form.view()),
            named("Stylistic set", set.view()),
            [alternates.view(), nothing()],
        ];
        let fine = column([
            heading("Character spacing"),
            grid("220,180", cells.into_iter().flatten()),
            heading("OpenType features"),
            grid("220,180", open.into_iter().flatten()),
        ]);
        let pages = tabs(vec![("Font", plain), ("Advanced", fine)]);
        let mut parts = vec![pages.upcast()];
        parts.extend(under);
        Self {
            view: column(parts),
            font,
            font_east_asia,
            face,
            size,
            color,
            underline,
            underline_color,
            checks,
            superscript,
            subscript,
            scale,
            spacing,
            position,
            kerns,
            kern,
            ligatures,
            number_spacing,
            number_form,
            set,
            alternates,
            has_underline: run.underline.is_some(),
        }
    }

    /// Fields that exclude each other are never on together.
    pub fn settle(&self, last: &Cell<(bool, bool, bool, bool)>) {
        let now = (
            self.superscript.is_on(),
            self.subscript.is_on(),
            self.checks[0].0.is_on(),
            self.checks[1].0.is_on(),
        );
        let old = last.get();
        if now.0 && now.1 {
            let other = if old.0 {
                &self.superscript
            } else {
                &self.subscript
            };
            other.set(false);
        }
        if now.2 && now.3 {
            self.checks[usize::from(!old.2)].0.set(false);
        }
        last.set((
            self.superscript.is_on(),
            self.subscript.is_on(),
            self.checks[0].0.is_on(),
            self.checks[1].0.is_on(),
        ));
        self.kern.enable(self.kerns.is_on());
    }

    /// What was changed.
    pub fn props(&self, form: &Form) -> RunProps {
        let mut run = RunProps::default();
        if let Some(name) = self.font.changed() {
            let [ascii, high, east, complex] = form.colors.font(&name);
            run.font_ascii = Some(ascii);
            run.font_high_ansi = Some(high);
            run.font_complex = Some(complex);
            if matches!(east, FontRef::Theme(_)) {
                run.font_east_asia = Some(east);
            }
        }
        if let Some(name) = self.font_east_asia.changed() {
            run.font_east_asia = Some(form.colors.font(&name)[2].clone());
        }
        if let Some((bold, italic)) = self.face.changed() {
            (run.bold, run.bold_complex) = (Some(bold), Some(bold));
            (run.italic, run.italic_complex) = (Some(italic), Some(italic));
        }
        if let Some(size) = self.size.changed() {
            run.set_size(size);
        }
        run.color = self.color.changed().map(|color| match color {
            Picked::Color(color) => color,
            Picked::None => Color::Auto,
        });
        let line = self.underline.changed();
        let line_color = self.underline_color.changed();
        if line.is_some() || (line_color.is_some() && self.has_underline) {
            let color = match self.underline_color.get() {
                Some(Picked::Color(Color::Auto)) | None | Some(Picked::None) => None,
                Some(Picked::Color(color)) => Some(color),
            };
            let kind = self.underline.get().unwrap_or(UnderlineKind::Single);
            run.underline = Some(Underline { kind, color });
        }
        for (check, field) in &self.checks {
            *field(&mut run) = check.changed();
        }
        if self.superscript.changed().is_some() || self.subscript.changed().is_some() {
            run.vertical = Some(if self.superscript.is_on() {
                VerticalPosition::Superscript
            } else if self.subscript.is_on() {
                VerticalPosition::Subscript
            } else {
                VerticalPosition::Baseline
            });
        }
        run.scale = self.scale.changed();
        run.spacing = self.spacing.changed();
        run.position = self.position.changed();
        if self.kerns.changed().is_some() || (self.kerns.is_on() && self.kern.is_changed()) {
            let kern = self.kern.whole().unwrap_or(24);
            run.kern = Some(if self.kerns.is_on() { kern } else { 0 });
        }
        run.ligatures = self.ligatures.changed();
        run.number_spacing = self.number_spacing.changed();
        run.number_form = self.number_form.changed();
        run.stylistic_sets = self.set.changed().map(|set| match set {
            0 => Vec::new(),
            set => vec![set],
        });
        run.contextual_alternates = self.alternates.changed();
        run
    }
}

pub(super) fn open(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let format = session.ask(characters::format);
    let sample = session.read(|editor| {
        let range = editor.selection().range();
        let text = editor.document().text_of(&range);
        let line = text.lines().next().unwrap_or_default().trim();
        line.chars().take(40).collect::<String>()
    });
    let sample = match sample.is_empty() {
        true => "Sample text AaBbCc 0123".to_owned(),
        false => sample,
    };
    let preview = Preview::sized(&session, 520.0, 72.0);
    let under = vec![heading("Preview"), preview.clone().upcast()];
    let fields = Rc::new(FontFields::new(form, &format, under));
    let view = fields.view.clone();

    let base = preview.editor(&session, &[(&sample, false)]);
    let (own, show) = (fields.clone(), preview.clone());
    let (weak, last) = (Rc::downgrade(form), Cell::default());
    let start = format.run.clone();
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        own.settle(&last);
        let mut editor = Editor::new(base.document().clone());
        select_paragraph(&mut editor, 0);
        let mut run = start.clone();
        run.style = None;
        run.vanish = None;
        run.change = None;
        run.apply(&own.props(&form));
        editor.format_text(&run);
        editor.format_paragraphs(&ParagraphProps {
            justification: Some(Justification::Center),
            before: Some(200),
            ..ParagraphProps::default()
        });
        show.show(editor.document());
    });
    let weak = Rc::downgrade(form);
    form.show("Font", view, DialogButtons::default(), move || {
        let Some(form) = weak.upgrade() else {
            return true;
        };
        let run = fields.props(&form);
        if !run.is_empty() {
            form.session
                .edit(|editor| characters::format_text(editor, &run));
        }
        true
    })
}

/// Which language the selected text is in, and whether its spelling is checked.
pub(super) fn open_language(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let now = session.ask(characters::format).run;
    let names: Vec<String> = LANGUAGES
        .iter()
        .map(|(_, name)| (*name).to_owned())
        .collect();
    let known = now.language.as_deref();
    let chosen = LANGUAGES.iter().position(|(tag, _)| Some(*tag) == known);
    let list = form.list(&names, chosen, 260.0);
    AutomationProperties::set_name(&list.view(), Some("Language"));
    let skips = form.check("Do not check spelling", now.no_proof);
    let view = wide(
        column([heading("Mark selected text as"), list.view(), skips.view()]),
        340.0,
    );
    let wanted = move |list: &ListField| {
        let index = list.get().filter(|index| Some(*index) != chosen)?;
        let (tag, _) = LANGUAGES.get(index)?;
        let mut run = RunProps::default();
        let language = match Letters::of(tag) {
            Letters::Latin => &mut run.language,
            Letters::EastAsian => &mut run.language_east_asia,
            Letters::Complex => &mut run.language_complex,
        };
        *language = Some((*tag).into());
        Some(run)
    };
    let (own, other) = (list.clone(), session.clone());
    form.on_other(move || {
        if let Some(run) = wanted(&own) {
            other.edit(|editor| editor.set_text_defaults(&run));
        }
        true
    });
    let buttons = DialogButtons {
        other: Some("Set As Default"),
        ..DialogButtons::default()
    };
    form.show("Language", view, buttons, move || {
        let mut run = wanted(&list).unwrap_or_default();
        run.no_proof = skips.changed();
        if !run.is_empty() {
            session.edit(|editor| characters::format_text(editor, &run));
        }
        true
    })
}
