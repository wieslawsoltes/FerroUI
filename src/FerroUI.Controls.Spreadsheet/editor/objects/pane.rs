//! The pane with everything about the look of the selected shapes, pictures and charts.

use super::{ObjectSession, Objects};
use crate::commands::EditorCommand;
use crate::editor::{EditorNumber, SpreadsheetEditor};
use crate::grid::ShapeCaret;
use crate::objects::first_shape;
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::{FontWeight, IBrush};
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Button, Control, Dock, DockPanel, ScrollViewer, ToolTip};
use ferroui_controls_office::format::{
    add_bevel, add_chart, add_fill, add_glow, add_line, add_rotation, add_shadow, add_shape_fill, choose, label, FillPlace, Form,
    Number, SeenFill,
};
use ferroui_controls_office::OfficeIcon;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::picture::{PictureEffect, PictureFill};
use ferroui_drawingml::text::{Autofit, BodyProperties, CharacterProperties, TextAnchor, TextWrap, VerticalText};
use ferroui_openxml::units::{EMU_PER_INCH, EMU_PER_POINT};
use ferroui_openxml::{Element, Ns};
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior, DrawingContent};
use std::rc::Rc;
use std::sync::Arc;

type ObjectForm = Form<ObjectSession>;

/// The width of the panes for drawings.
pub(super) const WIDTH: f64 = 330.0;

/// A button without an edge, as in the heading of a pane.
pub(super) fn flat_button(icon: &str, name: &str, run: impl Fn() + 'static) -> Ref<Button> {
    let button = Button::new();
    match OfficeIcon::of(icon) {
        Some(icon) => button.set_content(Some(Rc::new(icon))),
        None => button.set_content(Some(Rc::new(name.to_owned()))),
    }
    let clear: Rc<dyn IBrush> = crate::util::brush(0x0080_8080);
    button.set_background(Some(clear));
    button.set_border_thickness(Thickness::uniform(0.0));
    button.set_padding(Thickness::symmetric(6.0, 3.0));
    ToolTip::set_tip(&button, Some(Rc::new(name.to_owned())));
    AutomationProperties::set_name(&button, Some(name));
    button.click(move |_, _| run());
    button
}

/// The heading and the button to close a pane around its content, which scrolls.
pub(super) fn frame(
    title: &str,
    editor: &WeakRef<SpreadsheetEditor>,
    close: fn(&SpreadsheetEditor),
    top: Option<Ref<Control>>,
    content: Ref<Control>,
) -> Ref<Control> {
    let frame = DockPanel::new();
    frame.set_width(WIDTH);
    let heading = DockPanel::new();
    heading.set_margin(Thickness::new(12.0, 8.0, 6.0, 6.0));
    let weak = editor.clone();
    let close = flat_button("Close", "Close", move || {
        if let Some(editor) = weak.upgrade() {
            close(&editor);
            editor.focus_cells();
        }
    });
    DockPanel::set_dock(&close, Dock::Right);
    heading.children().add(close);
    let text = label(title);
    text.set_font_size(16.0);
    text.set_font_weight(FontWeight::SemiBold);
    text.set_vertical_alignment(VerticalAlignment::Center);
    heading.children().add(text);
    DockPanel::set_dock(&heading, Dock::Top);
    frame.children().add(heading);
    if let Some(top) = top {
        top.set_margin(Thickness::new(12.0, 0.0, 12.0, 8.0));
        DockPanel::set_dock(&top, Dock::Top);
        frame.children().add(top);
    }
    let viewer = ScrollViewer::new();
    // The bar for scrolling is beside the rows.
    content.set_margin(Thickness::new(12.0, 0.0, 16.0, 12.0));
    viewer.set_content(Some(Rc::new(content)));
    frame.children().add(viewer);
    AutomationProperties::set_name(&frame, Some(title));
    frame.upcast()
}

/// The format pane of an editor.
pub(crate) struct ObjectPane {
    form: ObjectForm,
    control: Ref<Control>,
}

impl ObjectPane {
    pub fn new(editor: &SpreadsheetEditor) -> Self {
        let form = Form::new();
        let weak = editor.to_ref().downgrade();
        let pick = {
            let weak = weak.clone();
            move || {
                if let Some(editor) = weak.upgrade() {
                    editor.fill_with_picture();
                }
            }
        };
        let hint = form.section("Format", true, |objects: &Objects| objects.drawings.is_empty());
        hint.add(label("Select a shape, a picture or a chart on the worksheet to format it."));
        add_chart(&form);
        add_shape_fill(&form, Some(Rc::new(pick)));
        add_line(&form);
        add_text(&form);
        add_shadow(&form);
        add_glow(&form);
        add_bevel(&form);
        add_rotation(&form);
        add_picture(&form);
        add_slicer(&form, editor.is_metric());
        add_size(&form, editor.is_metric());
        add_placement(&form);
        add_text_box(&form, editor.is_metric());
        add_alt_text(&form);
        form.set_session(Some(&Rc::new(ObjectSession::of(editor))));
        let close = |editor: &SpreadsheetEditor| editor.set_shows_format_pane(false);
        let control = frame("Format", &weak, close, None, form.panel().clone().upcast());
        Self { form, control }
    }

