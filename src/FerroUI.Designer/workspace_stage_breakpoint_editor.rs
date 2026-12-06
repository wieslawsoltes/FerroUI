//! Inspect and edit the accepted responsive rules on a Studio preview stage.

use super::DesignerWorkspace;
use crate::icons;
use crate::{
    BreakpointChange, BreakpointReview, BreakpointReviewField, BreakpointReviewRule,
    BreakpointStatus, PreviewStageInfo,
};
use ferroui_base::input::{InputElement, Key};
use ferroui_base::layout::Orientation;
use ferroui_base::media::{FontWeight, TextWrapping};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::{AutomationLiveSetting, AutomationProperties};
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::{
    Button, ColumnDefinitions, ComboBox, Control, Flyout, Grid, ScrollViewer, StackPanel,
    TextBlock, TextBox, ToolTip,
};
use ferroui_designer_core::SourceSpan;
use std::rc::Rc;

enum Command {
    Reveal {
        uri: String,
        span: SourceSpan,
    },
    Edit {
        rule: String,
        field: String,
        value: String,
    },
    Compare {
        rule: String,
        field: String,
    },
}

type Submit = Rc<dyn Fn(Command)>;

impl DesignerWorkspace {
    pub(super) fn show_preview_stage_breakpoints(
        self: &Rc<Self>,
        stage: &PreviewStageInfo,
        anchor: &Control,
    ) -> Result<(), String> {
        let review = Rc::new(self.preview_stage_breakpoint_review(stage.id, stage.epoch)?);
        if let Some(old) = self.preview_stages.flyout.borrow().as_ref() {
            old.hide();
        }
        let flyout = Flyout::new();
        flyout.flyout_presenter_classes().add("designer-chrome");
        let body = StackPanel::new();
        body.set_width(420.0);
        body.set_spacing(6.0);
        let heading = text("Responsive breakpoints");
        heading.set_font_weight(FontWeight::SemiBold);
        body.children().add(heading.upcast::<Control>());
        let context = text(&stage_summary(&review));
        context.classes().add("designer-muted");
        body.children().add(context.upcast::<Control>());

        let status = text("");
        status.classes().add("designer-error");
        status.set_is_visible(false);
        AutomationProperties::set_live_setting(&status, AutomationLiveSetting::Polite);
        let weak_status = status.downgrade();
        let weak = Rc::downgrade(self);
        let close = flyout.downgrade();
        let (id, epoch) = (stage.id, stage.epoch);
        let model = review.model.clone();
        let submit: Submit = Rc::new(move |command| {
            let Some(workspace) = weak.upgrade() else {
                return;
            };
            let mut source_span = None;
            let result = match command {
                Command::Reveal { uri, span } => workspace
                    .preview_stage_breakpoint_review(id, epoch)
                    .and_then(|current| {
                        if current.model != model {
                            return Err(
                                "The responsive rules changed. Reopen the current stage.".into()
                            );
                        }
                        workspace.activate_document(&uri)?;
                        source_span = Some(span);
                        Ok(())
                    }),
                Command::Edit { rule, field, value } => workspace.edit_preview_stage_breakpoint(
                    id,
                    epoch,
                    &BreakpointChange {
                        rule,
                        field,
                        value,
                        expected_model: model.clone(),
                    },
                ),
                Command::Compare { rule, field } => {
                    workspace.compare_preview_stage_breakpoint(id, epoch, &model, &rule, &field)
                }
            };
            if result.is_ok() {
                if let Some(flyout) = close.upgrade() {
                    flyout.hide();
                }
                if let Some(span) = source_span {
                    workspace.select_source_span(span);
                }
            } else if let (Err(error), Some(status)) = (&result, weak_status.upgrade()) {
                status.set_text(Some(error));
                status.set_is_visible(true);
            }
            workspace.report(result);
        });

        add_rule_picker(&body, review, submit);
        body.children().add(status.upcast::<Control>());
        flyout.set_content(Some(Control::boxed(body.upcast::<Control>())));
        *self.preview_stages.flyout.borrow_mut() = Some(flyout.clone());
        flyout.show_at(anchor);
        Ok(())
    }
}

fn stage_summary(review: &BreakpointReview) -> String {
    let viewport = &review.viewport;
    let mut parts = vec![format!("Viewport {} × {}", viewport.width, viewport.height)];
    let measured = &review.measured;
    if measured.width != viewport.width || measured.height != viewport.height {
        parts.push(format!("Measured {} × {}", measured.width, measured.height));
    }
    if let Some(fixture) = &review.fixture {
        parts.push(fixture.clone());
    }
    parts.join(" · ")
}

