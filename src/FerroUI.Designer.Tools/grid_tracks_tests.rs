use super::*;

fn apply(document: &mut Document, axis: Axis, change: GridTrackChange) {
    let edits = plan_grid_track_change(document, document.ast().root(), axis, change).unwrap();
    document.apply("Edit grid tracks", edits).unwrap();
}

fn value<'a>(document: &'a Document, name: &str, property: &str) -> Option<&'a str> {
    document
        .ast()
        .find_name(name)
        .and_then(|id| document.ast().node(id))
        .and_then(|node| node.attribute(property))
}

#[test]
fn insert_and_remove_update_cells_spans_and_preserve_one_undo() {
    let source = r#"<Grid xmlns="https://github.com/ferroui" RowDefinitions="Auto,*,40">
    <!-- retained -->
    <Button Name="First" Grid.Row="0" />
    <Button Name="Middle" Grid.Row="1" />
    <Button Name="Spanning" Grid.RowSpan="3" />
    <Button Name="Tail" Grid.Row="2" />
    </Grid>"#;
    let mut document = Document::new(source).unwrap();
    let original = document.ast_snapshot();
    apply(
        &mut document,
        Axis::Vertical,
        GridTrackChange::Insert {
            index: 1,
            length: GridLength::Pixels(24.0),
        },
    );
    assert_eq!(value(&document, "First", "Grid.Row"), Some("0"));
    assert_eq!(value(&document, "Middle", "Grid.Row"), Some("2"));
    assert_eq!(value(&document, "Tail", "Grid.Row"), Some("3"));
    assert_eq!(value(&document, "Spanning", "Grid.RowSpan"), Some("4"));
    assert!(document.source().contains("<!-- retained -->"));
    assert_eq!(document.revision(), 1);
    document.undo().unwrap();
    assert_eq!(document.source(), source);
    assert_eq!(original.root(), document.ast().root());
    apply(
        &mut document,
        Axis::Vertical,
        GridTrackChange::Remove { index: 1 },
    );
    assert_eq!(value(&document, "Middle", "Grid.Row"), Some("1"));
    assert_eq!(value(&document, "Tail", "Grid.Row"), Some("1"));
    assert_eq!(value(&document, "Spanning", "Grid.RowSpan"), Some("2"));
    document.undo().unwrap();
    assert_eq!(document.source(), source);
}

#[test]
fn explicit_definitions_keep_namespace_constraints_comments_and_children_collection() {
    let source = r#"<p:Grid xmlns:p="https://github.com/ferroui">
    <p:Grid.ColumnDefinitions><!-- widths --><p:ColumnDefinition Width="Auto" MinWidth="16" SharedSizeGroup="A" /><p:ColumnDefinition Width="2*" MaxWidth="300" /></p:Grid.ColumnDefinitions>
    <p:Grid.Children><p:Button Name="Right" p:Grid.Column="1" /><p:Button Name="Span" Grid.ColumnSpan="2" /></p:Grid.Children>
    </p:Grid>"#;
    let mut document = Document::new(source).unwrap();
    apply(
        &mut document,
        Axis::Horizontal,
        GridTrackChange::Set {
            index: 1,
            length: GridLength::Star(3.0),
        },
    );
    assert!(document.source().contains("Width=\"3*\" MaxWidth=\"300\""));
    apply(
        &mut document,
        Axis::Horizontal,
        GridTrackChange::Insert {
            index: 1,
            length: GridLength::Pixels(8.0),
        },
    );
    assert!(
        document
            .source()
            .contains("<p:ColumnDefinition Width=\"8\" />")
    );
    assert!(
        document
            .source()
            .contains("MinWidth=\"16\" SharedSizeGroup=\"A\"")
    );
    assert!(document.source().contains("<!-- widths -->"));
    assert_eq!(value(&document, "Right", "p:Grid.Column"), Some("2"));
    assert_eq!(value(&document, "Span", "Grid.ColumnSpan"), Some("3"));
    assert_eq!(
        grid_track_values(&document, document.ast().root(), Axis::Horizontal).unwrap(),
        ["Auto", "8", "3*"]
    );
    document.undo().unwrap();
    document.undo().unwrap();
    assert_eq!(document.source(), source);
}

