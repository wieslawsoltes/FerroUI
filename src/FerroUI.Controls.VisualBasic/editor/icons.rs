//! The icons of the editor: lines and areas on a grid of 16 by 16.
//!
//! An icon is made of layers with `|` between them. The first letter of a layer is its color: `-`
//! that of the text, `b` blue, `g` green, `r` red, `y` yellow and `p` purple; a `#` behind it fills
//! the layer. A layer is path data, where `c` with a center and a radius is a circle.

use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::{DrawingContext, Geometry, IBrush, IPen, Pen, PenLineCap, PenLineJoin};
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, FerroObjectImpl, FerroProperty, Matrix, Ref, Size,
    StyledElementImpl, StyledProperty, Visual, VisualImpl,
};
use ferroui_controls::documents::TextElement;
use ferroui_controls::{Control, ControlImpl};
use ferroui_visualbasic_compiler::SuggestionKind;
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::rc::Rc;

use crate::style::brush;

const GRID: f64 = 16.0;

#[rustfmt::skip]
const ICONS: &[(&str, &str)] = &[
    // Files and projects
    ("Save", "-M2.5,2.5H11L13.5,5V13.5H2.5Z M5,2.5V6H10V2.5|bM5,13.5V9H11V13.5"),
    ("Project", "-M1.5,3.5H14.5V12.5H1.5Z|bM1.5,6H14.5|b#M4,8H7V10.5H4Z|y#M9,8H12V10.5H9Z"),
    ("Folder", "y#M1.5,3.5H6.5L8,5H14.5V12.5H1.5Z|-M1.5,3.5H6.5L8,5H14.5V12.5H1.5Z"),
    // Objects of applications
    ("Worksheet", "-M1.5,2.5H14.5V13.5H1.5Z M1.5,6H14.5 M1.5,9.8H14.5 M6,2.5V13.5|gM10.2,2.5V13.5"),
    ("Workbook", "-M3.5,1.5H9.5L12.5,4.5V14.5H3.5Z M9.5,1.5V4.5H12.5|gM5.5,7.5H10.5V12.5H5.5Z M5.5,10H10.5 M8,7.5V12.5"),
    ("TextDocument", "-M3.5,1.5H9.5L12.5,4.5V14.5H3.5Z M9.5,1.5V4.5H12.5|bM5.5,7.5H10.5 M5.5,9.8H10.5 M5.5,12H8.5"),
    ("Presentation", "-M1.5,2.5H14.5 M2.5,2.5V10.5H13.5V2.5 M8,10.5V12.5 M5,14.5L8,12.5L11,14.5|rM5,8.5V6.5 M8,8.5V4.5 M11,8.5V5.7"),
    ("Document", "-M3.5,1.5H9.5L12.5,4.5V14.5H3.5Z M9.5,1.5V4.5H12.5|gM5.5,7.5H10.5 M5.5,10H10.5 M8,7.5V12.5"),
    ("Module", "-M3.5,1.5H9.5L12.5,4.5V14.5H3.5Z M9.5,1.5V4.5H12.5|bM5.5,7.5H9 M7,10H10.5 M5.5,12.3H9"),
    ("Class", "-M3.5,1.5H9.5L12.5,4.5V14.5H3.5Z M9.5,1.5V4.5H12.5|pM8,7.2L10.8,10L8,12.8L5.2,10Z"),
    ("Form", "-M1.5,2.5H14.5V13.5H1.5Z|bM1.5,5H14.5|-M4,7.5H9 M9.5,10.3H12.5V11.8H9.5Z"),
    ("Library", "-M2.5,2.5H5.5V13.5H2.5Z M5.5,2.5H8.5V13.5H5.5Z|bM9.3,3.3L12,2.6L14.2,13L11.5,13.6Z"),
    ("ImportFile", "-M8,1.5H3.5V14.5H12.5V6L8,1.5V6H12.5|bM8,13V8.5 M6,10.5L8,8.5L10,10.5"),
    ("ExportFile", "-M8,1.5H3.5V14.5H12.5V6L8,1.5V6H12.5|bM8,8.5V13 M6,11L8,13L10,11"),
    ("Application", "-M1.5,2.5H14.5V13.5H1.5Z M1.5,5.5H14.5|b#M3,3.3H4.5V4.7H3Z"),
    // Edit
    ("Undo", "-M3,6H10A3.5,3.5 0 0 1 10,13H6|bM6,3L3,6L6,9"),
    ("Redo", "-M13,6H6A3.5,3.5 0 0 0 6,13H10|bM10,3L13,6L10,9"),
    ("Cut", "-M5.3,10.6L11,2 M10.7,10.6L5,2|bc4,12.3,1.9;c12,12.3,1.9"),
    ("Copy", "-M5.5,11.5H2.5V2.5H9.5V4.5|bM5.5,4.5H13.5V13.5H5.5Z"),
    ("Paste", "-M6.5,13.5H2.5V3.5H5 M10,3.5H12.5V6 M5,2H10V5H5Z|bM7.5,7H13.5V14H7.5Z"),
    ("Delete", "-M3,4H13 M6,4V2H10V4 M4,4L4.8,14H11.2L12,4"),
    ("Find", "-c6.8,6.8,4.3|bM10,10L14,14"),
    ("Indent", "-M2,3H14 M7,6.3H14 M7,9.6H14 M2,13H14|bM2,6L4.5,8L2,10"),
    ("Outdent", "-M2,3H14 M7,6.3H14 M7,9.6H14 M2,13H14|bM4.5,6L2,8L4.5,10"),
    ("CommentBlock", "-M6,4H14 M6,8H14 M6,12H14|gM3,3V5 M3,7V9 M3,11V13"),
    ("UncommentBlock", "-M6,4H14 M6,8H14 M6,12H14|rM1.5,6L4.5,10 M4.5,6L1.5,10"),
    ("ToggleBookmark", "b#M4.5,2H11.5V14L8,11L4.5,14Z"),
    // Windows
    ("ImmediateWindow", "-M1.5,2.5H14.5V13.5H1.5Z|bM4,6L6,8L4,10 M7.5,10.5H11"),
    ("LocalsWindow", "-M1.5,2.5H14.5V13.5H1.5Z M7,2.5V13.5|bM3.3,5.5H5.3 M3.3,8H5.3 M3.3,10.5H5.3|-M9,5.5H12.5 M9,8H12.5 M9,10.5H12.5"),
    ("WatchWindow", "-M1.5,2.5H14.5V13.5H1.5Z|bc5.3,8.7,1.8;c10.7,8.7,1.8;M7.1,8.3H8.9 M3.5,8.4L4.7,5.5 M12.5,8.4L11.3,5.5"),
    ("CallStack", "-M3.5,5.5H12.5V8H3.5Z M3.5,8H12.5V10.5H3.5Z M3.5,10.5H12.5V13H3.5Z|bM8,1.5V5 M6.3,3.5L8,5L9.7,3.5"),
    ("ErrorList", "-M1.5,2.5H14.5V13.5H1.5Z|rM4,5.3L6,7.3 M6,5.3L4,7.3|-M8,6.3H12.5|yM5,9.3L6.3,11.5H3.7Z|-M8,10.8H12.5"),
    ("ProjectExplorer", "-M2,2.5H6V5H2Z M4,5V12.3H7.5 M4,8H7.5|bM7.5,6.8H13V9.2H7.5Z M7.5,11.2H13V13.6H7.5Z"),
    ("PropertiesWindow", "-M1.5,2.5H14.5V13.5H1.5Z M8,2.5V13.5 M1.5,6.2H14.5 M1.5,9.8H14.5|b#M9.3,7H13V9H9.3Z"),
    ("ObjectBrowser", "-M2.5,5L8,2.5L13.5,5L8,7.5Z M2.5,5V10.5L8,13.5V7.5 M13.5,5V10.5L8,13.5"),
    ("Toolbox", "-M1.5,5.5H14.5V13H1.5Z M5.5,5.5V3H10.5V5.5|bM1.5,8.5H14.5 M7,8.5V10H9V8.5"),
    // The program
    ("Run", "g#M4,2.5L13,8L4,13.5Z"),
    ("Break", "b#M4,3H6.8V13H4Z M9.2,3H12V13H9.2Z"),
    ("Reset", "b#M3.5,3.5H12.5V12.5H3.5Z"),
    ("ToggleBreakpoint", "r#c8,8,5"),
    ("StepInto", "-M9,4H14 M9,7H14 M9,10H14 M9,13H14|bM2,3.5H5V11 M3,9L5,11L7,9"),
    ("StepOver", "-M5,13H14|bM2,9.5C3,3.5 10,3.5 11.5,8 M9,7L11.5,8.3L12.8,5.7"),
    ("StepOut", "-M9,4H14 M9,7H14 M9,10H14 M9,13H14|bM2,11.5H5V4 M3,6L5,4L7,6"),
    // What a name stands for
    ("Method", "p#M8,2L13.5,4.8V11.2L8,14L2.5,11.2V4.8Z"),
    ("Property", "-c10.5,5.5,3|-M8.3,7.7L2.5,13.5 M4.3,11.7L6,13.4"),
    ("Event", "y#M9.5,1.5L4,9H7.5L6.5,14.5L12,7H8.5Z"),
    ("Variable", "b#M8,3L14,6V10L8,13L2,10V6Z"),
    ("Constant", "-M2.5,3.5H13.5V12.5H2.5Z|bM5,6.5H11 M5,9.5H11"),
    ("Enumeration", "y#M6.5,2.5H13.5V9.5H6.5Z|-M9.5,11.5V13.5H2.5V6.5H4.5|-M8.3,4.8H11.7 M8.3,7.2H11.7"),
    ("Type", "-M2.5,3H13.5V13H2.5Z M2.5,6H13.5 M7,6V13"),
    ("Keyword", "bM2.5,5H13.5V11H2.5Z M4.5,8H11.5"),
    ("Argument", "-M5,3H3V13H5 M11,3H13V13H11|bM6.5,8H9.5"),
    ("Label", "-M2.5,5H9.5L13.5,8L9.5,11H2.5Z"),
    // Problems
    ("Error", "r#c8,8,6|wM5.8,5.8L10.2,10.2 M10.2,5.8L5.8,10.2"),
    ("Warning", "y#M8,2L14.5,13.5H1.5Z|-M8,6V9.5 M8,11.2V11.4"),
    ("Close", "-M4,4L12,12 M12,4L4,12"),
    ("DropDown", "-M4,6.3L8,10.3L12,6.3"),
    ("More", "-M3.5,10V10.2 M8,10V10.2 M12.5,10V10.2"),
    // The toolbox
    ("InsertForm", "-M1.5,2.5H14.5V13.5H1.5Z|bM1.5,5H14.5|-M4,7.5H9 M9.5,10.3H12.5V11.8H9.5Z"),
    ("SelectObjects", "-M4,2L12,9.5H8.3L10.3,13.8L8.4,14.6L6.5,10.4L4,12.7Z"),
    ("ToolLabel", "-M2.5,13L7,2.5H8.5L13,13 M4.3,9.2H11.2"),
    ("ToolTextBox", "-M1.5,4H14.5V12H1.5Z|bM4,6.2V9.8 M3.2,6.2H4.8 M3.2,9.8H4.8|-M7,8H12"),
    ("ToolComboBox", "-M1.5,2.5H14.5V6.5H1.5Z M10.5,2.5V6.5 M1.5,6.5V13.5H10.5V6.5|bM11.6,4L12.5,5L13.4,4|-M3.5,9H8.5 M3.5,11.3H7"),
    ("ToolListBox", "-M1.5,2.5H14.5V13.5H1.5Z M11,2.5V13.5 M3.5,5H9 M3.5,11H8|b#M3,7H9.5V9H3Z|-M12,5L12.8,4.2L13.6,5 M12,11L12.8,11.8L13.6,11"),
    ("ToolCheckBox", "-M2.5,3.5H11.5V12.5H2.5Z|bM4.5,7.8L6.7,10.2L13.5,2.5"),
    ("ToolOptionButton", "-c8,8,5.5|b#c8,8,2.6"),
    ("ToolToggleButton", "-M1.5,4.5H14.5V11.5H1.5Z|b#M8,4.5H14.5V11.5H8Z|-M4.8,6.5V9.5"),
    ("ToolFrame", "-M4,4H1.5V13.5H14.5V4H10.5|bM5.5,5.5L7.2,1.8L9,5.5 M6.1,4.3H8.4"),
    ("ToolCommandButton", "-M2.5,4H13.5A1,1 0 0 1 14.5,5V11A1,1 0 0 1 13.5,12H2.5A1,1 0 0 1 1.5,11V5A1,1 0 0 1 2.5,4Z|bM5,8H11"),
    ("ToolTabStrip", "-M1.5,6.5V13.5H14.5V6.5 M1.5,6.5V3.5H6V6.5 M10,6.5H14.5 M6,3.5H10V6.5|bM1.5,6.5H10"),
    ("ToolMultiPage", "-M1.5,5.5V13.5H14.5V5.5H6.5V2.5H1.5Z M6.5,3.5H10.5V5.5|bM4,8.3H12 M4,10.8H10"),
    ("ToolScrollBar", "-M5,1.5H11V14.5H5Z M5,5H11 M5,11H11|bM6.8,3.8L8,2.8L9.2,3.8 M6.8,12.2L8,13.2L9.2,12.2"),
    ("ToolSpinButton", "-M4,1.5H12V14.5H4Z M4,8H12|b#M8,3.3L10.2,6H5.8Z|b#M8,12.7L10.2,10H5.8Z"),
    ("ToolPictureBox", "-M1.5,2.5H14.5V13.5H1.5Z M3.5,4.5H12.5V11.5H3.5Z|gM4,11L6.5,8L8.3,10L9.8,8.8L12,11|yc10.3,6.6,1"),
    ("ToolHScrollBar", "-M1.5,5H14.5V11H1.5Z M5,5V11 M11,5V11|bM3.8,6.8L2.8,8L3.8,9.2 M12.2,6.8L13.2,8L12.2,9.2"),
    ("ToolVScrollBar", "-M5,1.5H11V14.5H5Z M5,5H11 M5,11H11|bM6.8,3.8L8,2.8L9.2,3.8 M6.8,12.2L8,13.2L9.2,12.2"),
    ("ToolTimer", "-c8,8,6|bM8,4V8H11"),
    ("ToolDriveListBox", "-M1.5,6H14.5V12H1.5Z M3.5,9H9|gc12.2,9,0.7|-M3,6L4.5,3.5H11.5L13,6"),
    ("ToolDirListBox", "y#M1.5,4H6.3L7.7,5.5H14.5V12.5H1.5Z|-M1.5,4H6.3L7.7,5.5H14.5V12.5H1.5Z"),
    ("ToolFileListBox", "-M3.5,1.5H9.5L12.5,4.5V14.5H3.5Z M9.5,1.5V4.5H12.5|bM5.5,7.5H10.5 M5.5,9.8H10.5 M5.5,12H9"),
    ("ToolShape", "b#M7,2.5H14V9.5H7Z|-c6.3,9.7,4.5"),
    ("ToolLine", "-M2.5,13.5L13.5,2.5"),
    ("MenuEditor", "-M1.5,2.5H14.5V5.5H1.5Z M4.5,5.5V13.5H12.5V5.5|bM3,4H6|-M6.5,8H10.5 M6.5,11H10.5"),
    ("ToolImage", "-M1.5,3H14.5V13H1.5Z|gM2,12L6,7.5L8.7,10.5L10.8,8.5L14,12|yc11,5.8,1.2"),
];

