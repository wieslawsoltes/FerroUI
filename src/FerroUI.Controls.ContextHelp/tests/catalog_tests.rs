//! The catalog, its search and the help session (carried over from the crate's first home).

use crate::{
    HelpCatalogError, HelpCatalog, HelpMode, HelpSession, HelpSessionSnapshot, HelpTopic, HelpSessionError,
};

fn catalog() -> HelpCatalog {
    HelpCatalog::new(vec![
        HelpTopic::new(
            "edit-text",
            "Edit text",
            "Replace text on the selected page.",
        )
        .category("Editing")
        .anchor("edit-text-button")
        .anchor("text-properties")
        .keywords(["font", "typeface", "文字"])
        .section(
            "Select text",
            "Select a text object, then change its content.",
        )
        .shortcut("Ctrl+Z", "Undo the change")
        .related("export"),
        HelpTopic::new("export", "Export", "Save a copy of the edited document.")
            .category("Files")
            .anchor("export-button")
            .section("Choose a format", "Export text and page content as a PDF."),
        HelpTopic::new("undo", "Undo", "Restore the previous edit.")
            .category("Editing")
            .anchor("undo-button")
            .keywords(["history"]),
    ])
    .unwrap()
}

#[test]
fn catalog_rejects_ambiguous_anchor_ownership_and_duplicate_topic_ids() {
    let first = HelpTopic::new("one", "One", "First feature").anchor("shared");
    let second = HelpTopic::new("two", "Two", "Second feature").anchor("shared");
    assert!(
        matches!(HelpCatalog::new(vec![first.clone(), second]), Err(HelpCatalogError::DuplicateAnchor { anchor, first_topic, second_topic }) if anchor == "shared" && first_topic == "one" && second_topic == "two")
    );
    assert!(
        matches!(HelpCatalog::new(vec![first.clone(), first]), Err(HelpCatalogError::DuplicateTopic(id)) if id == "one")
    );
}

#[test]
fn related_links_are_validated_after_all_topics_have_been_indexed() {
    assert_eq!(catalog().get("edit-text").unwrap().related, ["export"]);
    assert!(
        matches!(HelpCatalog::new(vec![HelpTopic::new("one", "One", "First").related("missing")]), Err(HelpCatalogError::UnknownRelatedTopic { topic, related }) if topic == "one" && related == "missing")
    );
}

#[test]
fn malformed_catalog_ids_and_missing_copy_fail_before_publication() {
    for id in ["", " leading", "trailing ", "line\nbreak"] {
        assert!(matches!(
            HelpCatalog::new(vec![HelpTopic::new(id, "Title", "Summary")]),
            Err(HelpCatalogError::InvalidIdentifier { .. })
        ));
    }
    assert!(matches!(
        HelpCatalog::new(vec![HelpTopic::new("valid", "   ", "Summary")]),
        Err(HelpCatalogError::MissingText { field: "title", .. })
    ));
}

#[test]
fn search_ranks_titles_requires_all_terms_and_preserves_a_stable_empty_query_order() {
    let catalog = catalog();
    assert_eq!(catalog.search("EDIT TEXT", 10)[0].topic.id, "edit-text");
    assert_eq!(
        catalog.search("typeface select", 10)[0].topic.id,
        "edit-text"
    );
    assert!(catalog.search("typeface unsupported", 10).is_empty());
    assert_eq!(catalog.search("文字", 10)[0].topic.id, "edit-text");
    assert_eq!(
        catalog
            .search("", 2)
            .iter()
            .map(|hit| hit.topic.id.as_str())
            .collect::<Vec<_>>(),
        ["edit-text", "export"]
    );
    assert_eq!(
        catalog
            .search_in("", Some("Editing"), 10)
            .iter()
            .map(|hit| hit.topic.id.as_str())
            .collect::<Vec<_>>(),
        ["edit-text", "undo"]
    );
    assert!(catalog.search("", 0).is_empty());
}

