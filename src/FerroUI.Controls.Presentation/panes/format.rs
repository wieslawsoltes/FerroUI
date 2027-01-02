//! The pane with everything about the look of the selected shapes, or of the background.

use super::form::{first, Form, Number};
use super::text::{add_bullets, add_characters, add_paragraph};
use super::Pane;
use crate::editor::PresentationEditor;
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::Control;
use ferroui_controls_office::format::{
    add_bevel, add_chart, add_fill, add_glow, add_line, add_rotation, add_shadow, add_shape_fill, choose, FillPlace,
    SeenFill, ACCENT,
};
use ferroui_drawingml::color::{DrawingColor, TransformKind};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::picture::PictureEffect;
use ferroui_drawingml::text::{Autofit, BodyProperties, CharacterProperties, TextAnchor, TextWrap, VerticalText};
use ferroui_openxml::units::{EMU_PER_INCH, EMU_PER_POINT};
use ferroui_presentation::edit::{Editor, MediaPlayback, MediaStart};
use ferroui_presentation::model::{Background, MediaCut, Shape, ShapeLock};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The editor of the pane, which the buttons for files need.
type HeldEditor = Rc<RefCell<Option<WeakRef<PresentationEditor>>>>;

pub(super) struct FormatPane {
    form: Form,
    control: Ref<Control>,
    editor: HeldEditor,
    changes: RefCell<Option<ferroui_base::reactive::Subscription>>,
}

impl Pane for FormatPane {
    fn control(&self) -> Ref<Control> {
        self.control.clone()
    }

    fn set_editor(&self, editor: Option<&PresentationEditor>) {
        *self.editor.borrow_mut() = editor.map(|editor| editor.to_ref().downgrade());
        let session = editor.and_then(|editor| editor.session());
        *self.changes.borrow_mut() = session.as_ref().map(|session| {
            let form = self.form.clone();
            session.changed(move |_| form.update())
        });
        self.form.set_session(session.as_ref());
    }

    fn show_section(&self, title: &str) -> bool {
        self.form.show_section(title)
    }
}

impl FormatPane {
    pub fn create() -> Rc<dyn Pane> {
        let form = Form::new();
        let editor: HeldEditor = Rc::default();
        add_background(&form, &editor);
        add_chart(&form);
        add_shape_fill(&form, picture_of(&editor));
        add_line(&form);
        add_text_fill(&form);
        add_shadow(&form);
        add_glow(&form);
        add_bevel(&form);
        add_rotation(&form);
        add_picture(&form);
        add_zoom(&form);
        add_playback(&form);
        add_size(&form);
        add_characters(&form);
        add_bullets(&form);
        add_paragraph(&form);
        add_text_box(&form);
        add_alt_text(&form);
        let control = super::frame("Format", &editor, None, form.panel().clone().upcast()).upcast();
        Rc::new(Self { form, control, editor, changes: RefCell::default() })
    }
}

fn has_shapes(editor: &Editor) -> bool {
    !editor.selection().is_empty()
}

/// Whether whole shapes are selected, and not a part of a chart.
fn is_whole(editor: &Editor) -> bool {
    has_shapes(editor) && editor.chart_part().is_none()
}

pub(super) fn inches(emu: i64) -> f64 {
    emu as f64 / EMU_PER_INCH as f64
}

pub(super) fn from_inches(inches: f64) -> i64 {
    (inches * EMU_PER_INCH as f64).round() as i64
}

fn points(emu: i64) -> f64 {
    emu as f64 / EMU_PER_POINT as f64
}

fn from_points(points: f64) -> i64 {
    (points * EMU_PER_POINT as f64).round() as i64
}

fn degrees(angle: i32) -> f64 {
    f64::from(angle) / 60_000.0
}

/// Asks for the file of a picture for what is selected.
fn picture_of(editor: &HeldEditor) -> Option<Rc<dyn Fn()>> {
    let editor = Rc::clone(editor);
    Some(Rc::new(move || {
        let held = editor.borrow().as_ref().and_then(WeakRef::upgrade);
        if let Some(editor) = held {
            editor.fill_with_picture_file();
        }
    }))
}