#[test]
fn implicit_tracks_materialize_and_last_track_cannot_be_removed() {
    for source in [
        r#"<Grid><Button Name="Only" /></Grid>"#,
        r#"<Grid><Grid.RowDefinitions><!-- empty --></Grid.RowDefinitions><Button Name="Only" /></Grid>"#,
    ] {
        let mut document = Document::new(source).unwrap();
        let root = document.ast().root();
        assert_eq!(
            grid_track_values(&document, root, Axis::Vertical).unwrap(),
            ["*"]
        );
        assert!(
            plan_grid_track_change(
                &document,
                root,
                Axis::Vertical,
                GridTrackChange::Remove { index: 0 }
            )
            .is_err()
        );
        apply(
            &mut document,
            Axis::Vertical,
            GridTrackChange::Insert {
                index: 0,
                length: GridLength::Auto,
            },
        );
        assert_eq!(
            grid_track_values(&document, root, Axis::Vertical).unwrap(),
            ["Auto", "*"]
        );
        assert_eq!(value(&document, "Only", "Grid.Row"), Some("1"));
        document.undo().unwrap();
        assert_eq!(document.source(), source);
    }
}

#[test]
fn expressions_invalid_indices_and_object_cells_fail_before_any_mutation() {
    for source in [
        r#"<Grid RowDefinitions="{Binding Rows}"><Button /></Grid>"#,
        r#"<Grid RowDefinitions="*,*"><Button Grid.Row="{Binding Row}" /></Grid>"#,
        r#"<Grid RowDefinitions="*,*"><Button><Grid.Row><Binding Path="Row" /></Grid.Row></Button></Grid>"#,
        r#"<Grid RowDefinitions="*,*"><Button Grid.RowSpan="0" /></Grid>"#,
    ] {
        let document = Document::new(source).unwrap();
        assert!(
            plan_grid_track_change(
                &document,
                document.ast().root(),
                Axis::Vertical,
                GridTrackChange::Insert {
                    index: 1,
                    length: GridLength::Star(1.0)
                }
            )
            .is_err(),
            "{source}"
        );
        assert_eq!(document.source(), source);
        assert!(!document.can_undo());
    }
    let document = Document::new("<Grid RowDefinitions=\"*,*\" />").unwrap();
    for change in [
        GridTrackChange::Remove { index: 2 },
        GridTrackChange::Set {
            index: 2,
            length: GridLength::Auto,
        },
        GridTrackChange::Insert {
            index: 3,
            length: GridLength::Auto,
        },
        GridTrackChange::Insert {
            index: 1,
            length: GridLength::Pixels(f64::INFINITY),
        },
    ] {
        assert!(
            plan_grid_track_change(&document, document.ast().root(), Axis::Vertical, change)
                .is_err()
        );
    }
}

#[test]
fn unrelated_bound_definition_survives_insertion_and_noop_does_not_write() {
    let source = r#"<Grid><Grid.RowDefinitions><RowDefinition Height="{Binding Height}" /><RowDefinition Height="*" /></Grid.RowDefinitions></Grid>"#;
    let mut document = Document::new(source).unwrap();
    let root = document.ast().root();
    assert!(
        plan_grid_track_change(
            &document,
            root,
            Axis::Vertical,
            GridTrackChange::Set {
                index: 0,
                length: GridLength::Auto
            }
        )
        .is_err()
    );
    assert!(
        plan_grid_track_change(
            &document,
            root,
            Axis::Vertical,
            GridTrackChange::Set {
                index: 1,
                length: GridLength::Star(1.0)
            }
        )
        .unwrap()
        .is_empty()
    );
    apply(
        &mut document,
        Axis::Vertical,
        GridTrackChange::Insert {
            index: 1,
            length: GridLength::Auto,
        },
    );
    assert!(document.source().contains("Height=\"{Binding Height}\""));
    assert_eq!(
        grid_track_values(&document, root, Axis::Vertical).unwrap(),
        ["{Binding Height}", "Auto", "*"]
    );
}