    pub const fn control(&self) -> &Ref<Control> {
        &self.control
    }

    /// Shows what is selected now.
    pub fn update(&self) {
        self.form.update();
    }
}

/// Whether whole drawings are selected, and not a part of a chart.
fn is_whole(objects: &Objects) -> bool {
    !objects.drawings.is_empty() && objects.chosen.part.is_none()
}

fn points(emu: i64) -> f64 {
    emu as f64 / EMU_PER_POINT as f64
}

fn from_points(points: f64) -> i64 {
    (points * EMU_PER_POINT as f64).round() as i64
}

/// The unit that lengths are shown in, and how many EMU it has.
fn length(is_metric: bool) -> (Number, f64) {
    if is_metric {
        (Number { minimum: -1_270.0, maximum: 1_270.0, step: 0.1, format: "0.##' cm'" }, EMU_PER_INCH as f64 / 2.54)
    } else {
        (Number::INCHES, EMU_PER_INCH as f64)
    }
}

// Texts

impl Objects {
    fn change_characters(&mut self, name: &'static str, change: &dyn Fn(&mut CharacterProperties)) {
        if self.chart().is_some() {
            self.change_chart(name, |chart, space, part| chart.change_characters(space, part, &|own, _| change(own)));
        } else {
            let chosen = self.chosen.caret.as_ref().map(ShapeCaret::range).filter(|range| !range.is_empty());
            self.change_texts(name, &|body| {
                body.change_characters(chosen.unwrap_or_else(|| body.all()), |own| change(own));
            });
        }
    }
}

fn add_text(form: &ObjectForm) {
    let part = form.section("Text", false, Objects::has_text);
    let get = |objects: &Objects| -> Option<SeenFill> {
        Some((objects.characters()?.fill.unwrap_or_else(|| Fill::Solid(DrawingColor::rgb(0))), None))
    };
    let set = |objects: &mut Objects, fill: Fill| {
        objects.change_characters("Font Color", &|own| own.fill = Some(fill.clone()));
    };
    add_fill(&part, &FillPlace::new(get, set), 3);
    part.heading("Outline");
    let line = |objects: &Objects| {
        let characters = objects.characters();
        characters.and_then(|characters| characters.line.as_deref().cloned()).unwrap_or_else(Line::none)
    };
    let change = move |objects: &mut Objects, change: &dyn Fn(&mut Line)| {
        let mut line = line(objects);
        change(&mut line);
        let line = Arc::new(line);
        objects.change_characters("Text Outline", &|own| own.line = Some(line.clone()));
    };
    let get = move |objects: &Objects| -> Option<SeenFill> { Some((line(objects).fill.unwrap_or(Fill::None), None)) };
    let set = move |objects: &mut Objects, fill: Fill| change(objects, &|line| line.fill = Some(fill.clone()));
    add_fill(&part, &FillPlace::new(get, set), 2);
    part.number(
        "Width",
        Number { step: 0.25, ..Number::POINTS },
        move |objects| Some(points(line(objects).width.unwrap_or(Line::DEFAULT_WIDTH))),
        move |objects, width| change(objects, &|line| line.width = Some(from_points(width))),
    );
    part.number(
        "Character spacing",
        Number::POINTS.from(-100.0, 100.0),
        |objects| Some(f64::from(objects.characters()?.spacing.unwrap_or(0)) / 100.0),
        |objects, spacing| {
            let spacing = (spacing * 100.0).round() as i32;
            objects.change_characters("Character Spacing", &|own| own.spacing = Some(spacing));
        },
    );
}