fn add_background(form: &Form, editor: &HeldEditor) {
    let part = form.section("Background", true, |editor| !has_shapes(editor));
    part.check(
        "Hide background graphics",
        |editor| Some(!editor.sheet().shows_master_shapes()),
        |editor, hides| {
            editor.set_shows_master_shapes(!hides);
        },
    );
    let get = |editor: &Editor| -> Option<SeenFill> {
        let context = editor.document().context(&editor.sheet());
        context.background().map(|fill| (fill.value, fill.placeholder)).or(Some((Fill::None, None)))
    };
    let set = |editor: &mut Editor, fill: Fill| {
        let background = Background::Own { fill, effects: Some(Arc::default()), shades_to_title: false };
        editor.set_background(Some(&background), false);
    };
    add_fill(&part, &FillPlace::new(get, set).with_pictures(picture_of(editor)), 5);
    part.action("Apply to All", |editor| {
        let sheet = editor.sheet();
        editor.set_background(sheet.background.as_ref(), true);
    });
    part.action("Reset Background", |editor| {
        editor.set_background(None, false);
    });
}

fn add_text_fill(form: &Form) {
    let part = form.section("Text Fill and Outline", false, |editor| editor.text_format().has_text);
    let get = |editor: &Editor| -> Option<SeenFill> {
        let format = editor.text_format();
        match format.characters.fill {
            Some(fill) => Some((fill, None)),
            None => {
                editor.text_color().map(|color| (Fill::Solid(DrawingColor::rgb(color.to_uint32() & 0xFF_FFFF)), None))
            }
        }
    };
    let set = |editor: &mut Editor, fill: Fill| {
        editor.format_characters("Font Color", &CharacterProperties { fill: Some(fill), ..Default::default() });
    };
    add_fill(&part, &FillPlace::new(get, set), 3);
    part.heading("Outline");
    let line = |editor: &Editor| editor.text_format().characters.line.as_deref().cloned().unwrap_or_else(Line::none);
    let get = move |editor: &Editor| -> Option<SeenFill> { Some((line(editor).fill.unwrap_or(Fill::None), None)) };
    let change = move |editor: &mut Editor, change: &dyn Fn(&mut Line)| {
        let mut line = line(editor);
        change(&mut line);
        let line = Some(Arc::new(line));
        editor.format_characters("Text Outline", &CharacterProperties { line, ..Default::default() });
    };
    let set = move |editor: &mut Editor, fill: Fill| change(editor, &|line| line.fill = Some(fill.clone()));
    add_fill(&part, &FillPlace::new(get, set), 2);
    part.number(
        "Width",
        Number { step: 0.25, ..Number::POINTS },
        move |editor| Some(points(line(editor).width.unwrap_or(Line::DEFAULT_WIDTH))),
        move |editor, width| change(editor, &|line| line.width = Some(from_points(width))),
    );
}

/// The brightness and the contrast of a picture.
fn corrections(shape: &Shape) -> Option<(i32, i32)> {
    let effects = &shape.picture_fill()?.blip.effects;
    let found = effects.iter().find_map(|effect| match effect {
        PictureEffect::Luminance { brightness, contrast } => Some((*brightness, *contrast)),
        _ => None,
    });
    Some(found.unwrap_or_default())
}

/// Where the selected zooms lead in a show, and how.
fn add_zoom(form: &Form) {
    let part = form.section("Zoom", true, |editor| editor.zoom().is_some());
    part.check(
        "Return to zoom",
        |editor| Some(editor.zoom()?.returns),
        |editor, value| {
            editor.change_zooms("Return to Zoom", |zoom| zoom.returns = value);
        },
    );
    part.check(
        "Zoom transition",
        |editor| Some(editor.zoom()?.duration.is_some()),
        |editor, value| {
            editor.change_zooms("Zoom Transition", |zoom| zoom.duration = value.then_some(1_000.0));
        },
    );
    part.number(
        "Duration",
        Number::SECONDS,
        |editor| Some(editor.zoom()?.duration? / 1_000.0),
        |editor, value| {
            editor.change_zooms("Duration", |zoom| zoom.duration = Some(value * 1_000.0));
        },
    );
    part.check(
        "Background of the slide",
        |editor| Some(editor.zoom()?.shows_background),
        |editor, value| {
            editor.change_zooms("Zoom Background", |zoom| zoom.shows_background = value);
        },
    );
}

