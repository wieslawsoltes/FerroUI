use super::*;
use crate::preview_stages::{PreviewStageConfiguration, PreviewStageLayout, PreviewStageSource};
use crate::{PreviewEnvironment, PreviewHostOptions};
use ferroui_base::layout::Orientation;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Grid, StackPanel, Window};
use ferroui_designer_core::Document;
use ferroui_designer_rsx::project_rust;

const URI: &str = "ferres://FerroUI.Designer.Tests/StageBreakpoints.xaml";
const SOURCE: &str = r#"<Grid xmlns="https://github.com/ferroui"
    xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml" x:Name="Surface">
    <VisualStateManager.VisualStateGroups>
        <VisualStateGroup x:Name="WindowModes">
            <VisualState x:Name="Compact">
                <VisualState.StateTriggers><AdaptiveTrigger MinWindowWidth="0"/></VisualState.StateTriggers>
                <VisualState.Setters><Setter Target="Target.Opacity" Value="0.5"/></VisualState.Setters>
            </VisualState>
            <VisualState x:Name="Expanded">
                <VisualState.StateTriggers>
                    <AdaptiveTrigger MinWindowWidth="640"/>
                    <AdaptiveTrigger MinWindowWidth="500"/>
                </VisualState.StateTriggers>
                <VisualState.Setters><Setter Target="Target.Opacity" Value="1"/></VisualState.Setters>
            </VisualState>
        </VisualStateGroup>
    </VisualStateManager.VisualStateGroups>
    <Interaction.Behaviors>
        <AdaptiveBehavior>
            <AdaptiveClassSetter ClassName="wide" MinWidth="320"/>
        </AdaptiveBehavior>
        <AspectRatioBehavior>
            <AspectRatioClassSetter ClassName="landscape" MinRatio="2"/>
        </AspectRatioBehavior>
    </Interaction.Behaviors>
    <Border x:Name="Target" Width="140" Height="180"/>
</Grid>"#;

fn configuration(name: &str, width: f64) -> PreviewStageConfiguration {
    let environment = PreviewEnvironment {
        width,
        height: 240.0,
        ..PreviewEnvironment::default()
    };
    PreviewStageConfiguration::new(name, URI, environment)
}

fn stages(document: &Document) -> PreviewStageBoard {
    let mut board = PreviewStageBoard::new();
    board
        .sync_sources(
            URI,
            vec![PreviewStageSource {
                uri: URI.into(),
                document: document.clone(),
                pending: false,
            }],
            PreviewHostOptions::default(),
            1,
        )
        .unwrap();
    board
}

fn show(panel: Ref<StackPanel>) -> Ref<Window> {
    let window = Window::new();
    window.set_width(1600.0);
    window.set_height(700.0);
    window.set_content(Some(Control::boxed(panel)));
    window.show();
    window.update_layout();
    window
}

