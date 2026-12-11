//! Studio's read-only geometry review and checked arrangement commit.
use crate::arrangement::{
    ArrangementAxis, ArrangementLayout, ArrangementOperation, ArrangementPlan,
};
use ferroui_base::input::{InputElement, Key};
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::{FontWeight, TextWrapping};
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::{
    Button, ColumnDefinitions, ComboBox, Control, Grid, ScrollViewer, StackPanel, TextBlock,
    TextBox, ToolTip,
};
use std::cell::RefCell;
use std::rc::Rc;

pub(super) type Review =
    Rc<dyn Fn(ArrangementOperation, Option<f64>) -> Result<ArrangementPlan, String>>;
pub(super) type Apply = Rc<dyn Fn(ArrangementOperation, Option<f64>, &str) -> Result<(), String>>;

use ArrangementOperation as Operation;
const OPTIONS: &[(Operation, &str)] = &[
    (Operation::Gap, "Equal gaps"),
    (Operation::AlignLeft, "Align left edges"),
    (Operation::AlignHorizontalCenter, "Align horizontal centers"),
    (Operation::AlignRight, "Align right edges"),
    (Operation::AlignTop, "Align top edges"),
    (Operation::AlignVerticalCenter, "Align vertical centers"),
    (Operation::AlignBottom, "Align bottom edges"),
    (Operation::DistributeHorizontal, "Distribute horizontally"),
    (Operation::DistributeVertical, "Distribute vertically"),
    (Operation::MatchWidth, "Match width"),
    (Operation::MatchHeight, "Match height"),
    (Operation::MatchSize, "Match size"),
];

pub(super) fn card(
    initial: Result<ArrangementPlan, String>,
    layout: ArrangementLayout,
    selection_count: usize,
    writable: bool,
    review: Review,
    apply: Apply,
) -> Ref<StackPanel> {
    let panel = StackPanel::new();
    panel.set_spacing(4.0);
    let title = label("Smart Arrangement");
    title.set_font_weight(FontWeight::SemiBold);
    panel.children().add(title.upcast::<Control>());

    let row = grid("*,24,24");
    let (choice, options) = match layout {
        ArrangementLayout::Canvas => {
            let (choice, options) = operation_picker(selection_count);
            row.children().add(choice.clone().upcast::<Control>());
            (Some(choice), options)
        }
        ArrangementLayout::Stack => {
            row.children().add(label("Equal gaps").upcast::<Control>());
            (None, Vec::new())
        }
    };
    let preview = icon_button(
        "Preview arrangement",
        "F1 M1,8 C4,3 12,3 15,8 C12,13 4,13 1,8 Z M8,6 C6.9,6 6,6.9 6,8 C6,9.1 6.9,10 8,10 C9.1,10 10,9.1 10,8 C10,6.9 9.1,6 8,6 Z",
    );
    let commit = icon_button(
        "Apply reviewed arrangement",
        "F1 M2,8 L6,12 14,4 15,5 6,14 1,9 Z",
    );
    Grid::set_column(&preview, 1);
    Grid::set_column(&commit, 2);
    row.children().add(preview.clone().upcast::<Control>());
    row.children().add(commit.clone().upcast::<Control>());
    panel.children().add(row.upcast::<Control>());

    let gap_row = grid("Auto,*");
    gap_row
        .children()
        .add(label("Gap (px)").upcast::<Control>());
    let gap = TextBox::new();
    gap.classes().add("designer-property-field");
    gap.set_min_width(0.0);
    gap.set_font_size(11.0);
    gap.set_padding(Thickness::symmetric(4.0, 2.0));
    AutomationProperties::set_name(&gap, Some("Arrangement gap in logical pixels"));
    Grid::set_column(&gap, 1);
    gap_row.children().add(gap.clone().upcast::<Control>());
    panel.children().add(gap_row.clone().upcast::<Control>());

    let status = label("");
    panel.children().add(status.clone().upcast::<Control>());
    let details = label("");
    AutomationProperties::set_help_text(
        &details,
        Some("Before and after positions or sizes in logical pixels."),
    );
    let scroll = ScrollViewer::new();
    scroll.set_max_height(112.0);
    scroll.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled);
    scroll.set_vertical_scroll_bar_visibility(ScrollBarVisibility::Auto);
    scroll.set_content(Some(Control::boxed(&details)));
    panel.children().add(scroll.upcast::<Control>());

    let card = Rc::new(ReviewCard {
        choice: choice.as_ref().map(Ref::downgrade),
        options,
        gap_row: gap_row.downgrade(),
        gap: gap.downgrade(),
        preview: preview.downgrade(),
        commit: commit.downgrade(),
        status: status.downgrade(),
        details: details.downgrade(),
        draft: RefCell::new(None),
        writable,
        review,
        apply,
    });
    card.show(initial);
    if let Some(choice) = choice {
        let select = card.clone();
        choice.selection_changed(move |_, _| {
            if let Some(operation) = select.operation() {
                if let Some(row) = select.gap_row.upgrade() {
                    row.set_is_visible(operation == Operation::Gap);
                }
                select.show((select.review)(operation, None));
            }
        });
    }
    let input = card.clone();
    gap.text_changed(move |_, _| input.sync());
    let from_key = card.clone();
    gap.add_handler(InputElement::key_down_event(), move |_, event| {
        if event.key == Key::Enter {
            event.set_handled(true);
            from_key.preview();
        }
    });
    let eye = card.clone();
    preview.click(move |_, _| eye.preview());
    commit.click(move |_, _| card.commit());
    panel
}