/// How the selected sounds and videos play in a show.
fn add_playback(form: &Form) {
    let part = form.section("Playback", true, |editor| !editor.selected_media().is_empty());
    // The names of the menu are too long here.
    let starts = MediaStart::ALL.map(|start| match start {
        MediaStart::InClickSequence => "In sequence",
        MediaStart::Automatically => "Automatic",
        MediaStart::WhenClicked => "On click",
    });
    part.choice(
        "Start",
        &starts,
        |editor| {
            let start = editor.media_playback()?.start;
            MediaStart::ALL.iter().position(|known| *known == start)
        },
        |editor, index| {
            let Some(start) = MediaStart::ALL.get(index).copied() else { return };
            editor.change_media_playback("Start", |playback| playback.start = start);
        },
    );
    part.number(
        "Volume",
        Number::PERCENT,
        |editor| Some(editor.media_playback()?.volume * 100.0),
        |editor, value| {
            editor.change_media_playback("Volume", |playback| playback.volume = value / 100.0);
        },
    );
    type Part = fn(&mut MediaPlayback) -> &mut bool;
    let check = |label: &'static str, part_of: Part| {
        part.check(
            label,
            move |editor| editor.media_playback().map(|mut playback| *part_of(&mut playback)),
            move |editor, value| {
                editor.change_media_playback(label, |playback| *part_of(playback) = value);
            },
        );
    };
    check("Mute", |playback| &mut playback.is_mute);
    type Time = fn(&mut MediaCut) -> &mut f64;
    let time = |label: &'static str, name: &'static str, part_of: Time| {
        part.number(
            label,
            Number::SECONDS,
            move |editor| editor.media_playback().map(|mut playback| *part_of(&mut playback.cut) / 1_000.0),
            move |editor, value| {
                editor.change_media_playback(name, |playback| *part_of(&mut playback.cut) = value * 1_000.0);
            },
        );
    };
    time("Cut off at the start", "Trim", |cut| &mut cut.start);
    time("Cut off at the end", "Trim", |cut| &mut cut.end);
    time("Fade in", "Fade", |cut| &mut cut.fade_in);
    time("Fade out", "Fade", |cut| &mut cut.fade_out);
    part.check(
        "Play across slides",
        |editor| Some(editor.media_playback()?.slides > 1),
        |editor, value| {
            let slides = if value { MediaPlayback::ALL_SLIDES } else { 1 };
            editor.change_media_playback("Play Across Slides", |playback| playback.slides = slides);
        },
    );
    check("Loop until stopped", |playback| &mut playback.is_looped);
    check("Rewind after playing", |playback| &mut playback.rewinds);
    check("Hide while not playing", |playback| &mut playback.is_hidden);
    check("Play full screen", |playback| &mut playback.is_full_screen);
}