#[test]
fn stage_breakpoints_use_each_virtual_window_and_the_actual_class_bounds() {
    let _application = UnitTestApplication::start(TestServices::styled_window());
    let document = Document::new(SOURCE).unwrap();
    let mut board = stages(&document);
    let narrow = board.add(configuration("Compact", 300.0)).unwrap();
    let wide = board.add(configuration("At threshold", 640.0)).unwrap();
    assert!(board.preview_breakpoints(narrow).is_err());

    let panel = StackPanel::new();
    panel.set_orientation(Orientation::Horizontal);
    for id in [narrow, wide] {
        panel.children().add(board.control(id).unwrap());
    }
    let app = Grid::new();
    let app_group = VisualStateGroup::with_name("WindowModes");
    let app_state = ferroui_controls::VisualState::with_name("UsesWindow");
    let app_trigger = AdaptiveTrigger::new();
    app_trigger.set_min_window_width(0.0);
    app_state.state_triggers().add(app_trigger.upcast());
    app_group.states().add(app_state);
    VisualStateManager::get_visual_state_groups(&app).add(app_group.clone());
    panel.children().add(app);
    let window = show(panel);

    let group = |report: &PreviewStageBreakpoints| report.groups.first().unwrap().clone();
    let target = document
        .ast()
        .nodes()
        .find(|node| node.xaml_name() == Some("Target"))
        .unwrap()
        .id;
    let expanded = document
        .ast()
        .nodes()
        .find(|node| {
            node.local_name() == "AdaptiveTrigger"
                && node
                    .attributes
                    .iter()
                    .any(|attribute| attribute.value == "640")
        })
        .unwrap()
        .id;
    let expected_wide = document
        .ast()
        .nodes()
        .find(|node| node.local_name() == "AdaptiveClassSetter")
        .unwrap()
        .id;
    let small = board.preview_breakpoints(narrow).unwrap();
    let large = board.preview_breakpoints(wide).unwrap();
    assert_eq!(small.measured.width, 300.0);
    assert_eq!(large.viewport.width, 640.0);
    assert_eq!(group(&small).native.as_deref(), Some("Compact"));
    assert_eq!(group(&small).current.as_deref(), Some("Compact"));
    assert_eq!(group(&small).manual, None);
    assert_eq!(group(&small).triggers[1].qualified, Some(false));
    assert_eq!(group(&small).setters[0].target, Some(target));
    assert_eq!(group(&small).setters[0].property, "Opacity");
    assert_eq!(group(&small).setters[0].value, "0.5");
    assert_eq!(group(&large).native.as_deref(), Some("Expanded"));
    assert_eq!(group(&large).triggers[1].node, Some(expanded));
    assert_eq!(group(&large).triggers[1].qualified, Some(true));
    assert!(group(&large).triggers[1].winning);
    assert_eq!(group(&large).triggers[2].qualified, Some(true));
    assert!(!group(&large).triggers[2].winning);
    let review = board
        .review_breakpoints(wide, &document, SOURCE, None)
        .unwrap();
    let rule = review
        .rules
        .iter()
        .find(|rule| rule.id == expanded.to_string())
        .unwrap();
    assert!(matches!(rule.status, crate::BreakpointStatus::Winning));
    assert!(rule
        .overrides
        .iter()
        .any(|row| row.label.ends_with(".Opacity") && row.effective.as_deref() == Some("1")));
    let narrow_review = board
        .review_breakpoints(narrow, &document, SOURCE, None)
        .unwrap();
    let inactive = narrow_review
        .rules
        .iter()
        .find(|row| row.id == rule.id)
        .unwrap();
    assert!(matches!(inactive.status, crate::BreakpointStatus::Inactive));
    assert!(inactive
        .overrides
        .iter()
        .all(|row| row.active == Some(false)));
    assert_eq!(
        rule.fields[0]
            .probes
            .iter()
            .map(|probe| probe.width)
            .collect::<Vec<_>>(),
        [639.0, 640.0, 641.0]
    );
    let change = crate::BreakpointChange {
        rule: rule.id.clone(),
        field: "MinWindowWidth".into(),
        value: "700".into(),
        expected_model: review.model.clone(),
    };
    let patches = review.xaml_patches(&document, &change).unwrap();
    let updated = ferroui_designer_core::TextPatch::apply_all(SOURCE, patches).unwrap();
    assert_eq!(
        updated,
        SOURCE.replace("MinWindowWidth=\"640\"", "MinWindowWidth=\"700\"")
    );
    let foreign = Document::new(SOURCE).unwrap();
    assert!(board
        .review_breakpoints(wide, &foreign, SOURCE, None)
        .is_err());
    assert!(review.xaml_patches(&foreign, &change).is_err());
    assert_eq!(small.classes.len(), 2);
    assert!(!small.classes[0].active);
    assert!(!small.classes[1].qualified);
    assert_eq!(large.classes[0].node, Some(expected_wide));
    assert_eq!(large.classes[0].bounds.width, 640.0);
    assert!(large
        .classes
        .iter()
        .all(|class| class.active && class.qualified));
    assert_eq!(app_group.trigger_viewport(), Some(window.client_size()));

    let instance = board.stages[board.index(narrow).unwrap()]
        .rendered
        .as_ref()
        .unwrap()
        .preview
        .root()
        .unwrap();
    let mut resized = configuration("Content-fit comparison", 700.0);
    resized.layout = PreviewStageLayout::SizeThatFits;
    board.update(narrow, resized).unwrap();
    let fit = board.preview_breakpoints(narrow).unwrap();
    assert_eq!(fit.measured.width, 140.0);
    assert_eq!(fit.viewport.width, 700.0);
    assert_eq!(group(&fit).native.as_deref(), Some("Expanded"));
    assert!(!fit.classes[0].qualified);
    assert_eq!(fit.classes[0].bounds.width, 140.0);
    assert_eq!(
        group(&board.preview_breakpoints(wide).unwrap())
            .native
            .as_deref(),
        Some("Expanded")
    );
    assert_eq!(
        board.stages[board.index(narrow).unwrap()]
            .rendered
            .as_ref()
            .unwrap()
            .preview
            .root(),
        Some(instance)
    );
    assert_eq!(fit.revision, document.revision());
    assert_eq!(document.source(), SOURCE);
    board.set_paused(narrow, true).unwrap();
    assert!(board.preview_breakpoints(narrow).is_err());
    window.close();
}