/// The name of the picture for what a name stands for.
pub(super) fn icon_of_kind(kind: SuggestionKind) -> &'static str {
    match kind {
        SuggestionKind::Method => "Method",
        SuggestionKind::Property => "Property",
        SuggestionKind::Event => "Event",
        SuggestionKind::Variable => "Variable",
        SuggestionKind::Constant => "Constant",
        SuggestionKind::Enumeration => "Enumeration",
        SuggestionKind::Type => "Type",
        SuggestionKind::Class => "Class",
        SuggestionKind::Module => "Module",
        SuggestionKind::Library => "Library",
        SuggestionKind::Keyword => "Keyword",
        SuggestionKind::Argument => "Argument",
        SuggestionKind::Label => "Label",
    }
}

/// A layer: its color, where it is not that of the text, and whether it is filled.
struct Layer {
    color: Option<u32>,
    is_filled: bool,
    geometry: Ref<Geometry>,
}

fn color_of(letter: char) -> Option<u32> {
    Some(match letter {
        'b' => 0xFF2F_80DA,
        'g' => 0xFF3A_A655,
        'r' => 0xFFD1_3B3B,
        'y' => 0xFFE0_A21B,
        'p' => 0xFF8E_5BC0,
        'w' => 0xFFFF_FFFF,
        _ => return None,
    })
}