fn add_picture(form: &Form) {
    let is_picture = |editor: &Editor| first(editor).is_some_and(|laid| laid.shape.picture_fill().is_some());
    let part = form.section("Picture", true, is_picture);
    let signed = Number { minimum: -100.0, ..Number::PERCENT };
    part.number(
        "Brightness",
        signed,
        |editor| Some(f64::from(corrections(&first(editor)?.shape)?.0) / 1_000.0),
        |editor, value| {
            let contrast = first(editor).and_then(|laid| corrections(&laid.shape)).unwrap_or_default().1;
            editor.correct_pictures((value * 1_000.0).round() as i32, contrast);
        },
    );
    part.number(
        "Contrast",
        signed,
        |editor| Some(f64::from(corrections(&first(editor)?.shape)?.1) / 1_000.0),
        |editor, value| {
            let brightness = first(editor).and_then(|laid| corrections(&laid.shape)).unwrap_or_default().0;
            editor.correct_pictures(brightness, (value * 1_000.0).round() as i32);
        },
    );
    part.choice(
        "Recolor",
        &["No Recolor", "Grayscale", "Black and White", "Washout", "Accent 1"],
        |editor| {
            let laid = first(editor)?;
            let effects = &laid.shape.picture_fill()?.blip.effects;
            let found = effects.iter().find_map(|effect| match effect {
                PictureEffect::Grayscale => Some(1),
                PictureEffect::BlackAndWhite(_) => Some(2),
                PictureEffect::Luminance { brightness: 70_000, contrast: -70_000 } => Some(3),
                PictureEffect::Duotone(..) => Some(4),
                _ => None,
            });
            found.or(Some(0))
        },
        |editor, index| {
            let accent = ACCENT.to_drawing();
            editor.change_pictures("Recolor", |fill| {
                fill.blip.effects.retain(|effect| {
                    let is_recolored = matches!(
                        effect,
                        PictureEffect::Grayscale
                            | PictureEffect::BlackAndWhite(_)
                            | PictureEffect::Duotone(..)
                            | PictureEffect::Luminance { brightness: 70_000, contrast: -70_000 }
                    );
                    !is_recolored
                });
                let effect = match index {
                    1 => PictureEffect::Grayscale,
                    2 => PictureEffect::BlackAndWhite(50_000),
                    3 => PictureEffect::Luminance { brightness: 70_000, contrast: -70_000 },
                    4 => match &accent {
                        Some(accent) => PictureEffect::Duotone(
                            accent.clone().with(TransformKind::Shade, 45_000),
                            accent.clone().with(TransformKind::Tint, 20_000),
                        ),
                        None => return,
                    },
                    _ => return,
                };
                fill.blip.effects.push(effect);
            });
        },
    );
    part.number(
        "Transparency",
        Number::PERCENT,
        |editor| Some(100.0 - first(editor)?.shape.picture_fill()?.blip.opacity() * 100.0),
        |editor, percent| {
            editor.change_pictures("Picture Transparency", |fill| fill.blip.set_opacity(1.0 - percent / 100.0));
        },
    );
}

fn add_size(form: &Form) {
    let part = form.section("Size & Position", false, is_whole);
    for (text, is_height) in [("Height", true), ("Width", false)] {
        part.number(
            text,
            Number::INCHES.from(0.0, 500.0),
            move |editor| {
                let bounds = first(editor)?.transform.bounds;
                Some(inches(if is_height { bounds.height } else { bounds.width }))
            },
            move |editor, length| {
                let length = Some(from_inches(length));
                let keeps = first(editor).is_some_and(|laid| laid.shape.is_locked(ShapeLock::ChangeAspect));
                let (width, height) = if is_height { (None, length) } else { (length, None) };
                editor.set_size(width, height, keeps);
            },
        );
    }
    part.number(
        "Rotation",
        Number::DEGREES,
        |editor| Some(degrees(first(editor)?.transform.rotation)),
        |editor, degrees| {
            editor.set_rotation(degrees);
        },
    );
    part.check(
        "Lock aspect ratio",
        |editor| Some(first(editor)?.shape.is_locked(ShapeLock::ChangeAspect)),
        |editor, locks| {
            editor.change_shapes("Lock Aspect Ratio", |shape, _| shape.set_lock(ShapeLock::ChangeAspect, locks));
        },
    );
    for (text, is_vertical) in [("Horizontal position", false), ("Vertical position", true)] {
        part.number(
            text,
            Number::INCHES,
            move |editor| {
                let bounds = first(editor)?.transform.bounds;
                Some(inches(if is_vertical { bounds.y } else { bounds.x }))
            },
            move |editor, place| {
                let Some(bounds) = first(editor).map(|laid| laid.transform.bounds) else { return };
                let by = from_inches(place) - if is_vertical { bounds.y } else { bounds.x };
                let (x, y) = if is_vertical { (0, by) } else { (by, 0) };
                editor.move_shapes(x, y);
            },
        );
    }
}

