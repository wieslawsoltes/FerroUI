//! Galleries for texts: WordArt, colors, bullets and numbers.

use super::gallery::{palette, Choice, Gallery, Row};
use super::sample::{inside, Samples};
use super::slides::write;
use crate::commands::EditorCommand as C;
use crate::editor::{FormatSection, PresentationEditor};
use crate::flyouts::EditorFlyout;
use ferroui_base::{Point, Ref, Size};
use ferroui_controls::{Control, StackPanel};
use ferroui_controls_office::{language_name, DrawTile, PaletteColor, TileLabels, LANGUAGES};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::TextWarp;
use ferroui_drawingml::looks::{EffectGroup, EffectPreset, TextLook};
use ferroui_drawingml::text::{
    Autofit, BodyProperties, BulletFont, CharacterProperties, ParagraphProperties, TextAlignment, TextAnchor, TextBody,
    TextFont, TextWrap, WarpReference,
};
use ferroui_drawingml::transform::Transform2D;
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_presentation::edit::{Editor, ListKind, TextPlace};
use ferroui_presentation::model::Shape;
use std::rc::Rc;
use std::sync::Arc;

/// A box for a text in the middle of a sample.
fn text_sample(area: Size, text: &str, properties: &CharacterProperties) -> Shape {
    let mut body = TextBody::new(text);
    let range = body.all();
    body.change_characters(range, |own| own.clone_from(properties));
    let centered = ParagraphProperties { alignment: Some(TextAlignment::Center), ..ParagraphProperties::default() };
    body.change_paragraphs(body.all(), |own| own.clone_from(&centered));
    body.properties = Arc::new(BodyProperties {
        anchor: Some(TextAnchor::Center),
        wrap: Some(TextWrap::None),
        ..BodyProperties::default()
    });
    Shape::text_box(body, inside(area, 2.0))
}

/// The properties of a look, as they are put over what a text has.
fn take_look(editor: &mut Editor, look: &TextLook) {
    editor.format_characters("WordArt Style", &look.properties());
}

fn looks(editor: &Editor, run: impl Fn(&mut Editor, &'static TextLook) + Clone + 'static) -> Vec<Choice> {
    let area = Size::new(74.0, 62.0);
    let all = TextLook::all();
    let samples = Samples::new(editor, area, move |_, _| {
        let sample = |look: &TextLook| {
            let properties = CharacterProperties { size: Some(3_600), bold: Some(true), ..look.properties() };
            text_sample(area, "A", &properties)
        };
        all.iter().map(sample).collect()
    });
    let choice = |(index, look): (usize, &'static TextLook)| {
        let run = run.clone();
        Choice::new(look.name, samples.tile(index), move |editor: &mut Editor| run(editor, look))
    };
    all.iter().enumerate().map(choice).collect()
}

/// The looks for a text that is there.
pub(super) fn style_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let clear = |editor: &PresentationEditor| {
            let Some(session) = editor.session() else { return };
            session.edit(|editor| {
                editor.change_characters("Clear WordArt", |own, _| {
                    (own.fill, own.line, own.effects) = (None, None, None);
                })
            });
        };
        let gallery = Gallery::new((52.0, 44.0), 5).part("", looks(editor, take_look));
        Some(gallery.row("Clear WordArt", "ClearFormatting", true, clear))
    })
}

/// The looks for a new text.
pub(super) fn insert_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let gallery = editor.session()?.read(|editor| {
        let insert = |editor: &mut Editor, look: &'static TextLook| {
            let (width, height) = editor.document().sheet_size(editor.view());
            let (own_width, own_height) = (EMU_PER_INCH * 6, EMU_PER_INCH);
            let place = ferroui_drawingml::transform::EmuRect::new(
                (width - own_width) / 2,
                (height - own_height) / 2,
                own_width,
                own_height,
            );
            let mut body = TextBody::new("Your text here");
            let properties = CharacterProperties { size: Some(5_400), ..look.properties() };
            body.change_characters(body.all(), |own| own.clone_from(&properties));
            let centered =
                ParagraphProperties { alignment: Some(TextAlignment::Center), ..ParagraphProperties::default() };
            body.change_paragraphs(body.all(), |own| own.clone_from(&centered));
            body.properties = Arc::new(BodyProperties {
                wrap: Some(TextWrap::None),
                autofit: Some(Autofit::Shape),
                ..BodyProperties::default()
            });
            if let Some(id) = editor.insert_shape("Insert WordArt", Shape::text_box(body, place), "WordArt") {
                editor.edit_shape(TextPlace { shape: id, cell: None }, true);
            }
        };
        Gallery::new((52.0, 44.0), 5).part("", looks(editor, insert))
    });
    Some(gallery)
}