/// Path data of the parts of a layer.
fn path_of(layer: &str) -> String {
    let part = |part: &str| {
        let numbers: Option<Vec<f64>> =
            part.strip_prefix('c').map(|rest| rest.split(',').filter_map(|number| number.parse::<f64>().ok()).collect());
        match numbers.as_deref() {
            Some(&[x, y, radius]) => {
                let (left, right): (f64, f64) = (x - radius, x + radius);
                format!("M{left},{y}A{radius},{radius} 0 1 1 {right},{y}A{radius},{radius} 0 1 1 {left},{y}Z")
            }
            _ => part.to_owned(),
        }
    };
    layer.split(';').map(part).collect::<Vec<_>>().join(" ")
}

ferroui_base::ferro_thread_local! {
    static DRAWN: RefCell<FxHashMap<&'static str, Rc<[Layer]>>> = RefCell::default();
}

fn layers(name: &str) -> Option<Rc<[Layer]>> {
    if let Some(icon) = DRAWN.with_borrow(|icons| icons.get(name).cloned()) {
        return Some(icon);
    }
    let (name, text) = ICONS.iter().find(|(own, _)| *own == name)?;
    let layer = |layer: &str| {
        let color = color_of(layer.chars().next()?);
        let rest = layer.get(1..)?;
        let (is_filled, rest) = rest.strip_prefix('#').map_or((false, rest), |rest| (true, rest));
        let geometry = Geometry::parse(&path_of(rest));
        debug_assert!(geometry.is_ok(), "the icon {name}: {rest}");
        Some(Layer { color, is_filled, geometry: geometry.ok()? })
    };
    let icon: Rc<[Layer]> = text.split('|').filter_map(layer).collect();
    DRAWN.with_borrow_mut(|icons| icons.insert(name, icon.clone()));
    Some(icon)
}

