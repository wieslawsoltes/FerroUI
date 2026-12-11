//! The workflow engine: gates, receipts, navigation and checkpoints (carried over from the crate's
//! first home).

use crate::{
    WizardActionOutcome, WizardAdvance, WizardCompletionRule, WizardStepDefinition, WizardStepReadiness, WizardDefinition,
    WizardError, WizardSession, WizardStatus,
};

fn flow() -> WizardDefinition {
    WizardDefinition::new(
        "edit",
        "Edit a document",
        vec![
            WizardStepDefinition::acknowledge(
                "intro",
                "Get ready",
                "Review the changes you want to make.",
            ),
            WizardStepDefinition::condition(
                "select",
                "Select content",
                "Select an object on the page.",
                "selection",
            ),
            WizardStepDefinition::action(
                "apply",
                "Apply changes",
                "Use Apply to commit the change.",
                "edit.apply",
            )
            .requires("selection", "Select an object first."),
            WizardStepDefinition::acknowledge("review", "Review", "Inspect the resulting page."),
        ],
    )
}

fn session_at_action() -> WizardSession {
    let mut session = WizardSession::start(flow(), "document:1").unwrap();
    assert_eq!(session.next(), Ok(WizardAdvance::Step { index: 1 }));
    session.set_condition("selection", true);
    assert_eq!(session.next(), Ok(WizardAdvance::Step { index: 2 }));
    session
}

#[test]
fn definitions_are_validated_at_the_session_boundary() {
    let mut definition = flow();
    definition.steps[1].id = definition.steps[0].id.clone();
    assert!(matches!(
        WizardSession::start(definition, ""),
        Err(WizardError::InvalidDefinition(_))
    ));

    let invalid = vec![
        WizardStepDefinition::acknowledge("", "Title", "Instruction"),
        WizardStepDefinition::acknowledge("id", " ", "Instruction"),
        WizardStepDefinition::condition("id", "Title", "Instruction", ""),
        WizardStepDefinition::action("id", "Title", "Instruction", "key\n"),
        WizardStepDefinition::acknowledge("id", "Title", "Instruction")
            .requires("same", "First")
            .requires("same", "Second"),
    ];
    for step in invalid {
        assert!(WizardDefinition::new("test", "Test", vec![step])
            .validate()
            .is_err());
    }
    assert!(WizardDefinition::new("test", "Test", vec![])
        .validate()
        .is_err());
}

#[test]
fn deserialized_definitions_are_not_implicitly_trusted() {
    let mut value = serde_json::to_value(flow()).unwrap();
    value["steps"][0]["id"] = serde_json::Value::String(String::new());
    let definition = serde_json::from_value(value).unwrap();
    assert!(matches!(
        WizardSession::start(definition, ""),
        Err(WizardError::InvalidDefinition(_))
    ));
}

#[test]
fn conditions_gate_navigation_and_unknown_keys_do_not_change_state() {
    let mut session = WizardSession::start(flow(), "document:1").unwrap();
    let before = session.clone();
    assert!(!session.set_condition("not-used-by-this-guide", true));
    assert_eq!(session, before);
    session.next().unwrap();
    assert!(matches!(session.readiness(), WizardStepReadiness::Blocked(_)));
    assert!(matches!(
        session.next(),
        Err(WizardError::RequirementsNotMet(_))
    ));
    assert!(session.set_condition("selection", true));
    assert!(!session.set_condition("selection", true));
    assert!(session.can_advance());
    session.next().unwrap();
    assert_eq!(session.readiness(), WizardStepReadiness::WaitingForAction);
}

#[test]
fn next_never_completes_an_operation() {
    let mut session = session_at_action();
    assert_eq!(session.next(), Err(WizardError::CompletionPending));
    assert!(!session.has_action_proof("apply"));
    let ticket = session.begin_action("edit.apply").unwrap();
    assert_eq!(ticket.key(), "edit.apply");
    assert_eq!(ticket.step_id(), "apply");
    assert_eq!(ticket.scope(), "document:1");
    assert_eq!(session.next(), Err(WizardError::Busy));
    assert_eq!(session.back(), Err(WizardError::Busy));
    assert_eq!(session.begin_action("edit.apply"), Err(WizardError::Busy));
    assert!(!session.can_go_back());
    assert!(!session.has_action_proof("apply"));
    session
        .resolve_action(ticket.token(), WizardActionOutcome::Succeeded)
        .unwrap();
    assert!(session.has_action_proof("apply"));
    assert!(session.can_advance());
    assert_eq!(session.next(), Ok(WizardAdvance::Step { index: 3 }));
}

