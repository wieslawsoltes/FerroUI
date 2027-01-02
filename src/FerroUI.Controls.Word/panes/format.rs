//! The pane with everything about the look of the selected picture or shape, or of the selected part
//! of a chart.

use super::Pane;
use crate::charts;
use crate::dialogs::form::text;
use crate::look;
use crate::session::WordSession;
use ferroui_base::media::Color;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{Control, ScrollViewer};
use ferroui_controls_office::format::{
    add_bevel, add_chart, add_glow, add_line, add_rotation, add_shadow, add_shape_fill, choose,
    Form, FormatChart, FormatLook, FormatSession, Number,
};
use ferroui_controls_office::ColorPalette;
use ferroui_drawingml::color::{DrawingColor, Rgba};
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::picture::Blip;
use ferroui_drawingml::properties::{Appearance, ThemeContext};
use ferroui_drawingml::text::{Autofit, BodyProperties, TextAnchor, TextWrap, VerticalText};
use ferroui_drawingml::three_d::{Scene3D, Shape3D};
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_openxml::{Element, Ns};
use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::{ChartKind, ChartSpace, Part};
use ferroui_word_model::edit::Editor;
use ferroui_word_model::Drawing;
use std::rc::Rc;

impl FormatSession for WordSession {
    type Editor = Editor;

    fn read<T>(&self, read: impl FnOnce(&Editor) -> T) -> T {
        Self::read(self, read)
    }

    fn edit<T>(&self, edit: impl FnOnce(&mut Editor) -> T) -> T {
        Self::edit(self, edit)
    }

    fn preview(&self, edit: Option<&dyn Fn(&mut Editor)>) {
        Self::preview(self, edit);
    }

    fn set_scheme(editor: &Editor, palette: &ColorPalette) {
        let colors = look::colors(editor);
        palette.set_scheme(&colors.0.colors, &colors.1);
    }

    fn resolve(editor: &Editor, color: &DrawingColor, style: Option<Rgba>) -> Color {
        let colors = look::colors(editor);
        let context = ThemeContext {
            theme: &colors.0,
            map: &colors.1,
        };
        color.resolve(&context.colors(style)).to_color()
    }
}

impl FormatLook for WordSession {
    fn look(editor: &Editor) -> Option<Rc<Appearance>> {
        look::look(editor)
    }

    fn has_area(editor: &Editor) -> bool {
        look::has_area(editor)
    }

    fn has_line(editor: &Editor) -> bool {
        look::has_line(editor)
    }

    fn can_be_solid(editor: &Editor) -> bool {
        look::can_be_solid(editor)
    }

    fn set_fill(editor: &mut Editor, fill: &Fill) {
        look::set_fill(editor, fill);
    }

    fn change_line(editor: &mut Editor, change: &dyn Fn(&mut Line)) {
        look::change_line(editor, change);
    }

    fn change_effects(editor: &mut Editor, change: &dyn Fn(&mut Effects)) {
        look::change_effects(editor, change);
    }

    fn change_solid(editor: &mut Editor, change: &dyn Fn(&mut Shape3D)) {
        look::change_solid(editor, &|_, shape| change(shape));
    }

    fn change_scene(editor: &mut Editor, change: &dyn Fn(&mut Scene3D)) {
        look::change_solid(editor, &|scene, _| change(scene));
    }
}

impl FormatChart for WordSession {
    fn read_chart<T>(editor: &Editor, read: impl FnOnce(&ChartSpace) -> T) -> Option<T> {
        charts::chart_space(editor).map(|space| read(&space))
    }

    fn chart_part(editor: &Editor) -> Option<Part> {
        charts::chart_part(editor)
    }