/// The effects for the letters.
pub(super) fn effect_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let area = Size::new(64.0, 56.0);
        let groups =
            [("Shadow", EffectGroup::Shadow), ("Reflection", EffectGroup::Reflection), ("Glow", EffectGroup::Glow)];
        let mut gallery = Gallery::new((52.0, 46.0), 7);
        for (title, group) in groups {
            let presets = EffectPreset::all(group);
            let seen = presets.clone();
            let samples = Samples::new(editor, area, move |_, _| {
                let sample = |preset: &EffectPreset| {
                    let mut effects = Default::default();
                    preset.apply(&mut effects);
                    let effects = Some(Arc::new(effects));
                    let properties = CharacterProperties {
                        size: Some(3_000),
                        bold: Some(true),
                        effects,
                        ..CharacterProperties::default()
                    };
                    text_sample(area, "A", &properties)
                };
                seen.iter().map(sample).collect()
            });
            let choices = presets.into_iter().enumerate().map(|(index, preset)| {
                Choice::new(preset.name.clone(), samples.tile(index), move |editor: &mut Editor| {
                    editor.change_characters("Text Effects", |own, resolved| {
                        let mut effects = resolved.effects.as_deref().cloned().unwrap_or_default();
                        preset.apply(&mut effects);
                        own.effects = Some(Arc::new(effects));
                    });
                })
            });
            gallery = gallery.part(title, choices.collect());
        }
        Some(gallery)
    })
}

/// The forms for a text, with the names they have in PowerPoint.
const PATHS: [(&str, &str); 4] =
    [("Arch", "textArchUp"), ("Arch: Down", "textArchDown"), ("Circle", "textCircle"), ("Button", "textButton")];
const WARPS: [(&str, &str); 36] = [
    ("Square", "textPlain"),
    ("Stop", "textStop"),
    ("Triangle: Up", "textTriangle"),
    ("Triangle: Down", "textTriangleInverted"),
    ("Chevron: Up", "textChevron"),
    ("Chevron: Down", "textChevronInverted"),
    ("Ring: Inside", "textRingInside"),
    ("Ring: Outside", "textRingOutside"),
    ("Arch: Up, Pour", "textArchUpPour"),
    ("Arch: Down, Pour", "textArchDownPour"),
    ("Circle: Pour", "textCirclePour"),
    ("Button: Pour", "textButtonPour"),
    ("Curve: Up", "textCurveUp"),
    ("Curve: Down", "textCurveDown"),
    ("Can: Up", "textCanUp"),
    ("Can: Down", "textCanDown"),
    ("Wave: Down", "textWave1"),
    ("Wave: Up", "textWave2"),
    ("Double Wave: Down, Up", "textDoubleWave1"),
    ("Double Wave: Up, Down", "textWave4"),
    ("Inflate", "textInflate"),
    ("Deflate", "textDeflate"),
    ("Inflate: Bottom", "textInflateBottom"),
    ("Deflate: Bottom", "textDeflateBottom"),
    ("Inflate: Top", "textInflateTop"),
    ("Deflate: Top", "textDeflateTop"),
    ("Deflate, Inflate", "textDeflateInflate"),
    ("Deflate, Inflate, Deflate", "textDeflateInflateDeflate"),
    ("Fade: Right", "textFadeRight"),
    ("Fade: Left", "textFadeLeft"),
    ("Fade: Up", "textFadeUp"),
    ("Fade: Down", "textFadeDown"),
    ("Slant: Up", "textSlantUp"),
    ("Slant: Down", "textSlantDown"),
    ("Cascade: Up", "textCascadeUp"),
    ("Cascade: Down", "textCascadeDown"),
];

/// What a text is bent into.
pub(super) fn transform_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let area = Size::new(96.0, 72.0);
        // Letters that follow a path are outside of it, so that one has more room around it.
        let forms = |forms: &'static [(&'static str, &'static str)], text: &'static str, size: i32, margin: f64| {
            let place = Transform2D::new(inside(area, margin));
            let samples = Samples::new(editor, area, move |_, _| {
                let sample = |(_, name): &(&str, &str)| {
                    let properties = CharacterProperties { size: Some(size), ..CharacterProperties::default() };
                    let mut shape = text_sample(area, text, &properties);
                    shape.set_transform(Some(place));
                    let body = Arc::make_mut(&mut shape.text_mut().properties);
                    body.warp = Some(Arc::new(WarpReference::new(TextWarp::from_name(name))));
                    shape
                };
                forms.iter().map(sample).collect()
            });
            let choice = |(index, (name, form)): (usize, &(&str, &'static str))| {
                let form = TextWarp::from_name(form);
                Choice::new(*name, samples.tile(index), move |editor: &mut Editor| {
                    editor.bend_text(form);
                })
            };
            forms.iter().enumerate().map(choice).collect::<Vec<_>>()
        };
        let straight = forms(&[("No Transform", "")], "abc", 1_800, 0.0);
        let gallery = Gallery::new((64.0, 48.0), 6);
        let gallery =
            gallery.part("No Transform", straight).part("Follow Path", forms(&PATHS, "along a path", 1_200, 16.0));
        Some(gallery.part("Warp", forms(&WARPS, "abcde", 1_800, 6.0)))
    })
}

