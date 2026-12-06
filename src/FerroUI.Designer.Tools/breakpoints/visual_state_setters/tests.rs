use super::{plan_visual_state_setter_edit, visual_state_setters};
use ferroui_designer_core::{Document, NodeId, TextPatch};

const PREFIX: &str = r#"<Grid xmlns="https://github.com/ferroui"
    xmlns:c="using:FerroUI.Controls"
    xmlns:s="clr-namespace:FerroUI.Styling;assembly=FerroUI.Base"
    xmlns:a="using:FerroUI.Controls" xmlns:f="urn:foreign">
  <c:VisualStateManager.VisualStateGroups>
    <c:VisualStateGroup Name="Sizes">
      <c:VisualStateGroup.States>
        <c:VisualState Name="Compact">
          <c:VisualState.Setters>"#;
const SUFFIX: &str = r#"
          </c:VisualState.Setters>
        </c:VisualState>
        <VisualState Name="Wide">
          <VisualState.Setters><Setter Target="Title.Text" Value="Wide" /></VisualState.Setters>
        </VisualState>
      </c:VisualStateGroup.States>
    </c:VisualStateGroup>
  </c:VisualStateManager.VisualStateGroups>
  <TextBlock Name="Title" />
</Grid>"#;

fn document(body: &str) -> Document {
    Document::new(format!("{PREFIX}{body}{SUFFIX}").replace('\n', "\r\n")).unwrap()
}

fn compact(document: &Document) -> NodeId {
    document.ast().find_name("Compact").unwrap()
}

#[test]
fn replaces_only_the_existing_literal_value_with_the_original_quotes_and_crlf() {
    let document = document(
        r#"
            <!-- Keep source and 🍃 Unicode -->
            <s:Setter s:Setter.Target='Title.Text' s:Setter.Value='🍃 &amp; normal' />
            <Setter Target="Title.(c:Grid.Row)" Value="0" />"#,
    );
    let state = compact(&document);
    let rows = visual_state_setters(&document, state).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].ordinal, 0);
    assert_eq!(rows[1].ordinal, 1);
    assert_eq!(&document.source()[rows[0].span.range()], "s:Setter");
    let target = rows[0].target.as_ref().unwrap();
    assert_eq!(target.name, "Title");
    assert_eq!(target.path, "Text");
    assert_eq!(rows[1].target.as_ref().unwrap().path, "(c:Grid.Row)");
    assert_eq!(rows[0].value.as_deref(), Some("🍃 & normal"));
    let replacement = "\\{ready} & 'shown' <wide>\r\nLine";
    let plan = plan_visual_state_setter_edit(&document, state, rows[0].node, replacement).unwrap();
    assert_eq!(plan.len(), 1);
    assert_eq!(Some(plan[0].span), rows[0].value_span);
    assert_eq!(
        plan[0].replacement,
        "{}\\{ready} &amp; &apos;shown&apos; &lt;wide>&#13;&#10;Line"
    );
    let result = TextPatch::apply_all(document.source(), plan).unwrap();
    assert!(result.contains("Keep source and 🍃 Unicode"));
    assert!(result.contains("s:Setter.Value='{}\\{ready}"));
    assert!(!result.replace("\r\n", "").contains('\n'));
    assert!(result.contains("Target=\"Title.(c:Grid.Row)\" Value=\"0\""));
    assert!(result.contains("Value=\"Wide\""));
    assert_eq!(rows[0].reason, None);
    assert!(
        plan_visual_state_setter_edit(&document, state, rows[0].node, "🍃 & normal")
            .unwrap()
            .is_empty()
    );
    assert!(
        plan_visual_state_setter_edit(&document, state, rows[0].node, "invalid\0value").is_err()
    );
}

#[test]
fn refuses_duplicate_targets_and_keeps_other_states_independent() {
    let document = document(
        r#"
            <Setter Target="Title.Opacity" Value="0.5" />
            <s:Setter Target="Title . Opacity" Value="{Binding Opacity}" />
            <Setter Target="Title.(c:Grid.Row)" Value="0" />
            <Setter Target="Title.(a:Grid.Row)" Value="1" />"#,
    );
    let state = compact(&document);
    let rows = visual_state_setters(&document, state).unwrap();
    assert_eq!(rows.len(), 4);
    for row in rows {
        assert!(row.reason.unwrap().contains("More than one"));
        assert!(plan_visual_state_setter_edit(&document, state, row.node, "1").is_err());
    }
    let wide = document.ast().find_name("Wide").unwrap();
    let wide_rows = visual_state_setters(&document, wide).unwrap();
    assert!(
        plan_visual_state_setter_edit(&document, state, wide_rows[0].node, "Wide now").is_err()
    );
    assert!(plan_visual_state_setter_edit(&document, wide, wide_rows[0].node, "Wide now").is_ok());
}

#[test]
fn preserves_bindings_property_elements_foreign_setters_and_duplicate_aliases() {
    let document = document(
        r#"
            <Setter Target="Title.Opacity" Value="{Binding Opacity}" />
            <Setter Target="Title.Background"><Setter.Value><SolidColorBrush Color="Red"/></Setter.Value></Setter>
            <Setter Value="32"><Setter.Target><TargetPropertyPath TargetName="Title" Path="FontSize" /></Setter.Target></Setter>
            <Setter Target="Title.MaxWidth" Value="10" s:Setter.Value="20" />
            <Setter Target="Title.Height" Property="Width" Value="10" />
            <f:Setter Target="Title.ZIndex" Value="4" />
            <Setter Target="Title.(unmapped:Grid.Row)" Value="2" />
            <Setter Target="Title.Width.Value" Value="32" />
            <Setter Target="Title.Text" Value="{}{Ready}" />"#,
    );
    let state = compact(&document);
    let rows = visual_state_setters(&document, state).unwrap();
    assert_eq!(rows.len(), 9);
    assert_eq!(rows[0].authored.as_deref(), Some("{Binding Opacity}"));
    assert_eq!(rows[0].value, None);
    for row in &rows[..8] {
        assert!(row.reason.is_some());
        assert!(plan_visual_state_setter_edit(&document, state, row.node, "100").is_err());
    }
    assert_eq!(rows[8].value.as_deref(), Some("{Ready}"));
    assert!(rows[8].reason.is_none());
    let plan =
        plan_visual_state_setter_edit(&document, state, rows[8].node, "{Binding LiteralText}")
            .unwrap();
    assert_eq!(plan[0].replacement, "{}{Binding LiteralText}");
}

#[test]
fn refuses_non_state_parents_and_parallel_setter_collections() {
    let document = document(
        r#"
            <Setter Target="Title.Text" Value="First" />
          </c:VisualState.Setters>
          <c:VisualState.Setters>
            <Setter Target="Title.Text" Value="Second" />"#,
    );
    assert!(visual_state_setters(&document, compact(&document)).is_err());
    assert!(visual_state_setters(&document, document.ast().root()).is_err());
}