    fn change_chart(
        editor: &mut Editor,
        _name: &'static str,
        change: impl FnOnce(&mut ChartEditor<'_>) -> bool,
    ) -> bool {
        charts::change_chart(editor, |_, chart| change(chart))
    }

    fn series_kind(editor: &Editor) -> Option<(usize, ChartKind, bool)> {
        charts::series_kind(editor)
    }

    fn set_series_kind(
        editor: &mut Editor,
        index: usize,
        kind: ChartKind,
        is_secondary: bool,
    ) -> bool {
        charts::set_series_kind(editor, index, kind, is_secondary)
    }
}

pub(super) fn fill(pane: &Rc<Pane>) {
    let form = Form::<WordSession>::new();
    let nothing = form.group(|editor| look::selected(editor).is_none());
    nothing.add(text(
        "Select a picture, a shape or a chart to see its format.",
    ));
    add_chart(&form);
    let editor = pane.form.editor.clone();
    let pick = Rc::new(move || {
        if let Some(editor) = editor.upgrade() {
            editor.choose_fill_picture();
        }
    });
    add_shape_fill(&form, Some(pick));
    add_line(&form);
    add_shadow(&form);
    add_glow(&form);
    add_bevel(&form);
    add_rotation(&form);
    add_picture(&form);
    add_text_box(&form, pane.form.metric);
    add_alt_text(&form);
    form.set_session(Some(&pane.form.session));
    let content: Ref<Control> = form.panel().clone().upcast();
    content.set_margin(Thickness::new(10.0, 0.0, 10.0, 12.0));
    let viewer = ScrollViewer::new();
    viewer.set_content(Some(Rc::new(content)));
    pane.fill(viewer.upcast());
    pane.on_update(move |_| form.update());
}

/// The selected picture.
fn picture(editor: &Editor) -> Option<look::Selected> {
    look::selected(editor).filter(|drawing| drawing.picture_resource().is_some())
}

fn blip_of(drawing: &Drawing) -> Option<Blip> {
    let fill = drawing.part("blipFill")?;
    fill.child(Ns::A, "blip").map(Blip::read)
}

fn add_picture(form: &Form<WordSession>) {
    let part = form.section("Picture", true, |editor| picture(editor).is_some());
    let level = Number {
        minimum: -100.0,
        ..Number::PERCENT
    };
    type Level = fn(&mut (i32, i32)) -> &mut i32;
    let levels: [(&str, Level); 2] = [
        ("Brightness", |levels| &mut levels.0),
        ("Contrast", |levels| &mut levels.1),
    ];
    for (name, one) in levels {
        part.number(
            name,
            level,
            move |editor| Some(f64::from(*one(&mut picture(editor)?.brightness())) / 1_000.0),
            move |editor, percent| {
                look::change(editor, |drawing| {
                    let mut levels = drawing.brightness();
                    *one(&mut levels) = (percent * 1_000.0).round() as i32;
                    drawing.set_brightness(levels.0, levels.1);
                });
            },
        );
    }
    part.number(
        "Transparency",
        Number::PERCENT,
        |editor| Some(100.0 - blip_of(&*picture(editor)?)?.opacity() * 100.0),
        |editor, percent| {
            look::change(editor, |drawing| {
                look::change_blip(drawing, &|blip| blip.set_opacity(1.0 - percent / 100.0));
            });
        },
    );
    part.heading("Crop");
    for (index, name) in ["Left", "Top", "Right", "Bottom"].into_iter().enumerate() {
        part.number(
            name,
            Number {
                step: 1.0,
                format: "0.#'%'",
                ..level
            },
            move |editor| Some(f64::from(picture(editor)?.crop()[index]) / 1_000.0),
            move |editor, percent| {
                look::change(editor, |drawing| {
                    let mut crop = drawing.crop();
                    crop[index] = (percent * 1_000.0).round() as i32;
                    drawing.set_crop(crop);
                });
            },
        );
    }
}

/// The properties of the text in the selected shape.
fn body(editor: &Editor) -> Option<BodyProperties> {
    look::selected(editor)?
        .part("bodyPr")
        .map(BodyProperties::read)
}

fn change_body(editor: &mut Editor, change: impl Fn(&mut BodyProperties)) {
    look::change(editor, |drawing| {
        drawing.edit_part("bodyPr", |element| {
            let mut body = BodyProperties::read(element);
            change(&mut body);
            // It has the same content everywhere, but another name.
            *element = Element {
                ns: element.ns,
                local: element.local.clone(),
                ..body.write()
            };
        });
    });
}

fn add_text_box(form: &Form<WordSession>, metric: bool) {
    let part = form.section("Text Box", false, |editor| body(editor).is_some());
    let anchors = [TextAnchor::Top, TextAnchor::Center, TextAnchor::Bottom];
    part.choice(
        "Vertical alignment",
        &["Top", "Middle", "Bottom"],
        move |editor| {
            let now = body(editor)?.anchor.unwrap_or(TextAnchor::Top);
            anchors.iter().position(|anchor| *anchor == now)
        },
        move |editor, index| {
            change_body(editor, |body| body.anchor = Some(anchors[index.min(2)]));
        },
    );
    choose::<_, VerticalText>(
        &part,
        "Text direction",
        |editor| Some(body(editor)?.vertical.unwrap_or_default()),
        |editor, direction| change_body(editor, |body| body.vertical = Some(direction)),
    );
    part.check(
        "Resize shape to fit text",
        |editor| Some(body(editor)?.autofit == Some(Autofit::Shape)),
        |editor, fits| {
            let autofit = if fits { Autofit::Shape } else { Autofit::None };
            change_body(editor, |body| body.autofit = Some(autofit));
        },
    );
    part.check(
        "Wrap text in shape",
        |editor| Some(body(editor)?.wrap != Some(TextWrap::None)),
        |editor, wraps| {
            let wrap = if wraps {
                TextWrap::Square
            } else {
                TextWrap::None
            };
            change_body(editor, |body| body.wrap = Some(wrap));
        },
    );
    part.heading("Internal margins");
    let (unit, one) = if metric {
        (Number::CENTIMETERS, EMU_PER_INCH as f64 / 2.54)
    } else {
        (Number::INCHES, EMU_PER_INCH as f64)
    };
    let (wide, high) = BodyProperties::INSETS;
    type Margin = fn(&mut BodyProperties) -> &mut Option<i64>;
    let margins: [(&str, Margin, i64); 4] = [
        ("Left", |body| &mut body.left, wide),
        ("Right", |body| &mut body.right, wide),
        ("Top", |body| &mut body.top, high),
        ("Bottom", |body| &mut body.bottom, high),
    ];
    for (name, margin, usual) in margins {
        part.number(
            name,
            unit.from(0.0, unit.maximum),
            move |editor| Some(margin(&mut body(editor)?).unwrap_or(usual) as f64 / one),
            move |editor, length| {
                change_body(editor, |body| {
                    *margin(body) = Some((length * one).round() as i64);
                });
            },
        );
    }
}

fn add_alt_text(form: &Form<WordSession>) {
    let is_whole =
        |editor: &Editor| look::selected(editor).is_some() && charts::chart_part(editor).is_none();
    let part = form.section("Alt Text", false, is_whole);
    part.text(
        "",
        3,
        |editor| {
            look::selected(editor)
                .map_or_else(String::new, |drawing| drawing.description.to_string())
        },
        |editor, text| {
            let known = look::selected(editor).map(|drawing| drawing.description.to_string());
            let at = editor.selected_object();
            if let Some(at) = at.filter(|_| known.as_deref() != Some(text)) {
                editor.describe_object(&at, text.trim());
            }
        },
    );
}
