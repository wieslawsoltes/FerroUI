//! Contextual native Studio controls for the shared responsive sizing planner.
use crate::sizing::{SizingAxisModel, SizingEdit, SizingLimit, SizingMode, SizingModel};
use crate::sizing_context::SizeAxis;
use ferroui_base::input::{InputElement, Key};
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{
    Button, ColumnDefinitions, ComboBox, Control, Grid, StackPanel, TextBlock, TextBox, ToolTip,
};
use std::rc::Rc;

pub(super) type Submit = Rc<dyn Fn(SizeAxis, Result<SizingEdit, String>)>;

pub(super) fn card(model: &SizingModel, writable: bool, submit: Submit) -> Ref<StackPanel> {
    let panel = StackPanel::new();
    panel.set_spacing(4.0);
    for axis in &model.axes {
        panel
            .children()
            .add(mode_row(axis, writable, submit.clone()).upcast::<Control>());
        panel
            .children()
            .add(limit_row(axis, writable, submit.clone()).upcast::<Control>());
    }
    panel
}

fn mode_row(axis: &SizingAxisModel, writable: bool, submit: Submit) -> Ref<Grid> {
    let row = grid("80,*,58,24");
    let title = axis_name(axis.axis);
    let measured = axis
        .actual
        .map_or(title.to_owned(), |value| format!("{title} · {value:.0}"));
    let summary = label(&measured);
    let mut measurements = vec![axis.behavior.description().to_owned()];
    if let Some(desired) = axis.desired {
        measurements.push(format!("Desired {desired:.2} px"));
    }
    if let Some(slot) = axis.slot {
        measurements.push(format!("Slot {slot:.2} px"));
    }
    ToolTip::set_tip(&summary, Some(Rc::new(measurements.join(" · "))));
    row.children().add(summary.upcast::<Control>());

    let modes = [
        (SizingMode::Fixed, "Fixed", axis.supports.fixed.enabled),
        (
            SizingMode::FitContent,
            "Fit Content",
            axis.supports.fit_content.enabled,
        ),
        (SizingMode::Fill, "Fill", axis.supports.fill.enabled),
        (SizingMode::Automatic, "Parent controlled", false),
    ];
    let options = modes
        .into_iter()
        .filter(|(mode, _, enabled)| *enabled || *mode == axis.mode)
        .collect::<Vec<_>>();
    let choice = ComboBox::new();
    choice.classes().add("designer-property-field");
    choice.set_font_size(11.0);
    for (_, label, _) in &options {
        choice.items().add(Some(Rc::new((*label).to_owned())));
    }
    let current = options
        .iter()
        .position(|(mode, _, _)| *mode == axis.mode)
        .unwrap_or(0);
    choice.set_selected_index(current as i32);
    choice.set_is_enabled(writable && options.iter().any(|(_, _, enabled)| *enabled));
    AutomationProperties::set_name(&choice, Some(&format!("{title} sizing mode")));
    Grid::set_column(&choice, 1);
    row.children().add(choice.clone().upcast::<Control>());

    let text = number_field(
        &format!("Fixed {title} in pixels"),
        axis.effective.size.or(axis.actual),
    );
    let apply = Button::new();
    apply.classes().add("property-track-command");
    let check = crate::property_controls::property_icon("F1 M2,8 L6,12 14,4 15,5 6,14 1,9 Z", 12.0);
    apply.set_content(Some(Control::boxed(&check)));
    AutomationProperties::set_name(&apply, Some(&format!("Apply {title} sizing")));
    ToolTip::set_tip(&apply, Some(Rc::new(format!("Apply {title} sizing"))));
    Grid::set_column(&text, 2);
    Grid::set_column(&apply, 3);
    row.children().add(text.clone().upcast::<Control>());
    row.children().add(apply.clone().upcast::<Control>());

    let options = Rc::new(options);
    let selected = {
        let choice = choice.downgrade();
        let options = options.clone();
        move || {
            options
                .get(choice.upgrade()?.selected_index() as usize)
                .copied()
        }
    };
    let sync = {
        let selected = selected.clone();
        let text = text.downgrade();
        let apply = apply.downgrade();
        move || {
            let Some((mode, _, enabled)) = selected() else {
                return;
            };
            if let Some(text) = text.upgrade() {
                text.set_is_enabled(writable && enabled && mode == SizingMode::Fixed);
            }
            if let Some(apply) = apply.upgrade() {
                apply.set_is_enabled(writable && enabled);
            }
        }
    };
    sync();
    choice.selection_changed(move |_, _| sync());
    let dimension = axis.axis;
    let field = text.downgrade();
    let commit = move || {
        let Some((mode, _, true)) = selected() else {
            return;
        };
        if !writable {
            return;
        }
        let Some(field) = field.upgrade() else {
            return;
        };
        let value = if mode == SizingMode::Fixed {
            read_number(&field).and_then(|value| {
                value
                    .ok_or_else(|| format!("Enter a fixed {} in pixels", title.to_lowercase()))
                    .map(Some)
            })
        } else {
            Ok(None)
        };
        submit(
            dimension,
            value.map(|value| SizingEdit::SetMode { mode, value }),
        );
    };
    let from_key = commit.clone();
    apply.click(move |_, _| commit());
    text.add_handler(InputElement::key_down_event(), move |_, event| {
        if event.key == Key::Enter {
            event.set_handled(true);
            from_key();
        }
    });
    row
}