#[test]
fn stage_breakpoints_edit_the_visual_state_value_with_an_inherited_base() {
    let _application = UnitTestApplication::start(TestServices::styled_window());
    let source = r#"<Grid xmlns="https://github.com/ferroui"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        x:Name="Surface" TextElement.FontSize="12">
      <VisualStateManager.VisualStateGroups>
        <VisualStateGroup x:Name="Sizing">
          <VisualState x:Name="Wide">
            <VisualState.StateTriggers><AdaptiveTrigger MinWindowWidth="640"/></VisualState.StateTriggers>
            <VisualState.Setters>
              <Setter Target="Headline.FontSize" Value='24'/>
            </VisualState.Setters>
          </VisualState>
        </VisualStateGroup>
      </VisualStateManager.VisualStateGroups>
      <TextBlock x:Name="Headline" Text="🍃 Localized title"/>
    </Grid>"#.replace('\n', "\r\n");
    let document = Document::new(&source).unwrap();
    let mut board = stages(&document);
    let narrow = board.add(configuration("Narrow", 400.0)).unwrap();
    let wide = board.add(configuration("Wide", 680.0)).unwrap();
    let panel = StackPanel::new();
    for id in [narrow, wide] {
        panel.children().add(board.control(id).unwrap());
    }
    let _window = show(panel);
    let review = board
        .review_breakpoints(wide, &document, &source, None)
        .unwrap();
    let rule = &review.rules[0];
    let value = &rule.overrides[0];
    assert_eq!(value.active, Some(true));
    assert_eq!(value.label, "Headline.FontSize");
    assert_eq!(value.authored.as_deref(), Some("24"));
    assert_eq!(value.effective.as_deref(), Some("24"));
    assert_eq!(value.base.as_deref(), Some("12"));
    assert!(value
        .base_origin
        .as_deref()
        .is_some_and(|origin| origin.starts_with("Inherited")));
    assert!(value.reason.is_none(), "{:?}", value.reason);
    let narrow_review = board
        .review_breakpoints(narrow, &document, &source, None)
        .unwrap();
    let inactive = &narrow_review.rules[0].overrides[0];
    assert_eq!(inactive.active, Some(false));
    assert_eq!(inactive.effective.as_deref(), Some("12"));
    let mut change = crate::BreakpointChange {
        rule: rule.id.clone(),
        field: value.id.clone(),
        value: "30".into(),
        expected_model: review.model.clone(),
    };
    assert!(narrow_review.xaml_patches(&document, &change).is_err());
    let patches = review.xaml_patches(&document, &change).unwrap();
    assert_eq!(patches.len(), 1);
    let updated = ferroui_designer_core::TextPatch::apply_all(&source, patches).unwrap();
    assert_eq!(updated, source.replace("Value='24'", "Value='30'"));
    change.value = "UnavailableSize".into();
    assert!(review.xaml_patches(&document, &change).is_err());
    let unchanged = board
        .review_breakpoints(wide, &document, &source, None)
        .unwrap();
    assert_eq!(unchanged.model, review.model);
}

#[test]
fn responsive_rust_rules_report_the_projected_native_result_and_authored_span() {
    let _application = UnitTestApplication::start(TestServices::styled_window());
    let rust = r#"
        use ferroui_view::{behavior, behavior::Comparison, prelude::*};
        fn view() -> Element {
            rsx! { Grid {
                behaviors: [
                    behavior::aspect_ratio(None, None, [
                        behavior::aspect_ratio_class("landscape", false, None,
                            behavior::breakpoint_range(Some(2.0), Comparison::GreaterThanOrEqual,
                                None, Comparison::LessThan)),
                    ]),
                ],
            } }
        }
    "#;
    let projection = project_rust(rust, rust.find("rsx!").unwrap()).unwrap();
    let document = Document::new(projection.xaml()).unwrap();
    let mut board = stages(&document);
    let id = board.add(configuration("Rust window", 480.0)).unwrap();
    let panel = StackPanel::new();
    panel.children().add(board.control(id).unwrap());
    let window = show(panel);

    let report = board.preview_breakpoints(id).unwrap();
    assert!(report.groups.is_empty());
    assert_eq!(report.classes.len(), 1);
    let class = &report.classes[0];
    assert_eq!(class.class_name, "landscape");
    assert_eq!(class.source, Some(class.owner));
    assert!(class.qualified && class.active);
    let rule = document.ast().node(class.node.unwrap()).unwrap();
    let span = projection.breakpoint_source(rule.span.start).unwrap();
    assert!(rust[span.range()].starts_with("behavior::aspect_ratio_class("));
    window.close();
}