#[test]
fn wrong_commands_and_missing_requirements_cannot_start_a_ticket() {
    let mut session = session_at_action();
    assert!(matches!(
        session.begin_action("unrelated.export"),
        Err(WizardError::WrongAction { .. })
    ));
    assert!(session.pending_action().is_none());
    session.set_condition("selection", false);
    assert_eq!(
        session.begin_action("edit.apply"),
        Err(WizardError::RequirementsNotMet(vec![
            "Select an object first.".into()
        ]))
    );
    session.back().unwrap();
    assert_eq!(
        session.begin_action("edit.apply"),
        Err(WizardError::NotAnActionStep)
    );
}

#[test]
fn failed_or_cancelled_actions_allow_retry_without_marking_success() {
    let mut session = session_at_action();
    let first = session.begin_action("edit.apply").unwrap();
    session
        .resolve_action(
            first.token(),
            WizardActionOutcome::Failed("Backend rejected this operation.".into()),
        )
        .unwrap();
    assert_eq!(
        session.last_error(),
        Some("Backend rejected this operation.")
    );
    assert!(!session.can_advance());
    assert!(!session.has_action_proof("apply"));

    let second = session.begin_action("edit.apply").unwrap();
    assert_ne!(first.token(), second.token());
    assert!(session.last_error().is_none());
    assert_eq!(
        session.resolve_action(first.token(), WizardActionOutcome::Succeeded),
        Err(WizardError::StaleAction)
    );
    assert_eq!(session.pending_action(), Some(&second));
    session
        .resolve_action(second.token(), WizardActionOutcome::Cancelled)
        .unwrap();
    assert!(!session.can_advance());

    let third = session.begin_action("edit.apply").unwrap();
    session
        .resolve_action(third.token(), WizardActionOutcome::Succeeded)
        .unwrap();
    assert!(session.can_advance());
    assert!(session.last_error().is_none());
    assert_eq!(
        session.resolve_action(third.token(), WizardActionOutcome::Succeeded),
        Err(WizardError::StaleAction)
    );
    assert!(session.has_action_proof("apply"));
}

#[test]
fn action_receipt_survives_consumed_selection() {
    let mut session = session_at_action();
    let ticket = session.begin_action("edit.apply").unwrap();
    session.set_condition("selection", false);
    session
        .resolve_action(ticket.token(), WizardActionOutcome::Succeeded)
        .unwrap();
    assert!(
        session.can_advance(),
        "deleting the selection must not trap the completed step"
    );
    session.next().unwrap();
}

#[test]
fn independent_sessions_and_diverged_clones_have_unique_tickets() {
    let mut first = session_at_action();
    let mut second = session_at_action();
    let mut cloned = first.clone();
    let first_ticket = first.begin_action("edit.apply").unwrap();
    let second_ticket = second.begin_action("edit.apply").unwrap();
    let cloned_ticket = cloned.begin_action("edit.apply").unwrap();
    assert_ne!(first_ticket.token(), second_ticket.token());
    assert_ne!(first_ticket.token(), cloned_ticket.token());
    assert_eq!(
        second.resolve_action(first_ticket.token(), WizardActionOutcome::Succeeded),
        Err(WizardError::StaleAction)
    );
    assert_eq!(
        cloned.resolve_action(first_ticket.token(), WizardActionOutcome::Succeeded),
        Err(WizardError::StaleAction)
    );
}

#[test]
fn opaque_ticket_token_roundtrips_through_json_as_a_string() {
    let mut session = session_at_action();
    let ticket = session.begin_action("edit.apply").unwrap();
    let json = serde_json::to_value(&ticket).unwrap();
    let roundtrip = json["token"].as_str().unwrap();
    assert_eq!(roundtrip, ticket.token());
    session
        .resolve_action(roundtrip, WizardActionOutcome::Succeeded)
        .unwrap();
}

#[test]
fn restart_invalidates_pending_receipts_but_retains_live_inputs() {
    let mut session = session_at_action();
    let old = session.begin_action("edit.apply").unwrap();
    session.restart();
    assert_eq!(session.current_index(), 0);
    assert_eq!(session.completed_count(), 0);
    assert!(session.condition("selection"));
    assert!(session.pending_action().is_none());
    assert_eq!(
        session.resolve_action(old.token(), WizardActionOutcome::Succeeded),
        Err(WizardError::StaleAction)
    );
    session.next().unwrap();
    session.next().unwrap();
    let fresh = session.begin_action("edit.apply").unwrap();
    assert_ne!(old.token(), fresh.token());
}