fn add_rule_picker(body: &StackPanel, review: Rc<BreakpointReview>, submit: Submit) {
    if review.rules.is_empty() {
        body.children()
            .add(text("This stage has no authored responsive rules.").upcast::<Control>());
        return;
    }
    let combo = ComboBox::new();
    combo.classes().add("designer-property-field");
    AutomationProperties::set_name(&combo, Some("Responsive rule"));
    for rule in &review.rules {
        combo.items().add(Some(Rc::new(format!(
            "{} · {}",
            rule.label,
            rule.status.label()
        ))));
    }
    let initial = review
        .rules
        .iter()
        .position(|rule| rule.status == BreakpointStatus::Winning)
        .unwrap_or(0);
    combo.set_selected_index(initial as i32);
    body.children().add(combo.clone().upcast::<Control>());

    let rows = StackPanel::new();
    rows.set_spacing(5.0);
    let scroll = ScrollViewer::new();
    scroll.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled);
    scroll.set_max_height(350.0);
    scroll.set_content(Some(Control::boxed(rows.clone().upcast::<Control>())));
    body.children().add(scroll.upcast::<Control>());
    show_rule(&rows, &review.rules[initial], &submit);
    let weak_rows = rows.downgrade();
    let weak_combo = combo.downgrade();
    combo.selection_changed(move |_, _| {
        if let (Some(rows), Some(combo)) = (weak_rows.upgrade(), weak_combo.upgrade()) {
            if let Some(rule) = review.rules.get(combo.selected_index() as usize) {
                show_rule(&rows, rule, &submit);
            }
        }
    });
}

#[path = "workspace_stage_setter_editor.rs"]
mod state_overrides;

