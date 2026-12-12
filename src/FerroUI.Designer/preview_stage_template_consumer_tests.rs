use super::*;
use crate::{
    PreviewHostOptions, PreviewStageBoard, PreviewStageId, PreviewStageSet, PreviewStageSource,
    PreviewStageStatus,
};
use ferroui_base::Ref;
use ferroui_controls::{
    ContentControl, Control, TextBlock, Window,
    testing::{TestServices, UnitTestApplication},
};
use ferroui_designer_project::{PreviewSourceBuffer, file_uri, local_preview_sources};
use std::path::PathBuf;

const ASSIGNED: &str =
    include_str!("../../docs/designer/samples/fixtures/ItemTemplatesWorkbench.xaml");
const CONSUMER: &str =
    include_str!("../../docs/designer/samples/fixtures/IncludedItemTemplates.xaml");
const DICTIONARY: &str =
    include_str!("../../docs/designer/samples/fixtures/Templates/Customer Rows.xaml");

fn source(document: &Document, uri: &str, pending: bool) -> PreviewStageSource {
    PreviewStageSource {
        document: document.clone(),
        uri: uri.into(),
        pending,
    }
}

fn mount(board: &mut PreviewStageBoard, id: PreviewStageId) -> Ref<Window> {
    let window = Window::new();
    window.set_width(960.0);
    window.set_height(700.0);
    window.set_content(Some(Control::boxed(board.control(id).unwrap())));
    window.show();
    window.update_layout();
    board.refresh_runtime_mapping(id).unwrap();
    window
}

fn customer(board: &PreviewStageBoard, id: PreviewStageId) -> String {
    board
        .control(id)
        .unwrap()
        .get_visual_descendants()
        .filter_map(|visual| visual.cast::<TextBlock>())
        .find(|text| text.name().as_deref() == Some("CustomerName"))
        .and_then(|text| text.text())
        .unwrap()
}

#[test]
fn captured_assigned_template_retains_its_fixture_after_stage_set_restore() {
    let _application = UnitTestApplication::start(TestServices::styled_window());
    let mut session = DesignerSession::new(ASSIGNED, ContentControl::new()).unwrap();
    let owner = session.document().ast().find_name("Directory").unwrap();
    session.set_design_fixture(Some("Trial".into())).unwrap();
    session
        .preview_item_template(owner, ItemTemplateMember::ItemTemplate)
        .unwrap();
    let spec = session
        .capture_preview_definition_stage(PreviewEnvironment::default(), PreviewStageMode::Select)
        .unwrap();
    assert!(matches!(
        spec.configuration.target,
        PreviewStageTarget::Definition {
            consumer: Some(PreviewStageTemplateConsumer::Assigned {
                property: ItemTemplateMember::ItemTemplate,
                ..
            }),
            ..
        }
    ));
    assert_eq!(spec.design_fixture.as_deref(), Some("Trial"));
    let document = session.document().snapshot_without_history();
    let uri = session.document_uri();
    let mut board = PreviewStageBoard::new();
    board
        .sync_sources(
            uri,
            vec![source(&document, uri, false)],
            PreviewHostOptions::default(),
            1,
        )
        .unwrap();
    board.add_spec(spec).unwrap();
    let saved = board.stage_set().to_json().unwrap();
    board
        .restore_stage_set(PreviewStageSet::from_json_with_fixtures(&saved).unwrap())
        .unwrap();
    let id = board.active().unwrap();
    let window = mount(&mut board, id);
    assert_eq!(customer(&board, id), "Cedar Systems");
    assert_eq!(session.document().source(), ASSIGNED);
    assert!(!session.document().can_undo());
    window.close();
}

#[test]
fn included_template_stage_updates_its_consumer_draft_and_rejects_reassignment() {
    let _application = UnitTestApplication::start(TestServices::styled_window());
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/designer/samples/fixtures")
        .canonicalize()
        .unwrap();
    let uri = file_uri(root.join("IncludedItemTemplates.xaml")).unwrap();
    let dictionary_uri = file_uri(root.join("Templates/Customer Rows.xaml")).unwrap();
    let mut consumer = Document::new(CONSUMER).unwrap();
    let dictionary = Document::new(DICTIONARY).unwrap();
    let owner = consumer.ast().find_name("Directory").unwrap();
    let definition = dictionary
        .ast()
        .elements()
        .find(|node| {
            ferroui_designer_tools::keyed_template(node, ItemTemplateMember::ItemTemplate)
                .as_deref()
                == Some("CustomerRow")
        })
        .unwrap()
        .id;
    let mut configuration = PreviewStageConfiguration::new(
        "Customer row",
        &dictionary_uri,
        PreviewEnvironment::default(),
    );
    configuration.target = PreviewStageTarget::Definition {
        anchor: PreviewSourceAnchor::capture(&dictionary, definition).unwrap(),
        options: Default::default(),
        consumer: Some(PreviewStageTemplateConsumer::Included {
            source_uri: uri.clone(),
            owner: PreviewSourceAnchor::capture(&consumer, owner).unwrap(),
            property: ItemTemplateMember::ItemTemplate,
            key: Some("CustomerRow".into()),
        }),
    };
    let synchronize = |board: &mut PreviewStageBoard, consumer: &Document, pending: bool| {
        let buffers = [
            PreviewSourceBuffer {
                uri: uri.clone(),
                source: (!pending).then(|| consumer.source().into()),
            },
            PreviewSourceBuffer {
                uri: dictionary_uri.clone(),
                source: Some(dictionary.source().into()),
            },
        ];
        let sources = local_preview_sources(Some(&root), &uri, consumer, &buffers);
        board
            .sync_sources_with_local_includes(
                &dictionary_uri,
                vec![
                    source(consumer, &uri, pending),
                    source(&dictionary, &dictionary_uri, false),
                ],
                PreviewHostOptions::default(),
                1,
                &BTreeMap::from([(uri.as_str(), &sources)]),
            )
            .unwrap();
    };

    let mut board = PreviewStageBoard::new();
    synchronize(&mut board, &consumer, false);
    let id = board
        .add_spec(PreviewStageSpec {
            configuration,
            design_fixture: Some("Customers".into()),
        })
        .unwrap();
    let window = mount(&mut board, id);
    assert_eq!(board.fixture_options(id).unwrap(), ["Customers"]);
    assert_eq!(customer(&board, id), "Alpine & Co.");

    assert!(
        consumer
            .update_source(
                "Edit consumer draft",
                CONSUMER.replace("Alpine &amp; Co.", "Current draft customer")
            )
            .valid
    );
    assert!(!board.dependencies_are_current(
        id,
        &[
            source(&consumer, &uri, true),
            source(&dictionary, &dictionary_uri, false)
        ]
    ));
    synchronize(&mut board, &consumer, true);
    assert!(matches!(
        board.stage(id).unwrap().status,
        PreviewStageStatus::Failed { .. }
    ));
    assert_eq!(customer(&board, id), "Alpine & Co.");
    synchronize(&mut board, &consumer, false);
    window.update_layout();
    assert_eq!(customer(&board, id), "Current draft customer");

    let reassigned = consumer.source().replace(
        "{StaticResource CustomerRow}",
        "{StaticResource CompactCustomer}",
    );
    assert!(
        consumer
            .update_source("Reassign template", reassigned)
            .valid
    );
    synchronize(&mut board, &consumer, false);
    assert!(
        matches!(board.stage(id).unwrap().status, PreviewStageStatus::Failed { message, .. } if message.contains("no longer resolves"))
    );
    assert_eq!(customer(&board, id), "Current draft customer");
    window.close();
}