/// A selected color of the text for a palette.
fn color_of(fill: Option<&Fill>) -> Option<PaletteColor> {
    match fill? {
        Fill::Solid(color) => PaletteColor::from_drawing(color),
        _ => None,
    }
}

pub(super) fn set_text_color(editor: &mut Editor, color: PaletteColor) {
    let fill = color.to_drawing().map_or(Fill::None, Fill::Solid);
    editor.format_characters("Font Color", &CharacterProperties { fill: Some(fill), ..Default::default() });
}

pub(super) fn set_highlight(editor: &mut Editor, color: PaletteColor) {
    editor.change_characters("Text Highlight Color", |own, _| own.highlight = color.to_drawing());
}

pub(super) fn set_text_outline(editor: &mut Editor, color: PaletteColor) {
    editor.change_characters("Text Outline", |own, resolved| {
        let mut line = resolved.line.as_deref().cloned().unwrap_or_default();
        line.fill = Some(color.to_drawing().map_or(Fill::None, Fill::Solid));
        own.line = Some(Arc::new(line));
    });
}

fn with_rows(
    palette: Ref<ferroui_controls_office::ColorPalette>,
    rows: Vec<Row>,
    editor: &PresentationEditor,
    done: &Rc<dyn Fn()>,
) -> Ref<Control> {
    let stack = StackPanel::new();
    stack.children().add(palette);
    super::gallery::add_rows(&stack, rows, editor, done);
    stack.upcast()
}

fn format_row(text: &str) -> Row {
    let run = |editor: &PresentationEditor| {
        editor.show_format(FormatSection::TextFill);
    };
    Row::Other(text.to_owned(), "FormatPane", true, Rc::new(run))
}

pub(super) fn color_palette(editor: &PresentationEditor, done: &Rc<dyn Fn()>) -> Option<Ref<Control>> {
    let selected = color_of(editor.status()?.text.characters.fill.as_ref());
    let remember = |editor: &PresentationEditor, color| editor.remember_choice(EditorFlyout::FontColor, color);
    let palette = palette(editor, None, selected, done, set_text_color, remember);
    Some(with_rows(palette, vec![format_row("Gradient and More…")], editor, done))
}

pub(super) fn outline_palette(editor: &PresentationEditor, done: &Rc<dyn Fn()>) -> Option<Ref<Control>> {
    let status = editor.status()?;
    let selected = color_of(status.text.characters.line.as_ref().and_then(|line| line.fill.as_ref()));
    let remember = |editor: &PresentationEditor, color| editor.remember_choice(EditorFlyout::TextOutline, color);
    let palette = palette(editor, Some("No Outline"), selected, done, set_text_outline, remember);
    Some(with_rows(palette, vec![format_row("Width and More…")], editor, done))
}

pub(super) fn highlight_palette(editor: &PresentationEditor, done: &Rc<dyn Fn()>) -> Option<Ref<Control>> {
    let selected = editor.status()?.text.characters.highlight.as_ref().and_then(PaletteColor::from_drawing);
    let remember = |editor: &PresentationEditor, color| editor.remember_choice(EditorFlyout::Highlight, color);
    Some(palette(editor, Some("No Color"), selected, done, set_highlight, remember).upcast())
}

/// Three paragraphs with bullets or numbers of a kind.
fn list_sample(kind: Option<&ListKind>, area: Size) -> Shape {
    let Some(kind) = kind else {
        return text_sample(area, "None", &CharacterProperties { size: Some(1_100), ..CharacterProperties::default() });
    };
    // A line of em dashes stands for a text.
    let mut body = TextBody::new("———\n———\n———");
    body.change_characters(body.all(), |own| own.size = Some(1_200));
    body.change_paragraphs(body.all(), |own| {
        own.bullet = Some(kind.bullet());
        let font = match kind {
            ListKind::Bullet(_, Some(font)) => font,
            _ => "+mj-lt",
        };
        own.bullet_font = Some(BulletFont::Own(TextFont::new(font)));
        (own.margin_start, own.indent) = (Some(190_500), Some(-190_500));
    });
    body.properties = Arc::new(BodyProperties {
        anchor: Some(TextAnchor::Center),
        left: Some(38_100),
        right: Some(0),
        top: Some(0),
        bottom: Some(0),
        ..BodyProperties::default()
    });
    Shape::text_box(body, inside(area, 2.0))
}