fn add_text_box(form: &Form) {
    let part = form.section("Text Box", false, |editor| editor.text_format().has_text && editor.laid_chart().is_none());
    let body = |editor: &Editor| editor.text_format().body;
    let anchors = [TextAnchor::Top, TextAnchor::Center, TextAnchor::Bottom];
    part.choice(
        "Vertical alignment",
        &["Top", "Middle", "Bottom"],
        move |editor| anchors.iter().position(|anchor| *anchor == body(editor).anchor.unwrap_or(TextAnchor::Top)),
        move |editor, index| {
            editor.anchor_text(anchors[index.min(2)]);
        },
    );
    choose::<_, VerticalText>(
        &part,
        "Text direction",
        move |editor| Some(body(editor).vertical.unwrap_or_default()),
        |editor, direction| {
            editor.turn_text(direction);
        },
    );
    let own = part.group(|editor| editor.selected_table().is_none());
    own.choice(
        "Autofit",
        &["Do not Autofit", "Shrink text on overflow", "Resize shape to fit text"],
        move |editor| {
            Some(match body(editor).autofit {
                None | Some(Autofit::None) => 0,
                Some(Autofit::Shrink { .. }) => 1,
                Some(Autofit::Shape) => 2,
            })
        },
        |editor, index| {
            let shrink = Autofit::Shrink { font_scale: 100_000, line_reduction: 0 };
            editor.set_autofit([Autofit::None, shrink, Autofit::Shape][index.min(2)]);
        },
    );
    let (wide, high) = BodyProperties::INSETS;
    type Margin = fn(&mut BodyProperties) -> &mut Option<i64>;
    let margins: [(&str, Margin, i64); 4] = [
        ("Left margin", |body| &mut body.left, wide),
        ("Right margin", |body| &mut body.right, wide),
        ("Top margin", |body| &mut body.top, high),
        ("Bottom margin", |body| &mut body.bottom, high),
    ];
    for (text, margin, usual) in margins {
        own.number(
            text,
            Number { step: 0.05, ..Number::INCHES.from(0.0, 22.0) },
            move |editor| Some(inches(margin(&mut body(editor)).unwrap_or(usual))),
            move |editor, length| {
                editor.change_text_box("Text Margins", |body| *margin(body) = Some(from_inches(length)));
            },
        );
    }
    own.check(
        "Wrap text in shape",
        move |editor| Some(body(editor).wrap != Some(TextWrap::None)),
        |editor, wraps| {
            let wrap = Some(if wraps { TextWrap::Square } else { TextWrap::None });
            editor.change_text_box("Wrap Text", |body| body.wrap = wrap);
        },
    );
    own.number(
        "Columns",
        Number { minimum: 1.0, maximum: 16.0, step: 1.0, format: "0" },
        move |editor| Some(f64::from(body(editor).columns.unwrap_or(1).max(1))),
        move |editor, count| {
            let spacing = body(editor).column_spacing.unwrap_or(0);
            editor.set_columns(count as i32, spacing);
        },
    );
    own.number(
        "Column spacing",
        Number::INCHES.from(0.0, 22.0),
        move |editor| Some(inches(body(editor).column_spacing.unwrap_or(0))),
        move |editor, spacing| {
            let count = body(editor).columns.unwrap_or(1);
            editor.set_columns(count, from_inches(spacing));
        },
    );
}

fn add_alt_text(form: &Form) {
    let part = form.section("Alt Text", false, is_whole);
    part.check(
        "Mark as decorative",
        |editor| first(editor).map(|laid| laid.shape.is_decorative()),
        |editor, is_decorative| {
            if first(editor).is_some_and(|laid| laid.shape.is_decorative() != is_decorative) {
                editor.set_decorative(is_decorative);
            }
        },
    );
    part.text(
        "",
        3,
        |editor| {
            first(editor).and_then(|laid| laid.shape.description.as_deref().map(str::to_owned)).unwrap_or_default()
        },
        |editor, text| {
            let known = first(editor).and_then(|laid| laid.shape.description.as_deref().map(str::to_owned));
            if known.unwrap_or_default() != text {
                editor.set_alt_text(text);
            }
        },
    );
}
