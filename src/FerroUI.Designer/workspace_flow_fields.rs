//! Native panel-flow fields make their edits through the accepted layout model.
use crate::flow_layout::{
    FlowAxis, FlowLayoutField, FlowLayoutGroup, FlowLayoutKind, FlowLayoutModel,
};
use crate::flow_layout_review::is_reviewed_flow_field;
use ferroui_base::input::{InputElement, Key};
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::FontWeight;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{
    Button, CheckBox, ColumnDefinitions, ComboBox, Control, Grid, StackPanel, TextBlock, TextBox,
    ToolTip,
};
use ferroui_designer_core::NodeId;
use std::cell::Cell;
use std::rc::Rc;

pub(super) type Submit = Rc<dyn Fn(NodeId, &'static str, &str) -> bool>;
type Commit = Rc<dyn Fn(&str) -> bool>;

pub(super) fn card(
    model: &FlowLayoutModel,
    writable: bool,
    reviewable: bool,
    submit: Submit,
) -> Ref<StackPanel> {
    let panel = StackPanel::new();
    panel.set_spacing(4.0);
    let (main, cross) = match model.main_axis {
        Some(FlowAxis::Horizontal) => ("Main axis · Horizontal", "Cross axis · Vertical"),
        Some(FlowAxis::Vertical) => ("Main axis · Vertical", "Cross axis · Horizontal"),
        None => ("Main axis", "Cross axis"),
    };
    let panel_title = if model.main_axis.is_some() {
        "Flow"
    } else {
        "Panel"
    };
    for (group, title) in [
        (FlowLayoutGroup::Flow, panel_title),
        (FlowLayoutGroup::Main, main),
        (FlowLayoutGroup::Cross, cross),
        (FlowLayoutGroup::Child, "Selected child"),
    ] {
        let mut fields = model
            .fields
            .iter()
            .filter(|field| field.group == group)
            .peekable();
        if fields.peek().is_none() {
            continue;
        }
        let heading = label(title);
        heading.set_font_weight(FontWeight::SemiBold);
        panel.children().add(heading.upcast::<Control>());
        for field in fields {
            let review = is_reviewed_flow_field(field.key);
            let enabled = field.enabled && if review { reviewable } else { writable };
            panel
                .children()
                .add(row(field, enabled, review, submit.clone()));
        }
    }
    panel
}

fn row(field: &FlowLayoutField, enabled: bool, review: bool, submit: Submit) -> Ref<Control> {
    let row = Grid::new();
    row.set_column_definitions(ColumnDefinitions::parse("96,*,24").expect("Static flow columns"));
    row.set_column_spacing(4.0);
    let caption = label(field.label);
    let help = field
        .disabled_reason
        .clone()
        .unwrap_or_else(|| match field.authored.as_deref() {
            Some(source) if source != field.value => {
                format!("Effective {} · Authored {source}", field.value)
            }
            _ => format!("{} · {}", field.label, field.value),
        });
    let node = field.node;
    let key = field.key;
    let commit: Commit = Rc::new(move |value| submit(node, key, value));
    let (control, apply) = match field.kind {
        FlowLayoutKind::Choice => choice(field, review, commit),
        FlowLayoutKind::Number => number(field, commit),
        FlowLayoutKind::Toggle => (toggle(field, commit), None),
    };
    control.set_is_enabled(enabled);
    AutomationProperties::set_name(&control, Some(field.label));
    ToolTip::set_tip(&control, Some(Rc::new(help.clone())));
    ToolTip::set_tip(&caption, Some(Rc::new(help)));
    row.children().add(caption.upcast::<Control>());
    Grid::set_column(&control, 1);
    row.children().add(control);
    if let Some(apply) = apply {
        apply.set_is_enabled(enabled);
        Grid::set_column(&apply, 2);
        row.children().add(apply.upcast::<Control>());
    }
    row.upcast()
}

fn choice(
    field: &FlowLayoutField,
    review: bool,
    commit: Commit,
) -> (Ref<Control>, Option<Ref<Button>>) {
    let combo = ComboBox::new();
    combo.classes().add("designer-property-field");
    combo.set_min_width(0.0);
    combo.set_font_size(11.0);
    let values = field
        .choices
        .iter()
        .map(|choice| {
            combo.items().add(Some(Rc::new(choice.label.to_owned())));
            choice.value
        })
        .collect::<Vec<_>>();
    let current = values.iter().position(|value| *value == field.value);
    if let Some(index) = current {
        combo.set_selected_index(index as i32);
    } else {
        combo.items().add(Some(Rc::new(field.value.clone())));
        combo.set_selected_index(values.len() as i32);
    }
    let weak = combo.downgrade();
    let apply = action_button(field.label, review, move || {
        if let Some(value) = weak
            .upgrade()
            .and_then(|combo| values.get(combo.selected_index() as usize))
        {
            commit(value);
        }
    });
    (combo.upcast(), Some(apply))
}

fn number(field: &FlowLayoutField, commit: Commit) -> (Ref<Control>, Option<Ref<Button>>) {
    let text = TextBox::new();
    text.classes().add("designer-property-field");
    text.set_min_width(0.0);
    text.set_font_size(11.0);
    text.set_padding(Thickness::symmetric(4.0, 2.0));
    let allow_auto = field.allow_auto.unwrap_or_default();
    if allow_auto {
        text.set_placeholder_text(Some("Auto"));
        AutomationProperties::set_help_text(
            &text,
            Some("Enter a size in pixels, or enter Auto to use the content size."),
        );
    }
    if !allow_auto || field.value != "Auto" {
        text.set_text(Some(&field.value));
    }
    let weak = text.downgrade();
    let apply_value = move || {
        if let Some(text) = weak.upgrade() {
            let input = text.text().unwrap_or_default();
            let value = input.trim();
            if allow_auto && (value.is_empty() || value.eq_ignore_ascii_case("Auto")) {
                commit("Auto");
            } else {
                commit(value);
            }
        }
    };
    let apply = action_button(field.label, false, apply_value.clone());
    text.add_handler(InputElement::key_down_event(), move |_, event| {
        if event.key == Key::Enter {
            event.set_handled(true);
            apply_value();
        }
    });
    (text.upcast(), Some(apply))
}

fn toggle(field: &FlowLayoutField, commit: Commit) -> Ref<Control> {
    let check = CheckBox::new();
    check.classes().add("property-boolean");
    let accepted = Cell::new(field.value.eq_ignore_ascii_case("true"));
    check.set_is_checked(Some(accepted.get()));
    let weak = check.downgrade();
    check.is_checked_changed(move |_, _| {
        let Some(check) = weak.upgrade() else {
            return;
        };
        let Some(checked) = check
            .is_checked()
            .filter(|checked| *checked != accepted.get())
        else {
            return;
        };
        if commit(if checked { "True" } else { "False" }) {
            accepted.set(checked);
        } else {
            check.set_is_checked(Some(accepted.get()));
        }
    });
    check.upcast()
}

fn label(text: &str) -> Ref<TextBlock> {
    let label = TextBlock::new();
    label.set_text(Some(text));
    label.set_font_size(11.0);
    label.set_vertical_alignment(VerticalAlignment::Center);
    label
}

fn action_button(label: &str, review: bool, apply: impl Fn() + 'static) -> Ref<Button> {
    let button = Button::new();
    button.classes().add("property-track-command");
    let (verb, path) = if review {
        (
            "Preview",
            "F1 M1,8 C4,3 12,3 15,8 C12,13 4,13 1,8 Z M8,6 C6.9,6 6,6.9 6,8 C6,9.1 6.9,10 8,10 C9.1,10 10,9.1 10,8 C10,6.9 9.1,6 8,6 Z",
        )
    } else {
        ("Apply", "F1 M2,8 L6,12 14,4 15,5 6,14 1,9 Z")
    };
    let icon = crate::property_controls::property_icon(path, 12.0);
    button.set_content(Some(Control::boxed(&icon)));
    let title = format!("{verb} {label}");
    AutomationProperties::set_name(&button, Some(&title));
    ToolTip::set_tip(&button, Some(Rc::new(title)));
    button.click(move |_, _| apply());
    button
}