#[test]
fn document_scope_rebind_clears_inputs_proof_and_pending_receipts() {
    let mut session = session_at_action();
    let old = session.begin_action("edit.apply").unwrap();
    let snapshot = session.clone();
    assert!(!session.rebind_scope("document:1"));
    assert_eq!(session, snapshot);
    assert!(session.rebind_scope("document:2"));
    assert_eq!(session.scope(), "document:2");
    assert_eq!(session.current_index(), 0);
    assert_eq!(session.completed_count(), 0);
    assert!(!session.condition("selection"));
    assert!(!session.has_action_proof("apply"));
    assert!(session.pending_action().is_none());
    assert_eq!(
        session.resolve_action(old.token(), WizardActionOutcome::Succeeded),
        Err(WizardError::StaleAction)
    );
    assert!(
        session.set_condition("selection", true),
        "condition registry survives scope reset"
    );
}

#[test]
fn closing_guide_does_not_accept_late_action_completion() {
    let mut session = session_at_action();
    let old = session.begin_action("edit.apply").unwrap();
    session.cancel();
    assert_eq!(session.status(), WizardStatus::Cancelled);
    assert!(!session.can_advance());
    assert!(!session.can_go_back());
    assert_eq!(session.next(), Err(WizardError::NotActive));
    assert_eq!(session.back(), Err(WizardError::NotActive));
    assert_eq!(
        session.resolve_action(old.token(), WizardActionOutcome::Succeeded),
        Err(WizardError::StaleAction)
    );
    session.restart();
    assert_eq!(
        session.resolve_action(old.token(), WizardActionOutcome::Succeeded),
        Err(WizardError::StaleAction)
    );
}

#[test]
fn completion_and_back_review_preserve_real_action_proof() {
    let mut session = session_at_action();
    let ticket = session.begin_action("edit.apply").unwrap();
    session
        .resolve_action(ticket.token(), WizardActionOutcome::Succeeded)
        .unwrap();
    session.next().unwrap();
    assert_eq!(session.next(), Ok(WizardAdvance::Completed));
    assert_eq!(session.status(), WizardStatus::Completed);
    assert_eq!(session.completed_count(), session.total_steps());
    assert!(session.can_go_back());
    assert_eq!(session.back(), Ok(3));
    assert_eq!(session.status(), WizardStatus::Active);
    assert_eq!(session.back(), Ok(2));
    assert!(session.has_action_proof("apply"));
    assert!(session.can_advance());
}

#[test]
fn navigation_cannot_jump_over_unfinished_work() {
    let mut session = WizardSession::start(flow(), "document:1").unwrap();
    assert_eq!(session.back(), Err(WizardError::AtFirstStep));
    assert_eq!(
        session.go_to("apply"),
        Err(WizardError::LockedStep("apply".into()))
    );
    assert_eq!(
        session.go_to("unknown"),
        Err(WizardError::UnknownStep("unknown".into()))
    );
    session.next().unwrap();
    assert_eq!(session.go_to("intro"), Ok(0));
    assert_eq!(session.go_to("select"), Ok(1));
    assert_eq!(
        session.go_to("review"),
        Err(WizardError::LockedStep("review".into()))
    );
}

#[test]
fn repeating_an_earlier_action_withdraws_dependent_proof() {
    let definition = WizardDefinition::new(
        "two-actions",
        "Two actions",
        vec![
            WizardStepDefinition::action("first", "First", "Run the first operation.", "first.run"),
            WizardStepDefinition::action(
                "second",
                "Second",
                "Run the second operation.",
                "second.run",
            ),
        ],
    );
    let mut session = WizardSession::start(definition, "scope").unwrap();
    for action in ["first.run", "second.run"] {
        let ticket = session.begin_action(action).unwrap();
        session
            .resolve_action(ticket.token(), WizardActionOutcome::Succeeded)
            .unwrap();
        session.next().unwrap();
    }
    assert!(session.has_action_proof("second"));
    session.go_to("first").unwrap();
    session.begin_action("first.run").unwrap();
    assert!(!session.has_action_proof("first"));
    assert!(!session.has_action_proof("second"));
    assert_eq!(session.completed_count(), 0);
}

#[test]
fn explicit_invalidation_rewinds_and_rejects_pending_receipts() {
    let mut session = session_at_action();
    let ticket = session.begin_action("edit.apply").unwrap();
    session.invalidate_from("select").unwrap();
    assert_eq!(session.current_index(), 1);
    assert!(session.step_completed("intro"));
    assert!(!session.step_completed("select"));
    assert_eq!(
        session.resolve_action(ticket.token(), WizardActionOutcome::Succeeded),
        Err(WizardError::StaleAction)
    );
}