fn show_rule(rows: &StackPanel, rule: &BreakpointReviewRule, submit: &Submit) {
    rows.children().clear();
    let owner = [
        Some(rule.owner.as_str()),
        rule.group.as_deref(),
        Some(if rule.scope == "viewport" {
            "Viewport"
        } else {
            "Control"
        }),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    let title = Grid::new();
    title.set_column_definitions(
        ColumnDefinitions::parse("*,Auto").expect("Static breakpoint title columns"),
    );
    let summary = text(&format!("{owner}\n{}", rule.condition));
    title.children().add(summary.upcast::<Control>());
    if let Some(source) = &rule.source {
        let reveal = reveal_button("Reveal rule in source", &source.uri, source.span, submit);
        Grid::set_column(&reveal, 1);
        title.children().add(reveal.upcast::<Control>());
    }
    rows.children().add(title.upcast::<Control>());
    if let Some(measured) = &rule.measured {
        rows.children().add(
            text(&format!(
                "Measured {} × {}",
                measured.width, measured.height
            ))
            .upcast::<Control>(),
        );
    }
    if !rule.classes.is_empty() {
        rows.children()
            .add(text(&format!("Classes · {}", rule.classes.join(" "))).upcast::<Control>());
    }
    for setting in &rule.settings {
        rows.children().add(text(setting).upcast::<Control>());
    }
    for field in &rule.fields {
        rows.children().add(field_row(&rule.id, field, submit));
    }
    if !rule.overrides.is_empty() {
        rows.children()
            .add(text("State property overrides").upcast::<Control>());
        for value in &rule.overrides {
            state_overrides::add_row(rows, &rule.id, value, submit);
        }
    }
}

fn field_row(rule: &str, field: &BreakpointReviewField, submit: &Submit) -> Ref<Control> {
    let row = Grid::new();
    row.set_column_definitions(
        ColumnDefinitions::parse("128,*,Auto").expect("Static breakpoint field columns"),
    );
    row.set_column_spacing(4.0);
    let label = text(&field.label);
    row.children().add(label.clone().upcast::<Control>());
    let tools = StackPanel::new();
    tools.set_orientation(Orientation::Horizontal);
    tools.set_spacing(2.0);
    let panel = Rc::clone(submit);
    let rule_id = rule.to_owned();
    let field_id = field.id.clone();
    let authored = field.authored.as_ref().map(|_| field.value.clone());
    let apply = move |value: &str| {
        if authored.as_deref() != Some(value) {
            panel(Command::Edit {
                rule: rule_id.clone(),
                field: field_id.clone(),
                value: value.to_owned(),
            });
        }
    };
    let (editor, apply): (Ref<Control>, Ref<Button>) = if field.choices.is_empty() {
        let edit = TextBox::new();
        edit.classes().add("designer-property-field");
        edit.set_min_width(0.0);
        edit.set_padding(Thickness::symmetric(4.0, 2.0));
        edit.set_text(Some(&field.value));
        let weak = edit.downgrade();
        let commit = move || {
            if let Some(edit) = weak.upgrade() {
                apply(&edit.text().unwrap_or_default());
            }
        };
        let button = icon_button(&format!("Apply {}", field.label), icons::CHECK);
        let click = commit.clone();
        button.click(move |_, _| click());
        edit.add_handler(InputElement::key_down_event(), move |_, event| {
            if event.key == Key::Enter {
                event.set_handled(true);
                commit();
            }
        });
        (edit.upcast(), button)
    } else {
        let choices = ComboBox::new();
        choices.classes().add("designer-property-field");
        choices.set_min_width(0.0);
        for choice in &field.choices {
            choices.items().add(Some(Rc::new(choice.clone())));
        }
        choices.set_selected_index(
            field
                .choices
                .iter()
                .position(|choice| {
                    choice == &field.value
                        || (field.kind == "boolean" && choice.eq_ignore_ascii_case(&field.value))
                })
                .map_or(-1, |i| i as i32),
        );
        let weak = choices.downgrade();
        let values = field.choices.clone();
        let button = icon_button(&format!("Apply {}", field.label), icons::CHECK);
        button.click(move |_, _| {
            if let Some(value) = weak
                .upgrade()
                .and_then(|choices| values.get(choices.selected_index() as usize))
            {
                apply(value);
            }
        });
        (choices.upcast(), button)
    };
    let help = field.reason.clone().or_else(|| {
        let ratio = matches!(field.id.as_str(), "MinRatio" | "MaxRatio");
        match (ratio, field.allow_infinity) {
            (true, true) => Some("Enter a unitless aspect ratio or Infinity.".into()),
            (true, false) => Some("Enter a unitless aspect ratio.".into()),
            (false, true) => Some("Enter a finite value or Infinity.".into()),
            (false, false) => Some(match &field.authored {
                Some(value) => format!("Authored · {value}"),
                None => format!("Default · {}", field.value),
            }),
        }
    });
    AutomationProperties::set_name(&editor, Some(&field.label));
    if let Some(help) = help {
        AutomationProperties::set_help_text(&editor, Some(&help));
        ToolTip::set_tip(&label, Some(Rc::new(help)));
    }
    editor.set_is_enabled(field.reason.is_none());
    apply.set_is_enabled(field.reason.is_none());
    tools.children().add(apply.upcast::<Control>());
    if let Some(source) = &field.source {
        tools.children().add(
            reveal_button(
                &format!("Reveal {} in source", field.label),
                &source.uri,
                source.span,
                submit,
            )
            .upcast::<Control>(),
        );
    }
    if !field.probes.is_empty() || field.probe_reason.is_some() {
        tools
            .children()
            .add(compare_button(rule, field, submit).upcast::<Control>());
    }
    Grid::set_column(&editor, 1);
    Grid::set_column(&tools, 2);
    row.children().add(editor);
    row.children().add(tools.upcast::<Control>());
    row.upcast()
}

fn compare_button(rule: &str, field: &BreakpointReviewField, submit: &Submit) -> Ref<Button> {
    let title = format!("Compare around {}", field.label);
    let button = icon_button(&title, icons::FIT);
    let help = field.probe_reason.clone().unwrap_or_else(|| {
        field
            .probes
            .iter()
            .map(|probe| format!("{} · {} × {}", probe.name, probe.width, probe.height))
            .collect::<Vec<_>>()
            .join("\n")
    });
    AutomationProperties::set_help_text(&button, Some(&help));
    ToolTip::set_tip(&button, Some(Rc::new(format!("{title}\n{help}"))));
    ToolTip::set_show_on_disabled(&button, true);
    button.set_is_enabled(field.probe_reason.is_none());
    let (rule, field, submit) = (rule.to_owned(), field.id.clone(), submit.clone());
    button.click(move |_, _| {
        submit(Command::Compare {
            rule: rule.clone(),
            field: field.clone(),
        })
    });
    button
}

fn reveal_button(title: &str, uri: &str, span: SourceSpan, submit: &Submit) -> Ref<Button> {
    let button = icon_button(title, icons::SOURCE);
    let (uri, submit) = (uri.to_owned(), submit.clone());
    button.click(move |_, _| {
        submit(Command::Reveal {
            uri: uri.clone(),
            span,
        })
    });
    button
}

fn icon_button(title: &str, data: &str) -> Ref<Button> {
    let button = Button::new();
    button.classes().add("property-track-command");
    button.set_content(Some(Control::boxed(
        icons::vector_icon(data, 12.0).upcast::<Control>(),
    )));
    AutomationProperties::set_name(&button, Some(title));
    ToolTip::set_tip(&button, Some(Rc::new(title.to_owned())));
    button
}

fn text(value: &str) -> Ref<TextBlock> {
    let text = TextBlock::new();
    text.set_font_size(11.0);
    text.set_text(Some(value));
    text.set_text_wrapping(TextWrapping::Wrap);
    text
}