#[test]
fn batch_lengths_edit_both_axes_without_rewriting_unselected_definitions() {
    let source = r#"<Grid ColumnDefinitions=" 40 ,1* , * ">
  <Grid.RowDefinitions>
    <RowDefinition Height="{Binding A}" MinHeight="5" />
    <!-- keep existing definition metadata -->
    <RowDefinition Height='15' MaxHeight="60" SharedSizeGroup="A" />
  </Grid.RowDefinitions>
  <Border Grid.Row="1" Grid.Column="2" />
</Grid>"#;
    let mut document = Document::new(source).unwrap();
    let root = document.ast().root();
    let edit = |axis, index, length| GridTrackLengthEdit { axis, index, length };
    let edits = [
        edit(Axis::Horizontal, 0, GridLength::Auto),
        edit(Axis::Vertical, 1, GridLength::Pixels(22.0)),
        edit(Axis::Horizontal, 1, GridLength::Star(2.0)),
        edit(Axis::Horizontal, 2, GridLength::Star(1.0)),
    ];
    for rejected in [
        [edits[0], edits[0]],
        [edits[0], edit(Axis::Vertical, 0, GridLength::Auto)],
        [edits[0], edit(Axis::Vertical, 4, GridLength::Auto)],
    ] {
        assert!(plan_grid_track_lengths(&document, root, &rejected).is_err());
    }
    assert!(!document.can_undo());
    let planned = plan_grid_track_lengths(&document, root, &edits).unwrap();
    assert_eq!(planned.len(), 2);
    document.apply("Grid length batch", planned).unwrap();
    assert_eq!(document.source(), source.replace(" 40 ,1* , * ", " Auto ,2* , * ").replace("Height='15'", "Height='22'"));
    assert!(plan_grid_track_lengths(&document, root, &edits).unwrap().is_empty());
    document.undo().unwrap();
    assert_eq!(document.source(), source);
    assert!(!document.can_undo());
}

#[test]
fn reorder_moves_compact_track_groups_and_preserves_contiguous_effective_spans() {
    let source = r#"<Grid ColumnDefinitions=' 10, 20 ,30, 40 '>
  <Border Name="Span" Grid.Column="1" Grid.ColumnSpan="2" />
  <Border Name="Clipped" Grid.Column="3" Grid.ColumnSpan="8" />
  <Border Name="Unaffected" />
</Grid>"#;
    let mut document = Document::new(source).unwrap();
    let change = |start, count, destination| GridTrackChange::Reorder { start, count, destination };
    let root = document.ast().root();
    for rejected in [change(1, 1, 3), change(0, 0, 0), change(1, 2, 3), change(0, 129, 0)] {
        assert!(plan_grid_track_change(&document, root, Axis::Horizontal, rejected).is_err());
    }
    assert!(plan_grid_track_change(&document, root, Axis::Horizontal, change(1, 2, 1)).unwrap().is_empty());
    assert!(!document.can_undo());
    apply(&mut document, Axis::Horizontal, change(1, 2, 2));
    assert!(document.source().contains("ColumnDefinitions=' 10, 40 ,20, 30 '"));
    assert_eq!(value(&document, "Span", "Grid.Column"), Some("2"));
    assert_eq!(value(&document, "Span", "Grid.ColumnSpan"), Some("2"));
    assert_eq!(value(&document, "Clipped", "Grid.Column"), Some("1"));
    assert_eq!(value(&document, "Clipped", "Grid.ColumnSpan"), Some("1"));
    assert_eq!(value(&document, "Unaffected", "Grid.Column"), None);
    document.undo().unwrap();
    assert_eq!(document.source(), source);
    assert!(!document.can_undo());
}

