use super::*;
use crate::{PreviewEnvironment, PreviewStageLayout};

fn fixture() -> (Document, PreviewStageConfiguration) {
    let document =
        Document::new(r#"<Grid xmlns="https://github.com/ferroui" Name="Root"/>"#).unwrap();
    let config = PreviewStageConfiguration::new(
        "Screen",
        "memory://matrix/Screen.xaml",
        PreviewEnvironment::default(),
    );
    (document, config)
}

#[test]
fn product_is_deterministic_and_preserves_untouched_configuration() {
    let (document, mut base) = fixture();
    base.pinned = true;
    base.auto_update = false;
    base.layout = PreviewStageLayout::FixedWidth;
    let matrix = PreviewStageMatrix {
        sizes: vec![
            PreviewStageMatrixSize {
                name: "Phone".into(),
                width: 390.0,
                height: 844.0,
            },
            PreviewStageMatrixSize {
                name: "Desktop".into(),
                width: 1280.0,
                height: 800.0,
            },
        ],
        themes: vec![PreviewTheme::Light, PreviewTheme::Dark],
        directions: vec![
            PreviewFlowDirection::LeftToRight,
            PreviewFlowDirection::RightToLeft,
        ],
        design_time_data: vec![true, false],
        ..Default::default()
    };
    assert_eq!(matrix.count().unwrap(), 16);
    let product = matrix.expand(&base, &document, 16).unwrap();
    assert_eq!(product.len(), 16);
    assert_eq!(
        product[0].name,
        "Screen · Phone · Light · LTR · Design data"
    );
    assert_eq!(
        product[15].name,
        "Screen · Desktop · Dark · RTL · Runtime data"
    );
    for config in product {
        assert!(config.pinned);
        assert!(!config.auto_update);
        assert_eq!(config.layout, base.layout);
        assert_eq!(config.target, base.target);
    }
    assert_eq!(document.revision(), 0);
    assert!(
        matrix
            .expand(&base, &document, 15)
            .unwrap_err()
            .contains("16 stages")
    );
}

#[test]
fn axes_reject_duplicate_invalid_and_excessive_values_before_expansion() {
    let (document, base) = fixture();
    let mut matrix = PreviewStageMatrix {
        themes: vec![PreviewTheme::Dark, PreviewTheme::Dark],
        ..Default::default()
    };
    assert!(matrix.count().is_err());
    matrix.themes.clear();
    matrix.sizes.push(PreviewStageMatrixSize {
        name: "Invalid".into(),
        width: f64::INFINITY,
        height: 40.0,
    });
    assert!(matrix.count().is_err());
    matrix.sizes[0].width = 200.0;
    matrix.sizes.push(PreviewStageMatrixSize {
        name: "Duplicate dimensions".into(),
        width: 200.0,
        height: 40.0,
    });
    assert!(matrix.count().is_err());
    assert!(
        PreviewStageMatrix::default()
            .expand(&base, &document, 0)
            .is_err()
    );
    assert_eq!(
        PreviewStageMatrix::default()
            .expand(&base, &document, 1)
            .unwrap()[0]
            .name,
        "Screen · Copy"
    );
    assert!(serde_json::from_str::<PreviewStageMatrix>(r#"{"unknown":[]}"#).is_err());
}

#[test]
fn long_unicode_names_remain_distinct_bounded_and_valid() {
    let (document, mut base) = fixture();
    base.name = "视图".repeat(20);
    let matrix = PreviewStageMatrix {
        themes: vec![PreviewTheme::Light, PreviewTheme::Dark],
        directions: vec![
            PreviewFlowDirection::LeftToRight,
            PreviewFlowDirection::RightToLeft,
        ],
        ..Default::default()
    };
    let product = matrix.expand(&base, &document, 4).unwrap();
    let names = product
        .iter()
        .map(|config| {
            config.validate().unwrap();
            assert!(config.name.len() <= 128);
            config.name.as_str()
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(names.len(), 4);
}

#[test]
fn authored_state_axes_validate_owner_and_names_without_constructing_controls() {
    let (mut document, base) = fixture();
    let owner = document.ast().root();
    let group = ferroui_designer_animation::VisualStateGroup {
        owner,
        name: "Screen".into(),
        transitions: vec![],
        states: ["Loading", "Content"]
            .into_iter()
            .map(|name| ferroui_designer_animation::VisualState {
                name: name.into(),
                setters: vec![],
            })
            .collect(),
    };
    document
        .apply("Fixture states", group.plan(&document).unwrap())
        .unwrap();
    let axis = PreviewStageStateAxis {
        owner: PreviewSourceAnchor::capture(&document, document.ast().root()).unwrap(),
        group: "Screen".into(),
        states: vec!["Loading".into(), "Content".into()],
    };
    let mut matrix = PreviewStageMatrix {
        themes: vec![PreviewTheme::Light, PreviewTheme::Dark],
        state_groups: vec![axis],
        ..Default::default()
    };
    let product = matrix.expand(&base, &document, 4).unwrap();
    assert_eq!(product.len(), 4);
    assert_eq!(product[0].states[0].state, "Loading");
    assert_eq!(product[3].states[0].state, "Content");
    matrix.state_groups[0].states.push("Missing".into());
    assert!(
        matrix
            .expand(&base, &document, 16)
            .unwrap_err()
            .contains("Missing")
    );
}

#[test]
fn matrix_rejects_ineligible_definitions_and_stale_retained_states_before_creation() {
    let (document, mut base) = fixture();
    let anchor = PreviewSourceAnchor::capture(&document, document.ast().root()).unwrap();
    let matrix = PreviewStageMatrix {
        themes: vec![PreviewTheme::Light, PreviewTheme::Dark],
        ..Default::default()
    };
    base.target = PreviewStageTarget::Definition {
        anchor: anchor.clone(),
        options: Default::default(),
        consumer: None,
    };
    assert!(
        matrix
            .expand(&base, &document, 2)
            .unwrap_err()
            .contains("authored component")
    );
    base.target = PreviewStageTarget::Document;
    base.states.push(PreviewStageState {
        owner: anchor,
        group: "RemovedGroup".into(),
        state: "OldState".into(),
    });
    assert!(
        matrix
            .expand(&base, &document, 2)
            .unwrap_err()
            .contains("RemovedGroup")
    );
}

#[test]
fn template_matrix_varies_the_native_host_and_keeps_each_named_fixture() {
    let document = Document::new(r#"<ResourceDictionary xmlns="https://github.com/ferroui" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
      <ControlTemplate x:Key="Action" TargetType="Button"><Border><ContentPresenter Content="{TemplateBinding Content}"/></Border></ControlTemplate>
    </ResourceDictionary>"#).unwrap();
    let node = document
        .ast()
        .elements()
        .find(|node| node.local_name() == "ControlTemplate")
        .unwrap();
    let mut base = PreviewStageSpec::from(PreviewStageConfiguration::new(
        "Action",
        "memory://matrix/Action.xaml",
        PreviewEnvironment::default(),
    ));
    base.configuration.target = PreviewStageTarget::Definition {
        anchor: PreviewSourceAnchor::capture(&document, node.id).unwrap(),
        options: DefinitionPreviewOptions::default(),
        consumer: None,
    };
    base.design_fixture = Some("Loading".into());
    let fixtures = ["Loading".into(), "Ready".into()];
    let mut matrix = PreviewStageMatrix {
        sample_sizes: vec![
            PreviewStageMatrixSize {
                name: "Narrow".into(),
                width: 120.0,
                height: 60.0,
            },
            PreviewStageMatrixSize {
                name: "Wide".into(),
                width: 280.0,
                height: 80.0,
            },
        ],
        sample_contents: vec![PreviewStageSampleContent {
            name: "Caption".into(),
            content: "{Review 🍃}\nContinue".into(),
        }],
        design_fixtures: fixtures.to_vec(),
        ..Default::default()
    };
    let cards = matrix.expand_specs(&base, &document, 4, &fixtures).unwrap();
    assert_eq!(cards.len(), 4);
    for (index, card) in cards.iter().enumerate() {
        assert_eq!(card.design_fixture.as_ref(), Some(&fixtures[index % 2]));
        assert_eq!(
            card.configuration.environment,
            base.configuration.environment
        );
        assert!(card.configuration.design_time_data);
        let PreviewStageTarget::Definition { options, .. } = &card.configuration.target else {
            panic!("Definition target changed")
        };
        assert_eq!(
            (options.width, options.height),
            if index < 2 {
                (120.0, 60.0)
            } else {
                (280.0, 80.0)
            }
        );
        assert!(options.sample_content_override);
        let scope = crate::definition_projection::scope_for(
            &document,
            node.id,
            options.clone(),
            Vec::new(),
        )
        .unwrap();
        let projection = crate::definition_projection::project(&document, &scope, None).unwrap();
        assert!(projection.document.source().contains(&format!(
            "Width=\"{}\" Height=\"{}\" Content=\"{{}}{{Review 🍃}}&#10;Continue\"",
            options.width, options.height
        )));
    }
    assert!(
        matrix
            .expand_specs(&base, &document, 4, &fixtures[..1])
            .unwrap_err()
            .contains("Unknown design fixture")
    );
    matrix.design_time_data = vec![false];
    assert!(
        matrix
            .count()
            .unwrap_err()
            .contains("requires design-time data")
    );
    matrix.design_fixtures.clear();
    matrix.design_time_data.clear();
    matrix.sample_contents.clear();
    let kept = matrix.expand_specs(&base, &document, 2, &fixtures).unwrap();
    assert!(
        kept.iter()
            .all(|card| card.design_fixture == base.design_fixture)
    );
    let PreviewStageTarget::Definition { options, .. } = &kept[0].configuration.target else {
        panic!("Definition target changed")
    };
    assert!(!options.sample_content_override);
    base.configuration.target = PreviewStageTarget::Document;
    assert!(
        matrix
            .expand_specs(&base, &document, 2, &fixtures)
            .unwrap_err()
            .contains("sample size")
    );
}
