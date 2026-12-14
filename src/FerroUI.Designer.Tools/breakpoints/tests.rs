use super::{breakpoint, breakpoints, plan_breakpoint_edit, BreakpointKind, BreakpointRule};
use ferroui_designer_core::{Document, Edit};

#[test]
fn adaptive_trigger_retains_qualified_threshold_and_protects_binding() {
    let source = r#"<Grid xmlns="https://github.com/ferroui"
    xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
    xmlns:c="clr-namespace:FerroUI.Controls;assembly= FerroUI.Controls ">
  <VisualStateManager.VisualStateGroups>
    <VisualStateGroup x:Name="Modes">
      <VisualStateGroup.States>
        <VisualState x:Name="Wide">
          <VisualState.StateTriggers>
            <!-- Keep 🍃 -->
            <c:AdaptiveTrigger c:AdaptiveTrigger.MinWindowWidth='640' MinWindowHeight="{Binding MinimumHeight}"/>
          </VisualState.StateTriggers>
        </VisualState>
      </VisualStateGroup.States>
    </VisualStateGroup>
  </VisualStateManager.VisualStateGroups>
</Grid>"#;
    let mut document = Document::new(source.replace('\n', "\r\n")).unwrap();
    let [rule] = breakpoints(&document).try_into().unwrap();
    assert_eq!(rule.kind, BreakpointKind::AdaptiveTrigger);
    assert_eq!(rule.owner, document.ast().root());
    assert_eq!(rule.group_name.as_deref(), Some("Modes"));
    assert_eq!(rule.state_name.as_deref(), Some("Wide"));
    assert_eq!(&document.source()[rule.span.range()], "c:AdaptiveTrigger");
    assert_eq!(field(&rule, "MinWindowWidth").value.as_deref(), Some("640"));
    assert!(field(&rule, "MinWindowHeight").reason.is_some());
    assert!(plan_breakpoint_edit(&document, rule.node, "MinWindowHeight", Some("200")).is_err());
    assert!(plan_breakpoint_edit(&document, rule.node, "MinWindowHeight", None).is_err());
    assert!(plan_breakpoint_edit(&document, rule.node, "MinWindowWidth", Some("NaN")).is_err());
    let edits =
        plan_breakpoint_edit(&document, rule.node, "MinWindowWidth", Some("800.50")).unwrap();
    assert_eq!(
        edits,
        [Edit::SetAttribute {
            node: rule.node,
            name: "c:AdaptiveTrigger.MinWindowWidth".into(),
            value: "800.5".into(),
        }]
    );
    document.apply("Edit breakpoints", edits).unwrap();
    assert!(document
        .source()
        .contains("c:AdaptiveTrigger.MinWindowWidth='800.5'"));
    assert!(document.source().contains("Keep 🍃"));
    assert!(!document.source().replace("\r\n", "").contains('\n'));
    let edits = plan_breakpoint_edit(&document, rule.node, "MinWindowWidth", None).unwrap();
    document.apply("Reset threshold", edits).unwrap();
    let updated = breakpoint(&document, rule.node).unwrap();
    assert_eq!(
        field(&updated, "MinWindowWidth").value.as_deref(),
        Some("-1")
    );
    assert!(field(&updated, "MinWindowWidth").authored.is_none());
}

