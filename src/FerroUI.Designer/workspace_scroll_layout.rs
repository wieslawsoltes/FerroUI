//! Read-only native measurements for the selected scroll region.
use crate::scroll_layout::{ScrollAxis, ScrollLayoutModel, ScrollUnits};
use ferroui_base::Ref;
use ferroui_base::media::{FontWeight, TextWrapping};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Control, StackPanel, TextBlock, ToolTip};
use std::rc::Rc;

pub(super) fn card(model: &ScrollLayoutModel) -> Ref<StackPanel> {
    let panel = StackPanel::new();
    panel.set_spacing(4.0);
    let mut title = String::from("Scroll Layout");
    if let Some(name) = &model.name {
        title.push_str(" · ");
        title.push_str(name);
    }
    let suffix = match model.units {
        ScrollUnits::Pixels => " px",
        ScrollUnits::Logical => {
            title.push_str(" · Logical units");
            ""
        }
        ScrollUnits::Native => {
            title.push_str(" · Native units");
            ""
        }
    };
    let header = label(&title);
    header.set_font_weight(FontWeight::SemiBold);
    panel.children().add(header.upcast::<Control>());
    for axis in &model.axes {
        let direction = match axis.axis {
            ScrollAxis::Horizontal => "Horizontal",
            ScrollAxis::Vertical => "Vertical",
        };
        let values = format!(
            "{direction} · {}\nViewport {}{suffix} · Extent {}{suffix}\nOffset {}{suffix} · Overflow {}{suffix}",
            axis.policy,
            metric(axis.viewport),
            metric(axis.extent),
            metric(axis.offset),
            metric(axis.overflow),
        );
        let readout = label(&values);
        let start = axis.start_fraction * 100.0;
        let end = (axis.start_fraction + axis.visible_fraction).min(1.0) * 100.0;
        let help = format!(
            "{direction} scrollbar policy {}. Visible interval {}% to {}%.",
            axis.policy,
            metric(start),
            metric(end),
        );
        AutomationProperties::set_help_text(&readout, Some(&help));
        ToolTip::set_tip(&readout, Some(Rc::new(help)));
        panel.children().add(readout.upcast::<Control>());
    }
    panel
}

fn label(text: &str) -> Ref<TextBlock> {
    let label = TextBlock::new();
    label.set_text(Some(text));
    label.set_font_size(11.0);
    label.set_text_wrapping(TextWrapping::Wrap);
    label
}

fn metric(value: f64) -> String {
    format!("{value:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}
