//! Studio's read-only geometry review and checked equal-gap commit.
use crate::arrangement::{ArrangementAxis, ArrangementPlan};
use ferroui_base::input::{InputElement, Key};
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::{FontWeight, TextWrapping};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::{
    Button, ColumnDefinitions, Control, Grid, ScrollViewer, StackPanel, TextBlock, TextBox, ToolTip,
};
use std::cell::RefCell;
use std::rc::Rc;

pub(super) type Review = Rc<dyn Fn(f64) -> Result<ArrangementPlan, String>>;
pub(super) type Apply = Rc<dyn Fn(f64, &str) -> Result<(), String>>;

pub(super) fn card(
    plan: ArrangementPlan,
    writable: bool,
    review: Review,
    apply: Apply,
) -> Ref<StackPanel> {
    let panel = StackPanel::new();
    panel.set_spacing(4.0);
    let title = label("Smart Arrangement");
    title.set_font_weight(FontWeight::SemiBold);
    panel.children().add(title.upcast::<Control>());

    let row = Grid::new();
    row.set_column_spacing(4.0);
    row.set_column_definitions(
        ColumnDefinitions::parse("Auto,*,24,24").expect("Static arrangement columns"),
    );
    row.children().add(label("Gap (px)").upcast::<Control>());
    let gap = TextBox::new();
    gap.classes().add("designer-property-field");
    gap.set_min_width(0.0);
    gap.set_font_size(11.0);
    gap.set_padding(Thickness::symmetric(4.0, 2.0));
    gap.set_is_enabled(writable);
    gap.set_text(Some(&plan.gap.to_string()));
    AutomationProperties::set_name(&gap, Some("Arrangement gap in logical pixels"));
    Grid::set_column(&gap, 1);
    row.children().add(gap.clone().upcast::<Control>());
    let preview = icon_button(
        "Preview gap",
        "F1 M1,8 C4,3 12,3 15,8 C12,13 4,13 1,8 Z M8,6 C6.9,6 6,6.9 6,8 C6,9.1 6.9,10 8,10 C9.1,10 10,9.1 10,8 C10,6.9 9.1,6 8,6 Z",
    );
    let commit = icon_button("Apply reviewed gap", "F1 M2,8 L6,12 14,4 15,5 6,14 1,9 Z");
    Grid::set_column(&preview, 2);
    Grid::set_column(&commit, 3);
    row.children().add(preview.clone().upcast::<Control>());
    row.children().add(commit.clone().upcast::<Control>());
    panel.children().add(row.upcast::<Control>());

    let status = label("");
    panel.children().add(status.clone().upcast::<Control>());
    let details = label("");
    AutomationProperties::set_help_text(
        &details,
        Some("Before and after positions in layout order, in logical pixels."),
    );
    write_positions(&details, &plan);
    let scroll = ScrollViewer::new();
    scroll.set_max_height(112.0);
    scroll.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled);
    scroll.set_vertical_scroll_bar_visibility(ScrollBarVisibility::Auto);
    scroll.set_content(Some(Control::boxed(&details)));
    panel.children().add(scroll.upcast::<Control>());

    let draft = Rc::new(RefCell::new(plan));
    let input = gap.downgrade();
    let sync = {
        let draft = draft.clone();
        let input = input.clone();
        let review_button = preview.downgrade();
        let apply_button = commit.downgrade();
        let status = status.downgrade();
        move || {
            if let (Some(input), Some(review_button), Some(apply_button), Some(status)) = (
                input.upgrade(),
                review_button.upgrade(),
                apply_button.upgrade(),
                status.upgrade(),
            ) {
                let value = read_gap(&input);
                let plan = draft.borrow();
                let reviewed = value == Some(plan.gap);
                review_button.set_is_enabled(writable && value.is_some() && !reviewed);
                apply_button.set_is_enabled(writable && reviewed && plan.edit_count > 0);
                let message = if value.is_none() {
                    "Enter a finite nonnegative gap.".into()
                } else if !reviewed {
                    "Preview the new gap before applying it.".into()
                } else if plan.edit_count == 0 {
                    "The selection already has this gap.".into()
                } else {
                    let axis = if plan.axis == ArrangementAxis::Horizontal {
                        "Row"
                    } else {
                        "Column"
                    };
                    format!("{axis} · {} controls", plan.items.len())
                };
                status.set_text(Some(&message));
            }
        }
    };
    sync();
    let sync_text = sync.clone();
    gap.text_changed(move |_, _| sync_text());

    let review_gap = {
        let input = input.clone();
        let draft = draft.clone();
        let details = details.downgrade();
        let status = status.downgrade();
        move || {
            let Some(gap) = input.upgrade().and_then(|input| read_gap(&input)) else {
                return;
            };
            if !writable || gap == draft.borrow().gap {
                return;
            }
            match review(gap) {
                Ok(plan) => {
                    if let Some(details) = details.upgrade() {
                        write_positions(&details, &plan);
                    }
                    *draft.borrow_mut() = plan;
                    sync();
                }
                Err(error) => {
                    if let Some(status) = status.upgrade() {
                        status.set_text(Some(&error));
                    }
                }
            }
        }
    };
    let from_key = review_gap.clone();
    preview.click(move |_, _| review_gap());
    gap.add_handler(InputElement::key_down_event(), move |_, event| {
        if event.key == Key::Enter {
            event.set_handled(true);
            from_key();
        }
    });
    let status = status.downgrade();
    let apply_button = commit.downgrade();
    commit.click(move |_, _| {
        let plan = draft.borrow();
        if !writable
            || plan.edit_count == 0
            || input.upgrade().and_then(|input| read_gap(&input)) != Some(plan.gap)
        {
            return;
        }
        if let Err(error) = apply(plan.gap, &plan.model) {
            if let Some(status) = status.upgrade() {
                status.set_text(Some(&error));
            }
            if let Some(button) = apply_button.upgrade() {
                button.set_is_enabled(false);
            }
        }
    });
    panel
}

fn read_gap(input: &TextBox) -> Option<f64> {
    input
        .text()?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
}

fn write_positions(details: &TextBlock, plan: &ArrangementPlan) {
    let horizontal = plan.axis == ArrangementAxis::Horizontal;
    let axis = if horizontal { "X" } else { "Y" };
    let mut lines = Vec::new();
    for item in &plan.items {
        let name = item.name.as_deref().unwrap_or(&item.control_type);
        let (before, after) = if horizontal {
            (item.before.x, item.after.x)
        } else {
            (item.before.y, item.after.y)
        };
        lines.push(format!("{name} · {axis} {before:.2} → {after:.2} px"));
    }
    details.set_text(Some(&lines.join("\n")));
}

fn label(text: &str) -> Ref<TextBlock> {
    let label = TextBlock::new();
    label.set_text(Some(text));
    label.set_font_size(11.0);
    label.set_text_wrapping(TextWrapping::Wrap);
    label.set_vertical_alignment(VerticalAlignment::Center);
    label
}

fn icon_button(name: &str, path: &str) -> Ref<Button> {
    let button = Button::new();
    button.classes().add("property-track-command");
    let icon = crate::property_controls::property_icon(path, 12.0);
    button.set_content(Some(Control::boxed(&icon)));
    AutomationProperties::set_name(&button, Some(name));
    ToolTip::set_tip(&button, Some(Rc::new(name.to_owned())));
    button
}
