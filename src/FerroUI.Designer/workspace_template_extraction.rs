//! Contextual review for a checked extraction of one inline XAML template.

use super::super::reviewed_sources::ui::{panel, toolbar};
use super::{add_button, picker, text, TemplateActions};
use crate::{flow_layout_review::geometry::label, icons};
use ferroui_base::input::{InputElement, Key};
use ferroui_base::media::{FontFamily, FontWeight, TextWrapping};
use ferroui_base::{layout::HorizontalAlignment, Ref, WeakRef};
use ferroui_controls::{
    automation::{AutomationLiveSetting, AutomationProperties},
    Control, StackPanel, TabControl, TabItem, TextBlock, TextBox,
};
use ferroui_designer_core::NodeId;
use ferroui_designer_tools::ItemTemplateMember;
use ferroui_markup_xaml::FromXamlObject;
use std::rc::Rc;

pub(super) fn start(actions: &TemplateActions, property: ItemTemplateMember) {
    actions.run(|workspace| {
        let flyout = actions.flyout.upgrade().ok_or("Reopen Item Templates")?;
        let session = workspace.session.borrow();
        let slot = session.item_template_slot(actions.owner, property)?;
        let owners = session.inline_template_extraction_owners(&slot);
        drop(session);
        if owners.is_empty() {
            return Err("This template has no eligible resource scope".into());
        }

        let body = panel(workspace);
        heading(&body, "Extract to Template Resource");
        let scope = picker(
            "Template resource scope",
            owners.iter().map(|owner| owner.label.as_str()),
            0,
        );
        body.children().add(scope.clone().upcast::<Control>());
        let input = TextBox::new();
        input.set_horizontal_alignment(HorizontalAlignment::Stretch);
        input.set_placeholder_text(Some("Resource key"));
        AutomationProperties::set_name(&input, Some("Template resource key"));
        body.children().add(input.clone().upcast::<Control>());
        let status = new_status(&body);
        let actions = with_status(actions, &status);
        let page = body.downgrade();
        let selected = scope.downgrade();
        let key = input.downgrade();
        let submit = {
            let actions = actions.clone();
            let page = page.clone();
            move || {
                if !current_page(&actions, &page) {
                    return;
                }
                let (Some(scope), Some(key)) = (selected.upgrade(), key.upgrade()) else {
                    return;
                };
                let owner = usize::try_from(scope.selected_index())
                    .ok()
                    .and_then(|index| owners.get(index));
                if let Some(owner) = owner {
                    let key = key.text().unwrap_or_default();
                    review(&actions, property, owner.node, key.trim());
                }
            }
        };
        let buttons = toolbar();
        add_button(
            &buttons,
            icons::SOURCE,
            "Review template extraction",
            submit.clone(),
        );
        add_cancel(&buttons, &actions, page);
        body.children().add(buttons.upcast::<Control>());
        input.add_handler(InputElement::key_down_event(), move |_, event| {
            if event.key == Key::Enter {
                event.set_handled(true);
                submit();
            }
        });
        flyout.set_content(Some(Control::boxed(body)));
        input.focus();
        Ok(())
    });
}

fn review(
    actions: &TemplateActions,
    property: ItemTemplateMember,
    resource_owner: NodeId,
    key: &str,
) {
    actions.run(|workspace| {
        let flyout = actions.flyout.upgrade().ok_or("Reopen Item Templates")?;
        let (plan, control) = {
            let session = workspace.session.borrow();
            let slot = session.item_template_slot(actions.owner, property)?;
            let plan = session.plan_inline_template_extraction(&slot, resource_owner, key)?;
            (plan, label(session.document(), slot.owner))
        };
        let body = panel(workspace);
        heading(&body, "Review template extraction");
        note(
            &body,
            &format!(
                "{control} · {} → {} · {}",
                property.name(),
                plan.owner_label,
                plan.key
            ),
        );
        note(
            &body,
            "Referenced resources keep their existing resolution in this scope.",
        );
        let source = TabControl::new();
        source_tab(&source, "Original source", &plan.before);
        let proposed = source_tab(&source, "Proposed source", &plan.after);
        source.set_selected_index(1);
        body.children().add(source.upcast::<Control>());
        let status = new_status(&body);
        let actions = with_status(actions, &status);
        let page = body.downgrade();
        let buttons = toolbar();
        let edit = actions.clone();
        add_button(&buttons, icons::CHECK, "Apply template extraction", {
            let page = page.clone();
            move || {
                if !current_page(&edit, &page) {
                    return;
                }
                edit.apply(|session| {
                    let slot = session.item_template_slot(edit.owner, property)?;
                    session.apply_reviewed_inline_template_extraction(
                        &slot,
                        plan.resource_owner,
                        &plan.key,
                        &plan.model,
                    )
                });
            }
        });
        add_cancel(&buttons, &actions, page);
        body.children().add(buttons.upcast::<Control>());
        flyout.set_content(Some(Control::boxed(body)));
        proposed.focus();
        Ok(())
    });
}

fn heading(body: &StackPanel, label: &str) {
    let title = text(label);
    title.set_font_weight(FontWeight::SemiBold);
    body.children().add(title.upcast::<Control>());
}

fn note(body: &StackPanel, label: &str) {
    let note = text(label);
    note.set_text_wrapping(TextWrapping::Wrap);
    body.children().add(note.upcast::<Control>());
}

fn source_tab(tabs: &TabControl, label: &str, source: &str) -> Ref<TextBox> {
    let editor = TextBox::new();
    editor.set_text(Some(source));
    editor.set_is_read_only(true);
    editor.set_accepts_return(true);
    editor.set_height(244.0);
    editor.set_font_family(FontFamily::from("monospace"));
    editor.set_font_size(11.0);
    AutomationProperties::set_name(&editor, Some(label));
    let tab = TabItem::new();
    tab.set_header(Some(Rc::new(label.to_owned())));
    tab.set_content(Some(Control::boxed(editor.clone())));
    tabs.items().add(Some(Control::boxed(tab)));
    editor
}

fn new_status(body: &StackPanel) -> Ref<TextBlock> {
    let status = text("");
    status.set_text_wrapping(TextWrapping::Wrap);
    status.set_is_visible(false);
    AutomationProperties::set_live_setting(&status, AutomationLiveSetting::Polite);
    body.children().add(status.clone().upcast::<Control>());
    status
}

fn with_status(actions: &TemplateActions, status: &TextBlock) -> TemplateActions {
    TemplateActions {
        status: status.to_ref().downgrade(),
        ..actions.clone()
    }
}

fn add_cancel(buttons: &StackPanel, actions: &TemplateActions, page: WeakRef<StackPanel>) {
    let actions = actions.clone();
    add_button(
        buttons,
        icons::CLOSE,
        "Cancel template extraction",
        move || {
            if current_page(&actions, &page) {
                actions.close();
            }
        },
    );
}

fn current_page(actions: &TemplateActions, page: &WeakRef<StackPanel>) -> bool {
    let (Some(flyout), Some(page)) = (actions.flyout.upgrade(), page.upgrade()) else {
        return false;
    };
    flyout.is_open()
        && flyout
            .content()
            .as_ref()
            .and_then(Ref::<Control>::from_xaml_object)
            .is_some_and(|active| active == page)
}
