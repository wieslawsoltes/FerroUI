//! The Android widget class a node reports to accessibility services, from which TalkBack
//! takes the role it announces.

use ferroui_accessibility_contracts::{AutomationControlType, IAccessibilityNode};

fn role(control_type: AutomationControlType) -> Option<&'static str> {
    Some(match control_type {
        AutomationControlType::Button | AutomationControlType::SplitButton => "android.widget.Button",
        AutomationControlType::Calendar => "android.widget.DatePicker",
        AutomationControlType::CheckBox => "android.widget.CheckBox",
        AutomationControlType::ComboBox => "android.widget.Spinner",
        AutomationControlType::Image => "android.widget.ImageView",
        AutomationControlType::List => "android.widget.ListView",
        AutomationControlType::ProgressBar => "android.widget.ProgressBar",
        AutomationControlType::RadioButton => "android.widget.RadioButton",
        AutomationControlType::ScrollViewer => "android.widget.ScrollView",
        AutomationControlType::Slider => "android.widget.SeekBar",
        AutomationControlType::Tab => "android.widget.TabWidget",
        AutomationControlType::Edit => "android.widget.EditText",
        AutomationControlType::Text => "android.widget.TextView",
        _ => return None,
    })
}

/// The class name of the Android accessibility node: an override of the application, the widget
/// of a control that has a more specific one, the widget of its control type, or the class name
/// of the node.
pub(crate) fn get_class_name(node: &dyn IAccessibilityNode) -> String {
    if let Some(class_name) = node.class_name_override() {
        return class_name;
    }

    let control_type = node.role();
    let class_name = node.class_name();
    let specific = match control_type {
        AutomationControlType::Button if class_name == "ToggleSwitch" => Some("android.widget.Switch"),
        AutomationControlType::Button | AutomationControlType::SplitButton if node.as_toggle().is_some() => {
            Some("android.widget.ToggleButton")
        }
        AutomationControlType::Spinner if class_name == "NumericUpDown" => Some("android.widget.NumberPicker"),
        AutomationControlType::Custom if class_name == "DatePicker" => Some("android.widget.DatePicker"),
        AutomationControlType::Button if class_name == "CalendarDatePicker" => Some("android.widget.DatePicker"),
        AutomationControlType::Custom if class_name == "TimePicker" => Some("android.widget.TimePicker"),
        _ => None,
    };

    specific.or_else(|| role(control_type)).map_or(class_name, str::to_owned)
}