#[test]
fn restore_revalidates_live_conditions_and_never_restores_action_proof() {
    let mut session = session_at_action();
    let ticket = session.begin_action("edit.apply").unwrap();
    session
        .resolve_action(ticket.token(), WizardActionOutcome::Succeeded)
        .unwrap();
    session.next().unwrap();
    session.next().unwrap();
    let checkpoint = session.checkpoint();
    assert_eq!(checkpoint.acknowledged_steps, vec!["intro", "review"]);
    let json = serde_json::to_string(&checkpoint).unwrap();
    assert!(!json.contains(ticket.token()));
    let mut restored =
        WizardSession::restore(flow(), "document:1", serde_json::from_str(&json).unwrap()).unwrap();
    assert_eq!(restored.current_step().id, "select");
    assert_eq!(restored.status(), WizardStatus::Active);
    assert!(restored.step_completed("intro"));
    assert!(!restored.condition("selection"));
    assert!(!restored.has_action_proof("apply"));
    assert!(restored.pending_action().is_none());
    assert_eq!(
        restored.resolve_action(ticket.token(), WizardActionOutcome::Succeeded),
        Err(WizardError::StaleAction)
    );
}

#[test]
fn restore_preserves_completed_instruction_only_guides() {
    let definition = WizardDefinition::new(
        "tour",
        "Tour",
        vec![
            WizardStepDefinition::acknowledge("one", "One", "Read one."),
            WizardStepDefinition::acknowledge("two", "Two", "Read two."),
        ],
    );
    let mut session = WizardSession::start(definition.clone(), "global").unwrap();
    session.next().unwrap();
    session.next().unwrap();
    let restored = WizardSession::restore(definition, "global", session.checkpoint()).unwrap();
    assert_eq!(restored.status(), WizardStatus::Completed);
    assert_eq!(restored.completed_count(), 2);
}

#[test]
fn changed_definitions_and_different_scopes_cannot_restore() {
    let session = session_at_action();
    let checkpoint = session.checkpoint();
    assert!(matches!(
        WizardSession::restore(flow(), "document:2", checkpoint.clone()),
        Err(WizardError::IncompatibleCheckpoint)
    ));
    assert!(matches!(
        WizardSession::restore(flow().with_revision(2), "document:1", checkpoint.clone()),
        Err(WizardError::IncompatibleCheckpoint)
    ));
    let mut changed = flow();
    changed.steps[2].instruction = "Run a different operation.".into();
    assert!(matches!(
        WizardSession::restore(changed, "document:1", checkpoint.clone()),
        Err(WizardError::IncompatibleCheckpoint)
    ));
    let mut unsupported = checkpoint;
    unsupported.schema_version = 999;
    assert!(matches!(
        WizardSession::restore(flow(), "document:1", unsupported),
        Err(WizardError::IncompatibleCheckpoint)
    ));
}

#[test]
fn forged_acknowledgements_cannot_satisfy_condition_or_action_steps() {
    let session = session_at_action();
    for forged in ["select", "apply", "unknown"] {
        let mut checkpoint = session.checkpoint();
        checkpoint.acknowledged_steps.push(forged.into());
        assert!(matches!(
            WizardSession::restore(flow(), "document:1", checkpoint),
            Err(WizardError::InvalidCheckpoint(_))
        ));
    }
    let mut duplicate = session.checkpoint();
    duplicate.acknowledged_steps.push("intro".into());
    assert!(matches!(
        WizardSession::restore(flow(), "document:1", duplicate),
        Err(WizardError::InvalidCheckpoint(_))
    ));
}

#[test]
fn forged_completion_before_last_step_is_rejected() {
    let session = session_at_action();
    let mut checkpoint = session.checkpoint();
    checkpoint.was_completed = true;
    assert!(matches!(
        WizardSession::restore(flow(), "document:1", checkpoint),
        Err(WizardError::InvalidCheckpoint(_))
    ));
}

#[test]
fn definition_fingerprint_is_stable_and_sensitive_to_semantics() {
    let definition = flow();
    let roundtrip: WizardDefinition =
        serde_json::from_str(&serde_json::to_string(&definition).unwrap()).unwrap();
    assert_eq!(definition.fingerprint(), roundtrip.fingerprint());
    let mut changed = definition.clone();
    changed.steps[2].completion = WizardCompletionRule::Action("another.action".into());
    assert_ne!(definition.fingerprint(), changed.fingerprint());
    changed = definition.clone();
    changed.steps.swap(0, 1);
    assert_ne!(definition.fingerprint(), changed.fingerprint());
}
