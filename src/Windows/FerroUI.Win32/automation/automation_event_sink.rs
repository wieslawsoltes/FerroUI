// Copyright (c) Microsoft Corporation. All rights reserved.
// Licensed under the MIT License. See NOTICE.md in the crate root for license information.

//! The native public-peer event route mirrors CUIAWindow's lazy provider
//! creation. The portable peer has already applied EventsSource once.

use super::automation_node::AutomationNode;
use super::interop::{TextEditChangeType, UiaCoreProviderApi};
use ferroui_accessibility_contracts::{IAccessibilityEventSink, IAccessibilityNode, TextEditTextChangedEventArgs};
use ferroui_platform_core::threading::Dispatcher;
use ferroui_platform_core::FerroLocator;
use std::rc::Rc;

pub(crate) struct Win32AutomationEventSink;

impl Win32AutomationEventSink {
    pub(crate) fn register() {
        FerroLocator::current_mutable()
            .bind::<dyn IAccessibilityEventSink>()
            .to_constant(Rc::new(Self));
    }
}

impl IAccessibilityEventSink for Win32AutomationEventSink {
    fn raise_text_edit_text_changed(
        &self,
        source: &Rc<dyn IAccessibilityNode>,
        event: &TextEditTextChangedEventArgs,
    ) {
        Dispatcher::ui_thread().verify_access();
        if let Some(node) = AutomationNode::get_or_create(Some(source)) {
            // Native strings/SAFEARRAY are owned only for this synchronous call.
            // An ordinary peer needs no TextEdit pattern or existing COM node.
            let status = UiaCoreProviderApi::uia_raise_text_edit_text_changed_event(
                Some(&node),
                TextEditChangeType(event.change_type as i32),
                &event.changed_data,
            );
            if cfg!(feature = "uia-trace") {
                let id = AutomationNode::id_for_peer(source).unwrap_or(0);
                super::trace::event(
                    super::trace::Node(id),
                    format_args!("TextEditTextChanged {}", event.change_type as i32),
                    status,
                );
            }
        }
    }
}