#[test]
fn closest_exact_named_control_wins_without_prefix_collisions() {
    let catalog = catalog();
    assert_eq!(
        catalog
            .resolve_anchor_path(["path-icon", "edit-text-button", "export-button"])
            .unwrap()
            .id,
        "edit-text"
    );
    assert_eq!(
        catalog.for_anchor("text-properties").unwrap().id,
        "edit-text"
    );
    assert!(catalog
        .resolve_anchor_path(["edit-text-button-copy", "unregistered-parent"])
        .is_none());
}

#[test]
fn navigating_after_back_discards_forward_history_and_unknown_topics_do_nothing() {
    let catalog = catalog();
    let mut session = HelpSession::default();
    assert!(session.open(&catalog, "edit-text"));
    assert!(!session.can_go_back());
    session.open(&catalog, "export");
    assert!(session.back(&catalog));
    assert_eq!(session.current_id(), Some("edit-text"));
    assert!(session.can_go_forward());
    let before = session.clone();
    assert!(!session.open(&catalog, "missing"));
    assert_eq!(before, session);
    session.open(&catalog, "undo");
    assert!(!session.can_go_forward());
    assert!(session.back(&catalog));
    assert_eq!(session.current_id(), Some("edit-text"));
}

#[test]
fn library_participates_in_back_and_forward_navigation() {
    let catalog = catalog();
    let mut session = HelpSession::default();
    session.show_library();
    session.open(&catalog, "edit-text");
    assert!(session.back(&catalog));
    assert_eq!(session.current_id(), None);
    assert!(session.forward(&catalog));
    assert_eq!(session.current_id(), Some("edit-text"));
    session.show_library();
    assert!(session.back(&catalog));
    assert_eq!(session.current_id(), Some("edit-text"));
    assert!(session.forward(&catalog));
    assert_eq!(session.current_id(), None);
}

#[test]
fn inspect_mode_selects_help_without_losing_history_and_dismiss_is_reversible() {
    let catalog = catalog();
    let mut session = HelpSession::default();
    session.open(&catalog, "export");
    session.inspect();
    assert_eq!(session.mode(), HelpMode::Inspect);
    assert!(session.inspect_anchor(&catalog, ["icon", "edit-text-button"]));
    assert_eq!(session.mode(), HelpMode::Inspect);
    assert_eq!(session.current_id(), Some("edit-text"));
    session.dismiss();
    assert!(!session.is_visible());
    assert_eq!(session.mode(), HelpMode::Browse);
    session.reopen();
    assert!(session.is_visible());
    assert!(session.back(&catalog));
    assert_eq!(session.current_id(), Some("export"));
}

#[test]
fn restore_prunes_removed_topics_bounds_history_and_rejects_future_schemas() {
    let catalog = catalog();
    let mut back = (0..100)
        .map(|_| Some("edit-text".to_owned()))
        .collect::<Vec<_>>();
    back.push(Some("removed".into()));
    back.push(None);
    let snapshot = HelpSessionSnapshot {
        version: 1,
        visible: true,
        mode: HelpMode::Browse,
        current: Some("removed".into()),
        back,
        forward: vec![Some("export".into())],
    };
    let session = HelpSession::restore(snapshot.clone(), &catalog).unwrap();
    assert_eq!(session.current_id(), None);
    assert_eq!(session.snapshot().back.len(), 63);
    assert_eq!(session.snapshot().back.last(), Some(&None));
    let json = serde_json::to_string(&session.snapshot()).unwrap();
    assert_eq!(
        HelpSession::restore(serde_json::from_str(&json).unwrap(), &catalog).unwrap(),
        session
    );
    assert_eq!(
        HelpSession::restore(
            HelpSessionSnapshot {
                version: 2,
                ..snapshot
            },
            &catalog
        ),
        Err(HelpSessionError::UnsupportedSnapshotVersion(2))
    );
}

#[test]
fn long_sessions_never_retain_more_than_sixty_four_history_entries() {
    let catalog = catalog();
    let mut session = HelpSession::default();
    for index in 0..500 {
        session.open(
            &catalog,
            if index % 2 == 0 {
                "edit-text"
            } else {
                "export"
            },
        );
    }
    assert_eq!(session.snapshot().back.len(), 64);
    for _ in 0..100 {
        session.back(&catalog);
    }
    assert!(session.snapshot().forward.len() <= 64);
    assert!(!session.can_go_back());
}