pub(super) fn list_gallery(editor: &PresentationEditor, has_numbers: bool) -> Option<Gallery> {
    let session = editor.session()?;
    let current = editor.status()?.text.paragraph.bullet.clone();
    session.read(|editor| {
        let all: &'static [ListKind] = if has_numbers { &ListKind::NUMBERS } else { &ListKind::BULLETS };
        let area = Size::new(74.0, 64.0);
        let samples = Samples::new(editor, area, move |_, _| {
            std::iter::once(None).chain(all.iter().map(Some)).map(|kind| list_sample(kind, area)).collect()
        });
        let none = Choice::new("None", samples.tile(0), |editor: &mut Editor| {
            editor.set_list(None);
        });
        let kinds = all.iter().enumerate().map(|(index, kind)| {
            let name = match kind {
                ListKind::Number(scheme, _) => [1, 2, 3].map(|number| scheme.format(number)).join(" "),
                _ => format!("Bullets {}", index + 1),
            };
            Choice::new(name, samples.tile(index + 1), move |editor: &mut Editor| {
                editor.set_list(Some(kind));
            })
        });
        let is_current = |kind: &ListKind| current.as_ref() == Some(&kind.bullet());
        let selected = all.iter().position(is_current).map_or(0, |index| index + 1);
        let gallery = Gallery::new((74.0, 64.0), 4).labels(TileLabels::None).selected(Some(selected));
        let gallery = gallery.part("", std::iter::once(none).chain(kinds).collect());
        Some(gallery.rows(&[C::IncreaseIndent, C::DecreaseIndent, C::BulletOptions]))
    })
}

/// Signs that are not on a keyboard, in groups.
const SYMBOLS: [(&str, &str); 6] = [
    ("Signs", "©®™°§¶†‡•…–—“”‘’«»¿¡·"),
    ("Currency", "€£¥¢₹₽₩₿"),
    ("Mathematics", "±×÷≈≠≤≥∞√∑∏∫∂∆∇∈∉∩∪⊂⊃∀∃∅"),
    ("Arrows", "←↑→↓↔↕⇐⇒⇔↩↪"),
    ("Greek", "αβγδεζηθικλμνξοπρστυφχψωΓΔΘΛΞΠΣΦΨΩ"),
    ("Shapes", "■□▪▫▲△▼▽◆◇○●◦★☆✓✔✗✘♠♣♥♦"),
];

pub(super) fn symbol_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let area = Size::new(34.0, 34.0);
        let mut gallery = Gallery::new((30.0, 30.0), 12).without_preview();
        gallery.spacing = 1.0;
        for (title, signs) in SYMBOLS {
            let samples = Samples::new(editor, area, move |_, _| {
                let properties = CharacterProperties { size: Some(1_500), ..CharacterProperties::default() };
                signs.chars().map(|sign| text_sample(area, &sign.to_string(), &properties)).collect()
            });
            let choices = signs.chars().enumerate().map(|(index, sign)| {
                Choice::new(sign.to_string(), samples.tile(index), move |editor: &mut Editor| {
                    editor.insert_text(&sign.to_string());
                })
            });
            gallery = gallery.part(title, choices.collect());
        }
        Some(gallery)
    })
}

/// The languages: those of the presentation, then all.
pub(super) fn language_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let (used, current) =
        editor.session()?.read(|editor| (editor.languages(), editor.text_format().characters.language));
    let choice = |tag: &str| {
        let code = tag.split('-').next().unwrap_or(tag).to_uppercase();
        let draw: DrawTile = Rc::new(move |context, rect| {
            write(context, &code, "Inter", 11.0, 0xFF2F_80DA, Point::new(rect.x + 6.0, rect.y + 5.0));
        });
        let tag = tag.to_owned();
        Choice::new(language_name(&tag).to_owned(), draw, move |editor: &mut Editor| {
            editor.set_language(&tag);
        })
    };
    let all =
        LANGUAGES.iter().map(|(tag, _)| *tag).filter(|tag| used.iter().all(|used| !used.eq_ignore_ascii_case(tag)));
    let selected = current.and_then(|current| used.iter().position(|used| *used == current));
    let gallery = Gallery::new((38.0, 26.0), 1).labels(TileLabels::Beside(210.0)).without_preview();
    let gallery = gallery.part("In This Presentation", used.iter().map(|tag| choice(tag)).collect());
    Some(gallery.part("All Languages", all.map(choice).collect()).selected(selected).rows(&[C::SkipSpelling]))
}
