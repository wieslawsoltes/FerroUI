//! Contextual native panel layout authoring.
use crate::DesignerSession;
use crate::layout_property::{LayoutTarget, RustLayoutMap, RustSource};
use ferroui_base::layout::Orientation;
use ferroui_controls::{DockPanel, FlexPanel, StackPanel, WrapPanel};
use ferroui_designer_core::{Edit, NodeId};
use serde::Serialize;

#[path = "flow_layout_dock.rs"]
mod dock;
#[path = "flow_layout_field.rs"]
mod field;
#[path = "flow_layout_fields.rs"]
mod fields;
#[path = "flow_layout_wrap.rs"]
mod wrap;
use fields::Fields;

pub(crate) const FLOW_LAYOUT_LABEL: &str = "Edit flow layout";

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FlowAxis {
    Horizontal,
    Vertical,
}

impl From<Orientation> for FlowAxis {
    fn from(orientation: Orientation) -> Self {
        match orientation {
            Orientation::Horizontal => Self::Horizontal,
            Orientation::Vertical => Self::Vertical,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FlowLayoutKind {
    Choice,
    Number,
    Toggle,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FlowLayoutGroup {
    Flow,
    Main,
    Cross,
    Child,
}

#[derive(Clone, Copy, Serialize)]
pub(crate) struct FlowLayoutChoice {
    pub(crate) value: &'static str,
    pub(crate) label: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FlowLayoutModel {
    pub(crate) panel: NodeId,
    #[serde(rename = "type")]
    pub(crate) panel_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) child: Option<NodeId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) main_axis: Option<FlowAxis>,
    pub(crate) fields: Vec<FlowLayoutField>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FlowLayoutField {
    pub(crate) node: NodeId,
    pub(crate) key: &'static str,
    pub(crate) label: &'static str,
    pub(crate) group: FlowLayoutGroup,
    pub(crate) value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) authored: Option<String>,
    #[serde(skip_serializing_if = "slice_is_empty")]
    pub(crate) choices: &'static [FlowLayoutChoice],
    pub(crate) kind: FlowLayoutKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) minimum: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) allow_auto: Option<bool>,
    pub(crate) enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) disabled_reason: Option<String>,
}

fn slice_is_empty<T>(slice: &&[T]) -> bool {
    slice.is_empty()
}

struct Context<'a> {
    panel: LayoutTarget<'a>,
    child: Option<LayoutTarget<'a>>,
}

impl<'a> Context<'a> {
    fn find(
        session: &'a DesignerSession,
        node: NodeId,
        rust: Option<RustSource<'a>>,
    ) -> Result<Option<Self>, String> {
        let rust = rust.map(RustLayoutMap::new);
        let Some(selected) = LayoutTarget::find(session, node, rust.as_ref())? else {
            return Ok(None);
        };
        let is_flow = |target: &LayoutTarget<'_>| {
            target.layout.downcast_ref::<StackPanel>().is_some()
                || target.layout.downcast_ref::<FlexPanel>().is_some()
                || target.layout.downcast_ref::<WrapPanel>().is_some()
                || target.layout.downcast_ref::<DockPanel>().is_some()
        };
        if is_flow(&selected) {
            return Ok(Some(Self {
                panel: selected,
                child: None,
            }));
        }
        let Ok(owner) = crate::workspace_tools::parent(session, node) else {
            return Ok(None);
        };
        let Some(panel) = LayoutTarget::find(session, owner, rust.as_ref())?.filter(is_flow) else {
            return Ok(None);
        };
        if !selected
            .layout
            .visual_parent()
            .is_some_and(|parent| parent == panel.layout)
        {
            return Ok(None);
        }
        Ok(Some(Self {
            panel,
            child: Some(selected),
        }))
    }

    fn model(&self, fields: Fields<'_, '_>) -> Result<FlowLayoutModel, String> {
        let source = self
            .panel
            .session
            .document()
            .ast()
            .node(self.panel.node)
            .ok_or("The flow panel changed")?;
        Ok(FlowLayoutModel {
            panel: self.panel.node,
            panel_type: source.local_name().into(),
            name: source.xaml_name().map(str::to_owned),
            child: self.child.as_ref().map(|child| child.node),
            main_axis: fields.axis,
            fields: fields
                .items
                .into_iter()
                .map(|field| field.model())
                .collect(),
        })
    }
}

impl DesignerSession {
    pub(crate) fn flow_layout_model(
        &self,
        node: NodeId,
    ) -> Result<Option<FlowLayoutModel>, String> {
        let projection = self
            .rust
            .as_ref()
            .map(|rust| rust.projection())
            .transpose()?;
        self.flow_layout_model_with_source(
            node,
            projection
                .as_ref()
                .map(|projection| (self.authored_source(), projection)),
        )
    }

    pub(crate) fn flow_layout_model_with_source(
        &self,
        node: NodeId,
        rust: Option<RustSource<'_>>,
    ) -> Result<Option<FlowLayoutModel>, String> {
        let Some(context) = Context::find(self, node, rust)? else {
            return Ok(None);
        };
        context.model(Fields::of(&context)).map(Some)
    }

    pub(crate) fn apply_flow_layout(
        &mut self,
        node: NodeId,
        field_node: NodeId,
        key: &str,
        value: &str,
    ) -> Result<(), String> {
        let projection = self
            .rust
            .as_ref()
            .map(|rust| rust.projection())
            .transpose()?;
        let edits = self.plan_flow_layout(
            node,
            field_node,
            key,
            value,
            projection
                .as_ref()
                .map(|projection| (self.authored_source(), projection)),
        )?;
        self.apply_layout_source(FLOW_LAYOUT_LABEL, edits)
    }

    pub(crate) fn plan_flow_layout(
        &self,
        node: NodeId,
        field_node: NodeId,
        key: &str,
        value: &str,
        rust: Option<RustSource<'_>>,
    ) -> Result<Vec<Edit>, String> {
        self.ensure_writable().map_err(|error| error.to_string())?;
        if !self.can_manipulate() {
            return Err("The current design is read-only".into());
        }
        self.plan_flow_layout_draft(node, field_node, key, value, rust)
    }

    pub(crate) fn plan_flow_layout_draft(
        &self,
        node: NodeId,
        field_node: NodeId,
        key: &str,
        value: &str,
        rust: Option<RustSource<'_>>,
    ) -> Result<Vec<Edit>, String> {
        let context =
            Context::find(self, node, rust)?.ok_or("Select an authored flow panel or its child")?;
        let fields = Fields::of(&context);
        let field = fields
            .items
            .into_iter()
            .find(|field| field.node() == field_node && field.key() == key)
            .ok_or("This field does not belong to the selected flow layout")?;
        field.plan(value)
    }
}