#[test]
fn adaptive_setters_edit_requested_literals_and_preserve_rule_scope() {
    let source = r#"<Grid xmlns="https://github.com/ferroui"
    xmlns:i="using:FerroUI.Xaml.Interactivity"
    xmlns:r="using:FerroUI.Xaml.Interactions.Responsive" xmlns:f="urn:foreign">
  <i:Interaction.Behaviors>
    <i:BehaviorCollection>
      <r:AdaptiveBehavior SourceControl="{Binding #Container}">
        <r:AdaptiveBehavior.Setters>
          <r:AdaptiveClassSetters>
            <r:AdaptiveClassSetter MinWidth="320" ClassName="compact">
              <r:AdaptiveClassSetter.MinHeight><Binding Path="Min"/></r:AdaptiveClassSetter.MinHeight>
            </r:AdaptiveClassSetter>
            <f:AdaptiveClassSetter MinWidth="640"/>
          </r:AdaptiveClassSetters>
        </r:AdaptiveBehavior.Setters>
      </r:AdaptiveBehavior>
    </i:BehaviorCollection>
  </i:Interaction.Behaviors>
</Grid>"#;
    let mut document = Document::new(source.to_owned()).unwrap();
    let [rule] = breakpoints(&document).try_into().unwrap();
    assert_eq!(rule.kind, BreakpointKind::AdaptiveClass);
    assert_eq!(rule.owner, document.ast().root());
    assert_eq!(rule.source_control.as_deref(), Some("{Binding #Container}"));
    assert!(field(&rule, "MinHeight").reason.is_some());
    assert!(field(&rule, "MaxWidth").allow_infinity);
    assert_eq!(field(&rule, "MaxWidth").value.as_deref(), Some("Infinity"));
    assert!(field(&rule, "MaxWidth").authored.is_none());
    assert!(plan_breakpoint_edit(&document, rule.node, "MinHeight", Some("10")).is_err());
    assert!(plan_breakpoint_edit(&document, rule.node, "ClassName", Some(":short")).is_err());
    let edits = plan_breakpoint_edit(&document, rule.node, "IsPseudoClass", Some("true")).unwrap();
    assert_eq!(edits.len(), 2);
    document.apply("Make pseudo-class", edits).unwrap();
    assert_eq!(breakpoint(&document, rule.node).unwrap().label, ":compact");
    let edits = plan_breakpoint_edit(
        &document,
        rule.node,
        "MaxWidthOperator",
        Some("lessThanOrEqual"),
    )
    .unwrap();
    document.apply("Edit condition", edits).unwrap();
    assert!(document
        .source()
        .contains("MaxWidthOperator=\"LessThanOrEqual\""));
    assert!(document.source().contains("Path=\"Min\""));
}

#[test]
fn style_templates_keep_definition_ownership_and_native_ratio_defaults() {
    let source =
        include_str!("../../../samples/BehaviorsGallery/pages/AspectRatioBehaviorView.xaml");
    let document = Document::new(source.to_owned()).unwrap();
    let rules = breakpoints(&document);
    assert_eq!(rules.len(), 2);
    let rule = &rules[0];
    assert_eq!(rule.kind, BreakpointKind::AspectRatioClass);
    assert_eq!(rule.label, "vertical");
    assert_eq!(
        document.ast().node(rule.owner).unwrap().local_name(),
        "Style"
    );
    assert_eq!(
        field(rule, "MinRatioOperator").value.as_deref(),
        Some("GreaterThanOrEqual")
    );
    assert_eq!(field(rule, "MaxRatio").value.as_deref(), Some("1"));
    assert!(plan_breakpoint_edit(&document, rule.node, "MinRatio", Some("-1")).is_err());
    assert!(plan_breakpoint_edit(&document, rule.node, "ClassName", Some("{Binding}")).is_err());
    assert!(plan_breakpoint_edit(&document, rule.node, "MinWidth", Some("80")).is_err());
    assert_eq!(
        plan_breakpoint_edit(&document, rule.node, "MaxRatio", Some("1.0")).unwrap(),
        Vec::new(),
    );
}

#[test]
fn repeated_aliases_are_never_rewritten() {
    let source = r#"<Grid xmlns="https://github.com/ferroui" xmlns:c="using:FerroUI.Controls">
  <VisualStateManager.VisualStateGroups>
    <VisualStateGroup>
      <VisualState>
        <VisualState.StateTriggers>
          <AdaptiveTrigger MinWindowWidth="640" c:AdaptiveTrigger.MinWindowWidth="800" />
        </VisualState.StateTriggers>
      </VisualState>
    </VisualStateGroup>
  </VisualStateManager.VisualStateGroups>
</Grid>"#;
    let document = Document::new(source.to_owned()).unwrap();
    let [rule] = breakpoints(&document).try_into().unwrap();
    assert!(field(&rule, "MinWindowWidth")
        .reason
        .unwrap()
        .contains("duplicate"));
    assert!(plan_breakpoint_edit(&document, rule.node, "MinWindowWidth", Some("900")).is_err());
}

fn field<'a>(rule: &'a BreakpointRule, name: &str) -> &'a super::BreakpointField {
    rule.fields.iter().find(|field| field.key == name).unwrap()
}