fn add_text_box(form: &ObjectForm, is_metric: bool) {
    let part = form.section("Text Box", false, |objects| objects.text().is_some());
    let body = |objects: &Objects| objects.text().map(|text| text.properties);
    let anchors = [TextAnchor::Top, TextAnchor::Center, TextAnchor::Bottom];
    part.choice(
        "Vertical alignment",
        &["Top", "Middle", "Bottom"],
        move |objects| {
            let now = body(objects)?.anchor();
            anchors.iter().position(|anchor| *anchor == now)
        },
        move |objects, index| {
            let anchor = anchors.get(index).copied();
            objects.change_body("Align Text", &|body| body.anchor = anchor.or(body.anchor));
        },
    );
    choose::<_, VerticalText>(
        &part,
        "Text direction",
        move |objects| Some(body(objects)?.vertical()),
        |objects, direction| objects.change_body("Text Direction", &|body| body.vertical = Some(direction)),
    );
    part.choice(
        "Autofit",
        &["Do not Autofit", "Shrink text on overflow", "Resize shape to fit text"],
        move |objects| {
            Some(match body(objects)?.autofit {
                None | Some(Autofit::None) => 0,
                Some(Autofit::Shrink { .. }) => 1,
                Some(Autofit::Shape) => 2,
            })
        },
        |objects, index| {
            let shrink = Autofit::Shrink { font_scale: 100_000, line_reduction: 0 };
            let autofit = [Autofit::None, shrink, Autofit::Shape][index.min(2)];
            objects.change_body("Autofit", &|body| body.autofit = Some(autofit));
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
    let (number, unit) = length(is_metric);
    for (text, margin, usual) in margins {
        part.number(
            text,
            Number { step: 0.05, ..number.from(0.0, number.maximum) },
            move |objects| {
                let mut own = BodyProperties::clone(&*body(objects)?);
                Some(margin(&mut own).unwrap_or(usual) as f64 / unit)
            },
            move |objects, length| {
                objects.change_body("Text Margins", &|body| *margin(body) = Some((length * unit).round() as i64));
            },
        );
    }
    part.check(
        "Wrap text in shape",
        move |objects| Some(body(objects)?.wraps()),
        |objects, wraps| {
            let wrap = if wraps { TextWrap::Square } else { TextWrap::None };
            objects.change_body("Wrap Text", &|body| body.wrap = Some(wrap));
        },
    );
    part.number(
        "Columns",
        Number { minimum: 1.0, maximum: 16.0, step: 1.0, format: "0" },
        move |objects| Some(f64::from(body(objects)?.columns.unwrap_or(1).max(1))),
        |objects, count| objects.change_body("Columns", &|body| body.columns = Some(count as i32)),
    );
}

// Pictures

/// The image of a picture and what is done to it.
fn picture_of(objects: &Objects) -> Option<PictureFill> {
    let object = crate::objects::markup_of(objects.first()?)?;
    let shape = first_shape(object.content()).filter(|shape| shape.local == "pic")?;
    shape.child_local("blipFill").map(PictureFill::read)
}

/// The brightness and the contrast in thousandths of a percent.
fn corrections(fill: &PictureFill) -> (i32, i32) {
    let found = fill.blip.effects.iter().find_map(|effect| match effect {
        PictureEffect::Luminance { brightness, contrast } => Some((*brightness, *contrast)),
        _ => None,
    });
    found.unwrap_or_default()
}

fn change_picture(objects: &mut Objects, name: &'static str, change: &dyn Fn(&mut PictureFill)) {
    objects.change_shapes(name, &|shape: &mut Element| {
        let Some(old) = shape.child_mut(Ns::XDR, "blipFill") else { return };
        let mut fill = PictureFill::read(old);
        change(&mut fill);
        if let Some(blip) = old.child_mut(Ns::A, "blip") {
            *blip = fill.blip.write();
        }
    });
}

fn correct(objects: &mut Objects, change: &dyn Fn(&mut (i32, i32))) {
    change_picture(objects, "Picture Corrections", &|fill| {
        let mut values = corrections(fill);
        change(&mut values);
        fill.blip.effects.retain(|effect| !matches!(effect, PictureEffect::Luminance { .. }));
        if values != (0, 0) {
            fill.blip.effects.push(PictureEffect::Luminance { brightness: values.0, contrast: values.1 });
        }
    });
}

fn add_picture(form: &ObjectForm) {
    let part = form.section("Picture", true, |objects| objects.is_picture());
    let signed = Number { minimum: -100.0, ..Number::PERCENT };
    let thousandths = |percent: f64| (percent * 1_000.0).round() as i32;
    part.number(
        "Brightness",
        signed,
        |objects| Some(f64::from(corrections(&picture_of(objects)?).0) / 1_000.0),
        move |objects, percent| correct(objects, &|values| values.0 = thousandths(percent)),
    );
    part.number(
        "Contrast",
        signed,
        |objects| Some(f64::from(corrections(&picture_of(objects)?).1) / 1_000.0),
        move |objects, percent| correct(objects, &|values| values.1 = thousandths(percent)),
    );
    part.number(
        "Transparency",
        Number::PERCENT,
        |objects| Some(100.0 - picture_of(objects)?.blip.opacity() * 100.0),
        |objects, percent| {
            change_picture(objects, "Picture Transparency", &|fill| fill.blip.set_opacity(1.0 - percent / 100.0));
        },
    );
}

// Places

fn add_size(form: &ObjectForm, is_metric: bool) {
    let part = form.section("Size", false, is_whole);
    for (index, number) in [EditorNumber::DrawingHeight, EditorNumber::DrawingWidth].into_iter().enumerate() {
        let (shown, _) = length(is_metric);
        let (least, most) = number.range(is_metric);
        part.number(
            number.label(),
            shown.from(least, most),
            move |objects| objects.numbers[index],
            move |objects, value| {
                objects.does_later(move |editor| {
                    editor.set_number(number, value);
                });
            },
        );
    }
    let turned = part.group(|objects| objects.numbers[2].is_some());
    turned.number(
        "Rotation",
        Number::DEGREES,
        |objects| objects.numbers[2],
        |objects, value| {
            objects.does_later(move |editor| {
                editor.set_number(EditorNumber::DrawingRotation, value);
            });
        },
    );
}

fn add_slicer(form: &ObjectForm, is_metric: bool) {
    let part = form.section("Position and Layout", true, |objects| objects.slicer.is_some());
    let (inches, _) = length(is_metric);
    let numbers = [
        ("Number of columns", EditorNumber::SlicerColumns, Number { format: "0", step: 1.0, ..inches }),
        ("Button height", EditorNumber::SlicerButtonHeight, inches),
        ("Button width", EditorNumber::SlicerButtonWidth, inches),
    ];
    for (index, (name, number, shown)) in numbers.into_iter().enumerate() {
        let (least, most) = number.range(is_metric);
        part.number(
            name,
            shown.from(least, most),
            move |objects| Some(objects.slicer?[index]),
            move |objects, value| {
                objects.does_later(move |editor| {
                    editor.set_number(number, value);
                });
            },
        );
    }
    let locked = |objects: &Objects| {
        objects.drawings.iter().find_map(|drawing| match &drawing.content {
            DrawingContent::Slicer(slicer) => Some(slicer.is_position_locked),
            _ => None,
        })
    };
    part.check("Disable resizing and moving", locked, |objects, locks| {
        objects.change_each("Lock Slicer", |drawing| {
            if let DrawingContent::Slicer(slicer) = &mut drawing.content {
                Arc::make_mut(slicer).is_position_locked = locks;
            }
        });
    });
}

fn add_placement(form: &ObjectForm) {
    let part = form.section("Properties", false, is_whole);
    const WAYS: [(&str, EditorCommand); 3] = [
        ("Move and size with cells", EditorCommand::MoveAndSizeWithCells),
        ("Move but don't size with cells", EditorCommand::MoveWithCells),
        ("Don't move or size with cells", EditorCommand::KeepPlace),
    ];
    part.choice(
        "Placement",
        &WAYS.map(|way| way.0),
        |objects| {
            Some(match objects.first()?.anchor {
                Anchor::TwoCells { behavior: AnchorBehavior::MoveAndSize, .. } => 0,
                Anchor::TwoCells { behavior: AnchorBehavior::Move, .. } | Anchor::OneCell { .. } => 1,
                _ => 2,
            })
        },
        |objects, index| {
            if let Some((_, command)) = WAYS.get(index).copied() {
                objects.does_later(move |editor| {
                    editor.execute(command);
                });
            }
        },
    );
    part.check(
        "Print object",
        |objects| Some(objects.first()?.is_printed),
        |objects, prints| objects.change_each("Print Object", |drawing| drawing.is_printed = prints),
    );
    part.check(
        "Locked",
        |objects| Some(objects.first()?.is_locked),
        |objects, locks| objects.change_each("Lock Object", |drawing| drawing.is_locked = locks),
    );
}

fn add_alt_text(form: &ObjectForm) {
    let part = form.section("Alt Text", false, is_whole);
    let text_of = |objects: &Objects| objects.first().map(|drawing| drawing.description.to_string()).unwrap_or_default();
    part.text("", 3, text_of, move |objects, text| {
        if text_of(objects) != text {
            let text: Arc<str> = text.into();
            objects.change_each("Alt Text", |drawing| drawing.description = text.clone());
        }
    });
}

impl SpreadsheetEditor {
    /// Asks for the file of a picture, and fills the selected shapes with it.
    fn fill_with_picture(&self) {
        self.pick_picture(|editor, data, content_type| {
            editor.change_objects(|objects| objects.fill_with_image(&data, content_type));
        });
    }
}