fn limit_row(axis: &SizingAxisModel, writable: bool, submit: Submit) -> Ref<Grid> {
    let row = grid("34,*,34,*");
    for (index, (limit, caption, value, support)) in [
        (
            SizingLimit::Min,
            "Min",
            Some(axis.effective.min),
            &axis.supports.min,
        ),
        (
            SizingLimit::Max,
            "Max",
            axis.effective.max,
            &axis.supports.max,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let caption_control = label(caption);
        Grid::set_column(&caption_control, (index * 2) as i32);
        row.children().add(caption_control.upcast::<Control>());
        let field = number_field(
            &format!("{caption} {} in pixels", axis_name(axis.axis)),
            value,
        );
        field.set_is_enabled(writable && support.enabled);
        let tip = support
            .disabled_reason
            .clone()
            .unwrap_or_else(|| "Enter to apply. Clear the value and press Enter to reset.".into());
        ToolTip::set_tip(&field, Some(Rc::new(tip)));
        Grid::set_column(&field, (index * 2 + 1) as i32);
        row.children().add(field.clone().upcast::<Control>());
        let target = field.downgrade();
        let allowed = writable && support.enabled;
        let dimension = axis.axis;
        let submit = submit.clone();
        field.add_handler(InputElement::key_down_event(), move |_, event| {
            if event.key != Key::Enter || !allowed {
                return;
            }
            if let Some(field) = target.upgrade() {
                event.set_handled(true);
                submit(
                    dimension,
                    read_number(&field).map(|value| SizingEdit::SetLimit { limit, value }),
                );
            }
        });
    }
    row
}

fn grid(columns: &str) -> Ref<Grid> {
    let grid = Grid::new();
    grid.set_column_definitions(ColumnDefinitions::parse(columns).expect("Static sizing columns"));
    grid.set_column_spacing(3.0);
    grid
}

fn label(text: &str) -> Ref<TextBlock> {
    let label = TextBlock::new();
    label.set_text(Some(text));
    label.set_font_size(11.0);
    label.set_vertical_alignment(VerticalAlignment::Center);
    label
}

fn number_field(title: &str, value: Option<f64>) -> Ref<TextBox> {
    let field = TextBox::new();
    field.classes().add("designer-property-field");
    field.set_min_width(0.0);
    field.set_font_size(11.0);
    field.set_padding(Thickness::symmetric(4.0, 2.0));
    field.set_placeholder_text(Some("Auto"));
    field.set_text(value.map(|value| value.to_string()).as_deref());
    AutomationProperties::set_name(&field, Some(title));
    field
}

fn read_number(field: &TextBox) -> Result<Option<f64>, String> {
    let raw = field.text().unwrap_or_default();
    let text = raw.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(Some)
        .ok_or_else(|| "Enter a finite nonnegative dimension in pixels".into())
}

fn axis_name(axis: SizeAxis) -> &'static str {
    match axis {
        SizeAxis::Width => "Width",
        SizeAxis::Height => "Height",
    }
}