struct ReviewCard {
    choice: Option<WeakRef<ComboBox>>,
    options: Vec<Operation>,
    gap_row: WeakRef<Grid>,
    gap: WeakRef<TextBox>,
    preview: WeakRef<Button>,
    commit: WeakRef<Button>,
    status: WeakRef<TextBlock>,
    details: WeakRef<TextBlock>,
    draft: RefCell<Option<ArrangementPlan>>,
    writable: bool,
    review: Review,
    apply: Apply,
}

impl ReviewCard {
    fn operation(&self) -> Option<Operation> {
        let Some(choice) = &self.choice else {
            return Some(Operation::Gap);
        };
        let index = choice.upgrade()?.selected_index() as usize;
        self.options.get(index).copied()
    }

    fn request(&self) -> Option<(Operation, Option<f64>)> {
        let operation = self.operation()?;
        let gap = if operation == Operation::Gap {
            let value = self.gap.upgrade()?.text()?.trim().parse::<f64>().ok()?;
            if !value.is_finite() || value < 0.0 {
                return None;
            }
            Some(value)
        } else {
            None
        };
        Some((operation, gap))
    }

    fn reviewed_request(plan: &ArrangementPlan) -> (Operation, Option<f64>) {
        let gap = if plan.operation == Operation::Gap {
            plan.gap
        } else {
            None
        };
        (plan.operation, gap)
    }

    fn preview(&self) {
        let Some((operation, gap)) = self.request() else {
            return;
        };
        self.show((self.review)(operation, gap));
    }

    fn show(&self, result: Result<ArrangementPlan, String>) {
        match result {
            Ok(plan) => {
                if let Some((field, value)) = self
                    .gap
                    .upgrade()
                    .zip(plan.gap)
                    .filter(|_| plan.operation == Operation::Gap)
                {
                    field.set_text(Some(&value.to_string()));
                }
                *self.draft.borrow_mut() = Some(plan);
                self.sync();
            }
            Err(error) => {
                *self.draft.borrow_mut() = None;
                self.sync();
                self.message(&error);
            }
        }
    }

    fn commit(&self) {
        let draft = self.draft.borrow();
        let Some(plan) = draft.as_ref() else {
            return;
        };
        let (operation, gap) = Self::reviewed_request(plan);
        if !self.writable || plan.edit_count == 0 || self.request() != Some((operation, gap)) {
            return;
        }
        let model = plan.model.clone();
        drop(draft);
        if let Err(error) = (self.apply)(operation, gap, &model) {
            self.show(Err(error));
        }
    }

    fn sync(&self) {
        let draft = self.draft.borrow();
        let request = self.request();
        let reviewed = draft
            .as_ref()
            .filter(|plan| request == Some(Self::reviewed_request(plan)));
        let valid = request.is_some();
        if let Some(button) = self.preview.upgrade() {
            button.set_is_enabled(valid && reviewed.is_none());
        }
        if let Some(button) = self.commit.upgrade() {
            button
                .set_is_enabled(self.writable && reviewed.is_some_and(|plan| plan.edit_count > 0));
        }
        if let Some(details) = self.details.upgrade() {
            details.set_is_visible(reviewed.is_some());
            if let Some(plan) = reviewed {
                let summary = positions(plan);
                details.set_text(Some(&summary));
            }
        }
        let message = match reviewed {
            Some(plan) => match (plan.gap, plan.spacing) {
                (Some(gap), Some(spacing)) => format!("Gap {gap:.2} px · Spacing {spacing:.2} px"),
                _ if plan.edit_count == 0 => {
                    "The selection already matches this arrangement.".into()
                }
                (Some(gap), None) => format!("Gap {gap:.2} px · {} controls", plan.items.len()),
                _ => format!("{} controls", plan.items.len()),
            },
            None if valid => "Preview the arrangement before applying it.".into(),
            None => "Enter a finite nonnegative gap.".into(),
        };
        self.message(&message);
    }

    fn message(&self, text: &str) {
        if let Some(status) = self.status.upgrade() {
            status.set_text(Some(text));
        }
    }
}

fn operation_picker(selection_count: usize) -> (Ref<ComboBox>, Vec<Operation>) {
    let choice = ComboBox::new();
    choice.classes().add("designer-property-field");
    choice.set_min_width(0.0);
    choice.set_font_size(11.0);
    AutomationProperties::set_name(&choice, Some("Arrangement operation"));
    let options = OPTIONS
        .iter()
        .copied()
        .filter(|(operation, _)| {
            selection_count >= 3
                || !matches!(
                    operation,
                    Operation::DistributeHorizontal | Operation::DistributeVertical
                )
        })
        .map(|(operation, name)| {
            choice.items().add(Some(Rc::new(name.to_owned())));
            operation
        })
        .collect();
    choice.set_selected_index(0);
    (choice, options)
}

fn positions(plan: &ArrangementPlan) -> String {
    plan.items
        .iter()
        .map(|item| {
            let name = item.name.as_deref().unwrap_or(&item.control_type);
            let change = match plan.operation {
                Operation::MatchSize => format!(
                    "{:.2} × {:.2} → {:.2} × {:.2} px",
                    item.before.width, item.before.height, item.after.width, item.after.height
                ),
                Operation::MatchWidth => measurement("Width", item.before.width, item.after.width),
                Operation::MatchHeight => {
                    measurement("Height", item.before.height, item.after.height)
                }
                _ if plan.axis == ArrangementAxis::Horizontal => {
                    measurement("X", item.before.x, item.after.x)
                }
                _ => measurement("Y", item.before.y, item.after.y),
            };
            format!("{name} · {change}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn measurement(axis: &str, before: f64, after: f64) -> String {
    format!("{axis} {before:.2} → {after:.2} px")
}

fn grid(columns: &str) -> Ref<Grid> {
    let row = Grid::new();
    row.set_column_spacing(4.0);
    row.set_column_definitions(
        ColumnDefinitions::parse(columns).expect("Static arrangement columns"),
    );
    row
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