#[test]
fn reorder_keeps_expanded_definition_identity_bindings_and_comments() {
    let source = r#"<p:Grid xmlns:p="https://github.com/ferroui">
  <p:Grid.RowDefinitions>
    <p:RowDefinition Height="10" />
    <!-- Preserve collection trivia. -->
    <p:RowDefinition Height="{Binding TrackHeight}" MinHeight="12"><!-- Preserve track trivia. --></p:RowDefinition>
    <p:RowDefinition Height="30" MaxHeight="60" SharedSizeGroup="Group" />
    <p:RowDefinition Height="40" />
  </p:Grid.RowDefinitions>
  <p:Border Name="Anchor" p:Grid.Row="0" />
  <p:Border Name="Span" p:Grid.Row="1" p:Grid.RowSpan="2" />
</p:Grid>"#;
    let mut document = Document::new(source).unwrap();
    let collection = document.ast().elements().find(|node| node.local_name() == "RowDefinition").unwrap().parent.unwrap();
    let before = document.ast().element_children(collection);
    apply(&mut document, Axis::Vertical, GridTrackChange::Reorder { start: 1, count: 2, destination: 0 });
    assert_eq!(document.ast().element_children(collection), [before[1], before[2], before[0], before[3]]);
    for text in ["<!-- Preserve collection trivia. -->", "Height=\"{Binding TrackHeight}\" MinHeight=\"12\"><!-- Preserve track trivia. -->", "Height=\"30\" MaxHeight=\"60\" SharedSizeGroup=\"Group\""] {
        assert!(document.source().contains(text));
    }
    assert_eq!(value(&document, "Span", "p:Grid.Row"), Some("0"));
    assert_eq!(value(&document, "Anchor", "p:Grid.Row"), Some("2"));
    document.undo().unwrap();
    assert_eq!(document.source(), source);
}

#[test]
fn reorder_rejects_bound_or_incomplete_child_placements() {
    let document = Document::new(r#"<Grid RowDefinitions="10,20"><Border Grid.Row="{Binding Row}" /></Grid>"#).unwrap();
    let change = GridTrackChange::Reorder { start: 0, count: 1, destination: 1 };
    assert!(plan_grid_track_change(&document, document.ast().root(), Axis::Vertical, change.clone()).is_err());
    let document = Document::new(r#"<Grid RowDefinitions="10,20"><Border /></Grid>"#).unwrap();
    assert!(plan_grid_track_change_with_placements(&document, document.ast().root(), Axis::Vertical, change, &BTreeMap::new()).is_err());
}

#[test]
fn new_attached_properties_resolve_in_each_childs_lexical_framework_scope() {
    let source = r#"<f:Grid xmlns:f="https://github.com/ferroui" xmlns="urn:project" RowDefinitions="*,*"><f:Button Name="A" Grid.Row="17" /><f:Button xmlns:f="urn:shadow" xmlns:n="https://github.com/ferroui" Name="Unused" /></f:Grid>"#;
    // A non-framework attached property is independent of the framework cell position.
    let mut document = Document::new(source).unwrap();
    apply(
        &mut document,
        Axis::Vertical,
        GridTrackChange::Insert {
            index: 0,
            length: GridLength::Auto,
        },
    );
    assert_eq!(value(&document, "A", "Grid.Row"), Some("17"));
    assert_eq!(value(&document, "A", "f:Grid.Row"), Some("1"));
    assert_eq!(value(&document, "Unused", "n:Grid.Row"), Some("1"));
    document.undo().unwrap();
    assert_eq!(document.source(), source);
}

#[test]
fn resolved_cells_preserve_style_positions_and_both_content_representations() {
    let source = r#"<Grid RowDefinitions="*,*"><Grid.Children><Button Name="A" /></Grid.Children><Button Name="B" /></Grid>"#;
    let mut document = Document::new(source).unwrap();
    let a = document.ast().find_name("A").unwrap();
    let b = document.ast().find_name("B").unwrap();
    let placements = BTreeMap::from([
        (a, GridTrackPlacement { index: 1, span: 1 }),
        (b, GridTrackPlacement { index: 0, span: 2 }),
    ]);
    let edits = plan_grid_track_change_with_placements(
        &document,
        document.ast().root(),
        Axis::Vertical,
        GridTrackChange::Insert {
            index: 1,
            length: GridLength::Auto,
        },
        &placements,
    )
    .unwrap();
    document.apply("Insert resolved track", edits).unwrap();
    assert_eq!(value(&document, "A", "Grid.Row"), Some("2"));
    assert_eq!(value(&document, "B", "Grid.RowSpan"), Some("3"));
    document.undo().unwrap();
    assert_eq!(document.source(), source);
}