/// Shows an icon of the editor in the color of the text around it.
#[repr(C)]
pub struct VisualBasicIcon {
    base: Control,
}

ferro_class!(VisualBasicIcon: Control);
ferroui_base::ferro_class_info!(VisualBasicIcon { new: VisualBasicIcon::new });

ferro_properties! {
    impl VisualBasicIcon {
        /// The name of the icon, such as `StepInto`.
        pub fn icon_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<Self, _>("Icon", None)
        }
    }
}

ferro_impl_classes!(VisualBasicIcon: StyledElementImpl, InteractiveImpl, FerroObjectImpl, InputElementImpl, ControlImpl);

impl LayoutableImpl for VisualBasicIcon {
    fn measure_override(_: &Self, _: Size) -> Size {
        Size::new(GRID, GRID)
    }
}

impl VisualImpl for VisualBasicIcon {
    fn render(this: &Self, context: &mut DrawingContext) {
        let Some(own) = TextElement::get_foreground(this) else { return };
        let Some(layers) = this.icon().and_then(|name| layers(&name)) else { return };
        let size = this.bounds().size();
        let scale = (size.width / GRID).min(size.height / GRID);
        let (left, top) = ((size.width - GRID * scale) / 2.0, (size.height - GRID * scale) / 2.0);
        let _place = context.push_transform(Matrix::create_scale(scale, scale) * Matrix::create_translation(left, top));
        let _opacity = (!this.is_effectively_enabled()).then(|| context.push_opacity(0.4));
        for layer in layers.iter() {
            let color: Rc<dyn IBrush> = layer.color.map_or_else(|| own.clone(), brush);
            if layer.is_filled {
                context.draw_geometry(Some(&color), None, &layer.geometry);
            } else {
                let pen: Rc<dyn IPen> = Pen::with_all(Some(color), 1.2, None, PenLineCap::Round, PenLineJoin::Round, 10.0).into();
                context.draw_geometry(None, Some(&pen), &layer.geometry);
            }
        }
    }
}

impl VisualBasicIcon {
    fn static_constructor() {
        Visual::affects_render::<Self>(&[Self::icon_property().as_property(), TextElement::foreground_property().as_property()]);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: Control::construct() }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The control for an icon, or nothing when there is none with the name.
    pub fn of(name: &str) -> Option<Ref<Self>> {
        let name = name.strip_prefix("Insert").unwrap_or(name);
        ICONS.iter().any(|(own, _)| *own == name).then(|| {
            let icon = Self::new();
            icon.set_icon(Some(name));
            icon
        })
    }

    pub fn icon(&self) -> Option<String> {
        self.get_value(Self::icon_property())
    }

    pub fn set_icon(&self, name: Option<&str>) {
        self.set_value(Self::icon_property(), name.map(str::to_owned));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_button_has_an_icon() {
        use crate::editor::commands::{Entry, BUTTONS};
        crate::tests::run(|| {
            for button in BUTTONS {
                if let Entry::Command(command) = button {
                    let is_own = *command == crate::editor::VisualBasicCommand::ShowApplication;
                    let name = if is_own { "Application" } else { command.name() };
                    assert!(super::VisualBasicIcon::of(name).is_some(), "{command:?}");
                }
            }
        });
    }

    #[test]
    fn all_icons_can_be_read() {
        crate::tests::run(|| {
            for (name, text) in super::ICONS {
                assert_eq!(super::layers(name).map(|layers| layers.len()), Some(text.split('|').count()), "{name}");
            }
        });
    }
}
